//! Экспорт и импорт мира одним архивом `.zip`:
//! `world.sqlite` (целостная копия) + `assets/<файлы>`.

use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;

use anyhow::{Context, Result, bail};
use rusqlite::Connection;
use serde_json::Value;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::{ASSETS_DIR, DB_FILE, Store, is_safe_asset_name};

/// Предел распакованного размера архива (защита от «zip-бомб»).
const MAX_UNPACKED: u64 = 4 * 1024 * 1024 * 1024;
pub const MAX_ARCHIVE_SIZE: u64 = MAX_UNPACKED + 64 * 1024 * 1024;
const CAMPAIGN_ARCHIVE: &str = "campaign_archive";
/// Подписи медиатеки: в архив кампании идут только подписи её файлов.
const META_MEDIA: &str = "media";
/// Настройки, которые относятся к миру целиком и в архив кампании не идут.
const WORLD_ONLY: [&str; 7] = [
    "name",
    "active_scene",
    "combat",
    "world_picture",
    // Какая идёт сессия и её черновик итогов.
    "session",
    META_MEDIA,
    CAMPAIGN_ARCHIVE,
];

/// Собрать картинки и звуки, на которые ссылается запись: любая строка,
/// совпадающая с именем файла в папке мира. Так архив не зависит от того,
/// как игровая система раскладывает свои данные.
fn mentioned_assets(store: &Store, value: &Value, out: &mut HashSet<String>) {
    match value {
        Value::String(s) => {
            if store.asset_path(s).is_some() {
                out.insert(s.clone());
            }
        }
        Value::Array(items) => items.iter().for_each(|v| mentioned_assets(store, v, out)),
        Value::Object(map) => map.values().for_each(|v| mentioned_assets(store, v, out)),
        _ => {}
    }
}

/// Сохранить мир в архив `dest`.
pub fn export_world(store: &Store, dest: &Path) -> Result<()> {
    export_snapshot(store, dest, false)
}

/// Копия для коллеги сохраняет игроков и героев, но выдаёт новые ключи входа.
pub fn export_shared_world(store: &Store, dest: &Path) -> Result<()> {
    export_snapshot(store, dest, true)
}

fn export_snapshot(store: &Store, dest: &Path, rotate_keys: bool) -> Result<()> {
    let tmp = tempfile::tempdir_in(parent(dest))?;
    let db = tmp.path().join(DB_FILE);
    store.backup_to(&db)?;
    if rotate_keys {
        let mut conn = Connection::open(&db)?;
        let tx = conn.transaction()?;
        for player in store.players()? {
            tx.execute(
                "UPDATE players SET token = ?1 WHERE id = ?2",
                (new_id(), player.id),
            )?;
        }
        tx.commit()?;
    }
    write_zip(&db, &store.dir().join(ASSETS_DIR), dest)
}

