//! Стол с WASM-системой: «Простая к6» (лист, броски, бой), сбой модуля,
//! мир с отсутствующей или несовместимой системой.

#[path = "../../systems/tests/common/mod.rs"]
mod common;

use std::path::Path;
use std::sync::Arc;

use rustforge_protocol::{
    ActorRecord, ChatBody, ClientMsg, MASTER_ID, ServerMsg, TokenDraft,
    combat::{HpChange, TokenHp},
};
use rustforge_server::{Registry, Table, open_world};
use rustforge_storage::Store;
use serde_json::{Value, json};
use tokio::sync::broadcast::Receiver;

type Events = Receiver<Arc<rustforge_server::Outbound>>;

struct Fixture {
    table: Arc<Table>,
    events: Events,
    player: String,
    _dir: tempfile::TempDir,
}

fn registry(packages: &Path) -> Registry {
    let mut r = Registry::new();
    // D&D 5e — тот же пакет с `rules.wasm`, что поставляется с приложением.
    rustforge_systems::dev::dnd5e_package_dir(&packages.join("dnd5e"));
    r.scan(packages);
    r
}

/// Мир «Простой к6» с одним игроком.
fn simple_world() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let packages = dir.path().join("systems");
    common::simple_d6_package(&packages);
    let r = registry(&packages);
    assert!(r.broken.is_empty(), "{:?}", r.broken);
    let store = Store::open(&dir.path().join("world")).unwrap();
    r.assign(&store, "simple-d6").unwrap();
    let table = open_world(store, &r).unwrap();
    let events = table.subscribe();
    let player = table.join("Аня", "", "test").unwrap().player.id;
    Fixture {
        table,
        events,
        player,
        _dir: dir,
    }
}

fn system(msg: Value) -> ClientMsg {
    ClientMsg::System(msg)
}

/// Что получил `viewer` с прошлого вызова.
fn drain(f: &mut Fixture, viewer: &str) -> Vec<ServerMsg> {
    let mut out = Vec::new();
    while let Ok(ev) = f.events.try_recv() {
        out.extend(f.table.view(&ev, viewer));
    }
    out
}

fn denied(msgs: &[ServerMsg]) -> Vec<String> {
    msgs.iter()
        .filter_map(|m| match m {
            ServerMsg::Denied { reason } => Some(reason.clone()),
            _ => None,
        })
        .collect()
}

fn hero(f: &Fixture, name: &str) -> ActorRecord {
    f.table
        .snapshot(MASTER_ID, None)
        .characters
        .into_iter()
        .find(|c| c.name == name)
        .unwrap()
}

fn data(c: &ActorRecord) -> Value {
    c.system.0["data"].clone()
}

fn scene(f: &Fixture) -> String {
    f.table.snapshot(MASTER_ID, None).content.scene.id
}

fn place(
    f: &Fixture,
    name: &str,
    col: i32,
    character: Option<String>,
    hp: Option<TokenHp>,
) -> String {
    let scene_id = scene(f);
    f.table.act(
        MASTER_ID,
        ClientMsg::CreateToken {
            scene_id,
            id: None,
            token: TokenDraft {
                image: None,
                name: name.into(),
                col,
                row: 0,
                size: 1,
                color: "#888888".into(),
                owner: None,
                hidden: false,
                character,
                resources: hp
                    .map(|h| [("hp".to_owned(), h)].into())
                    .unwrap_or_default(),
                bars: Vec::new(),
                legacy_hp: None,
                conditions: Vec::new(),
                stat: None,
                vision: None,
                template: None,
                aura: None,
                facing: None,
                disposition: None,
            },
        },
    );
    f.table
        .snapshot(MASTER_ID, None)
        .content
        .tokens
        .into_iter()
        .find(|t| t.name == name)
        .unwrap()
        .id
}

