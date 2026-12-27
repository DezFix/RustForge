//! Зоны: переход спрашивает и уводит на другую сцену, события срабатывают на
//! вошедшего; игроки видят только открытые зоны и только свою сцену.

use std::sync::Arc;

use rustforge_protocol::mechanism::LinkAction;
use rustforge_protocol::vision::{Door, LightDraft, WallBlocks, WallDraft};
use rustforge_protocol::zone::{
    PassageCard, PassageWho, Zone, ZoneAct, ZoneDraft, ZoneKind, ZoneReader, ZoneSpot, ZoneWhen,
    ZoneWhom,
};
use rustforge_protocol::{Audience, ChatBody, ClientMsg, MASTER_ID, ServerMsg, TokenDraft};
use rustforge_storage::Store;
use serde_json::json;
use tokio::sync::broadcast;

use super::{Outbound, Table};

fn token(name: &str, owner: Option<&str>, col: i32, row: i32) -> TokenDraft {
    TokenDraft {
        name: name.into(),
        col,
        row,
        size: 1,
        color: "#7a2a1f".into(),
        owner: owner.map(Into::into),
        hidden: false,
        character: None,
        resources: Default::default(),
        bars: Vec::new(),
        legacy_hp: None,
        conditions: Vec::new(),
        stat: None,
        image: None,
        vision: None,
        template: None,
        aura: None,
        facing: None,
        disposition: None,
    }
}

type Rx = broadcast::Receiver<Arc<Outbound>>;

fn seen(rx: &mut Rx, viewer: &str) -> Vec<ServerMsg> {
    let mut out = Vec::new();
    while let Ok(o) = rx.try_recv() {
        out.extend(o.for_viewer(viewer, rustforge_systems::dev::shared_dnd5e()));
    }
    out
}

/// Выполнить намерение и вернуть отказ, если он был.
fn act(t: &Table, who: &str, msg: ClientMsg) -> Option<String> {
    let mut rx = t.subscribe();
    t.act(who, msg);
    seen(&mut rx, who).into_iter().find_map(|m| match m {
        ServerMsg::Denied { reason } => Some(reason),
        _ => None,
    })
}

fn ok(t: &Table, who: &str, msg: ClientMsg) {
    assert_eq!(act(t, who, msg), None);
}

struct Stage {
    t: Arc<Table>,
    dir: tempfile::TempDir,
    /// Верхний зал: Аня с «hero» в (1, 1), Боря с «boris» в (1, 3).
    hall: String,
    anya: String,
    boris: String,
}

/// Зал 10×10 и подвал «cellar»; в зале дверь «door» по x = 560.
fn setup() -> Stage {
    let dir = tempfile::tempdir().unwrap();
    let t = Table::open(
        Store::open(dir.path()).unwrap(),
        rustforge_systems::dev::dnd5e(),
    )
    .unwrap();
    let first = t.snapshot(MASTER_ID, None).content.scene;
    let hall = first.id.clone();
    ok(
        &t,
        MASTER_ID,
        ClientMsg::CreateScene {
            campaign_id: first.campaign_id.clone(),
            id: Some("cellar".into()),
            name: "Подвал".into(),
        },
    );
    for scene_id in [hall.clone(), "cellar".into()] {
        let mut grid = first.grid.clone();
        (grid.cols, grid.rows) = (10, 10);
        ok(&t, MASTER_ID, ClientMsg::SetGrid { scene_id, grid });
    }
    let anya = t.join("Аня", "", "x").unwrap().player.id;
    let boris = t.join("Боря", "", "y").unwrap().player.id;
    for (id, name, owner, row) in [("hero", "Арвен", &anya, 1), ("boris", "Брок", &boris, 3)]
    {
        ok(
            &t,
            MASTER_ID,
            ClientMsg::CreateToken {
                scene_id: hall.clone(),
                id: Some(id.into()),
                token: token(name, Some(owner), 1, row),
            },
        );
    }
    let x = 8.0 * first.grid.size as f32;
    ok(
        &t,
        MASTER_ID,
        ClientMsg::CreateWall {
            scene_id: hall.clone(),
            id: Some("door".into()),
            wall: WallDraft {
                x1: x,
                y1: 0.0,
                x2: x,
                y2: 700.0,
                blocks: WallBlocks::default(),
                door: Some(Door {
                    open: false,
                    locked: false,
                    secret: false,
                }),
            },
        },
    );
    Stage {
        t,
        dir,
        hall,
        anya,
        boris,
    }
}