/// Кампания переносится как отдельный мир, с общим справочником исходного мира.
pub fn export_campaign(store: &Store, id: &str, dest: &Path) -> Result<()> {
    let campaign = store
        .campaigns()?
        .into_iter()
        .find(|campaign| campaign.id == id)
        .context("такой кампании нет")?;
    let tmp = tempfile::tempdir_in(parent(dest))?;
    let copy = Store::open_briefly(tmp.path())?;
    let tx = copy.conn.unchecked_transaction()?;
    // Система мира, параметры и домашние правила.
    for (key, value) in store.metas()? {
        if !WORLD_ONLY.contains(&key.as_str()) {
            copy.set_meta(&key, &value)?;
        }
    }
    copy.set_meta("name", &campaign.name)?;
    copy.set_meta(CAMPAIGN_ARCHIVE, id)?;
    copy.save_campaign(&campaign)?;

    let active = store.meta("active_scene")?;
    let mut chosen = None;
    let mut assets = HashSet::new();
    let characters = store.characters::<Value>()?;
    let mut referenced_heroes = HashSet::new();
    for scene in store.scenes()?.into_iter().filter(|s| s.campaign_id == id) {
        if chosen.is_none() || active.as_ref() == Some(&scene.id) {
            chosen = Some(scene.id.clone());
        }
        if let Some(map) = &scene.map {
            assets.insert(map.asset.clone());
            assets.extend(map.still.clone());
        }
        if let Some(audio) = &scene.audio {
            assets.extend(
                audio
                    .playlist
                    .iter()
                    .filter(|t| !t.asset.starts_with("https://"))
                    .map(|track| track.asset.clone()),
            );
            assets.extend(
                audio
                    .sources
                    .iter()
                    .map(|source| source.track.asset.clone()),
            );
        }
        copy.save_scene(&scene)?;
        for mut token in store.tokens(&scene.id)? {
            token.owner = None;
            if let Some(hero) = &token.character {
                referenced_heroes.insert(hero.clone());
            }
            // Картинка токена и картинки данных системы на нём (например, товары магазина).
            mentioned_assets(store, &serde_json::to_value(&token)?, &mut assets);
            copy.save_token(&scene.id, &token)?;
        }
        for object in store.objects(&scene.id)? {
            assets.insert(object.asset.clone());
            copy.save_object(&scene.id, &object)?;
        }
        for note in store.notes(&scene.id)? {
            copy.save_note(&scene.id, &note)?;
        }
        for wall in store.walls(&scene.id)? {
            copy.save_wall(&scene.id, &wall)?;
        }
        for light in store.lights(&scene.id)? {
            copy.save_light(&scene.id, &light)?;
        }
        for drawing in store.drawings(&scene.id)? {
            copy.save_drawing(&scene.id, &drawing)?;
        }
        for mechanism in store.mechanisms(&scene.id)? {
            copy.save_mechanism(&scene.id, &mechanism)?;
        }
        for zone in store.zones(&scene.id)? {
            copy.save_zone(&scene.id, &zone)?;
        }
        copy.save_fog(&scene.id, &store.fog(&scene.id)?)?;
        copy.save_explored(&scene.id, &store.explored(&scene.id)?)?;
    }
    if let Some(scene) = chosen {
        copy.set_meta("active_scene", &scene)?;
    }
    // Героев хранилище не разбирает: берёт id и владельца, а картинки ищет по всему листу.
    for mut hero in characters {
        let Some(id) = hero.get("id").and_then(Value::as_str).map(str::to_owned) else {
            continue;
        };
        if !referenced_heroes.contains(&id) {
            continue;
        }
        if let Some(owner) = hero.get_mut("owner") {
            *owner = Value::Null;
        }
        mentioned_assets(store, &hero, &mut assets);
        copy.save_character(&id, &hero)?;
    }
    for article in store.articles()? {
        mentioned_assets(store, &serde_json::to_value(&article)?, &mut assets);
        copy.save_article(&article)?;
    }
    for (id, asset) in store.wiki_art()? {
        copy.save_wiki_art(&id, Some(&asset))?;
        assets.insert(asset);
    }
    for template in store.templates()? {
        copy.save_template(&template)?;
    }
    for item in store.items()? {
        mentioned_assets(store, &serde_json::to_value(&item)?, &mut assets);
        copy.save_item(&item)?;
    }
    for pack in store.packs()? {
        copy.save_pack(&pack)?;
    }
    for table in store.roll_tables()? {
        copy.save_roll_table(&table)?;
    }
    // Встречи других кампаний привязаны к их сценам и остаются дома.
    let elsewhere: HashSet<String> = store
        .scenes()?
        .into_iter()
        .filter(|s| s.campaign_id != id)
        .map(|s| s.id)
        .collect();
    for encounter in store.encounters()? {
        if encounter
            .scene
            .as_ref()
            .is_some_and(|s| elsewhere.contains(s))
        {
            continue;
        }
        mentioned_assets(store, &serde_json::to_value(&encounter)?, &mut assets);
        copy.save_encounter(&encounter)?;
    }
    for quest in store.quests()? {
        copy.save_quest(&quest)?;
    }
    // Игроки в архив не идут, поэтому и показанное — только общее.
    for handout in store.handouts()?.into_iter().filter(|h| h.to.is_empty()) {
        mentioned_assets(store, &serde_json::to_value(&handout)?, &mut assets);
        copy.save_handout(&handout)?;
    }
    for version in store.notes_versions(u32::MAX)? {
        copy.save_notes(&version, u32::MAX)?;
    }
    for recipe in store.recipes::<Value>()? {
        if let Some(id) = recipe.get("id").and_then(Value::as_str) {
            copy.save_recipe(id, &recipe)?;
        }
    }
    if let Some(media) = store.meta(META_MEDIA)? {
        copy.set_meta(META_MEDIA, &media_of(&media, &assets))?;
    }
    tx.commit()?;

    for asset in assets {
        if let Some(path) = store.asset_path(&asset) {
            std::fs::copy(path, copy.assets.join(asset))?;
        }
    }
    export_world(&copy, dest)
}

