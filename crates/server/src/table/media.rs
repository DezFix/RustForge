//! Медиатека мира: подписи и папки для файлов мира. Видит и правит только мастер.

use std::collections::{BTreeMap, BTreeSet};

use rustforge_protocol::media::{MediaAction, MediaFile, MediaKind, MediaLibrary};
use rustforge_protocol::{MapImage, ServerMsg};
use rustforge_storage::{MediaListing, media_listing};
use serde::{Deserialize, Serialize};

use super::{Inner, Outbound, Table, Visibility};

/// Подписи медиатеки (`meta`).
const META_MEDIA: &str = "media";

/// Подпись файла.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Label {
    name: String,
    folder: String,
    #[serde(default)]
    tags: String,
    /// Неподвижный кадр видео.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    still: Option<String>,
}

/// Что хранится в мире.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Stored {
    #[serde(default)]
    folders: BTreeSet<String>,
    #[serde(default)]
    files: BTreeMap<String, Label>,
}

/// Что было в папке медиатеки при последней сверке.
#[derive(Default)]
pub(super) struct Seen {
    done: Option<MediaListing>,
    /// Новый вид папки: принимается, когда перестал меняться (файл докопирован).
    pending: Option<MediaListing>,
}

/// Отправить файл в корзину. Отдельный поток: оболочка Windows требует своих
/// настроек COM, а этот поток уже мог выбрать другие.
fn discard(path: std::path::PathBuf) -> R {
    #[cfg(test)]
    let throw = |p: &std::path::Path| std::fs::remove_file(p).map_err(|e| e.to_string());
    #[cfg(not(test))]
    let throw = |p: &std::path::Path| trash::delete(p).map_err(|e| e.to_string());
    std::thread::spawn(move || throw(&path))
        .join()
        .unwrap_or_else(|_| Err("сбой корзины".into()))
        .map_err(|e| {
            tracing::error!("файл не ушёл в корзину: {e}");
            "Не удалось перенести файл в корзину: возможно, он открыт в другой программе.".into()
        })
}

type R = Result<(), String>;

fn load(store: &rustforge_storage::Store) -> Stored {
    store
        .meta(META_MEDIA)
        .ok()
        .flatten()
        .and_then(|j| serde_json::from_str(&j).ok())
        .unwrap_or_default()
}

fn save(store: &rustforge_storage::Store, stored: &Stored) -> R {
    let json = serde_json::to_string(stored).map_err(|e| e.to_string())?;
    store.set_meta(META_MEDIA, &json).map_err(|e| {
        tracing::error!("не удалось сохранить медиатеку: {e:#}");
        "Не удалось сохранить медиатеку.".to_owned()
    })
}

/// Путь папки без лишних пробелов и пустых частей; `None` — недопустимый.
fn clean_path(path: &str) -> Option<String> {
    let parts: Vec<&str> = path.split('/').map(str::trim).collect();
    if path.trim().is_empty()
        || parts.len() > 6
        || parts.iter().any(|p| p.is_empty() || p.chars().count() > 60)
    {
        return None;
    }
    Some(parts.join("/"))
}

/// Завести папку вместе со всеми, в которых она лежит.
fn add_folders(stored: &mut Stored, path: &str) {
    let mut at = path;
    while !at.is_empty() {
        stored.folders.insert(at.to_owned());
        at = parent(at);
    }
}

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(p, _)| p)
}

/// Путь `at` внутри `old` переносится под `new` (пусто — корень).
fn rebase(at: &str, old: &str, new: &str) -> Option<String> {
    let rest = if at == old {
        ""
    } else {
        at.strip_prefix(old)?.strip_prefix('/')?
    };
    Some(
        [new, rest]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("/"),
    )
}

