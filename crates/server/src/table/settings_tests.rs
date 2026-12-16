//! Параметры мира, генератор подземелий и медиатека на столе.

use std::sync::Arc;

use rustforge_protocol::media::{MediaAction, MediaKind};
use rustforge_protocol::settings::DungeonArgs;
use rustforge_protocol::{ClientMsg, MASTER_ID, ServerMsg};
use rustforge_storage::Store;
use serde_json::json;
use tokio::sync::broadcast;

use super::{Outbound, Table};

fn table() -> (Arc<Table>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    (
        Table::open(store, rustforge_systems::dev::dnd5e()).unwrap(),
        dir,
    )
}

fn reopen(dir: &tempfile::TempDir) -> Arc<Table> {
    Table::open(
        Store::open(dir.path()).unwrap(),
        rustforge_systems::dev::dnd5e(),
    )
    .unwrap()
}

fn seen(rx: &mut broadcast::Receiver<Arc<Outbound>>, viewer: &str) -> Vec<ServerMsg> {
    let mut out = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        out.extend(ev.for_viewer(viewer, rustforge_systems::dev::shared_dnd5e()));
    }
    out
}

fn denied(msgs: &[ServerMsg]) -> bool {
    msgs.iter().any(|m| matches!(m, ServerMsg::Denied { .. }))
}

fn set(key: &str, value: serde_json::Value) -> ClientMsg {
    ClientMsg::SetSetting {
        scope: "core".into(),
        key: key.into(),
        value,
    }
}

#[test]
fn master_changes_core_settings_within_limits() {
    let (table, dir) = table();
    let player = table.join("Аня", "", "t").unwrap().player.id;
    let mut rx = table.subscribe();
    table.act(&player, set("playerDrawing", json!(false)));
    assert!(denied(&seen(&mut rx, &player)), "параметры меняет мастер");
    for bad in [
        set("weatherDensity", json!(5)),
        set("attackFx", json!(3)),
        set("unknown", json!(true)),
        ClientMsg::SetSetting {
            scope: "weather".into(),
            key: "density".into(),
            value: json!(1),
        },
    ] {
        table.act(MASTER_ID, bad);
        assert!(denied(&seen(&mut rx, MASTER_ID)));
    }
    table.act(MASTER_ID, set("weatherDensity", json!(1.5)));
    table.act(MASTER_ID, set("playerDrawing", json!(false)));
    assert!(
        seen(&mut rx, &player)
            .iter()
            .any(|m| matches!(m, ServerMsg::Settings { .. }))
    );
    let table = {
        drop(table);
        reopen(&dir)
    };
    let s = table.snapshot(&player, None).settings;
    assert_eq!(s.get("core", "weatherDensity"), Some(&json!(1.5)));
    assert_eq!(s.get("core", "playerDrawing"), Some(&json!(false)));
}

#[test]
fn old_plugin_settings_move_to_core_and_the_rest_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    {
        let store = Store::open(dir.path()).unwrap();
        store
            .set_meta("plugins_enabled", r#"["weather","attack-fx"]"#)
            .unwrap();
        store
            .set_meta(
                "settings",
                r#"{"values":{"core":{"tokenNames":false},"weather":{"density":0.5},"attack-fx":{"sound":false,"speed":9},"gallery":{"x":1}}}"#,
            )
            .unwrap();
    }
    let table = reopen(&dir);
    let s = table.snapshot(MASTER_ID, None).settings;
    assert_eq!(s.values.len(), 1, "только раздел ядра: {s:?}");
    assert_eq!(s.get("core", "tokenNames"), Some(&json!(false)));
    assert_eq!(s.get("core", "weatherDensity"), Some(&json!(0.5)));
    assert_eq!(s.get("core", "attackSound"), Some(&json!(false)));
    // Значение вне границ не переносится.
    assert_eq!(s.get("core", "attackSpeed"), None);
}

fn dungeon(rooms: u8, preview: bool) -> ClientMsg {
    ClientMsg::Dungeon {
        args: DungeonArgs {
            name: "Каменный склеп".into(),
            seed: Some(24),
            rooms,
            torches: true,
            chests: true,
            secrets: true,
            entrance: 0,
            campaign: None,
        },
        preview,
    }
}

