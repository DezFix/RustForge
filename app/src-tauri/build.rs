//! Перед сборкой приложения собирается пакет D&D 5e: `system.json`,
//! ресурсы и `rules.wasm` из крейта `systems/dnd5e`. Пакет кладётся в
//! `gen/systems/dnd5e` и попадает в поставку ресурсом `systems/dnd5e`.
//! Так же собираются модули из `modules/`: файлы пакета и, если у модуля
//! есть крейт, его `plugin.wasm` — в `gen/modules/<id>`.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Что в папке системы относится к крейту, а не к пакету.
const NOT_PACKAGE: [&str; 7] = [
    "src",
    "plugin.wasm",
    "tests",
    "content",
    "target",
    "Cargo.toml",
    "rules.wasm",
];

fn main() {
    let app = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let root = app.join("../..");
    for watched in [
        "systems/dnd5e",
        "crates/system-api/src",
        "crates/wiki/src",
        "crates/protocol/src",
        "crates/plugin-sdk/src",
        "modules",
    ] {
        println!("cargo:rerun-if-changed={}", root.join(watched).display());
    }
    let wasm = build_wasm(&root, "rustforge-dnd5e");
    let dest = app.join("gen/systems/dnd5e");
    let _ = std::fs::remove_dir_all(&dest);
    copy_package(&root.join("systems/dnd5e"), &dest);
    std::fs::write(dest.join("rules.wasm"), wasm).expect("rules.wasm записан");
    build_modules(&root, &app.join("gen/modules"));
    tauri_build::build()
}

/// Модули из поставки. У модуля с `Cargo.toml` серверная часть собирается
/// в `plugin.wasm`.
fn build_modules(root: &Path, dest: &Path) {
    let _ = std::fs::remove_dir_all(dest);
    for entry in std::fs::read_dir(root.join("modules")).expect("папка modules") {
        let src = entry.expect("модуль").path();
        if !src.join("module.json").is_file() {
            continue;
        }
        let out = dest.join(src.file_name().expect("имя модуля"));
        copy_package(&src, &out);
        if let Some(name) = crate_name(&src.join("Cargo.toml")) {
            let wasm = build_wasm(root, &name);
            std::fs::write(out.join("plugin.wasm"), wasm).expect("plugin.wasm записан");
        }
    }
}

/// Имя пакета из `Cargo.toml` модуля (строка `name = "..."`).
fn crate_name(manifest: &Path) -> Option<String> {
    let text = std::fs::read_to_string(manifest).ok()?;
    text.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("name")?.trim().strip_prefix('=')?;
        Some(rest.trim().trim_matches('"').to_string())
    })
}

/// WASM крейта `package` (система или модуль). Сборка идёт в своей папке
/// `target/systems-wasm`, чтобы не ждать блокировки основной сборки.
fn build_wasm(root: &Path, package: &str) -> Vec<u8> {
    let target = root.join("target/systems-wasm");
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let mut cmd = Command::new(cargo);
    for var in [
        "CARGO_TARGET_DIR",
        "CARGO_BUILD_TARGET",
        "RUSTFLAGS",
        "CARGO_ENCODED_RUSTFLAGS",
        "CARGO_MAKEFLAGS",
        "RUSTC_WRAPPER",
        "RUSTC_WORKSPACE_WRAPPER",
        "CLIPPY_ARGS",
        "CLIPPY_CONF_DIR",
    ] {
        cmd.env_remove(var);
    }
    let status = cmd
        .current_dir(root)
        .args([
            "rustc",
            "-q",
            "-p",
            package,
            "--lib",
            "--target",
            "wasm32-unknown-unknown",
            "--release",
            "--crate-type",
            "cdylib",
            "--target-dir",
        ])
        .arg(&target)
        .status()
        .expect("cargo запускается");
    assert!(
        status.success(),
        "WASM {package} не собрался: нужна цель wasm32-unknown-unknown \
         (rustup target add wasm32-unknown-unknown)"
    );
    let file = format!("{}.wasm", package.replace('-', "_"));
    std::fs::read(target.join("wasm32-unknown-unknown/release").join(file)).expect("WASM собран")
}

fn copy_package(src: &Path, dest: &Path) {
    std::fs::create_dir_all(dest).expect("папка пакета");
    for entry in std::fs::read_dir(src).expect("папка системы") {
        let path = entry.expect("файл системы").path();
        let name = path.file_name().expect("имя файла");
        if NOT_PACKAGE.iter().any(|n| name == *n) {
            continue;
        }
        if path.is_dir() {
            copy_package(&path, &dest.join(name));
        } else {
            std::fs::copy(&path, dest.join(name)).expect("файл пакета");
        }
    }
}
