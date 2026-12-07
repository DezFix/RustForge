//! Шаблон новой системы (`template/`) собирается с текущим набором и работает.

#[path = "../template/src/lib.rs"]
mod template;

use rustforge_system_sdk::{Context, Hp, System, TokenView, native::fixed_rolls};

#[test]
fn template_resolves_attack() {
    fixed_rolls(&[15, 4]);
    let ctx = Context {
        tokens: vec![TokenView {
            id: "t".into(),
            hp: Some(Hp {
                current: 10,
                max: 10,
                temp: 0,
            }),
            ..TokenView::default()
        }],
        ..Context::default()
    };
    let out = template::MySystem
        .resolve(&ctx, "attack", &["t".into()])
        .unwrap();
    assert_eq!(out.tokens[0].hp.unwrap().current, 6);
}

#[test]
fn template_manifest_matches_schema_and_sheet() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("template");
    let read = |p: &str| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(root.join(p)).unwrap()).unwrap()
    };
    let manifest = read("system.json");
    let schema = read(manifest["schemas"]["actor"].as_str().unwrap());
    let sheet = read(manifest["sheets"]["actor"].as_str().unwrap());
    for field in sheet["tabs"][0]["fields"].as_array().unwrap() {
        let path = field["path"].as_str().unwrap();
        assert!(schema["fields"].get(path).is_some(), "{path}");
    }
}
