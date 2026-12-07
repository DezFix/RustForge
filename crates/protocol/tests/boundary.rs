//! Граница «ядро ↔ система»: протокол ядра не знает данных D&D.
//!
//! Лист героя, предметы, магазин, сундук, рецепты и схема SRD живут в крейте
//! `rustforge-dnd5e`. Протокол переносит их как данные системы (JSON), не
//! разбирая содержимое.

use std::fs;
use std::path::{Path, PathBuf};

/// Типы D&D (целым словом), которых не должно быть в протоколе.
const FORBIDDEN_TYPES: [&str; 12] = [
    "Character",
    "HeroData",
    "Sheet",
    "Derived",
    "InventoryItem",
    "ItemTemplate",
    "Shop",
    "Chest",
    "Recipe",
    "Spell",
    "Ability",
    "Srd",
];
/// Модули и крейты правил (подстрокой).
const FORBIDDEN_PATHS: [&str; 7] = [
    "srd::",
    "character::",
    "inventory::",
    "economy::",
    "rustforge_core",
    "rustforge_dnd5e",
    "rustforge_wiki",
];

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn protocol_has_no_game_data_types() {
    let mut files = Vec::new();
    rust_files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    let mut hits = Vec::new();
    for path in &files {
        let text = fs::read_to_string(path).unwrap();
        for (n, line) in text.lines().enumerate() {
            // Комментарии могут упоминать D&D как пример данных системы.
            let code = line.split("//").next().unwrap_or(line);
            let words: Vec<&str> = code
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .collect();
            let found = FORBIDDEN_TYPES
                .iter()
                .filter(|bad| words.contains(bad))
                .chain(FORBIDDEN_PATHS.iter().filter(|bad| code.contains(*bad)));
            for bad in found {
                hits.push(format!("{}:{}: {bad}", path.display(), n + 1));
            }
        }
    }
    assert!(
        hits.is_empty(),
        "данные D&D в протоколе:\n{}",
        hits.join("\n")
    );
}

/// Крейты ядра не зависят от системы D&D (кроме тестов).
#[test]
fn core_crates_do_not_depend_on_dnd5e() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for name in [
        "protocol",
        "storage",
        "server",
        "system-api",
        "wiki",
        "core",
    ] {
        let manifest = fs::read_to_string(crates.join(name).join("Cargo.toml")).unwrap();
        let deps = manifest
            .split("[dev-dependencies]")
            .next()
            .unwrap_or(&manifest);
        assert!(
            !deps.contains("rustforge-dnd5e"),
            "{name} зависит от rustforge-dnd5e"
        );
    }
}
