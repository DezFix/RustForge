//! Свежая сборка «Простой к6» для тестов: пакет из `systems/simple-d6` с
//! только что собранным `rules.wasm` во временной папке.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

pub fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Собрать `rules.wasm` «Простой к6» (один раз за прогон тестов).
pub fn simple_d6_wasm() -> &'static [u8] {
    static WASM: OnceLock<Vec<u8>> = OnceLock::new();
    WASM.get_or_init(|| {
        let root = workspace();
        let target = root.join("target/systems-wasm");
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let status = Command::new(cargo)
            .current_dir(&root)
            .args([
                "build",
                "-q",
                "-p",
                "rustforge-simple-d6",
                "--target",
                "wasm32-unknown-unknown",
                "--release",
                "--target-dir",
            ])
            .arg(&target)
            .status()
            .expect("cargo запускается");
        assert!(
            status.success(),
            "rules.wasm не собрался: нужна цель wasm32-unknown-unknown"
        );
        std::fs::read(target.join("wasm32-unknown-unknown/release/rustforge_simple_d6.wasm"))
            .expect("rules.wasm собран")
    })
}

/// Копия пакета «Простой к6» со свежим `rules.wasm` в `dir`.
pub fn simple_d6_package(dir: &Path) -> PathBuf {
    let src = workspace().join("systems/simple-d6");
    let dest = dir.join("simple-d6");
    copy_package(&src, &dest);
    std::fs::write(dest.join("rules.wasm"), simple_d6_wasm()).unwrap();
    dest
}

fn copy_package(src: &Path, dest: &Path) {
    std::fs::create_dir_all(dest).unwrap();
    for entry in std::fs::read_dir(src).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap();
        if name == "src" || name == "Cargo.toml" || name == "rules.wasm" {
            continue;
        }
        if path.is_dir() {
            copy_package(&path, &dest.join(name));
        } else {
            std::fs::copy(&path, dest.join(name)).unwrap();
        }
    }
}