/// Герой игрока «Ира» (Сила 3, Ловкость 2) и гоблин с 6 хитами.
fn heroes_and_goblin(f: &mut Fixture) -> (String, String, String) {
    f.table.act(
        MASTER_ID,
        system(json!({
            "op": "create", "name": "Ира", "type": "hero", "owner": f.player,
            "data": { "might": 3, "agility": 2 }
        })),
    );
    let ira = hero(f, "Ира");
    let hero_token = place(f, "Ира", 0, Some(ira.id.clone()), None);
    let gob = place(
        f,
        "Гоблин",
        1,
        None,
        Some(TokenHp {
            current: 6,
            max: 6,
            temp: 0,
        }),
    );
    drain(f, MASTER_ID);
    (ira.id, hero_token, gob)
}

#[test]
fn world_remembers_system_and_sheet_comes_from_schema_and_rules() {
    let mut f = simple_world();
    let snap = f.table.snapshot(MASTER_ID, None);
    assert_eq!(snap.game_system.id, "simple-d6");
    assert_eq!(snap.game_system.title, "Простая к6");
    assert_eq!(snap.game_system.version, "1.0.0");
    assert_eq!(snap.game_system.read_only, None);
    let stored = f.table.with_store(|s| s.meta("system_version").unwrap());
    assert_eq!(stored.as_deref(), Some("1.0.0"));
    // Клиент получает разметку листа и переводы подписей.
    let sheets = snap.game_system.sheets.clone().expect("разметка листов");
    let actor = sheets.actor.expect("лист персонажа");
    assert_eq!(actor.data, "data");
    assert_eq!(
        actor.edit,
        Some(json!({ "op": "edit", "actor": "$actor", "data": "$data" }))
    );
    assert!(actor.actions.is_some_and(|a| a.request.is_some()));
    assert_eq!(sheets.lang["SD6.might"], "Сила");
    // Шаги конструктора — поля разметки, шаг помнит клиент.
    let builder = sheets.builder.as_ref().expect("шаги конструктора");
    assert_eq!(builder.steps.len(), 2);
    assert!(builder.step.is_empty() && builder.steps[0].component.is_none());

    let (id, token, _) = heroes_and_goblin(&mut f);
    let ira = hero(&f, "Ира");
    // Значения по умолчанию из схемы, проверка и расчёт — из rules.wasm.
    assert_eq!(data(&ira)["wits"], 2);
    assert_eq!(data(&ira)["hp"], 8);
    assert_eq!(ira.system.0["derived"]["maxHp"], 10);
    let summary = snap_hero_line(&f, &id);
    assert_eq!(summary, "Сила 3 · Ловкость 2 · Ум 2");
    let t = f.table.snapshot(MASTER_ID, None).content.tokens;
    let t = t.iter().find(|t| t.id == token).unwrap();
    assert_eq!(t.resource("hp").map(|h| (h.current, h.max)), Some((8, 10)));

    // Игрок видит свой лист и правит его; чужие правки отклоняются.
    let p = f.player.clone();
    assert!(
        f.table
            .snapshot(&p, None)
            .characters
            .iter()
            .any(|c| c.id == id)
    );
    f.table.act(
        &p,
        system(json!({ "op": "edit", "actor": id, "data": { "might": 9, "agility": 2, "wits": 4, "hp": 3 } })),
    );
    let ira = hero(&f, "Ира");
    assert_eq!(
        data(&ira)["might"],
        6,
        "система ограничивает характеристику"
    );
    assert_eq!(data(&ira)["wits"], 4);
    f.table
        .act(&p, system(json!({ "op": "create", "name": "Второй" })));
    assert_eq!(denied(&drain(&mut f, &p)), vec!["Это может только мастер."]);
}

fn snap_hero_line(f: &Fixture, id: &str) -> String {
    f.table
        .snapshot(MASTER_ID, None)
        .heroes
        .into_iter()
        .find(|h| h.id == id)
        .unwrap()
        .line
}