fn stairs(who: PassageWho, back: bool) -> ZoneDraft {
    ZoneDraft {
        name: "Лестница вниз".into(),
        col: 4,
        row: 1,
        w: 1,
        h: 3,
        hidden: false,
        off: false,
        back,
        what: ZoneKind::Passage {
            to: Some(ZoneSpot {
                scene_id: "cellar".into(),
                col: 5,
                row: 5,
            }),
            who,
        },
    }
}

#[test]
fn the_way_back_is_named_for_where_it_leads() {
    let s = setup();
    let names = || {
        let w = s.t.lock();
        let cellar = w.scenes.iter().find(|x| x.scene.id == "cellar").unwrap();
        cellar
            .zones
            .iter()
            .map(|z| z.name.clone())
            .collect::<Vec<_>>()
    };
    put(&s, stairs(PassageWho::One, true));
    assert_eq!(names(), ["Лестница вверх"]);
    let rename = |id: String, zone: ZoneDraft| {
        ok(&s.t, MASTER_ID, ClientMsg::UpdateZone { id, zone });
    };
    // Мастер назвал лестницу иначе — обратная сторона следует за ней.
    let named = |name: &str| ZoneDraft {
        name: name.into(),
        ..stairs(PassageWho::One, true)
    };
    rename("z".into(), named("Спуск"));
    assert_eq!(names(), ["Подъём"]);
    // «Подъём в склеп» увёл бы не туда.
    rename("z".into(), named("Спуск в склеп"));
    assert_eq!(names(), ["Обратно"]);
    rename("z".into(), named("Портал"));
    assert_eq!(names(), ["Портал"]);
    // Своё имя обратного перехода не затирается.
    {
        let mut w = s.t.lock();
        let cellar = w.scenes.iter_mut().find(|x| x.scene.id == "cellar");
        cellar.unwrap().zones[0].name = "Из подвала".into();
    }
    rename("z".into(), named("Лестница вниз"));
    assert_eq!(names(), ["Из подвала"]);
}

fn event(when: ZoneWhen, once: bool, acts: Vec<ZoneAct>) -> ZoneDraft {
    ZoneDraft {
        name: "Порог".into(),
        what: ZoneKind::Event {
            when,
            whom: ZoneWhom::Heroes,
            once,
            acts,
        },
        ..stairs(PassageWho::One, false)
    }
}

fn text(s: &str, to: ZoneReader) -> ZoneAct {
    ZoneAct::Text { text: s.into(), to }
}

fn put(s: &Stage, zone: ZoneDraft) {
    ok(
        &s.t,
        MASTER_ID,
        ClientMsg::CreateZone {
            scene_id: s.hall.clone(),
            id: Some("z".into()),
            zone,
        },
    );
}

fn go(col: i32, row: i32) -> ClientMsg {
    ClientMsg::MoveToken {
        id: "hero".into(),
        col,
        row,
    }
}

fn enter(party: Option<bool>) -> ClientMsg {
    ClientMsg::UsePassage {
        zone: "z".into(),
        token: "hero".into(),
        party,
    }
}

fn scene_of(t: &Table, viewer: &str) -> String {
    t.snapshot(viewer, None).content.scene.id
}

fn place(t: &Table, id: &str) -> (String, i32, i32) {
    let w = t.lock();
    let (si, ti) = w.find_token(id).unwrap();
    let tok = &w.scenes[si].tokens[ti];
    (w.scenes[si].scene.id.clone(), tok.col, tok.row)
}

fn zone(t: &Table, id: &str) -> Option<(String, Zone)> {
    let w = t.lock();
    w.scenes.iter().find_map(|sd| {
        let z = sd.zones.iter().find(|z| z.id == id)?;
        Some((sd.scene.id.clone(), z.clone()))
    })
}

fn card(msgs: &[ServerMsg]) -> Option<PassageCard> {
    msgs.iter().find_map(|m| match m {
        ServerMsg::Passage { card } => Some(card.clone()),
        _ => None,
    })
}

