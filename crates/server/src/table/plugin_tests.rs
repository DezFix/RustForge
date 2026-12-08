//! Плагины на столе: включение, права, изоляция сбоев, хуки.

use std::sync::Arc;

use rustforge_protocol::plugin::{PluginAction, PluginInfo};
use rustforge_protocol::{Audience, ChatBody, ClientMsg, MASTER_ID, ServerMsg};
use rustforge_storage::Store;
use rustforge_systems::{PluginManifest, PluginPackage, Plugins};
use serde_json::json;
use tokio::sync::broadcast;

use super::{Outbound, Table};

fn table() -> (Arc<Table>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    (
        Table::open(store, rustforge_systems::dev::dnd5e()).unwrap(),
        dir,
    )
}

fn seen(rx: &mut broadcast::Receiver<Arc<Outbound>>, viewer: &str) -> Vec<ServerMsg> {
    let mut out = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        out.extend(ev.for_viewer(viewer, rustforge_systems::dev::shared_dnd5e()));
    }
    out
}

fn manifest(id: &str, extra: serde_json::Value) -> PluginManifest {
    let mut base = json!({ "id": id, "title": id, "version": "1.0.0", "core": ">=0.1.0" });
    base.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    serde_json::from_value(base).unwrap()
}

/// Плагин, который на любой вызов отвечает `reply` (JSON).
fn answering(reply: &str) -> String {
    format!(
        r#"(module (memory (export "memory") 1)
            (data (i32.const 1024) "{}")
            (func (export "rf_abi_version") (result i32) i32.const 1001)
            (func (export "rf_alloc") (param i32) (result i32) i32.const 4096)
            (func (export "rf_call") (param i32 i32) (result i64)
              i64.const {}))"#,
        reply.replace('\\', "\\\\").replace('"', "\\\""),
        (1024u64 << 32) | reply.len() as u64
    )
}

/// Плагин, который зависает.
const HANGS: &str = r#"(module (memory (export "memory") 1)
    (func (export "rf_abi_version") (result i32) i32.const 1001)
    (func (export "rf_alloc") (param i32) (result i32) i32.const 4096)
    (func (export "rf_call") (param i32 i32) (result i64) (loop (br 0)) i64.const 0))"#;

fn tool() -> serde_json::Value {
    json!([{ "command": "go", "label": "Пуск", "place": "scenes" }])
}

fn install(table: &Table, packages: Vec<PluginPackage>) {
    let mut plugins = Plugins::new();
    for p in packages {
        plugins.add(p).unwrap();
    }
    table.attach_plugins(Arc::new(plugins));
}

fn enable(table: &Table, actor: &str, ids: &[&str]) {
    table.act(
        actor,
        ClientMsg::Plugin {
            action: PluginAction::SetEnabled {
                enabled: ids.iter().map(|s| s.to_string()).collect(),
            },
        },
    );
}

fn command(plugin: &str) -> ClientMsg {
    ClientMsg::Plugin {
        action: PluginAction::Command {
            plugin: plugin.into(),
            command: "go".into(),
            args: json!({}),
        },
    }
}

fn plugins_of(table: &Table, viewer: &str) -> Vec<PluginInfo> {
    table.snapshot(viewer, None).plugins
}

#[test]
fn master_enables_compatible_plugins_and_players_see_only_enabled() {
    let (table, dir) = table();
    install(
        &table,
        vec![
            PluginPackage::from_parts(manifest("fx", json!({})), None).unwrap(),
            PluginPackage::from_parts(manifest("nets", json!({ "systems": ["cyber"] })), None)
                .unwrap(),
            PluginPackage::from_parts(manifest("floors", json!({ "requires": ["fx"] })), None)
                .unwrap(),
        ],
    );
    let player = table.join("Аня", "", "t").unwrap().player.id;
    let mut events = table.subscribe();

    // Игрок плагины не включает.
    enable(&table, &player, &["fx"]);
    assert!(
        seen(&mut events, &player)
            .iter()
            .any(|m| matches!(m, ServerMsg::Denied { .. }))
    );
    // Несовместимый с системой и без зависимости — нельзя.
    enable(&table, MASTER_ID, &["nets"]);
    enable(&table, MASTER_ID, &["floors"]);
    let denied: Vec<_> = seen(&mut events, MASTER_ID)
        .into_iter()
        .filter_map(|m| match m {
            ServerMsg::Denied { reason } => Some(reason),
            _ => None,
        })
        .collect();
    assert_eq!(denied.len(), 2, "{denied:?}");
    assert!(denied[0].contains("системе"), "{denied:?}");
    assert!(denied[1].contains("Требует"), "{denied:?}");
    assert!(plugins_of(&table, MASTER_ID).iter().all(|p| !p.enabled));

    enable(&table, MASTER_ID, &["fx", "floors"]);
    let master = plugins_of(&table, MASTER_ID);
    assert_eq!(master.len(), 3);
    assert!(
        master
            .iter()
            .find(|p| p.id == "nets")
            .unwrap()
            .problem
            .is_some()
    );
    let ids: Vec<_> = plugins_of(&table, &player)
        .into_iter()
        .map(|p| p.id)
        .collect();
    assert_eq!(ids, ["floors", "fx"]);

    // Включение хранится в мире; выключение не трогает остальное.
    drop(table);
    let table = Table::open(
        Store::open(dir.path()).unwrap(),
        rustforge_systems::dev::dnd5e(),
    )
    .unwrap();
    install(
        &table,
        vec![PluginPackage::from_parts(manifest("fx", json!({})), None).unwrap()],
    );
    assert!(plugins_of(&table, MASTER_ID)[0].enabled);
}

