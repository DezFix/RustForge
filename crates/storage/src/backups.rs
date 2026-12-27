//! Копии мира: список, возврат мира к копии и копия отдельным миром.

use std::path::Path;

use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OpenFlags};

use crate::SCHEMA_VERSION;

use crate::{ASSETS_DIR, DB_FILE, Store};

/// Папка копий внутри папки мира.
pub const BACKUPS_DIR: &str = "backups";
/// Сколько последних копий хранится.
pub const KEEP: usize = 5;

/// Копия мира на диске.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backup {
    /// Имя файла в папке копий.
    pub file: String,
    /// Когда сделана, мс с начала эпохи.
    pub at: i64,
    pub heroes: u32,
    pub scenes: u32,
}

/// Время копии по имени файла (`world-<наносекунды>.sqlite`).
pub(crate) fn stamp(file: &str) -> Option<u128> {
    file.strip_prefix("world-")?
        .strip_suffix(".sqlite")?
        .parse()
        .ok()
}

/// Копии мира из папки `world`, свежие первыми. Нечитаемые пропускаются.
pub fn backups(world: &Path) -> Vec<Backup> {
    let mut list: Vec<Backup> = files(&world.join(BACKUPS_DIR))
        .into_iter()
        .filter_map(|(at, file)| {
            let db = open_copy(world, &file).ok()?;
            let count = |sql: &str| db.query_row(sql, [], |r| r.get(0));
            Some(Backup {
                at: i64::try_from(at / 1_000_000).ok()?,
                heroes: count(
                    "SELECT COUNT(*) FROM characters
                     WHERE COALESCE(json_extract(data, '$.draft'), 0) = 0",
                )
                .ok()?,
                scenes: count("SELECT COUNT(*) FROM scenes").ok()?,
                file,
            })
        })
        .collect();
    list.reverse();
    list
}

/// Файлы копий от старых к новым: время и имя.
pub(crate) fn files(dir: &Path) -> Vec<(u128, String)> {
    let mut out: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            Some((stamp(&name)?, name))
        })
        .collect();
    out.sort();
    out
}

/// Копия мира `world` только для чтения; имя проверяется, файл — тоже.
fn open_copy(world: &Path, file: &str) -> Result<Connection> {
    // Время в имени — только цифры, поэтому выйти из папки копий нельзя.
    stamp(file).context("такой копии нет")?;
    let path = world.join(BACKUPS_DIR).join(file);
    if !path.is_file() {
        bail!("такой копии нет");
    }
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let version: i32 = db
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .context("копия повреждена")?;
    if version < 1 {
        bail!("копия повреждена");
    }
    if version > SCHEMA_VERSION {
        bail!("копия создана более новой версией приложения");
    }
    Ok(db)
}

/// Цела ли база: перед тем как заменить ею мир.
fn check_db(db: &Connection) -> Result<()> {
    let verdict: String = db
        .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
        .context("копия повреждена")?;
    if verdict != "ok" {
        bail!("копия повреждена: {verdict}");
    }
    Ok(())
}

fn copy_files(src: &Path, dest: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dest)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let to = dest.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_files(&entry.path(), &to)?;
        } else {
            std::fs::copy(entry.path(), to)?;
        }
    }
    Ok(())
}

/// Открыть копию отдельным миром в новой папке `dest`: картинки и звуки
/// берутся из нынешнего мира.
pub fn backup_to_world(world: &Path, file: &str, dest: &Path) -> Result<()> {
    if dest.exists() {
        bail!("папка {} уже существует", dest.display());
    }
    check_db(&open_copy(world, file)?)?;
    let name = dest.file_name().context("нет имени папки")?;
    // Недописанная копия миром не считается.
    let staging = dest.with_file_name(format!(".copy-{}", name.to_string_lossy()));
    if staging.exists() {
        std::fs::remove_dir_all(&staging)?;
    }
    let made = (|| -> Result<()> {
        copy_files(&world.join(ASSETS_DIR), &staging.join(ASSETS_DIR))?;
        std::fs::copy(world.join(BACKUPS_DIR).join(file), staging.join(DB_FILE))?;
        std::fs::rename(&staging, dest)?;
        Ok(())
    })();
    if made.is_err() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    made
}

