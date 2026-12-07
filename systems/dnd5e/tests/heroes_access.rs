//! Система читает и пишет героев мира только через `play::Heroes`.
//!
//! Тогда переход ядра на общие записи (JSON) меняет разбор героя в одном месте.

use std::fs;
use std::path::{Path, PathBuf};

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
fn heroes_only_through_accessor() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let accessor = src.join("play").join("mod.rs");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    let mut hits = Vec::new();
    for path in files.iter().filter(|p| **p != accessor) {
        for (n, line) in fs::read_to_string(path).unwrap().lines().enumerate() {
            let direct = line
                .split(".characters")
                .skip(1)
                .any(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_'));
            if direct {
                hits.push(format!("{}:{}", path.display(), n + 1));
            }
        }
    }
    assert!(
        hits.is_empty(),
        "герои мира в обход play::Heroes:\n{}",
        hits.join("\n")
    );
}