#[test]
fn settings_are_split_by_core_and_plugin_and_checked() {
    let (table, _dir) = table();
    let settings = json!({ "settings": [
        { "key": "sound", "label": "Звук попаданий", "type": "bool", "default": true },
        { "key": "speed", "label": "Скорость", "type": "number", "default": 1, "min": 0.5, "max": 3 }
    ]});
    install(
        &table,
        vec![PluginPackage::from_parts(manifest("fx", settings), None).unwrap()],
    );
    enable(&table, MASTER_ID, &["fx"]);
    let set = |scope: &str, key: &str, value| {
        table.act(
            MASTER_ID,
            ClientMsg::Plugin {
                action: PluginAction::SetSetting {
                    scope: scope.into(),
                    key: key.into(),
                    value,
                },
            },
        )
    };
    set("fx", "sound", json!(false));
    set("fx", "speed", json!(9));
    set("fx", "nope", json!(true));
    set("core", "playerDrawing", json!(false));
    let values = table.snapshot(MASTER_ID, None).settings;
    assert_eq!(values.get("fx", "sound"), Some(&json!(false)));
    assert_eq!(values.get("fx", "speed"), None);
    assert_eq!(values.get("fx", "nope"), None);

    // Параметр ядра действует на сервере: игрок больше не рисует.
    let player = table.join("Аня", "", "t").unwrap().player.id;
    let mut events = table.subscribe();
    let scene_id = table.snapshot(&player, None).content.scene.id;
    table.act(
        &player,
        ClientMsg::Draw {
            scene_id,
            id: None,
            drawing: serde_json::from_value(json!({
                "shape": "free", "points": [[0.0, 0.0], [10.0, 10.0]], "width": 2
            }))
            .unwrap(),
        },
    );
    assert!(
        seen(&mut events, &player)
            .iter()
            .any(|m| matches!(m, ServerMsg::Denied { reason } if reason.contains("рисовать")))
    );
}

