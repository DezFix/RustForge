//! Граница «ядро ↔ система»: сервер не знает правил D&D.
//!
//! Правила, лист героя и контент SRD живут в игровой системе; сервер
//! обращается к ним только через `GameSystem`.

use std::fs;
use std::path::Path;

/// Обращения, которых не должно быть в коде сервера.
const FORBIDDEN: &[&str] = &[
    "rustforge_dnd5e",
    "rustforge_core::hero",
    "rustforge_core::rules",
    "rustforge_wiki::monsters",
    "rustforge_wiki::condition_ids",
    "rustforge_wiki::Monster",
    "srd::",
    // Ядро не узнаёт систему по имени и не ветвится на ней.
    "\"dnd5e\"",
    // Словарь заклинаний и реакций D&D: область описывается свойствами
    // (`AreaTraits`), ожидание — `CombatState::waiting`.
    "polymorph",
    "react-",
    "slot_casters",
    "\"Паутина\"",
    "\"Шипы\"",
    "\"Тьма\"",
    "\"Туманное облако\"",
    "\"Тишина\"",
];

fn rust_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Тестовые модули стола проверяют поведение вместе с D&D, им можно.
fn is_test_module(path: &Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    name == "tests.rs" || name.ends_with("_tests.rs")
}

/// Ядро (сервер и граница system-api) не читает лист героя: только `GameSystem::hero_card`.
#[test]
fn core_does_not_read_hero_sheet() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    rust_files(&root.join("src"), &mut files);
    rust_files(&root.join("../system-api/src"), &mut files);
    let mut hits = Vec::new();
    for path in files.iter().filter(|p| !is_test_module(p)) {
        let text = fs::read_to_string(path).unwrap();
        for (n, line) in text.lines().enumerate() {
            for field in [".sheet", ".derived"] {
                let after = line.split(field).skip(1);
                // Целое поле: `.sheet.`, `.sheet;`, но не `.sheets` и не `.sheet_id`.
                if after
                    .into_iter()
                    .any(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
                {
                    hits.push(format!("{}:{}: {field}", path.display(), n + 1));
                }
            }
        }
    }
    assert!(
        hits.is_empty(),
        "ядро читает лист героя:\n{}",
        hits.join("\n")
    );
}

#[test]
fn server_does_not_depend_on_dnd5e() {
    let manifest =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).unwrap();
    // Обычные зависимости — от `[dependencies]` до следующего раздела.
    let deps = manifest
        .split("\n[dependencies]")
        .nth(1)
        .expect("раздел [dependencies]")
        .split("\n[")
        .next()
        .unwrap();
    assert!(
        !deps.contains("rustforge-dnd5e"),
        "сервер должен работать с системой только через rustforge-system-api"
    );
}

#[test]
fn server_code_has_no_game_rules() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    rust_files(&root.join("src"), &mut files);
    rust_files(&root.join("../system-api/src"), &mut files);
    let mut hits = Vec::new();
    for path in files.iter().filter(|p| !is_test_module(p)) {
        let text = fs::read_to_string(path).unwrap();
        for (n, line) in text.lines().enumerate() {
            for bad in FORBIDDEN {
                if line.contains(bad) {
                    hits.push(format!("{}:{}: {bad}", path.display(), n + 1));
                }
            }
        }
    }
    assert!(
        hits.is_empty(),
        "правила D&D в сервере:\n{}",
        hits.join("\n")
    );
}