/// Подписи медиатеки только для файлов `assets`.
fn media_of(json: &str, assets: &HashSet<String>) -> String {
    let mut media: Value = serde_json::from_str(json).unwrap_or_default();
    if let Some(files) = media.get_mut("files").and_then(Value::as_object_mut) {
        files.retain(|asset, _| assets.contains(asset));
    }
    if let Some(removed) = media.get_mut("removed").and_then(Value::as_array_mut) {
        removed.retain(|asset| asset.as_str().is_some_and(|a| assets.contains(a)));
    }
    media.to_string()
}

fn write_zip(db: &Path, assets: &Path, dest: &Path) -> Result<()> {
    let mut output = tempfile::NamedTempFile::new_in(parent(dest))?;
    {
        let mut zip = ZipWriter::new(output.as_file_mut());
        let packed = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        // Картинки уже сжаты — не тратим время.
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        zip.start_file(DB_FILE, packed)?;
        let mut total = std::io::copy(&mut File::open(db)?, &mut zip)?;
        if assets.is_dir() {
            for entry in std::fs::read_dir(assets)? {
                let entry = entry?;
                let name = entry.file_name().to_string_lossy().into_owned();
                if entry.file_type()?.is_file() && is_safe_asset_name(&name) {
                    zip.start_file(format!("{ASSETS_DIR}/{name}"), stored)?;
                    total += std::io::copy(&mut File::open(entry.path())?, &mut zip)?;
                    if total > MAX_UNPACKED {
                        bail!("архив слишком большой");
                    }
                }
            }
        }
        zip.finish()?.flush()?;
    }
    if output.as_file().metadata()?.len() > MAX_ARCHIVE_SIZE
        || std::fs::metadata(db)?.len() > MAX_UNPACKED
    {
        bail!("архив слишком большой");
    }
    output.persist(dest)?;
    Ok(())
}

/// Распаковать архив мира в новую папку `dest` (её не должно существовать).
/// Принимаются только `world.sqlite` и `assets/<безопасное имя>`.
pub fn import_world(archive: &Path, dest: &Path) -> Result<()> {
    if dest.exists() {
        bail!("папка {} уже существует", dest.display());
    }
    let mut zip = ZipArchive::new(File::open(archive).context("не удалось открыть архив")?)
        .context("файл не похож на архив мира")?;
    let staging = tempfile::Builder::new()
        .prefix(".import-")
        .tempdir_in(parent(dest))?;
    let dir = staging.path().join("world");
    std::fs::create_dir_all(dir.join(ASSETS_DIR))?;
    let mut left = MAX_UNPACKED;
    {
        for i in 0..zip.len() {
            let file = zip.by_index(i)?;
            if file.is_dir() {
                continue;
            }
            let name = file.name()?.replace('\\', "/");
            let target = if name == DB_FILE {
                dir.join(DB_FILE)
            } else if let Some(asset) = name.strip_prefix(&format!("{ASSETS_DIR}/"))
                && archive_asset_name(asset)
            {
                dir.join(ASSETS_DIR).join(asset)
            } else {
                continue; // Чужие файлы молча пропускаем.
            };
            if file.size() > left {
                bail!("архив слишком большой");
            }
            let mut out = OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(target)?;
            let written = std::io::copy(&mut file.take(left + 1), &mut out)?;
            if written > left {
                bail!("архив слишком большой");
            }
            left -= written;
        }
        if !dir.join(DB_FILE).is_file() {
            bail!("в архиве нет {DB_FILE} — это не архив мира");
        }
    }
    {
        let store = Store::open_briefly(&dir).context("база мира в архиве повреждена")?;
        if let Some(id) = store.meta(CAMPAIGN_ARCHIVE)? {
            let mut campaign = store
                .campaigns()?
                .into_iter()
                .find(|c| c.id == id)
                .context("в архиве нет кампании")?;
            campaign.id = new_id();
            store.save_campaign(&campaign)?;
            for mut scene in store.scenes()?.into_iter().filter(|s| s.campaign_id == id) {
                scene.campaign_id = campaign.id.clone();
                store.save_scene(&scene)?;
            }
            store.delete_campaign(&id)?;
            store.set_meta(CAMPAIGN_ARCHIVE, &campaign.id)?;
        }
    }
    std::fs::rename(dir, dest)?;
    Ok(())
}