#[test]
fn plugin_without_permission_changes_nothing_and_crashes_do_not_break_the_table() {
    let (table, _dir) = table();
    let chat = answering(r#"{"ok":[{"kind":"chat","text":"Привет от модуля"}]}"#);
    install(
        &table,
        vec![
            PluginPackage::from_parts(
                manifest("quiet", json!({ "server": "p.wasm", "tools": tool() })),
                Some(chat.as_bytes()),
            )
            .unwrap(),
            PluginPackage::from_parts(
                manifest(
                    "talker",
                    json!({ "server": "p.wasm", "tools": tool(), "permissions": ["chat"] }),
                ),
                Some(chat.as_bytes()),
            )
            .unwrap(),
            PluginPackage::from_parts(
                manifest("hang", json!({ "server": "p.wasm", "tools": tool() })),
                Some(HANGS.as_bytes()),
            )
            .unwrap(),
        ],
    );
    enable(&table, MASTER_ID, &["quiet", "talker", "hang"]);
    let mut events = table.subscribe();
    let chat_len = || table.snapshot(MASTER_ID, None).chat.len();
    let before = chat_len();

    // Без права «чат» эффект не выполняется, мастеру — объяснение.
    table.act(MASTER_ID, command("quiet"));
    assert_eq!(chat_len(), before);
    assert!(seen(&mut events, MASTER_ID).iter().any(
        |m| matches!(m, ServerMsg::PluginError { plugin, message } if plugin == "quiet" && message.contains("чат"))
    ));

    // С правом — запись в летописи от имени модуля.
    table.act(MASTER_ID, command("talker"));
    let snapshot = table.snapshot(MASTER_ID, None);
    let last = snapshot.chat.last().unwrap();
    assert_eq!(last.author.name, "talker");
    assert_eq!(last.audience, Audience::Public);
    assert!(matches!(&last.body, ChatBody::Text { text } if text == "Привет от модуля"));

    // Зависший плагин прерывается по времени, после трёх сбоев — остановлен.
    for _ in 0..super::MAX_FAILURES {
        table.act(MASTER_ID, command("hang"));
    }
    let errors = seen(&mut events, MASTER_ID)
        .into_iter()
        .filter(|m| matches!(m, ServerMsg::PluginError { plugin, .. } if plugin == "hang"))
        .count();
    assert_eq!(errors, super::MAX_FAILURES as usize);
    let hang = plugins_of(&table, MASTER_ID)
        .into_iter()
        .find(|p| p.id == "hang")
        .unwrap();
    assert!(hang.problem.unwrap().contains("Остановлен"));
    // Остановленный плагин игрокам не отдаётся, стол работает дальше.
    let player = table.join("Аня", "", "t").unwrap().player.id;
    assert!(plugins_of(&table, &player).iter().all(|p| p.id != "hang"));
    table.act(MASTER_ID, command("talker"));
    assert_eq!(table.snapshot(MASTER_ID, None).chat.len(), before + 2);
    // Включить заново — снять остановку.
    enable(&table, MASTER_ID, &["quiet", "talker", "hang"]);
    let hang = plugins_of(&table, MASTER_ID)
        .into_iter()
        .find(|p| p.id == "hang")
        .unwrap();
    assert!(hang.problem.is_none());
}

#[test]
fn chat_hook_sees_only_public_human_messages() {
    let (table, _dir) = table();
    // Отвечает на каждую запись своей: если бы он видел свои записи, был бы цикл.
    let echo = answering(r#"{"ok":[{"kind":"chat","text":"Эхо"}]}"#);
    install(
        &table,
        vec![
            PluginPackage::from_parts(
                manifest(
                    "echo",
                    json!({ "server": "p.wasm", "permissions": ["chat"] }),
                ),
                Some(echo.as_bytes()),
            )
            .unwrap(),
        ],
    );
    enable(&table, MASTER_ID, &["echo"]);
    let player = table.join("Аня", "", "t").unwrap().player.id;
    let texts = || -> Vec<String> {
        table
            .snapshot(MASTER_ID, None)
            .chat
            .into_iter()
            .filter_map(|e| match e.body {
                ChatBody::Text { text } => Some(text),
                _ => None,
            })
            .collect()
    };
    table.act(
        &player,
        ClientMsg::Say {
            text: "Шепчу мастеру".into(),
            audience: Audience::Master,
        },
    );
    assert_eq!(texts(), ["Шепчу мастеру"]);
    table.act(
        &player,
        ClientMsg::Say {
            text: "Всем привет".into(),
            audience: Audience::Public,
        },
    );
    assert_eq!(texts(), ["Шепчу мастеру", "Всем привет", "Эхо"]);
}

#[test]
fn dungeon_generator_plugin_creates_a_persisted_scene() {
    let (table, dir) = table();
    let build = tempfile::tempdir().unwrap();
    let plugins = rustforge_systems::dev::plugins(build.path());
    assert!(plugins.broken.is_empty(), "{:?}", plugins.broken);
    table.attach_plugins(Arc::new(plugins));
    let player = table.join("Аня", "", "t").unwrap().player.id;
    let generate = |rooms| ClientMsg::Plugin {
        action: PluginAction::Command {
            plugin: "dungeon-generator".into(),
            command: "generate".into(),
            args: json!({ "name": "Каменный склеп", "rooms": rooms, "seed": 24 }),
        },
    };
    let mut events = table.subscribe();
    // Выключенный плагин не работает.
    table.act(MASTER_ID, generate(6));
    assert!(
        seen(&mut events, MASTER_ID)
            .iter()
            .any(|m| matches!(m, ServerMsg::Denied { .. }))
    );
    enable(&table, MASTER_ID, &["dungeon-generator"]);
    table.act(&player, generate(6));
    assert!(
        seen(&mut events, &player)
            .iter()
            .any(|m| matches!(m, ServerMsg::Denied { .. }))
    );
    table.act(MASTER_ID, generate(0));
    assert!(
        seen(&mut events, MASTER_ID)
            .iter()
            .any(|m| matches!(m, ServerMsg::Denied { reason } if reason.contains("комнат")))
    );

    let scenes = || table.snapshot(MASTER_ID, None).library.unwrap().scenes;
    let before = scenes().len();
    table.act(MASTER_ID, generate(6));
    let scenes_now = scenes();
    assert_eq!(scenes_now.len(), before + 1);
    let id = scenes_now
        .iter()
        .find(|s| s.name == "Каменный склеп")
        .unwrap()
        .id
        .clone();
    let content = table.snapshot(MASTER_ID, Some(&id)).content;
    assert!(content.scene.lighting.vision);
    assert!(content.walls.iter().any(|w| w.door.is_some()));
    let map = content.scene.map.clone().unwrap();
    let image = image::open(table.asset_path(&map.asset).unwrap()).unwrap();
    assert_eq!(
        image.width(),
        content.scene.grid.cols * content.scene.grid.size
    );

    drop(table);
    let table = Table::open(
        Store::open(dir.path()).unwrap(),
        rustforge_systems::dev::dnd5e(),
    )
    .unwrap();
    let content = table.snapshot(MASTER_ID, Some(&id)).content;
    assert_eq!(content.scene.map.unwrap(), map);
}
