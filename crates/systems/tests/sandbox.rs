//! Пакет системы и песочница `rules.wasm`.

mod common;

use std::io::Write;
use std::time::{Duration, Instant};

use rustforge_system_sdk::{ActorView, Call, Context, Derived, User};
use rustforge_systems::{CallError, Limits, Rules, SystemPackage};
use serde_json::json;

/// Модуль-заглушка: `body` — тело `rf_call`.
fn wat(version: u32, body: &str, imports: &str) -> String {
    format!(
        r#"(module
            {imports}
            (memory (export "memory") 1)
            (func (export "rf_abi_version") (result i32) (i32.const {version}))
            (func (export "rf_alloc") (param i32) (result i32) (i32.const 1024))
            (func (export "rf_call") (param i32 i32) (result i64) {body}))"#
    )
}

fn quick() -> Limits {
    Limits {
        memory: 4 * 1024 * 1024,
        time: Duration::from_millis(200),
    }
}

fn derive_call() -> Call {
    Call::Derive {
        actor: ActorView {
            id: "a".into(),
            data: json!({ "might": 3, "agility": 2, "hp": 7 }),
            ..ActorView::default()
        },
    }
}

#[test]
fn simple_d6_package_loads_with_schemas_sheets_packs_and_language() {
    let dir = tempfile::tempdir().unwrap();
    let path = common::simple_d6_package(dir.path());
    let p = SystemPackage::load(&path).unwrap();
    assert_eq!(p.manifest.id, "simple-d6");
    assert_eq!(p.manifest.title, "Простая к6");
    assert_eq!(p.manifest.version, "1.0.0");
    assert_eq!(p.manifest.license, "MIT");
    assert!(p.actor_schema.fields.contains_key("might"));
    assert_eq!(p.actor_schema.defaults()["hp"], 8);
    assert!(!p.actor_sheet.as_ref().unwrap().tabs.is_empty());
    assert_eq!(p.packs[0].entries.len(), 3);
    assert_eq!(p.text("SD6.might"), "Сила");
    assert!(!p.rules.is_empty());
}

#[test]
fn package_loads_from_zip() {
    let dir = tempfile::tempdir().unwrap();
    let path = common::simple_d6_package(dir.path());
    let zip_path = dir.path().join("simple-d6.zip");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    for rel in [
        "system.json",
        "rules.wasm",
        "schemas/actor.json",
        "schemas/item.json",
        "sheets/actor.json",
        "sheets/item.json",
        "sheets/builder.json",
        "packs/foes.json",
        "lang/ru.json",
    ] {
        zip.start_file(format!("simple-d6/{rel}"), options).unwrap();
        zip.write_all(&std::fs::read(path.join(rel)).unwrap())
            .unwrap();
    }
    zip.finish().unwrap();
    let p = SystemPackage::load(&zip_path).unwrap();
    assert_eq!(p.manifest.id, "simple-d6");
    assert_eq!(p.packs.len(), 1);
}

#[test]
fn broken_packages_are_rejected_with_reason() {
    let dir = tempfile::tempdir().unwrap();
    let path = common::simple_d6_package(dir.path());
    let manifest = std::fs::read_to_string(path.join("system.json")).unwrap();
    let check = |text: String, expect: &str| {
        std::fs::write(path.join("system.json"), text).unwrap();
        let e = format!("{:#}", SystemPackage::load(&path).unwrap_err());
        assert!(e.contains(expect), "{e}");
    };
    check(
        manifest.replace("\"rules.wasm\"", "\"../rules.wasm\""),
        "недопустимый путь",
    );
    check(
        manifest.replace(">=0.1.0, <0.2.0", ">=9.0.0"),
        "рассчитана на ядро",
    );
    check(
        manifest.replace("\"simple-d6\"", "\"Simple D6\""),
        "id системы",
    );
    std::fs::write(path.join("system.json"), &manifest).unwrap();
    let sheet = std::fs::read_to_string(path.join("sheets/actor.json")).unwrap();
    std::fs::write(
        path.join("sheets/actor.json"),
        sheet.replace("\"wits\"", "\"luck\""),
    )
    .unwrap();
    let e = format!("{:#}", SystemPackage::load(&path).unwrap_err());
    assert!(e.contains("поле листа luck нет в схеме"), "{e}");
}