fn texts(t: &Table) -> Vec<(Audience, String)> {
    let w = t.lock();
    w.chat
        .iter()
        .filter_map(|e| match &e.body {
            ChatBody::Text { text } => Some((e.audience.clone(), text.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn players_never_learn_where_a_passage_leads_or_that_a_hidden_zone_exists() {
    let s = setup();
    put(&s, stairs(PassageWho::One, false));
    let zones = s.t.snapshot(&s.anya, None).content.zones;
    assert_eq!(zones.len(), 1);
    assert_eq!(zones[0].name, "Лестница вниз");
    let raw = serde_json::to_string(&zones).unwrap();
    assert!(!raw.contains("cellar"), "{raw}");
    let hidden = ZoneDraft {
        hidden: true,
        ..stairs(PassageWho::One, false)
    };
    ok(
        &s.t,
        MASTER_ID,
        ClientMsg::UpdateZone {
            id: "z".into(),
            zone: hidden,
        },
    );
    assert!(s.t.snapshot(&s.anya, None).content.zones.is_empty());
    // События игрокам не показываются никогда.
    let open = event(ZoneWhen::Enter, false, vec![text("ой", ZoneReader::Master)]);
    ok(
        &s.t,
        MASTER_ID,
        ClientMsg::UpdateZone {
            id: "z".into(),
            zone: open,
        },
    );
    let raw = serde_json::to_string(&s.t.snapshot(&s.anya, None).content.zones).unwrap();
    assert!(!raw.contains("ой"), "{raw}");
    assert!(
        act(&s.t, &s.anya, ClientMsg::DeleteZone { id: "z".into() }).is_some(),
        "зоны правит только мастер"
    );
}

#[test]
fn the_hero_is_asked_goes_down_alone_and_everyone_sees_their_own_scene() {
    let s = setup();
    put(&s, stairs(PassageWho::One, true));
    let mut rx = s.t.subscribe();
    ok(&s.t, &s.anya, go(4, 1));
    let msgs = seen(&mut rx, &s.anya);
    let c = card(&msgs).expect("карточка тому, кто пришёл");
    assert_eq!(
        (c.title.as_str(), c.to.as_str()),
        ("Лестница вниз", "Подвал")
    );
    // Чужим токеном и издалека не уйти.
    assert!(act(&s.t, &s.boris, enter(None)).is_some());
    ok(&s.t, &s.anya, enter(None));
    assert_eq!(place(&s.t, "hero"), ("cellar".into(), 5, 5));
    assert_eq!(scene_of(&s.t, &s.anya), "cellar");
    assert_eq!(scene_of(&s.t, &s.boris), s.hall);
    let there = s.t.snapshot(&s.boris, None).content;
    assert!(there.tokens.iter().all(|t| t.id != "hero"));
    // Прибытие не предлагает сразу вернуться, но обратный переход есть.
    let (_, z) = zone(&s.t, "z").unwrap();
    let (scene, pair) = zone(&s.t, &z.pair.unwrap()).unwrap();
    assert_eq!((scene.as_str(), pair.col, pair.row), ("cellar", 5, 5));
    ok(
        &s.t,
        &s.anya,
        ClientMsg::UsePassage {
            zone: pair.id,
            token: "hero".into(),
            party: None,
        },
    );
    assert_eq!(scene_of(&s.t, &s.anya), s.hall);
    assert!(s.t.lock().split.is_empty());
}

#[test]
fn the_party_goes_together_and_the_shared_scene_follows() {
    let s = setup();
    put(&s, stairs(PassageWho::Party, false));
    ok(&s.t, &s.anya, go(4, 1));
    ok(&s.t, &s.anya, enter(None));
    for p in [&s.anya, &s.boris] {
        assert_eq!(scene_of(&s.t, p), "cellar");
    }
    let (a, b) = (place(&s.t, "hero"), place(&s.t, "boris"));
    assert_eq!(b.0, "cellar");
    assert_ne!(a, b, "каждому своя клетка");
    assert_eq!(s.t.lock().active, "cellar");
    assert!(s.t.lock().split.is_empty());
    // Игрок сам за группу не решает: «Один герой» остаётся одним.
}

#[test]
fn heroes_led_by_the_master_go_with_the_party() {
    let s = setup();
    for (i, id) in ["absent", "rival"].into_iter().enumerate() {
        let draft = token(id, None, 1, 5 + i as i32);
        let (scene_id, id) = (s.hall.clone(), Some(id.into()));
        ok(
            &s.t,
            MASTER_ID,
            ClientMsg::CreateToken {
                scene_id,
                id,
                token: draft,
            },
        );
    }
    {
        // Герой без игрока и вражеский чародей с листом героя.
        let mut w = s.t.lock();
        let hall = w.scenes.iter_mut().find(|x| x.scene.id == s.hall).unwrap();
        for t in &mut hall.tokens {
            if t.id == "absent" || t.id == "rival" {
                t.character = Some(t.id.clone());
            }
            if t.id == "rival" {
                t.disposition = Some(rustforge_protocol::Disposition::Hostile);
            }
        }
    }
    put(&s, stairs(PassageWho::Party, false));
    ok(&s.t, &s.anya, go(4, 1));
    ok(&s.t, &s.anya, enter(None));
    assert_eq!(place(&s.t, "absent").0, "cellar");
    assert_eq!(place(&s.t, "rival").0, s.hall);
}

#[test]
fn a_split_party_and_its_zones_survive_a_restart() {
    let s = setup();
    put(&s, stairs(PassageWho::One, true));
    ok(&s.t, &s.anya, go(4, 1));
    ok(&s.t, &s.anya, enter(Some(true)));
    assert_eq!(
        scene_of(&s.t, &s.boris),
        s.hall,
        "группу ведёт только мастер"
    );
    let Stage { t, dir, hall, .. } = s;
    drop(t);
    let t = Table::open(
        Store::open(dir.path()).unwrap(),
        rustforge_systems::dev::dnd5e(),
    )
    .unwrap();
    assert_eq!(scene_of(&t, &s.anya), "cellar");
    assert_eq!(scene_of(&t, &s.boris), hall);
    assert_eq!(place(&t, "hero").0, "cellar");
    let w = t.lock();
    assert_eq!(w.scenes.iter().map(|sd| sd.zones.len()).sum::<usize>(), 2);
}

#[test]
fn the_master_decides_when_the_passage_says_ask() {
    let s = setup();
    put(&s, stairs(PassageWho::Ask, false));
    ok(&s.t, &s.anya, go(4, 1));
    ok(&s.t, &s.anya, enter(None));
    assert_eq!(place(&s.t, "hero").0, s.hall, "ждёт мастера");
    assert!(
        act(&s.t, &s.anya, enter(None)).is_some(),
        "второй раз не просит"
    );
    let entry = s.t.lock().chat.back().unwrap().clone();
    assert_eq!(entry.audience, Audience::Master);
    let button = entry.buttons[0].id.clone();
    let press = |who: &str| {
        act(
            &s.t,
            who,
            ClientMsg::ChatButton {
                entry: entry.id,
                button: button.clone(),
                tokens: Vec::new(),
            },
        )
    };
    assert!(press(&s.anya).is_some());
    assert_eq!(press(MASTER_ID), None);
    assert_eq!(scene_of(&s.t, &s.anya), "cellar");
    let w = s.t.lock();
    let asked = w.chat.iter().find(|e| e.id == entry.id).unwrap();
    assert!(asked.buttons.is_empty(), "кнопки решённой карточки убраны");
}

#[test]
fn a_hidden_passage_asks_the_master_only() {
    let s = setup();
    put(
        &s,
        ZoneDraft {
            hidden: true,
            ..stairs(PassageWho::One, false)
        },
    );
    let mut rx = s.t.subscribe();
    let mut master = s.t.subscribe();
    ok(&s.t, &s.anya, go(4, 1));
    assert!(card(&seen(&mut rx, &s.anya)).is_none());
    assert!(card(&seen(&mut master, MASTER_ID)).is_some());
    assert!(act(&s.t, &s.anya, enter(None)).is_some());
}

#[test]
fn an_event_speaks_opens_the_door_and_fires_once() {
    let s = setup();
    put(
        &s,
        event(
            ZoneWhen::Enter,
            true,
            vec![
                text("Плита щёлкает.", ZoneReader::Walker),
                ZoneAct::Door {
                    ids: vec!["door".into()],
                    set: LinkAction::On,
                },
                ZoneAct::Sound {
                    asset: "ambient:rain".into(),
                    name: "Дождь".into(),
                    volume: 60,
                },
            ],
        ),
    );
    let mut rx = s.t.subscribe();
    ok(&s.t, &s.anya, go(6, 1));
    assert_eq!(
        place(&s.t, "hero").1,
        6,
        "без проверки и урона зона не держит"
    );
    let msgs = seen(&mut rx, &s.anya);
    assert!(
        msgs.iter()
            .any(|m| matches!(m, ServerMsg::SoundCue { volume: 60, .. }))
    );
    let whisper = Audience::Whisper {
        to: vec![s.anya.clone()],
    };
    let said = |t: &Table| {
        texts(t)
            .iter()
            .filter(|(a, x)| *a == whisper && x == "Плита щёлкает.")
            .count()
    };
    assert_eq!(said(&s.t), 1);
    let open = |t: &Table| {
        let w = t.lock();
        let wall = &w.scene(&s.hall).unwrap().walls[0];
        wall.door.as_ref().unwrap().open
    };
    assert!(open(&s.t));
    ok(&s.t, &s.anya, go(1, 1));
    ok(&s.t, &s.anya, go(6, 1));
    assert_eq!(said(&s.t), 1, "один раз");
    assert!(zone(&s.t, "z").unwrap().1.spent);
}

#[test]
fn an_event_lights_the_torch() {
    let s = setup();
    ok(
        &s.t,
        MASTER_ID,
        ClientMsg::CreateLight {
            scene_id: s.hall.clone(),
            id: Some("torch".into()),
            light: LightDraft {
                x: 100.0,
                y: 100.0,
                bright: 20,
                dim: 20,
                color: "#ffb060".into(),
                flame: true,
                disabled: true,
                hidden: false,
                name: None,
            },
        },
    );
    let act = ZoneAct::Light {
        ids: vec!["torch".into()],
        set: LinkAction::On,
    };
    put(&s, event(ZoneWhen::Enter, false, vec![act]));
    let dark = |t: &Table| t.lock().scene(&s.hall).unwrap().lights[0].disabled;
    assert!(dark(&s.t));
    ok(&s.t, &s.anya, go(6, 1));
    assert!(!dark(&s.t), "факел зажжён");
}

#[test]
fn leaving_fires_and_a_quiet_move_does_not() {
    let s = setup();
    put(
        &s,
        event(
            ZoneWhen::Leave,
            false,
            vec![text("Ушёл.", ZoneReader::Master)],
        ),
    );
    let count = || texts(&s.t).iter().filter(|(_, x)| x == "Ушёл.").count();
    ok(&s.t, &s.anya, go(4, 1));
    assert_eq!(count(), 0);
    ok(&s.t, &s.anya, go(6, 1));
    assert_eq!(count(), 1);
    ok(
        &s.t,
        MASTER_ID,
        ClientMsg::QuietMove {
            id: "hero".into(),
            col: 1,
            row: 1,
        },
    );
    assert_eq!(count(), 1);
    let quiet = ClientMsg::QuietMove {
        id: "hero".into(),
        col: 2,
        row: 1,
    };
    assert!(act(&s.t, &s.anya, quiet).is_some(), "только мастер");
}

#[test]
fn damage_stops_the_walker_at_the_edge_and_hurts() {
    let s = setup();
    {
        let mut w = s.t.lock();
        let (si, ti) = w.find_token("hero").unwrap();
        w.scenes[si].tokens[ti].resources.insert(
            "hp".into(),
            rustforge_protocol::combat::TokenHp {
                current: 30,
                max: 30,
                temp: 0,
            },
        );
    }
    let rule = json!({ "kind": "damage", "save": null, "dc": 13, "damage": "1d1+4", "damageType": "огонь" });
    put(
        &s,
        event(ZoneWhen::Enter, false, vec![ZoneAct::Rule { rule }]),
    );
    ok(&s.t, &s.anya, go(6, 1));
    assert_eq!(place(&s.t, "hero").1, 4, "встал на краю зоны");
    let left =
        s.t.lock()
            .token("hero")
            .unwrap()
            .resource("hp")
            .unwrap()
            .current;
    assert_eq!(left, 25);
    // Негодное правило не сохранить.
    let rule = json!({ "kind": "damage", "save": "dex", "dc": 99, "damage": "1d6" });
    let bad = event(ZoneWhen::Enter, false, vec![ZoneAct::Rule { rule }]);
    assert!(
        act(
            &s.t,
            MASTER_ID,
            ClientMsg::UpdateZone {
                id: "z".into(),
                zone: bad
            }
        )
        .is_some()
    );
}

#[test]
fn a_creature_without_a_player_is_checked_at_once() {
    let s = setup();
    let rule = json!({ "kind": "check", "roll": { "kind": "save", "ability": "dex" }, "dc": 30, "condition": "prone" });
    put(
        &s,
        event(ZoneWhen::Enter, false, vec![ZoneAct::Rule { rule }]),
    );
    ok(&s.t, &s.anya, go(4, 1));
    let w = s.t.lock();
    let hero = w.token("hero").unwrap();
    assert!(hero.conditions.iter().any(|c| c == "prone"));
}

#[test]
fn a_check_lists_what_is_broken() {
    let s = setup();
    put(&s, stairs(PassageWho::One, true));
    ok(
        &s.t,
        MASTER_ID,
        ClientMsg::DeleteScene {
            scene_id: "cellar".into(),
        },
    );
    let mut rx = s.t.subscribe();
    ok(&s.t, MASTER_ID, ClientMsg::CheckZone { id: "z".into() });
    let broken = seen(&mut rx, MASTER_ID)
        .into_iter()
        .find_map(|m| match m {
            ServerMsg::ZoneCheck { check } => Some(check.broken),
            _ => None,
        })
        .unwrap();
    assert!(
        broken.iter().any(|b| b.contains("больше нет")),
        "{broken:?}"
    );
}

#[test]
fn undo_brings_the_token_and_the_player_back() {
    let s = setup();
    put(&s, stairs(PassageWho::One, false));
    ok(
        &s.t,
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: s.hall.clone(),
            group: false,
            surprised: Vec::new(),
        },
    );
    {
        let mut w = s.t.lock();
        let c = w.combat.as_mut().unwrap();
        c.turn = c.order.iter().position(|x| x.token == "hero").unwrap();
    }
    ok(&s.t, &s.anya, go(4, 1));
    ok(&s.t, &s.anya, enter(None));
    assert_eq!(place(&s.t, "hero").0, "cellar");
    assert!(
        s.t.snapshot(&s.anya, None).combat.is_some(),
        "бой продолжается и там"
    );
    ok(&s.t, MASTER_ID, ClientMsg::UndoCombat);
    assert_eq!(place(&s.t, "hero"), (s.hall.clone(), 4, 1));
    assert_eq!(scene_of(&s.t, &s.anya), s.hall);
    let w = s.t.lock();
    let copies = w.scenes.iter().flat_map(|sd| &sd.tokens);
    assert_eq!(copies.filter(|t| t.id == "hero").count(), 1);
}

/// Пока токен идёт, мастер выключил или удалил зону — она молчит.
#[tokio::test]
async fn a_zone_removed_while_the_token_walks_stays_silent() {
    let speech = || vec![text("Скрип", ZoneReader::Everyone)];
    let off = ClientMsg::UpdateZone {
        id: "z".into(),
        zone: ZoneDraft {
            off: true,
            ..event(ZoneWhen::Enter, false, speech())
        },
    };
    let gone = ClientMsg::DeleteZone { id: "z".into() };
    for change in [None, Some(off), Some(gone)] {
        let s = setup();
        put(&s, event(ZoneWhen::Enter, false, speech()));
        ok(&s.t, &s.anya, go(6, 1));
        let speaks = change.is_none();
        if let Some(msg) = change {
            ok(&s.t, MASTER_ID, msg);
        }
        tokio::time::sleep(std::time::Duration::from_millis(900)).await;
        let heard = texts(&s.t).iter().any(|(_, x)| x == "Скрип");
        assert_eq!(heard, speaks);
    }
}