#[test]
fn rolls_go_through_core_dice_into_chat() {
    let mut f = simple_world();
    let (id, _, _) = heroes_and_goblin(&mut f);
    let p = f.player.clone();
    f.table.act(
        &p,
        system(json!({ "op": "use", "actor": id, "action": "check:might" })),
    );
    let msgs = drain(&mut f, &p);
    let rolls: Vec<_> = msgs
        .iter()
        .filter_map(|m| match m {
            ServerMsg::Chat { entry } => match &entry.body {
                ChatBody::Roll { roll, label, .. } => Some((roll.clone(), label.clone())),
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(rolls.len(), 1, "{msgs:?}");
    assert_eq!(rolls[0].0.formula, "1d6+3");
    assert_eq!(rolls[0].1.as_deref(), Some("Ира: проверка, Сила"));
    let verdict = msgs.iter().any(|m| {
        matches!(m, ServerMsg::Chat { entry } if matches!(&entry.body,
            ChatBody::Text { text } if text == "Ира: успех." || text == "Ира: провал."))
    });
    assert!(verdict);

    // Список действий приходит только спросившему.
    f.table
        .act(&p, system(json!({ "op": "actions", "actor": id })));
    let list = drain(&mut f, &p)
        .into_iter()
        .find_map(|m| match m {
            ServerMsg::System(v) if v["event"] == "actions" => Some(v),
            _ => None,
        })
        .unwrap();
    assert_eq!(list["actions"][0]["id"], "attack");
    assert_eq!(list["actions"][0]["targets"], 1);
}

#[test]
fn combat_attack_damage_and_turn_hooks() {
    let mut f = simple_world();
    let (id, hero_token, gob) = heroes_and_goblin(&mut f);
    let scene_id = scene(&f);
    f.table.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id,
            group: false,
            surprised: Vec::new(),
        },
    );
    let combat = f.table.snapshot(MASTER_ID, None).combat.unwrap();
    assert_eq!(combat.order.len(), 2);

    // Атакуем, пока гоблин не выбыл: урон уходит в его токен.
    let mut hits = 0;
    for _ in 0..40 {
        f.table.act(
            MASTER_ID,
            system(json!({ "op": "use", "actor": id, "action": "attack", "targets": [gob] })),
        );
        let t = f.table.snapshot(MASTER_ID, None).content.tokens;
        let g = t.iter().find(|t| t.id == gob).unwrap();
        if g.resource("hp").unwrap().current < 6 {
            hits += 1;
        }
        if g.resource("hp").unwrap().current == 0 {
            assert!(g.conditions.iter().any(|c| c == "out"));
            break;
        }
    }
    assert!(hits > 0, "за 40 атак ни одного попадания");
    assert!(denied(&drain(&mut f, MASTER_ID)).is_empty());

    // Урон герою от мастера попадает в лист, токен показывает новые хиты.
    f.table.act(
        MASTER_ID,
        ClientMsg::ChangeHp {
            id: hero_token.clone(),
            change: HpChange::Damage(5),
        },
    );
    assert_eq!(data(&hero(&f, "Ира"))["hp"], 3);
    let t = f.table.snapshot(MASTER_ID, None).content.tokens;
    let t = t.iter().find(|t| t.id == hero_token).unwrap();
    assert_eq!(t.resource("hp").unwrap().current, 3);

    // «Защищаться» держится до начала своего хода.
    f.table.act(
        MASTER_ID,
        system(json!({ "op": "use", "actor": id, "action": "defend" })),
    );
    let defending = |f: &Fixture| {
        f.table
            .snapshot(MASTER_ID, None)
            .content
            .tokens
            .iter()
            .any(|t| t.id == hero_token && t.conditions.iter().any(|c| c == "defending"))
    };
    assert!(defending(&f));
    for _ in 0..2 {
        f.table.act(MASTER_ID, ClientMsg::NextTurn);
    }
    assert!(!defending(&f), "начало хода героя снимает защиту");

    // Отдых восстанавливает хиты.
    f.table.act(
        MASTER_ID,
        system(json!({ "op": "rest", "actor": id, "kind": "long" })),
    );
    assert_eq!(data(&hero(&f, "Ира"))["hp"], 10);
}

#[test]
fn player_acts_only_with_own_character() {
    let mut f = simple_world();
    let (_, _, gob) = heroes_and_goblin(&mut f);
    f.table.act(
        MASTER_ID,
        system(json!({ "op": "create", "name": "Орк", "data": { "might": 3 } })),
    );
    let orc = hero(&f, "Орк").id;
    let p = f.player.clone();
    drain(&mut f, &p);
    f.table.act(
        &p,
        system(json!({ "op": "use", "actor": orc, "action": "attack", "targets": [gob] })),
    );
    assert_eq!(denied(&drain(&mut f, &p)), vec!["Это не ваш персонаж."]);
    // Чужой лист игрок не получает ни в снимке, ни в контексте системы.
    assert!(
        !f.table
            .snapshot(&p, None)
            .characters
            .iter()
            .any(|c| c.id == orc)
    );
}

/// Пакет с правилами, которые зависают на каждом вызове.
fn hanging_world() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let pkg = dir.path().join("systems/hang");
    std::fs::create_dir_all(&pkg).unwrap();
    std::fs::write(
        pkg.join("system.json"),
        r#"{ "id": "hang", "title": "Зависалка", "version": "0.1.0", "core": ">=0.1.0", "rules": "rules.wat" }"#,
    )
    .unwrap();
    std::fs::write(
        pkg.join("rules.wat"),
        r#"(module
            (memory (export "memory") 1)
            (func (export "rf_abi_version") (result i32) (i32.const 1))
            (func (export "rf_alloc") (param i32) (result i32) (i32.const 1024))
            (func (export "rf_call") (param i32 i32) (result i64) (loop (br 0)) (i64.const 0)))"#,
    )
    .unwrap();
    let mut r = registry(&dir.path().join("systems"));
    r.limits.time = std::time::Duration::from_millis(100);
    let store = Store::open(&dir.path().join("world")).unwrap();
    r.assign(&store, "hang").unwrap();
    let table = open_world(store, &r).unwrap();
    let events = table.subscribe();
    let player = table.join("Аня", "", "test").unwrap().player.id;
    Fixture {
        table,
        events,
        player,
        _dir: dir,
    }
}