impl Inner {
    /// Медиатека для мастера: все файлы мира, подписанные и нет.
    pub(super) fn media(&self) -> MediaLibrary {
        let stored = load(&self.store);
        // Неподписанным файлам — понятные названия по тому, где они нужны.
        let mut known: BTreeMap<String, String> = BTreeMap::new();
        for s in &self.scenes {
            if let Some(map) = &s.scene.map {
                known
                    .entry(map.asset.clone())
                    .or_insert_with(|| format!("Карта: {}", s.scene.name));
                if let Some(still) = &map.still {
                    known
                        .entry(still.clone())
                        .or_insert_with(|| format!("Кадр: {}", s.scene.name));
                }
            }
        }
        let mut names = self.store.asset_names().unwrap_or_default();
        names.retain(|n| rustforge_storage::is_media_file(n));
        // Кадры видео — служебные: в списке только само видео.
        let stills: BTreeSet<&String> = names
            .iter()
            .filter_map(|n| stored.files.get(n)?.still.as_ref())
            .collect();
        let stills: Vec<String> = stills.into_iter().cloned().collect();
        names.retain(|n| !stills.contains(n));
        let mut used = self.media_users(&names);
        let mut files = Vec::new();
        for asset in names {
            let Some(path) = self.store.asset_path(&asset) else {
                continue;
            };
            let sound = rustforge_storage::is_sound_asset(&asset);
            let video = rustforge_storage::is_video_asset(&asset);
            let label = stored.files.get(&asset).cloned().unwrap_or_else(|| Label {
                name: known.get(&asset).cloned().unwrap_or_else(|| {
                    // Файл, положенный в папку мастером, зовётся своим именем.
                    let stem = asset.rsplit_once('.').map_or(asset.as_str(), |(s, _)| s);
                    if stem.len() != 32 || !stem.chars().all(|c| c.is_ascii_hexdigit()) {
                        return stem.to_owned();
                    }
                    let short: String = asset.chars().take(8).collect();
                    format!(
                        "{} {short}",
                        if sound {
                            "Звук"
                        } else if video {
                            "Видео"
                        } else {
                            "Картинка"
                        }
                    )
                }),
                ..Label::default()
            });
            let still = label
                .still
                .clone()
                .filter(|s| video && self.store.asset_path(s).is_some());
            let picture = match &still {
                Some(s) => self.store.asset_path(s),
                None => (!sound && !video).then(|| path.clone()),
            };
            files.push(MediaFile {
                kind: if sound {
                    MediaKind::Sound
                } else if video {
                    MediaKind::Video
                } else {
                    MediaKind::Image
                },
                size: picture
                    .and_then(|p| imagesize::size(p).ok())
                    .map(|s| [s.width as u32, s.height as u32]),
                bytes: std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0),
                used: used.remove(&asset).unwrap_or_default(),
                still,
                asset,
                name: label.name,
                folder: label.folder,
                tags: label.tags,
            });
        }
        files.sort_by(|a, b| a.name.cmp(&b.name).then(a.asset.cmp(&b.asset)));
        MediaLibrary {
            folders: stored.folders.into_iter().collect(),
            files,
        }
    }

    /// Где в мире нужен каждый файл: предупредить мастера перед удалением.
    fn media_users(&self, names: &[String]) -> BTreeMap<String, Vec<String>> {
        const SHOWN: usize = 4;
        let names: BTreeSet<&str> = names.iter().map(String::as_str).collect();
        let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut scan = |title: &dyn Fn() -> String, json: serde_json::Result<String>| {
            // Имя файла — всегда отдельная строка JSON, кавычек внутри нет.
            let json = json.unwrap_or_default();
            let found: BTreeSet<&str> = json.split('"').filter(|s| names.contains(s)).collect();
            for asset in found {
                let list = out.entry(asset.to_owned()).or_default();
                if list.len() < SHOWN {
                    list.push(title());
                }
            }
        };
        for s in &self.scenes {
            let parts = (&s.scene, &s.tokens, &s.objects);
            scan(
                &|| format!("сцена «{}»", s.scene.name),
                serde_json::to_string(&parts),
            );
        }
        for c in &self.characters {
            scan(&|| format!("герой «{}»", c.name), serde_json::to_string(c));
        }
        for t in &self.templates {
            scan(&|| format!("НПЦ «{}»", t.name), serde_json::to_string(t));
        }
        for i in &self.items {
            scan(
                &|| format!("предмет «{}»", i.name),
                serde_json::to_string(i),
            );
        }
        scan(
            &|| "статьи вики".into(),
            serde_json::to_string(&self.store.wiki_art().unwrap_or_default()),
        );
        out
    }
}

impl Table {
    /// Сверить медиатеку с папкой: новые файлы появляются, пропавшие уходят.
    /// Зовётся раз в пару секунд; без перемен только читает список файлов.
    pub fn sync_media(&self) {
        let now = media_listing(&self.media_dir);
        let mut seen = self.media_seen.lock().unwrap_or_else(|e| e.into_inner());
        if seen.done.as_ref() == Some(&now) {
            seen.pending = None;
            return;
        }
        if seen.pending.as_ref() != Some(&now) {
            seen.pending = Some(now);
            return;
        }
        seen.pending = None;
        let mut settled = true;
        let inner = self.lock();
        if self.read_only().is_none() {
            let (adopted, done) = inner.store.adopt_files().unwrap_or_else(|e| {
                tracing::warn!("папка медиатеки не читается: {e:#}");
                (Vec::new(), true)
            });
            settled = done;
            if !adopted.is_empty() {
                let mut stored = load(&inner.store);
                for file in adopted {
                    let folder = clean_path(&file.folder).unwrap_or_default();
                    add_folders(&mut stored, &folder);
                    // Файл вернулся на место — его прежняя подпись цела.
                    stored.files.entry(file.asset).or_insert_with(|| Label {
                        name: file.name.chars().take(80).collect(),
                        folder,
                        tags: String::new(),
                        still: None,
                    });
                }
                let _ = save(&inner.store, &stored);
            }
        }
        let media = inner.media();
        drop(inner);
        if settled {
            seen.done = Some(media_listing(&self.media_dir));
        }
        drop(seen);
        self.send(Outbound::to(Visibility::Master, ServerMsg::Media { media }));
    }

