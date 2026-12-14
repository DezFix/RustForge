//! Медиатека мира: подписи и папки для файлов мира. Видит и правит только мастер.

use std::collections::{BTreeMap, BTreeSet};

use rustforge_protocol::media::{MediaAction, MediaFile, MediaKind, MediaLibrary};
use rustforge_protocol::{MapImage, ServerMsg};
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
}

/// Что хранится в мире.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Stored {
    #[serde(default)]
    folders: BTreeSet<String>,
    #[serde(default)]
    files: BTreeMap<String, Label>,
    /// Убранные из медиатеки (файл остаётся в мире).
    #[serde(default)]
    removed: BTreeSet<String>,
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
            }
        }
        let mut files = Vec::new();
        for asset in self.store.asset_names().unwrap_or_default() {
            if stored.removed.contains(&asset) {
                continue;
            }
            let Some(path) = self.store.asset_path(&asset) else {
                continue;
            };
            let sound = rustforge_storage::is_sound_asset(&asset);
            let label = stored.files.get(&asset).cloned().unwrap_or_else(|| Label {
                name: known.get(&asset).cloned().unwrap_or_else(|| {
                    let short: String = asset.chars().take(8).collect();
                    format!(
                        "{} {short}",
                        if sound {
                            "Звук"
                        } else {
                            "Картинка"
                        }
                    )
                }),
                ..Label::default()
            });
            files.push(MediaFile {
                kind: if sound {
                    MediaKind::Sound
                } else {
                    MediaKind::Image
                },
                size: (!sound)
                    .then(|| imagesize::size(&path).ok())
                    .flatten()
                    .map(|s| [s.width as u32, s.height as u32]),
                bytes: std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0),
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
}

impl Table {
    pub(super) fn media_act(&self, action: MediaAction) -> R {
        if let Some(reason) = self.read_only() {
            return Err(reason.to_owned());
        }
        if let MediaAction::UseAsMap { asset, scene } = action {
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
                },
            );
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
                stored.removed.remove(&asset);
                stored.files.insert(
                    asset,
                    Label {
                        name: name.into(),
                        folder: folder.into(),
                        tags: tags.trim().chars().take(200).collect(),
                    },
                );
            }
            MediaAction::Remove { asset } => {
                stored.files.remove(&asset);
                stored.removed.insert(asset);
            }
            MediaAction::NewFolder { path } => {
                let path = clean_path(&path).ok_or("Недопустимое название папки.")?;
                if stored.folders.contains(&path) {
                    return Err("Такая папка уже есть.".into());
                }
                let mut at = path.as_str();
                while !at.is_empty() {
                    stored.folders.insert(at.to_owned());
                    at = parent(at);
                }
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