#[test]
fn hanging_system_rejects_one_intent_and_tells_master() {
    let mut f = hanging_world();
    f.table.act(
        MASTER_ID,
        system(json!({ "op": "create", "name": "Кто-то" })),
    );
    let master = denied(&drain(&mut f, MASTER_ID));
    assert_eq!(master.len(), 1);
    assert!(
        master[0].contains("«Зависалка» дала сбой: превышено время вызова"),
        "{master:?}"
    );
    // Стол жив: чат и токены работают.
    f.table.act(
        MASTER_ID,
        ClientMsg::Say {
            text: "живы".into(),
            audience: rustforge_protocol::Audience::Public,
        },
    );
    assert!(
        drain(&mut f, MASTER_ID)
            .iter()
            .any(|m| matches!(m, ServerMsg::Chat { .. }))
    );
}

#[test]
fn world_with_missing_system_opens_read_only() {
    let dir = tempfile::tempdir().unwrap();
    let packages = dir.path().join("systems");
    common::simple_d6_package(&packages);
    let world = dir.path().join("world");
    {
        let r = registry(&packages);
        let store = Store::open(&world).unwrap();
        r.assign(&store, "simple-d6").unwrap();
        let t = open_world(store, &r).unwrap();
        t.act(MASTER_ID, system(json!({ "op": "create", "name": "Ира" })));
    }
    // Система удалена.
    let r = registry(&dir.path().join("nothing"));
    let table = open_world(Store::open(&world).unwrap(), &r).unwrap();
    let mut events = table.subscribe();
    let snap = table.snapshot(MASTER_ID, None);
    let reason = snap.game_system.read_only.clone().unwrap();
    assert!(reason.contains("«Простая к6»"), "{reason}");
    assert!(reason.contains("не установлена"), "{reason}");
    // Данные мира на месте, но менять ничего нельзя.
    assert_eq!(snap.characters[0].name, "Ира");
    assert_eq!(snap.characters[0].system.0["data"]["hp"], 8);
    table.act(
        MASTER_ID,
        ClientMsg::Say {
            text: "привет".into(),
            audience: rustforge_protocol::Audience::Public,
        },
    );
    let ev = events.try_recv().unwrap();
    assert!(matches!(
        table.view(&ev, MASTER_ID),
        Some(ServerMsg::Denied { reason: r }) if r == reason
    ));
    let stored = Store::open(&world).unwrap();
    assert_eq!(
        stored.meta("system_id").unwrap().as_deref(),
        Some("simple-d6")
    );
}