#[test]
fn dungeon_generator_creates_a_persisted_scene_with_system_chests() {
    let (table, dir) = table();
    let player = table.join("Аня", "", "t").unwrap().player.id;
    let mut events = table.subscribe();
    table.act(&player, dungeon(6, false));
    assert!(
        denied(&seen(&mut events, &player)),
        "подземелья создаёт мастер"
    );
    table.act(MASTER_ID, dungeon(0, false));
    assert!(
        seen(&mut events, MASTER_ID)
            .iter()
            .any(|m| matches!(m, ServerMsg::Denied { reason } if reason.contains("комнат")))
    );

    // Предпросмотр — только мастеру, сцены не создаёт.
    let scenes = || table.snapshot(MASTER_ID, None).library.unwrap().scenes;
    let before = scenes().len();
    table.act(MASTER_ID, dungeon(6, true));
    let msgs = seen(&mut events, MASTER_ID);
    let preview = msgs
        .iter()
        .find_map(|m| match m {
            ServerMsg::DungeonPreview { preview } => Some(preview),
            _ => None,
        })
        .expect("предпросмотр");
    assert_eq!(preview.rooms.len(), 6);
    assert!(preview.png.starts_with("iVBOR"));
    assert!(
        !seen(&mut events, &player)
            .iter()
            .any(|m| matches!(m, ServerMsg::DungeonPreview { .. }))
    );
    assert_eq!(scenes().len(), before);

    table.act(MASTER_ID, dungeon(6, false));
    let scenes_now = scenes();
    assert_eq!(scenes_now.len(), before + 1);
    let id = scenes_now
        .iter()
        .find(|s| s.name == "Каменный склеп")
        .unwrap()
        .id
        .clone();
    let content = table.snapshot(MASTER_ID, Some(&id)).content;
    assert!(content.scene.lighting.vision && content.scene.lighting.fog);
    assert!(content.walls.iter().any(|w| w.door.is_some()));
    assert!(
        content
            .walls
            .iter()
            .any(|w| w.door.as_ref().is_some_and(|d| d.secret))
    );
    assert!(content.lights.iter().all(|l| l.flame));
    // Сундук D&D — данные системы, а не картинка.
    assert!(
        content
            .objects
            .iter()
            .any(|o| o.system.0.contains_key("chest") && o.asset.is_empty())
    );
    let map = content.scene.map.clone().unwrap();
    let image = image::open(table.asset_path(&map.asset).unwrap()).unwrap();
    assert_eq!(
        image.width(),
        content.scene.grid.cols * content.scene.grid.size
    );

    drop(table);
    let table = reopen(&dir);
    let content = table.snapshot(MASTER_ID, Some(&id)).content;
    assert_eq!(content.scene.map.unwrap(), map);
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbaImage::new(w, h)
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

fn media(action: MediaAction) -> ClientMsg {
    ClientMsg::Media { action }
}

#[test]
fn media_library_is_master_only_and_kept_in_world() {
    let (table, dir) = table();
    let player = table.join("Аня", "", "t").unwrap().player.id;
    let asset = table.put_asset(&png(30, 20), "png").unwrap();
    assert!(
        table.snapshot(&player, None).media.is_none(),
        "игроку медиатеку не шлём"
    );
    // Файл мира виден сразу — без папки.
    let lib = table.snapshot(MASTER_ID, None).media.unwrap();
    let file = lib.files.iter().find(|f| f.asset == asset).unwrap();
    assert_eq!(file.folder, "");
    assert_eq!(file.size, Some([30, 20]));
    assert_eq!(file.kind, MediaKind::Image);

    let mut rx = table.subscribe();
    table.act(
        &player,
        media(MediaAction::NewFolder {
            path: "Карты".into(),
        }),
    );
    assert!(denied(&seen(&mut rx, &player)), "медиатеку правит мастер");

    table.act(
        MASTER_ID,
        media(MediaAction::NewFolder {
            path: "Карты/ Подземелья ".into(),
        }),
    );
    let edit = |folder: &str| {
        media(MediaAction::Edit {
            asset: asset.clone(),
            name: "Склеп".into(),
            folder: folder.into(),
            tags: "вода".into(),
        })
    };
    table.act(MASTER_ID, edit("Нет такой"));
    assert!(denied(&seen(&mut rx, MASTER_ID)));
    table.act(MASTER_ID, edit("Карты/Подземелья"));
    let msgs = seen(&mut rx, MASTER_ID);
    assert!(!denied(&msgs));
    assert!(
        seen(&mut rx, &player)
            .iter()
            .all(|m| !matches!(m, ServerMsg::Media { .. })),
        "игрок не получает правки медиатеки"
    );
    let ServerMsg::Media { media: lib } = msgs.last().unwrap() else {
        panic!("ожидалась медиатека")
    };
    assert_eq!(lib.folders, ["Карты", "Карты/Подземелья"]);

    // Удалённая папка отдаёт содержимое родителю.
    table.act(
        MASTER_ID,
        media(MediaAction::DeleteFolder {
            path: "Карты/Подземелья".into(),
        }),
    );
    let scene = table.snapshot(MASTER_ID, None).content.scene.id;
    table.act(
        MASTER_ID,
        media(MediaAction::UseAsMap {
            asset: asset.clone(),
            scene: scene.clone(),
        }),
    );
    assert!(!denied(&seen(&mut rx, MASTER_ID)));

    drop(table);
    let table = reopen(&dir);
    let view = table.snapshot(MASTER_ID, None);
    let map = view.content.scene.map.unwrap();
    assert_eq!(
        (map.asset.as_str(), map.width, map.height),
        (asset.as_str(), 30, 20)
    );
    let lib = view.media.unwrap();
    assert_eq!(lib.folders, ["Карты"]);
    let file = lib.files.iter().find(|f| f.asset == asset).unwrap();
    assert_eq!(
        (file.name.as_str(), file.folder.as_str(), file.tags.as_str()),
        ("Склеп", "Карты", "вода")
    );

    // Мастер видит, где файл нужен; удалённый пропадает и из папки мира.
    assert!(file.used[0].starts_with("сцена"));
    table.act(
        MASTER_ID,
        media(MediaAction::Remove {
            asset: asset.clone(),
        }),
    );
    let view = table.snapshot(MASTER_ID, None);
    assert!(view.media.unwrap().files.iter().all(|f| f.asset != asset));
    assert!(table.asset_path(&asset).is_none());
}
