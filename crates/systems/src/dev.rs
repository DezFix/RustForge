//! Сборка систем из исходников репозитория: для тестов и отладочного стола.
//!
//! Нужна цель `wasm32-unknown-unknown`. Модуль собирается вложенным cargo
//! в `target/systems-wasm` один раз за процесс.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, OnceLock};

use rustforge_system_api::GameSystem;

use crate::SystemPackage;
use crate::rpc_system::{RpcSystem, full_limits};

/// Корень репозитория.
pub fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Собрать `rules.wasm` крейта системы (`rustforge-dnd5e`).
pub fn build_wasm(package: &str) -> Vec<u8> {
    let root = workspace();
    let target = root.join("target/systems-wasm");
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let status = Command::new(cargo)
        .current_dir(&root)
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
        "rules.wasm не собрался: нужна цель wasm32-unknown-unknown"
    );
    let file = package.replace('-', "_");
    std::fs::read(target.join(format!("wasm32-unknown-unknown/release/{file}.wasm")))
        .expect("rules.wasm собран")
}

/// Копия пакета системы со свежим `rules.wasm`: только файлы пакета,
/// без исходников крейта.
pub fn package_copy(src: &Path, wasm: &[u8], dest: &Path) -> PathBuf {
    copy_package(src, dest);
    std::fs::write(dest.join("rules.wasm"), wasm).expect("rules.wasm записан");
    dest.to_path_buf()
}

/// Что в папке системы относится к крейту, а не к пакету.
const NOT_PACKAGE: [&str; 6] = [
    "src",
    "tests",
    "content",
    "target",
    "Cargo.toml",
    "rules.wasm",
];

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

/// Свежий `rules.wasm` D&D 5e (собирается один раз за процесс).
pub fn dnd5e_wasm() -> &'static [u8] {
    static WASM: OnceLock<Vec<u8>> = OnceLock::new();
    WASM.get_or_init(|| build_wasm("rustforge-dnd5e"))
}

/// Пакет D&D 5e со свежим `rules.wasm` в папке `dest`.
pub fn dnd5e_package_dir(dest: &Path) -> PathBuf {
    package_copy(&workspace().join("systems/dnd5e"), dnd5e_wasm(), dest)
}

/// Пакет D&D 5e и скомпилированный модуль (один на процесс).
pub fn dnd5e_package() -> &'static (Arc<SystemPackage>, wasmtime::Module) {
    static PACKAGE: OnceLock<(Arc<SystemPackage>, wasmtime::Module)> = OnceLock::new();
    PACKAGE.get_or_init(|| {
        let dir = tempdir_for("dnd5e");
        let path = dnd5e_package_dir(&dir);
        let package = SystemPackage::load(&path).expect("пакет D&D 5e");
        let _ = std::fs::remove_dir_all(&dir);
        let module = crate::sandbox::compile(&package.rules).expect("rules.wasm D&D 5e");
        (Arc::new(package), module)
    })
}

fn tempdir_for(name: &str) -> PathBuf {
    let dir = workspace()
        .join("target/systems-wasm/packages")
        .join(format!(
            "{name}-{}-{}",
            std::process::id(),
            fastrand::u32(..)
        ));
    std::fs::create_dir_all(&dir).expect("папка пакета");
    dir
}

/// D&D 5e из `rules.wasm` — та же система, что поставляется с приложением.
pub fn dnd5e() -> Arc<dyn GameSystem> {
    let (package, module) = dnd5e_package();
    Arc::new(RpcSystem::new(package.clone(), module, full_limits()).expect("D&D 5e загружается"))
}

/// Общая D&D 5e процесса: для маскировки событий в тестах.
pub fn shared_dnd5e() -> &'static dyn GameSystem {
    static SYSTEM: OnceLock<Arc<dyn GameSystem>> = OnceLock::new();
    &**SYSTEM.get_or_init(dnd5e)
}

/// `plugin.wasm` «Генератора подземелий» (собирается один раз).
pub fn dungeon_plugin_wasm() -> &'static [u8] {
    static WASM: OnceLock<Vec<u8>> = OnceLock::new();
    WASM.get_or_init(|| build_wasm("rustforge-dungeon-generator"))
}

/// Папка плагина «Генератор подземелий» с собранным `plugin.wasm`.
pub fn dungeon_plugin_dir(dest: &Path) -> PathBuf {
    std::fs::create_dir_all(dest).expect("папка плагина");
    let src = workspace().join("modules/dungeon-generator/module.json");
    std::fs::copy(src, dest.join("module.json")).expect("module.json");
    std::fs::write(dest.join("plugin.wasm"), dungeon_plugin_wasm()).expect("plugin.wasm");
    dest.to_path_buf()
}

/// `plugin.wasm` «Галереи» (собирается один раз).
pub fn gallery_plugin_wasm() -> &'static [u8] {
    static WASM: OnceLock<Vec<u8>> = OnceLock::new();
    WASM.get_or_init(|| build_wasm("rustforge-gallery"))
}

/// Плагины из `modules/` для отладки и тестов: папки без сборки как есть,
/// «Генератор подземелий» и «Галерея» — со свежим `plugin.wasm` в `build`.
pub fn plugins(build: &Path) -> crate::Plugins {
    let mut plugins = crate::Plugins::new();
    plugins.scan(&workspace().join("modules"));
    plugins
        .broken
        .retain(|(path, _)| !path.ends_with("dungeon-generator") && !path.ends_with("gallery"));
    if let Err(e) = plugins.install(&dungeon_plugin_dir(&build.join("dungeon-generator"))) {
        plugins.broken.push((build.to_path_buf(), format!("{e:#}")));
    }
    let gallery = package_copy(
        &workspace().join("modules/gallery"),
        gallery_plugin_wasm(),
        &build.join("gallery"),
    );
    if let Err(e) = plugins.install(&gallery) {
        plugins.broken.push((build.to_path_buf(), format!("{e:#}")));
    }
    plugins
}