#[test]
fn world_with_incompatible_system_version_opens_read_only() {
    let dir = tempfile::tempdir().unwrap();
    let packages = dir.path().join("systems");
    common::simple_d6_package(&packages);
    let r = registry(&packages);
    let world = dir.path().join("world");
    let store = Store::open(&world).unwrap();
    r.assign(&store, "simple-d6").unwrap();
    store.set_meta("system_version", "2.1.0").unwrap();
    let table = open_world(store, &r).unwrap();
    let reason = table
        .snapshot(MASTER_ID, None)
        .game_system
        .read_only
        .unwrap();
    assert!(
        reason.contains("2.1.0") && reason.contains("1.0.0"),
        "{reason}"
    );
    // Версия мира не перезаписана установленной.
    let stored = Store::open(&world).unwrap();
    assert_eq!(
        stored.meta("system_version").unwrap().as_deref(),
        Some("2.1.0")
    );
}

#[test]
fn wasm_dnd_article_keeps_uploaded_item_image() {
    let dir = tempfile::tempdir().unwrap();
    let r = registry(&dir.path().join("nothing"));
    let store = Store::open(&dir.path().join("world")).unwrap();
    let table = open_world(store, &r).unwrap();
    let asset = table.put_asset(b"not really an image", "webp").unwrap();
    let mut events = table.subscribe();
    let draft: rustforge_protocol::wiki::WikiDraft = serde_json::from_value(json!({
        "section": "homebrew",
        "title": "Чудесный предмет",
        "summary": "",
        "body": "",
        "visible": false,
        "pages": [],
        "item": {
            "kind": "Чудесный предмет",
            "rarity": "необычный",
            "attunement": false,
            "maxCharges": 0,
            "initialCharges": null,
            "consumable": false,
            "formula": null,
            "effect": null,
            "image": asset,
            "weightTenths": 0,
            "cost": "",
            "damage": null,
            "armor": null
        }
    }))
    .unwrap();
    table.act(
        MASTER_ID,
        ClientMsg::WikiSave {
            id: Some("world/charm".into()),
            draft,
        },
    );
    let mut article = None;
    while let Ok(ev) = events.try_recv() {
        if let Some(msg) = ev.for_master() {
            match msg {
                ServerMsg::Denied { reason } => panic!("{reason}"),
                ServerMsg::WikiArticle { article: a } if a.meta.id == "world/charm" => {
                    article = Some(a)
                }
                _ => {}
            }
        }
    }
    let article = article.expect("article saved");
    let item = article
        .usage
        .system
        .get::<rustforge_dnd5e::inventory::ItemTemplate>("item")
        .expect("item");
    assert_eq!(item.image.as_deref(), Some(asset.as_str()));
}

