//! Экспорт и импорт мира одним архивом `.zip`:
//! `world.sqlite` (целостная копия) + `assets/<файлы>`.

use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

use anyhow::{Context, Result, bail};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::{ASSETS_DIR, DB_FILE, Store, is_safe_asset_name};

/// Предел распакованного размера архива (защита от «zip-бомб»).
const MAX_UNPACKED: u64 = 4 * 1024 * 1024 * 1024;

/// Сохранить мир в архив `dest`.
pub fn export_world(store: &Store, dest: &Path) -> Result<()> {
    let tmp = tempfile_in(dest)?;
    store.backup_to(&tmp)?;
    let result = (|| -> Result<()> {
        let mut zip = ZipWriter::new(File::create(dest)?);
        let packed = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        // Картинки уже сжаты — не тратим время.
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        zip.start_file(DB_FILE, packed)?;
        std::io::copy(&mut File::open(&tmp)?, &mut zip)?;
        let assets = store.dir().join(ASSETS_DIR);
        if assets.is_dir() {
            for entry in std::fs::read_dir(&assets)? {
                let entry = entry?;
                let name = entry.file_name().to_string_lossy().into_owned();
                if entry.file_type()?.is_file() && is_safe_asset_name(&name) {
                    zip.start_file(format!("{ASSETS_DIR}/{name}"), stored)?;
                    std::io::copy(&mut File::open(entry.path())?, &mut zip)?;
                }
            }
        }
        zip.finish()?.flush()?;
        Ok(())
    })();
    let _ = std::fs::remove_file(&tmp);
    result
}

/// Распаковать архив мира в новую папку `dest` (её не должно существовать).
/// Принимаются только `world.sqlite` и `assets/<безопасное имя>`.
pub fn import_world(archive: &Path, dest: &Path) -> Result<()> {
    if dest.exists() {
        bail!("папка {} уже существует", dest.display());
    }
    let mut zip = ZipArchive::new(File::open(archive).context("не удалось открыть архив")?)
        .context("файл не похож на архив мира")?;
    let mut has_db = false;
    let mut total = 0u64;
    std::fs::create_dir_all(dest.join(ASSETS_DIR))?;
    let result = (|| -> Result<()> {
        for i in 0..zip.len() {
            let mut file = zip.by_index(i)?;
            if file.is_dir() {
                continue;
            }
            let name = file.name()?.replace('\\', "/");
            let target = if name == DB_FILE {
                has_db = true;
                dest.join(DB_FILE)
            } else if let Some(asset) = name.strip_prefix(&format!("{ASSETS_DIR}/"))
                && is_safe_asset_name(asset)
            {
                dest.join(ASSETS_DIR).join(asset)
            } else {
                continue; // Чужие файлы молча пропускаем.
            };
            total += file.size();
            if total > MAX_UNPACKED {
                bail!("архив слишком большой");
            }
            let mut out = File::create(&target)?;
            let mut buf = [0u8; 64 * 1024];
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                out.write_all(&buf[..n])?;
            }
        }
        if !has_db {
            bail!("в архиве нет {DB_FILE} — это не архив мира");
        }
        // Проверяем, что база открывается и схема понятна.
        Store::open(dest).context("база мира в архиве повреждена")?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(dest);
    }
    result
}

fn tempfile_in(near: &Path) -> Result<std::path::PathBuf> {
    let dir = near.parent().unwrap_or(Path::new("."));
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    Ok(dir.join(format!(".rustforge-export-{stamp}.sqlite")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{scene, token};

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