impl Store {
    /// Вернуть мир к копии `file`. Нынешнее состояние прежде сохраняется ещё
    /// одной копией, картинки и звуки не меняются.
    pub fn restore(&mut self, file: &str) -> Result<()> {
        let copy = open_copy(&self.dir, file)?;
        check_db(&copy)?;
        // Лишние копии убираются после возврата: среди них может быть эта.
        self.backup_now()
            .context("не удалось сохранить нынешний мир")?;
        rusqlite::backup::Backup::new(&copy, &mut self.conn)?.run_to_completion(
            1000,
            std::time::Duration::from_millis(20),
            None,
        )?;
        drop(copy);
        // Копия прежней версии дополняется недостающими таблицами.
        let conn = std::mem::replace(&mut self.conn, Connection::open_in_memory()?);
        let fresh = Store::init(conn, self.dir.clone(), self.assets.clone())?;
        let backups = std::mem::take(&mut self.backups);
        *self = fresh;
        self.backups = backups;
        self.prune_backups(KEEP);
        Ok(())
    }

    /// Целостные копии базы в `backups/`; храним последние `keep` штук.
    pub fn backup_rotate(&self, keep: usize) -> Result<()> {
        self.backup_now()?;
        self.prune_backups(keep);
        Ok(())
    }

    /// Новая копия. Если мир с последней копии не менялся, она остаётся как
    /// есть: одинаковые копии вытеснили бы настоящие.
    fn backup_now(&self) -> Result<()> {
        let dir = self.dir.join(BACKUPS_DIR);
        std::fs::create_dir_all(&dir)?;
        let last = files(&dir).pop();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        // Часы могли перевести назад: новая копия всё равно последняя.
        let at = last.as_ref().map_or(now, |(prev, _)| now.max(prev + 1));
        let fresh = dir.join(format!("world-{at}.sqlite"));
        self.backup_to(&fresh)?;
        if let Some((_, last)) = last
            && same_file(&fresh, &dir.join(last))
        {
            let _ = std::fs::remove_file(fresh);
        }
        Ok(())
    }

    fn prune_backups(&self, keep: usize) {
        let dir = self.dir.join(BACKUPS_DIR);
        let files = files(&dir);
        for (_, old) in files.iter().take(files.len().saturating_sub(keep)) {
            let _ = std::fs::remove_file(dir.join(old));
        }
    }

    /// Цела ли база мира.
    pub fn check(&self) -> Result<()> {
        check_db(&self.conn)
    }

    /// То же хранилище без файла базы: записи никуда не попадают. Им
    /// заменяют хранилище стола, который закрывается.
    pub fn detached(&self) -> Result<Store> {
        Store::init(
            Connection::open_in_memory()?,
            self.dir.clone(),
            self.assets.clone(),
        )
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).ok();
    size(a) == size(b) && matches!((std::fs::read(a), std::fs::read(b)), (Ok(a), Ok(b)) if a == b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::scene;

    fn world(name: &str) -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open_briefly(dir.path()).unwrap();
        store.set_meta("name", name).unwrap();
        (dir, store)
    }
    fn hero(store: &Store, id: &str) {
        store
            .save_character(id, &serde_json::json!({ "id": id }))
            .unwrap();
    }

    #[test]
    fn list_tells_when_and_what_is_inside() {
        let (dir, s) = world("Тени");
        s.save_scene(&scene("s1")).unwrap();
        hero(&s, "h1");
        s.backup_rotate(KEEP).unwrap();
        s.save_scene(&scene("s2")).unwrap();
        s.save_character("h2", &serde_json::json!({ "id": "h2", "draft": true }))
            .unwrap();
        s.backup_rotate(KEEP).unwrap();
        std::fs::write(dir.path().join("backups/world-7.sqlite"), b"junk").unwrap();
        std::fs::write(dir.path().join("backups/notes.txt"), b"junk").unwrap();

        let list = backups(dir.path());
        assert_eq!(list.len(), 2, "мусор — не копия");
        assert!(list[0].at >= list[1].at && list[1].at > 1_700_000_000_000);
        // Черновик героем не считается.
        assert_eq!((list[0].heroes, list[0].scenes), (1, 2));
        assert_eq!((list[1].heroes, list[1].scenes), (1, 1));
    }