#[test]
fn old_world_without_system_opens_as_dnd5e() {
    let dir = tempfile::tempdir().unwrap();
    let r = registry(&dir.path().join("nothing"));
    let world = dir.path().join("world");
    let table = open_world(Store::open(&world).unwrap(), &r).unwrap();
    let info = table.snapshot(MASTER_ID, None).game_system;
    assert_eq!((info.id.as_str(), info.title.as_str()), ("dnd5e", "D&D 5e"));
    assert_eq!(info.read_only, None);
    // Лист D&D тоже строится по разметке системы.
    let sheets = info.sheets.expect("разметка листов D&D");
    let actor = sheets.actor.expect("лист героя");
    assert_eq!(actor.data, "sheet");
    assert!(actor.tabs.iter().any(|t| t.id == "spells"));
    assert_eq!(actor.actions.unwrap().items, "derived.actions");
    assert_eq!(sheets.lang["skill.athletics"], "Атлетика");
    // D&D 5e сохраняет свои девять шагов: готовые шаги клиента, номер — в листе.
    let builder = sheets.builder.as_ref().expect("шаги конструктора");
    assert_eq!(builder.step, "step");
    assert_eq!(builder.steps.len(), 9);
    assert_eq!(builder.steps[0].component.as_deref(), Some("dnd5e.species"));
    drop(table);
    let stored = Store::open(&world).unwrap();
    assert_eq!(stored.meta("system_id").unwrap().as_deref(), Some("dnd5e"));
}

/// Компендиум из пакета системы: «Противники» «Простой к6» видны в вики,
/// мастер переносит запись в мир — статьёй и заготовкой токена.
#[test]
fn system_manifest_packs_become_compendium_and_import() {
    let mut f = simple_world();
    f.table.act(MASTER_ID, ClientMsg::WikiCatalog);
    let msgs = drain(&mut f, MASTER_ID);
    let (articles, packs) = msgs
        .iter()
        .find_map(|m| match m {
            ServerMsg::WikiCatalog { articles, packs } => Some((articles, packs)),
            _ => None,
        })
        .expect("оглавление");
    let foes = packs.iter().find(|p| p.id == "system-foes").expect("пакет");
    assert_eq!((foes.label.as_str(), foes.count), ("Противники", 3));
    let goblin = articles
        .iter()
        .find(|a| a.id == "pack/system-foes/goblin")
        .expect("запись");
    assert_eq!(goblin.title, "Гоблин");
    f.table.act(
        MASTER_ID,
        ClientMsg::WikiImport {
            id: goblin.id.clone(),
            text: None,
        },
    );
    let snap = f.table.snapshot(MASTER_ID, None);
    assert!(snap.templates.iter().any(|t| t.name == "Гоблин"));
    assert!(denied(&drain(&mut f, MASTER_ID)).is_empty());
}

/// Метод с телом по умолчанию, забытый в прокси, молча ничего не делает:
/// так торговцы ставились на карту без лавки.
#[test]
fn every_system_method_reaches_the_module() {
    let root = rustforge_systems::dev::workspace();
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
    let api = read("crates/system-api/src/system.rs");
    let proxy = read("crates/systems/src/rpc_system.rs");
    let methods: Vec<_> = api
        .split_once("pub trait GameSystem")
        .unwrap()
        .1
        .lines()
        .filter_map(|l| l.strip_prefix("    fn ")?.split('(').next())
        .collect();
    assert!(methods.len() > 30, "{methods:?}");
    for name in methods {
        assert!(proxy.contains(&format!("    fn {name}(")), "нет {name}");
    }
}