fn archive_asset_name(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    is_safe_asset_name(name)
        && !name.ends_with('.')
        && !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !(stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit())
}

fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{scene, token};
    use crate::{StoredPlayer, WorldArticle};
    use rustforge_protocol::mechanism::{Mechanism, MechanismKind};
    use rustforge_protocol::wiki::{WikiDraft, WikiSection};
    use rustforge_protocol::{Campaign, MapImage, Note};

    #[test]
    fn export_then_import_roundtrip() {
        let src = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let store = Store::open(src.path()).unwrap();
        store.set_meta("name", "Тени").unwrap();
        store.save_scene(&scene("s1")).unwrap();
        store.save_token("s1", &token("a", 3)).unwrap();
        let asset = store.put_asset(b"fake-png", "png").unwrap();

        let zip_path = out.path().join("world.zip");
        export_world(&store, &zip_path).unwrap();

        let dest = out.path().join("imported");
        import_world(&zip_path, &dest).unwrap();
        let s = Store::open(&dest).unwrap();
        assert_eq!(s.meta("name").unwrap().as_deref(), Some("Тени"));
        assert_eq!(s.tokens("s1").unwrap()[0].col, 3);
        assert!(s.asset_path(&asset).is_some());
        // Повторный импорт в ту же папку запрещён.
        assert!(import_world(&zip_path, &dest).is_err());
    }

    #[test]
    fn campaign_carries_only_its_scenes_and_imports_as_distinct_copies() {
        let src = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let store = Store::open(src.path()).unwrap();
        store
            .save_campaign(&Campaign {
                id: "a".into(),
                name: "Берег".into(),
                calendar: Default::default(),
                detour: None,
                scene_folders: Vec::new(),
                scene_order: Vec::new(),
                long_rests: Default::default(),
            })
            .unwrap();
        store
            .save_campaign(&Campaign {
                id: "b".into(),
                name: "Горы".into(),
                calendar: Default::default(),
                detour: None,
                scene_folders: Vec::new(),
                scene_order: Vec::new(),
                long_rests: Default::default(),
            })
            .unwrap();
        let image = store.put_asset(b"map", "png").unwrap();
        let unrelated = store.put_asset(b"other map", "png").unwrap();
        let mut shore = scene("s1");
        shore.campaign_id = "a".into();
        shore.map = Some(MapImage {
            asset: image.clone(),
            width: 50,
            height: 50,
            still: None,
        });
        let mut mountains = scene("s2");
        mountains.campaign_id = "b".into();
        mountains.map = Some(MapImage {
            asset: unrelated.clone(),
            width: 60,
            height: 60,
            still: None,
        });
        store.save_scene(&shore).unwrap();
        store.save_scene(&mountains).unwrap();
        store.set_meta("active_scene", "s2").unwrap();
        store.save_fog("s1", &[[1, 2]]).unwrap();
        store.save_explored("s1", &[[3, 4]]).unwrap();
        for (key, value) in [
            ("system_id", "d6"),
            ("level_after_long_rest", "1"),
            ("combat", "{}"),
        ] {
            store.set_meta(key, value).unwrap();
        }
        let labels = serde_json::json!({
            "folders": ["Карты"],
            "files": {
                (image.clone()): { "name": "Берег", "folder": "Карты" },
                (unrelated.clone()): { "name": "Горы", "folder": "Карты" },
            },
        });
        store.set_meta("media", &labels.to_string()).unwrap();
        let lever = Mechanism {
            id: "m1".into(),
            kind: MechanismKind::Lever,
            col: 1,
            row: 2,
            label: "Рычаг у ворот".into(),
            on: false,
            hidden: false,
            links: Vec::new(),
        };
        store.save_mechanism("s1", &lever).unwrap();
        let stairs = rustforge_protocol::zone::Zone {
            id: "z1".into(),
            name: "Лестница вниз".into(),
            col: 1,
            row: 1,
            w: 2,
            h: 1,
            hidden: false,
            off: false,
            spent: false,
            pair: None,
            what: rustforge_protocol::zone::ZoneKind::Passage {
                to: Some(rustforge_protocol::zone::ZoneSpot {
                    scene_id: "s1".into(),
                    col: 5,
                    row: 5,
                }),
                who: Default::default(),
            },
        };
        store.save_zone("s1", &stairs).unwrap();
        let mut owned = token("t1", 3);
        owned.owner = Some("p1".into());
        owned.character = Some("h1".into());
        store.save_token("s1", &owned).unwrap();
        // Лист героя хранилище не разбирает: картинка найдётся в любом месте данных системы.
        let portrait = store.put_asset(b"portrait", "png").unwrap();
        let hero = serde_json::json!({
            "id": "h1",
            "owner": "p1",
            "sheet": { "portrait": { "kind": "upload", "asset": portrait } },
        });
        store.save_character("h1", &hero).unwrap();
        let stranger_art = store.put_asset(b"stranger", "png").unwrap();
        let stranger = serde_json::json!({ "id": "h2", "sheet": { "image": stranger_art } });
        store.save_character("h2", &stranger).unwrap();
        let note = Note {
            mechanism: None,
            id: "n1".into(),
            x: 10.0,
            y: 20.0,
            title: "Ключ".into(),
            text: "Под камнем".into(),
            system: Default::default(),
        };
        store.save_note("s1", &note).unwrap();
        let article = WorldArticle {
            id: "lore".into(),
            draft: WikiDraft {
                section: WikiSection::Plot,
                title: "Легенда".into(),
                summary: String::new(),
                body: "Первая глава".into(),
                visible: false,
                pages: Vec::new(),
                system: Default::default(),
            },
        };
        store.save_article(&article).unwrap();
        let artwork = store.put_asset(b"illustration", "webp").unwrap();
        store.save_wiki_art(&article.id, Some(&artwork)).unwrap();

        use rustforge_protocol::campaign::{Encounter, Handout, NotesVersion, Quest};
        let meeting = |id: &str, scene: Option<&str>| Encounter {
            id: id.into(),
            name: "Засада".into(),
            scene: scene.map(Into::into),
            spots: false,
            tokens: Vec::new(),
        };
        for e in [
            meeting("e1", Some("s1")),
            meeting("e2", Some("s2")),
            meeting("e3", None),
        ] {
            store.save_encounter(&e).unwrap();
        }
        let quest = Quest {
            id: "q1".into(),
            name: "Караван".into(),
            ..Default::default()
        };
        store.save_quest(&quest).unwrap();
        let picture = store.put_asset(b"handout", "png").unwrap();
        for (id, to) in [("h1", Vec::new()), ("h2", vec!["p1".to_owned()])] {
            let handout = Handout {
                id: id.into(),
                title: "Карта".into(),
                to,
                asset: Some(picture.clone()),
                article: None,
            };
            store.save_handout(&handout).unwrap();
        }
        let version = NotesVersion {
            id: 1,
            text: "Барон лжёт".into(),
            by: "Аня".into(),
            at: 5,
        };
        store.save_notes(&version, 50).unwrap();
        store.set_meta("session", "{}").unwrap();

        let zip = out.path().join("campaign.zip");
        assert!(export_campaign(&store, "missing", &zip).is_err());
        export_campaign(&store, "a", &zip).unwrap();
        let first = out.path().join("first");
        let second = out.path().join("second");
        import_world(&zip, &first).unwrap();
        import_world(&zip, &second).unwrap();
        let first = Store::open(&first).unwrap();
        let second = Store::open(&second).unwrap();
        let campaigns = first.campaigns().unwrap();
        assert_eq!(campaigns.len(), 1);
        assert_ne!(campaigns[0].id, "a");
        assert_ne!(campaigns, second.campaigns().unwrap());
        let scenes = first.scenes().unwrap();
        assert_eq!(scenes.len(), 1);
        assert_eq!(scenes[0].campaign_id, campaigns[0].id);
        assert_eq!(first.meta("active_scene").unwrap().as_deref(), Some("s1"));
        assert_eq!(first.fog("s1").unwrap(), [[1, 2]]);
        assert_eq!(first.explored("s1").unwrap(), [[3, 4]]);
        assert_eq!(first.mechanisms("s1").unwrap(), [lever]);
        assert_eq!(first.zones("s1").unwrap(), [stairs]);
        assert_eq!(first.meta("system_id").unwrap().as_deref(), Some("d6"));
        assert_eq!(
            first.meta("level_after_long_rest").unwrap().as_deref(),
            Some("1")
        );
        assert_eq!(first.meta("combat").unwrap(), None);
        let media: Value = serde_json::from_str(&first.meta("media").unwrap().unwrap()).unwrap();
        let files = media["files"].as_object().unwrap();
        assert_eq!(files.keys().collect::<Vec<_>>(), [&image]);
        assert_eq!(first.notes("s1").unwrap(), [note]);
        assert_eq!(first.articles().unwrap(), [article]);
        assert_eq!(
            first.wiki_art().unwrap(),
            [("lore".into(), artwork.clone())]
        );
        assert!(first.asset_path(&artwork).is_some());
        assert_eq!(first.tokens("s1").unwrap()[0].owner, None);
        assert_eq!(store.tokens("s1").unwrap()[0].owner.as_deref(), Some("p1"));
        assert!(first.asset_path(&image).is_some());
        assert!(first.asset_path(&unrelated).is_none());
        let heroes = first.characters::<Value>().unwrap();
        assert_eq!(heroes.len(), 1, "только герой, стоящий на сцене кампании");
        assert_eq!(heroes[0]["id"], "h1");
        assert_eq!(heroes[0]["owner"], Value::Null);
        assert!(first.asset_path(&portrait).is_some());
        assert!(first.asset_path(&stranger_art).is_none());
        let kept: Vec<_> = first.encounters().unwrap();
        assert_eq!(
            kept.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
            ["e1", "e3"],
            "встреча чужой сцены осталась"
        );
        assert_eq!(first.quests().unwrap(), [quest]);
        let shown = first.handouts().unwrap();
        assert_eq!((shown.len(), shown[0].id.as_str()), (1, "h1"));
        assert!(first.asset_path(&picture).is_some());
        assert_eq!(first.notes_versions(5).unwrap(), [version]);
        assert_eq!(first.meta("session").unwrap(), None);
    }

    #[test]
    fn shared_copy_rotates_login_keys() {
        let src = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let store = Store::open(src.path()).unwrap();
        let player = StoredPlayer {
            id: "p1".into(),
            name: "Игрок".into(),
            token: "original".into(),
            color: "#fff".into(),
        };
        store.add_player(&player, 0).unwrap();
        let zip = out.path().join("shared.zip");
        export_shared_world(&store, &zip).unwrap();
        let dest = out.path().join("copy");
        import_world(&zip, &dest).unwrap();
        let mut imported = Store::open(&dest).unwrap().players().unwrap().remove(0);
        assert_ne!(imported.token, player.token);
        imported.token = player.token.clone();
        assert_eq!(imported, player);
        assert_eq!(store.players().unwrap(), [player]);
    }

    #[test]
    fn rejects_foreign_archives_and_paths() {
        let out = tempfile::tempdir().unwrap();
        let zip_path = out.path().join("evil.zip");
        {
            let mut zip = ZipWriter::new(File::create(&zip_path).unwrap());
            let o = SimpleFileOptions::default();
            zip.start_file("../escape.txt", o).unwrap();
            zip.write_all(b"x").unwrap();
            zip.start_file("assets/../../x.png", o).unwrap();
            zip.write_all(b"x").unwrap();
            zip.finish().unwrap();
        }
        let dest = out.path().join("w");
        assert!(import_world(&zip_path, &dest).is_err());
        assert!(!dest.exists());
        assert!(!out.path().join("escape.txt").exists());
    }
}