    #[test]
    fn restore_brings_the_world_back_and_can_be_undone() {
        let (dir, mut s) = world("Тени");
        hero(&s, "h1");
        let map = s.put_asset(b"fake-png", "png").unwrap();
        s.backup_rotate(KEEP).unwrap();
        let old = backups(dir.path())[0].file.clone();
        s.set_meta("name", "Испорчено").unwrap();
        s.delete_character("h1").unwrap();

        s.restore(&old).unwrap();
        assert_eq!(s.meta("name").unwrap().as_deref(), Some("Тени"));
        assert_eq!(s.characters::<serde_json::Value>().unwrap().len(), 1);
        assert!(s.asset_path(&map).is_some());

        // Нынешний мир сохранён перед возвратом: к нему тоже можно вернуться.
        let list = backups(dir.path());
        assert_eq!(list[0].heroes, 0);
        s.restore(&list[0].file.clone()).unwrap();
        assert_eq!(s.meta("name").unwrap().as_deref(), Some("Испорчено"));
        // Возврат сохраняется на диске.
        drop(s);
        let s = Store::open_briefly(dir.path()).unwrap();
        assert_eq!(s.meta("name").unwrap().as_deref(), Some("Испорчено"));
    }

    #[test]
    fn restore_survives_when_the_oldest_copy_is_pushed_out() {
        let (dir, mut s) = world("0");
        for n in 1..=5 {
            s.set_meta("name", &n.to_string()).unwrap();
            s.backup_rotate(KEEP).unwrap();
        }
        s.set_meta("name", "сейчас").unwrap();
        let oldest = backups(dir.path()).last().unwrap().file.clone();
        s.restore(&oldest).unwrap();
        assert_eq!(s.meta("name").unwrap().as_deref(), Some("1"));
        assert_eq!(backups(dir.path()).len(), KEEP);
    }

    #[test]
    fn unchanged_world_does_not_push_out_older_copies() {
        let (dir, s) = world("Тени");
        s.backup_rotate(KEEP).unwrap();
        s.set_meta("name", "Свет").unwrap();
        drop(s);
        for _ in 0..8 {
            drop(Store::open(dir.path()).unwrap());
        }
        let list = backups(dir.path());
        assert_eq!(list.len(), 2, "одинаковые копии не нужны");
    }

    #[test]
    fn restored_world_of_an_older_version_is_upgraded() {
        let (dir, mut s) = world("Тени");
        s.backup_rotate(KEEP).unwrap();
        let file = backups(dir.path())[0].file.clone();
        let old = Connection::open(dir.path().join(BACKUPS_DIR).join(&file)).unwrap();
        old.execute_batch("DROP TABLE quests; PRAGMA user_version = 12;")
            .unwrap();
        drop(old);
        s.restore(&file).unwrap();
        assert!(s.quests().unwrap().is_empty());
    }

    #[test]
    fn only_copies_of_this_world_are_accepted() {
        let (dir, mut s) = world("Тени");
        s.backup_rotate(KEEP).unwrap();
        std::fs::copy(dir.path().join(DB_FILE), dir.path().join("x.sqlite")).unwrap();
        for bad in [
            "../x.sqlite",
            "world-1.sqlite",
            "",
            "..",
            "world-1/../../x.sqlite",
        ] {
            assert!(s.restore(bad).is_err(), "{bad}");
            assert!(backup_to_world(dir.path(), bad, &dir.path().join("new")).is_err());
        }
        std::fs::write(dir.path().join("backups/world-7.sqlite"), b"junk").unwrap();
        assert!(s.restore("world-7.sqlite").is_err());
        assert_eq!(s.meta("name").unwrap().as_deref(), Some("Тени"));
    }

    #[test]
    fn copy_opens_as_a_separate_world() {
        let (dir, s) = world("Тени");
        let map = s.put_asset(b"fake-png", "png").unwrap();
        s.backup_rotate(KEEP).unwrap();
        s.set_meta("name", "Свет").unwrap();
        let file = backups(dir.path())[0].file.clone();
        let dest = dir.path().join("other");
        backup_to_world(dir.path(), &file, &dest).unwrap();
        let copy = Store::open_briefly(&dest).unwrap();
        assert_eq!(copy.meta("name").unwrap().as_deref(), Some("Тени"));
        assert!(copy.asset_path(&map).is_some());
        // Исходный мир не тронут.
        assert_eq!(s.meta("name").unwrap().as_deref(), Some("Свет"));
        assert!(backup_to_world(dir.path(), &file, &dest).is_err());
    }
}
