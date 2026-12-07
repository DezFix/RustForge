//! Граница «ядро ↔ система»: хранилище не знает данных D&D.
//!
//! Героев и рецепты оно сохраняет как JSON, не разбирая содержимое.

use std::fs;
use std::path::Path;

/// Типы D&D (целым словом), которых не должно быть в коде хранилища.
const FORBIDDEN_TYPES: [&str; 5] = ["Character", "Sheet", "Portrait", "Recipe", "HeroSummary"];
/// Модули D&D (подстрокой).
const FORBIDDEN_PATHS: [&str; 4] = ["economy::", "inventory::", "srd::", "rustforge_dnd5e"];

#[test]
fn storage_code_has_no_game_data_types() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut hits = Vec::new();
    for entry in fs::read_dir(&src).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        // Модульные тесты в конце файла проверяют совместимость старых миров, им можно.
        let code = text.split("#[cfg(test)]").next().unwrap_or(&text);
        for (n, line) in code.lines().enumerate() {
            let words: Vec<&str> = line
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .collect();
            let found = FORBIDDEN_TYPES
                .iter()
                .filter(|bad| words.contains(bad))
                .chain(FORBIDDEN_PATHS.iter().filter(|bad| line.contains(*bad)));
            for bad in found {
                hits.push(format!("{}:{}: {bad}", path.display(), n + 1));
            }
        }
    }
    assert!(
        hits.is_empty(),
        "данные D&D в хранилище:\n{}",
        hits.join("\n")
    );
}
