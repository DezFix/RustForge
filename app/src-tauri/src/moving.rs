//! Смена папки миров. Каждый мир копируется в новую папку и проверяется;
//! прежние папки миров удаляются только после этого.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use rustforge_storage::{DB_FILE, Store};

use crate::worlds::{copy_missing, copy_world};

/// Папка внутри выбранной, если в выбранной уже лежит что-то своё.
const OWN_DIR: &str = "RustForge Миры";

/// Где будут миры, если мастер выбрал папку `chosen`: в ней самой, когда она
/// пуста или в ней уже есть миры, иначе — в своей папке внутри неё.
pub fn target_dir(chosen: &Path) -> PathBuf {
    let own = chosen.join(OWN_DIR);
    let free = std::fs::read_dir(chosen).map_or(true, |mut d| d.next().is_none());
    if free || has_worlds(chosen) {
        chosen.to_owned()
    } else {
        own
    }
}

fn has_worlds(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| e.path().join(DB_FILE).is_file())
}

/// Сколько места занимает папка, байты.
pub fn size(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => size(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map_or(0, |m| m.len()),
            _ => 0,
        })
        .sum()
}

/// Скопировать миры `ids` из `from` в `to` и проверить каждую копию. Базу
/// открытого мира пишет `save_open`. При ошибке новые копии убираются,
/// прежние миры не тронуты.
pub fn copy_all(
    from: &Path,
    to: &Path,
    ids: &[String],
    open: &str,
    save_open: impl Fn(&Path) -> Result<()>,
) -> Result<()> {
    if let Some(id) = ids.iter().find(|id| to.join(id).exists()) {
        bail!(
            "в папке «{}» уже есть мир «{}». Выберите пустую папку",
            to.display(),
            world_name(&to.join(id)).unwrap_or_else(|| id.clone())
        );
    }
    let mut made = Vec::new();
    let result = ids.iter().try_for_each(|id| {
        let (old, new) = (from.join(id), to.join(id));
        made.push(new.clone());
        copy_world(&old, &new, |db| {
            if id == open {
                save_open(db)
            } else {
                Store::open_briefly(&old)?.backup_to(db)
            }
        })
        .and_then(|()| verify(&old, &new))
        .with_context(|| {
            let name = world_name(&old).unwrap_or_else(|| id.clone());
            format!("мир «{name}» не скопировался")
        })
    });
    if result.is_err() {
        discard(&made);
    }
    result
}

/// Донести в копию то, что изменилось в открытом мире, пока миры копировались.
/// `store` — хранилище уже закрытого стола.
pub fn finish_open(old: &Path, new: &Path, store: &Store) -> Result<()> {
    copy_missing(old, new)?;
    let fresh = new.join(".moved.db");
    store.backup_to(&fresh)?;
    for tail in ["-wal", "-shm"] {
        let _ = std::fs::remove_file(new.join(format!("{DB_FILE}{tail}")));
    }
    std::fs::rename(fresh, new.join(DB_FILE))?;
    verify(old, new)
}

/// Убрать папки миров. Возвращает те, что удалить не вышло (файлы заняты).
pub fn discard(dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut left: Vec<PathBuf> = dirs.to_vec();
    for wait in [0, 200, 400, 800] {
        std::thread::sleep(std::time::Duration::from_millis(wait));
        left.retain(|d| d.exists() && std::fs::remove_dir_all(d).is_err() && d.exists());
        if left.is_empty() {
            break;
        }
    }
    left
}

/// Копия целая: база открывается и проходит проверку, все файлы на месте и
/// того же размера.
fn verify(old: &Path, new: &Path) -> Result<()> {
    Store::open_briefly(new)?.check()?;
    same_files(old, new)
}

fn same_files(old: &Path, new: &Path) -> Result<()> {
    for entry in std::fs::read_dir(old)? {
        let entry = entry?;
        let name = entry.file_name();
        if name.to_string_lossy().starts_with(DB_FILE) {
            continue;
        }
        let copy = new.join(&name);
        if entry.file_type()?.is_dir() {
            same_files(&entry.path(), &copy)?;
        } else if std::fs::metadata(&copy).map(|m| m.len()).ok() != Some(entry.metadata()?.len()) {
            bail!("файл «{}» скопирован не полностью", name.to_string_lossy());
        }
    }
    Ok(())
}