#[test]
fn rules_wasm_derives_and_rolls_core_dice() {
    let rules = Rules::new(common::simple_d6_wasm(), Limits::default()).unwrap();
    let answer = rules.call(&derive_call(), 1).unwrap();
    let d: Derived = serde_json::from_value(answer.value).unwrap();
    assert_eq!(d.card.hp.unwrap().max, 10);
    assert_eq!(d.public["defense"], 5);

    let ctx = Context {
        user: User {
            id: "m".into(),
            master: true,
        },
        actor: ActorView {
            id: "a".into(),
            name: "Ира".into(),
            data: json!({ "might": 3, "agility": 2, "wits": 2, "hp": 7 }),
            ..ActorView::default()
        },
        ..Context::default()
    };
    let answer = rules
        .call(
            &Call::Resolve {
                ctx: ctx.clone(),
                action: "check:might".into(),
                targets: Vec::new(),
            },
            7,
        )
        .unwrap();
    assert_eq!(answer.rolls.len(), 1);
    assert_eq!(answer.rolls[0].formula, "1d6+3");
    assert!((4..=9).contains(&answer.rolls[0].total));
    // Отказ по правилам — не сбой.
    let refused = rules.call(
        &Call::Resolve {
            ctx,
            action: "fly".into(),
            targets: Vec::new(),
        },
        7,
    );
    assert_eq!(
        refused.unwrap_err(),
        CallError::Refused("Неизвестное действие.".into())
    );
}

#[test]
fn hanging_module_is_stopped_and_next_call_works() {
    let rules = Rules::new(
        wat(1, "(loop (br 0)) (i64.const 0)", "").as_bytes(),
        quick(),
    )
    .unwrap();
    let started = Instant::now();
    let e = rules.call(&derive_call(), 0).unwrap_err();
    assert_eq!(e, CallError::Crashed("превышено время вызова".into()));
    assert!(started.elapsed() < Duration::from_secs(2));
    // Каждый вызов в свежем экземпляре: зависание не ломает следующий.
    assert!(matches!(
        rules.call(&derive_call(), 0),
        Err(CallError::Crashed(_))
    ));
}

#[test]
fn memory_limit_stops_greedy_module() {
    let body = "(drop (memory.grow (i32.const 1000))) (i64.const 0)";
    let rules = Rules::new(wat(1, body, "").as_bytes(), quick()).unwrap();
    let e = rules.call(&derive_call(), 0).unwrap_err();
    assert_eq!(e, CallError::Crashed("превышен лимит памяти".into()));
}

#[test]
fn files_network_and_wasi_are_not_available() {
    let imports = r#"(import "wasi_snapshot_preview1" "fd_write" (func (param i32 i32 i32 i32) (result i32)))"#;
    let e = Rules::new(wat(1, "(i64.const 0)", imports).as_bytes(), quick())
        .err()
        .unwrap();
    let e = format!("{e:#}");
    assert!(e.contains("wasi_snapshot_preview1.fd_write"), "{e}");
    assert!(e.contains("запрещены"), "{e}");
}

#[test]
fn wrong_interface_version_is_rejected() {
    let e = Rules::new(wat(99, "(i64.const 0)", "").as_bytes(), quick())
        .err()
        .unwrap();
    assert!(format!("{e:#}").contains("v99"), "{e:#}");
}

#[test]
fn garbage_answer_is_a_crash() {
    // Ответ указывает за пределы памяти.
    let body = "(i64.const 0x7fffffff00000010)";
    let rules = Rules::new(wat(1, body, "").as_bytes(), quick()).unwrap();
    assert!(matches!(
        rules.call(&derive_call(), 0),
        Err(CallError::Crashed(_))
    ));
}