    /// Видео как карта: размер — по кадру.
    pub(super) fn video_map(&self, asset: String, still: String) -> Result<MapImage, String> {
        let size = self
            .asset_path(&still)
            .and_then(|p| imagesize::size(p).ok())
            .ok_or("Не удалось прочитать кадр видео.")?;
        Ok(MapImage {
            asset,
            width: size.width as u32,
            height: size.height as u32,
            still: Some(still),
        })
    }

    pub(super) fn media_act(&self, action: MediaAction) -> R {
        if let Some(reason) = self.read_only() {
            return Err(reason.to_owned());
        }
        if let MediaAction::UseAsMap { asset, scene } = action {
            if rustforge_storage::is_video_asset(&asset) {
                let still = load(&self.lock().store)
                    .files
                    .get(&asset)
                    .and_then(|l| l.still.clone())
                    .ok_or(
                        "Кадр видео ещё не готов: откройте медиатеку и подождите пару секунд.",
                    )?;
                let map = self.video_map(asset, still)?;
                return self.set_map(&scene, map);
            }
            let path = self
                .asset_path(&asset)
                .filter(|_| !rustforge_storage::is_sound_asset(&asset))
                .ok_or("Такой картинки в мире нет.")?;
            let size = imagesize::size(&path).map_err(|_| "Не удалось прочитать картинку.")?;
            return self.set_map(
                &scene,
                MapImage {
                    asset,
                    width: size.width as u32,
                    height: size.height as u32,
                    still: None,
                },
            );
        }
        if let MediaAction::Remove { asset } = &action {
            let path = self.asset_path(asset).ok_or("Такого файла в мире нет.")?;
            discard(path)?;
        }
        let inner = self.lock();
        let mut stored = load(&inner.store);
        match action {
            MediaAction::Edit {
                asset,
                name,
                folder,
                tags,
            } => {
                if inner.store.asset_path(&asset).is_none() {
                    return Err("Такого файла в мире нет.".into());
                }
                let name = name.trim();
                if name.is_empty() || name.chars().count() > 80 {
                    return Err("Название — от 1 до 80 знаков.".into());
                }
                let folder = folder.trim();
                if !folder.is_empty() && !stored.folders.contains(folder) {
                    return Err("Такой папки нет.".into());
                }
                let still = stored.files.get(&asset).and_then(|l| l.still.clone());
                stored.files.insert(
                    asset,
                    Label {
                        name: name.into(),
                        folder: folder.into(),
                        tags: tags.trim().chars().take(200).collect(),
                        still,
                    },
                );
            }
            MediaAction::Still { asset, still } => {
                let picture = |a: &str| {
                    !rustforge_storage::is_video_asset(a)
                        && !rustforge_storage::is_sound_asset(a)
                        && inner.store.asset_path(a).is_some()
                };
                if !rustforge_storage::is_video_asset(&asset)
                    || inner.store.asset_path(&asset).is_none()
                    || !picture(&still)
                {
                    return Err("Такого видео в мире нет.".into());
                }
                if !stored.files.contains_key(&asset) {
                    let name = inner
                        .media()
                        .files
                        .into_iter()
                        .find(|f| f.asset == asset)
                        .map_or_else(|| "Видео".into(), |f| f.name);
                    stored.files.insert(
                        asset.clone(),
                        Label {
                            name,
                            ..Label::default()
                        },
                    );
                }
                if let Some(label) = stored.files.get_mut(&asset) {
                    label.still = Some(still);
                }
            }
            // Подпись остаётся: вернётся файл из корзины — вернутся и название с папкой.
            MediaAction::Remove { .. } => {}
            MediaAction::NewFolder { path } => {
                let path = clean_path(&path).ok_or("Недопустимое название папки.")?;
                if stored.folders.contains(&path) {
                    return Err("Такая папка уже есть.".into());
                }
                add_folders(&mut stored, &path);
            }
            MediaAction::DeleteFolder { path } => {
                if !stored.folders.contains(&path) {
                    return Err("Такой папки нет.".into());
                }
                let up = parent(&path).to_owned();
                stored.folders = std::mem::take(&mut stored.folders)
                    .into_iter()
                    .filter(|f| *f != path)
                    .map(|f| rebase(&f, &path, &up).unwrap_or(f))
                    .filter(|f| !f.is_empty())
                    .collect();
                for label in stored.files.values_mut() {
                    if let Some(next) = rebase(&label.folder, &path, &up) {
                        label.folder = next;
                    }
                }
            }
            MediaAction::UseAsMap { .. } => unreachable!("обработано выше"),
        }
        save(&inner.store, &stored)?;
        let media = inner.media();
        drop(inner);
        self.send(Outbound::to(Visibility::Master, ServerMsg::Media { media }));
        Ok(())
    }
}