/// Торговец через настоящий `rules.wasm`: токен сразу лавка с товарами,
/// закрытая лавка открывается с ними же, старые токены открываются один раз.
#[test]
fn merchant_token_is_a_shop_at_once() {
    use rustforge_protocol::{SystemData, TemplateDraft, TemplateNpc};
    let dir = tempfile::tempdir().unwrap();
    let r = registry(&dir.path().join("packages"));
    let world = dir.path().join("world");
    let table = open_world(Store::open(&world).unwrap(), &r).unwrap();
    let sheet = json!({ "ac": 11, "merchant": true, "goods": [
        { "article": "item/dagger", "name": "Кинжал", "quantity": 3 },
        { "article": "magic/potion-of-climbing", "name": "Зелье лазания", "quantity": 2 }
    ] });
    table.act(
        MASTER_ID,
        ClientMsg::SaveTemplate {
            id: Some("smith".into()),
            template: TemplateDraft {
                name: "Оружейник".into(),
                size: 1,
                color: "#888888".into(),
                note: String::new(),
                img: None,
                npc: TemplateNpc {
                    data: SystemData(sheet.as_object().unwrap().clone()),
                    ..Default::default()
                },
            },
        },
    );
    let content = table.snapshot(MASTER_ID, None).content;
    let mut token: TokenDraft = serde_json::from_value(json!({
        "name": "Оружейник", "col": 1, "row": 1, "size": 1, "color": "#888888",
        "owner": null, "hidden": false, "character": null, "template": "smith"
    }))
    .unwrap();
    token.template = table
        .snapshot(MASTER_ID, None)
        .templates
        .first()
        .map(|t| t.id.clone());
    assert!(token.template.is_some());
    table.act(
        MASTER_ID,
        ClientMsg::CreateToken {
            scene_id: content.scene.id.clone(),
            id: Some("shop".into()),
            token,
        },
    );
    let shop = |t: &Table| {
        let list = t.snapshot(MASTER_ID, None).content.tokens;
        let token = list.into_iter().find(|t| t.id == "shop").unwrap();
        token.system.0.get("shop").cloned()
    };
    let full = shop(&table).expect("лавка открыта");
    assert_eq!(full["offers"][0]["stock"]["article"], "item/dagger");
    assert_eq!(full["offers"][0]["stock"]["quantity"], 3);
    assert_eq!(full["offers"][0]["price"], 200, "цена из статьи, 2 зм");

    assert_eq!(full["offers"][0].get("unpriced"), None);
    // Волшебный предмет без цены стоит в лавке, но даром не продаётся.
    assert_eq!(full["offers"][1]["unpriced"], true);
    for msg in [
        json!({ "type": "createCharacter", "id": "buyer", "start": { "kind": "random" } }),
        json!({ "type": "economy", "action": { "kind": "setEconomy", "enabled": true } }),
    ] {
        table.act(MASTER_ID, system(msg));
    }
    let mut events = table.subscribe();
    let buy = json!({ "kind": "buy", "token": "shop", "hero": "buyer",
        "article": "magic/potion-of-climbing" });
    table.act(
        MASTER_ID,
        system(json!({ "type": "economy", "action": buy })),
    );
    let mut refusal = None;
    while let Ok(ev) = events.try_recv() {
        if let Some(ServerMsg::Denied { reason }) = ev.for_master() {
            refusal = Some(reason);
        }
    }
    assert!(
        refusal
            .as_ref()
            .is_some_and(|r| r.contains("не назначил цену")),
        "{refusal:?}"
    );
    assert_eq!(shop(&table), Some(full.clone()), "товар остался в лавке");

    let set = |t: &Table, enabled: bool| {
        t.act(
            MASTER_ID,
            system(json!({ "type": "economy", "action":
                { "kind": "setShop", "token": "shop", "enabled": enabled } })),
        );
    };
    set(&table, false);
    assert_eq!(shop(&table), None);
    set(&table, true);
    assert_eq!(shop(&table), Some(full.clone()));
    set(&table, false);
    drop(table);

    // Закрытая мастером лавка закрыта и после перезапуска…
    let table = open_world(Store::open(&world).unwrap(), &r).unwrap();
    assert_eq!(shop(&table), None);
    // …а в мире прошлой версии торговец открывается.
    table.with_store(|s| s.set_meta("placed_merchants_open", "0").unwrap());
    drop(table);
    let table = open_world(Store::open(&world).unwrap(), &r).unwrap();
    assert_eq!(shop(&table), Some(full));
}