fn world_name(dir: &Path) -> Option<String> {
    Store::open_briefly(dir).ok()?.meta("name").ok()?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world(dir: &Path, name: &str) -> Store {
        let s = Store::open(dir).unwrap();
        s.set_meta("name", name).unwrap();
        s
    }

    #[test]
    fn chosen_folder_is_used_itself_when_it_is_empty_or_has_worlds() {
        let dir = tempfile::tempdir().unwrap();
        let at = |n: &str| dir.path().join(n);
        std::fs::create_dir_all(at("пустая")).unwrap();
        assert_eq!(target_dir(&at("пустая")), at("пустая"));
        assert_eq!(target_dir(&at("новая")), at("новая"));
        drop(world(&at("миры/a"), "Тени"));
        assert_eq!(target_dir(&at("миры")), at("миры"));
        std::fs::create_dir_all(at("игры/Doom")).unwrap();
        assert_eq!(target_dir(&at("игры")), at("игры").join(OWN_DIR));
    }

    #[test]
    fn worlds_are_moved_with_media_and_late_changes() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join("a"), dir.path().join("b"));
        drop(world(&old.join("closed"), "Закрытый"));
        let open = world(&old.join("open"), "Открытый");
        let map = open.put_asset(b"map", "png").unwrap();
        let ids = ["closed".to_owned(), "open".to_owned()];
        copy_all(&old, &new, &ids, "open", |db| open.backup_to(db)).unwrap();

        // Пока копировались миры, мастер ещё играл.
        open.set_meta("name", "Поздняя правка").unwrap();
        let late = open.put_asset(b"late", "png").unwrap();
        finish_open(&old.join("open"), &new.join("open"), &open).unwrap();
        drop(open);
        assert!(discard(&[old.join("closed"), old.join("open")]).is_empty());

        assert!(!old.join("open").exists());
        let copy = Store::open_briefly(&new.join("open")).unwrap();
        assert_eq!(
            copy.meta("name").unwrap().as_deref(),
            Some("Поздняя правка")
        );
        assert!(copy.asset_path(&map).is_some() && copy.asset_path(&late).is_some());
        assert_eq!(world_name(&new.join("closed")).as_deref(), Some("Закрытый"));
    }

    #[test]
    fn failed_move_leaves_old_worlds_and_no_half_copies() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join("a"), dir.path().join("b"));
        drop(world(&old.join("one"), "Первый"));
        drop(world(&old.join("two"), "Второй"));
        let ids = ["one".to_owned(), "two".to_owned()];
        let e = copy_all(&old, &new, &ids, "two", |_| bail!("диск полон")).unwrap_err();
        assert!(format!("{e:#}").contains("«Второй»"), "{e:#}");
        assert!(!new.join("one").exists() && !new.join("two").exists());
        assert_eq!(world_name(&old.join("one")).as_deref(), Some("Первый"));

        // Чужой мир с тем же именем папки не затирается.
        drop(world(&new.join("two"), "Чужой"));
        let e = copy_all(&old, &new, &ids, "", |_| Ok(())).unwrap_err();
        assert!(e.to_string().contains("«Чужой»"), "{e}");
        assert!(!new.join("one").exists());
        assert_eq!(world_name(&new.join("two")).as_deref(), Some("Чужой"));
    }

    #[test]
    fn copy_with_a_missing_file_is_not_accepted() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join("a"), dir.path().join("b"));
        let s = world(&old, "Тени");
        let map = s.put_asset(b"map", "png").unwrap();
        copy_world(&old, &new, |db| s.backup_to(db)).unwrap();
        verify(&old, &new).unwrap();
        std::fs::write(new.join("assets").join(&map), b"m").unwrap();
        assert!(verify(&old, &new).is_err());
        assert_eq!(size(&old.join("assets")), 3);
    }
}
