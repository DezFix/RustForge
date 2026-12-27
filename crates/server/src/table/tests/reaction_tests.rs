//! Реакции: атака по возможности, «Контрзаклинание», «Адское возмездие»,
//! «Невероятное уклонение», таймер и очередь решений.

use super::automation_tests::{allowed, foe, give_turn, mage, plain, put};
use super::*;
use rustforge_dnd5e::actions::AttackChoice;
use rustforge_protocol::combat::CombatPrompt;

fn refused(t: &Table, who: &str, msg: impl Into<ClientMsg>) {
    let mut rx = t.subscribe();
    t.act(who, msg);
    assert!(denied(&seen(&mut rx, who)));
}

fn prompt(t: &Table, who: &str) -> Option<CombatPrompt> {
    t.snapshot(who, None).prompt
}

fn answer(p: &CombatPrompt, option: &str) -> ClientMsg {
    ClientMsg::AnswerPrompt {
        id: p.id.clone(),
        option: option.into(),
    }
}

fn cell(t: &Table, id: &str) -> (i32, i32) {
    let w = t.lock();
    let token = w.token(id).unwrap();
    (token.col, token.row)
}

fn hp(t: &Table, id: &str) -> u16 {
    t.lock().token(id).unwrap().resource("hp").unwrap().current
}

fn reaction(t: &Table, id: &str) -> u16 {
    let w = t.lock();
    let c = w.combat.as_ref().unwrap();
    c.resources(id)
        .iter()
        .find(|r| r.id == "reaction")
        .unwrap()
        .left
}

fn bandit(t: &Table, scene: &str, id: &str, col: i32, row: i32) {
    let mut d = draft(id, None, false);
    d.stat = Some("bandit".into());
    (d.col, d.row) = (col, row);
    d.resources.insert(
        "hp".into(),
        rustforge_protocol::combat::TokenHp {
            current: 200,
            max: 200,
            temp: 0,
        },
    );
    put(t, scene, id, d);
}

fn walk(col: i32, row: i32) -> ClientMsg {
    ClientMsg::MoveToken {
        id: "caster".into(),
        col,
        row,
    }
}

/// Хитов хватит на любой удар, своих реакций у героя нет.
fn tough(t: &Table, class: &str) {
    let mut w = t.lock();
    let mut hero = w.characters.hero(0);
    plain(&mut hero, class);
    hero.sheet.level = 20;
    hero.sheet.hp_rolls = vec![12; 19];
    hero.sheet.hp.current = None;
    let casting = hero.derived.spellcasting.clone();
    hero.derived = rustforge_dnd5e::hero::derive(&hero.sheet);
    hero.derived.spellcasting = casting;
    let max = hero.derived.hp_max;
    w.characters[0] = hero.to_record().unwrap();
    let (s, i) = w.find_token("caster").unwrap();
    w.scenes[s].tokens[i].resources.insert(
        "hp".into(),
        rustforge_protocol::combat::TokenHp {
            current: max,
            max,
            temp: 0,
        },
    );
}

#[test]
fn leaving_reach_asks_every_foe_and_then_the_walk_goes_on() {
    let (t, _dir, scene, player) = mage(&[]);
    tough(&t, "wizard");
    bandit(&t, &scene, "north", 5, 4);
    bandit(&t, &scene, "south", 5, 6);
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene,
            group: false,
            surprised: Vec::new(),
        },
    );
    give_turn(&t, "caster");
    allowed(&t, &player, walk(9, 5));
    // Маг встал на краю досягаемости, решает мастер.
    assert_eq!(cell(&t, "caster"), (6, 5));
    assert!(prompt(&t, &player).is_none(), "за чудовищ решает мастер");
    let first = prompt(&t, MASTER_ID).expect("мастеру нужна подсказка");
    assert!(first.options[0].label.contains("Скимитар"), "{first:?}");
    assert_eq!(first.total, 20);
    // Пока не решили, никто не ходит и ход не передаётся.
    refused(&t, &player, walk(9, 5));
    refused(&t, MASTER_ID, ClientMsg::NextTurn);
    refused(&t, &player, answer(&first, "pass"));
    allowed(&t, MASTER_ID, answer(&first, "attack:0"));
    assert_eq!(reaction(&t, &first.token), 0);
    assert!(
        t.lock()
            .chat
            .iter()
            .any(|e| matches!(&e.body, ChatBody::Strike { .. }))
    );
    // Второй враг пропускает — маг доходит.
    let second = prompt(&t, MASTER_ID).expect("второй враг тоже решает");
    assert_ne!(second.token, first.token);
    allowed(&t, MASTER_ID, answer(&second, "pass"));
    assert_eq!(cell(&t, "caster"), (9, 5));
    assert_eq!(reaction(&t, &second.token), 1);
    assert!(prompt(&t, MASTER_ID).is_none());
    let w = t.lock();
    let m = w.combat.as_ref().unwrap().movement("caster").unwrap();
    assert_eq!(m.max - m.left, 20, "движение потрачено один раз");
}

#[test]
fn disengage_and_a_spent_reaction_do_not_provoke() {
    let (t, _dir, scene, player) = mage(&[]);
    tough(&t, "wizard");
    bandit(&t, &scene, "north", 5, 4);
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene,
            group: false,
            surprised: Vec::new(),
        },
    );
    give_turn(&t, "caster");
    allowed(
        &t,
        &player,
        Dnd5eMsg::Battle {
            action: Box::new(Battle5e::Disengage {
                token: "caster".into(),
            }),
        },
    );
    allowed(&t, &player, walk(8, 5));
    assert_eq!(cell(&t, "caster"), (8, 5));
    assert!(prompt(&t, MASTER_ID).is_none());
    // Следующий ход: «Отход» кончился, но реакция уже потрачена.
    allowed(&t, MASTER_ID, ClientMsg::NextTurn);
    give_turn(&t, "caster");
    {
        let mut w = t.lock();
        let (s, i) = w.find_token("caster").unwrap();
        assert!(w.scenes[s].tokens[i].effects.is_empty());
        (w.scenes[s].tokens[i].col, w.scenes[s].tokens[i].row) = (5, 5);
        let c = w.combat.as_mut().unwrap();
        let list = c.budgets.get_mut("north").unwrap();
        list.iter_mut().find(|r| r.id == "reaction").unwrap().left = 0;
    }
    allowed(&t, &player, walk(8, 5));
    assert_eq!(cell(&t, "caster"), (8, 5));
}

#[test]
fn a_hero_decides_for_himself_and_silence_means_pass() {
    let (t, _dir, scene, player) = mage(&[]);
    tough(&t, "wizard");
    bandit(&t, &scene, "north", 5, 4);
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene,
            group: false,
            surprised: Vec::new(),
        },
    );
    give_turn(&t, "north");
    let leave = ClientMsg::MoveToken {
        id: "north".into(),
        col: 5,
        row: 1,
    };
    allowed(&t, MASTER_ID, leave);
    let p = prompt(&t, &player).expect("решает владелец героя");
    assert_eq!(p.token, "caster");
    assert_eq!(p.who, "north");
    t.prompt_timeout(p.id.clone());
    assert!(prompt(&t, &player).is_none());
    assert_eq!(cell(&t, "north"), (5, 1));
    // Запоздалый ответ отклоняется.
    refused(&t, &player, answer(&p, "attack:0"));
}

#[test]
fn counterspell_breaks_the_spell_but_not_the_slot() {
    let (t, _dir, scene, player) = mage(&["hold-person"]);
    let mut lich = draft("Архимаг", None, false);
    lich.stat = Some("archmage".into());
    (lich.col, lich.row) = (8, 5);
    put(&t, &scene, "lich", lich);
    foe(&t, &scene, "victim", 7, 5);
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene,
            group: false,
            surprised: Vec::new(),
        },
    );
    let cast = || Dnd5eMsg::CastTargets {
        hero: "mage".into(),
        spell: "hold-person".into(),
        targets: vec!["victim".into()],
        circle: None,
        center: None,
        variant: None,
    };
    let slots = |t: &Table| t.lock().characters.hero(0).sheet.slots_used;
    let action = |t: &Table| {
        let w = t.lock();
        let c = w.combat.as_ref().unwrap();
        c.resources("caster")
            .iter()
            .find(|r| r.id == "action")
            .unwrap()
            .left
    };
    let (mut broken, mut passed) = (false, false);
    for _ in 0..60 {
        give_turn(&t, "caster");
        {
            // Своих «Контрзаклинаний» у архимага три в день, а исхода ждём любого.
            let mut w = t.lock();
            let (s, i) = w.find_token("lich").unwrap();
            w.scenes[s].tokens[i].system.0.remove("spent");
        }
        let before = slots(&t);
        allowed(&t, &player, cast());
        let p = prompt(&t, MASTER_ID).expect("архимаг может сорвать заклинание");
        assert_eq!(slots(&t), before, "до решения ячейка цела");
        assert_eq!(action(&t), 1);
        assert_eq!(p.options[0].id, "counter");
        allowed(&t, MASTER_ID, answer(&p, "counter"));
        assert_eq!(action(&t), 0, "действие потрачено в любом случае");
        assert_eq!(reaction(&t, "lich"), 0);
        let last = t
            .lock()
            .chat
            .iter()
            .rev()
            .find_map(|e| match &e.body {
                ChatBody::Text { text } if text.contains("Контрзаклинание") => {
                    Some(text.clone())
                }
                _ => None,
            })
            .unwrap();
        if last.contains("сорвано") {
            broken = true;
            assert_eq!(slots(&t), before, "ячейка не тратится");
        } else {
            passed = true;
            assert_ne!(slots(&t), before);
        }
        if broken && passed {
            break;
        }
        {
            let mut w = t.lock();
            let mut hero = w.characters.hero(0);
            hero.sheet.slots_used = Default::default();
            w.characters[0] = hero.to_record().unwrap();
            let (s, i) = w.find_token("caster").unwrap();
            w.scenes[s].tokens[i].concentration = None;
        }
        allowed(&t, MASTER_ID, ClientMsg::NextTurn);
    }
    assert!(broken && passed);
}

#[test]
fn the_master_declares_a_monster_spell_and_heroes_may_counter() {
    let (t, _dir, scene, player) = mage(&["counterspell"]);
    let mut lich = draft("Архимаг", None, false);
    lich.stat = Some("archmage".into());
    (lich.col, lich.row) = (8, 5);
    put(&t, &scene, "lich", lich);
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene,
            group: false,
            surprised: Vec::new(),
        },
    );
    give_turn(&t, "lich");
    let mut rx = t.subscribe();
    t.act(
        MASTER_ID,
        Dnd5eMsg::TokenDefense {
            token: "lich".into(),
        },
    );
    let spells = seen(&mut rx, MASTER_ID)
        .iter()
        .find_map(|m| match event(m) {
            Some(Dnd5eEvent::TokenDefense { defense, .. }) => Some(defense.spells),
            _ => None,
        })
        .unwrap();
    assert!(spells.iter().any(|s| s == "lightning-bolt"), "{spells:?}");
    allowed(
        &t,
        MASTER_ID,
        Dnd5eMsg::Battle {
            action: Box::new(Battle5e::Declare {
                source: "lich".into(),
                spell: "lightning-bolt".into(),
            }),
        },
    );
    let p = prompt(&t, &player).expect("герой знает «Контрзаклинание»");
    assert!(p.text.contains("Молни"), "{p:?}");
    allowed(&t, &player, answer(&p, "counter"));
    assert_eq!(t.lock().characters.hero(0).sheet.slots_used[2], 1);
    assert!(prompt(&t, &player).is_none());
}

fn until_hit(t: &Table, ready: impl Fn(&Table) -> bool) {
    for _ in 0..80 {
        t.act(
            MASTER_ID,
            Dnd5eMsg::Battle {
                action: Box::new(Battle5e::Attack {
                    source: "north".into(),
                    target: "caster".into(),
                    attack: AttackChoice::Monster("Скимитар".into()),
                }),
            },
        );
        if ready(t) {
            return;
        }
    }
    panic!("ни одного попадания");
}

#[test]
fn hellish_rebuke_answers_the_damage() {
    let (t, _dir, scene, player) = mage(&[]);
    tough(&t, "wizard");
    {
        let mut w = t.lock();
        let mut hero = w.characters.hero(0);
        hero.sheet.spells.push("hellish-rebuke".into());
        w.characters[0] = hero.to_record().unwrap();
    }
    bandit(&t, &scene, "north", 5, 4);
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene,
            group: false,
            surprised: Vec::new(),
        },
    );
    until_hit(&t, |t| prompt(t, &player).is_some());
    let p = prompt(&t, &player).unwrap();
    assert_eq!(p.options[0].id, "rebuke");
    let before = hp(&t, "north");
    allowed(&t, &player, answer(&p, "rebuke"));
    assert!(hp(&t, "north") < before);
    assert_eq!(reaction(&t, "caster"), 0);
    assert_eq!(t.lock().characters.hero(0).sheet.slots_used[0], 1);
}

#[test]
fn uncanny_dodge_halves_the_damage() {
    let (t, _dir, scene, player) = mage(&[]);
    tough(&t, "rogue");
    bandit(&t, &scene, "north", 5, 4);
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene,
            group: false,
            surprised: Vec::new(),
        },
    );
    until_hit(&t, |t| prompt(t, &player).is_some());
    let p = prompt(&t, &player).unwrap();
    assert_eq!(p.options[0].id, "dodge");
    let rolled = |t: &Table| {
        t.lock()
            .chat
            .iter()
            .rev()
            .find_map(|e| match &e.body {
                ChatBody::Strike { outcome } if outcome.hit => outcome.damage,
                _ => None,
            })
            .unwrap()
    };
    let (full, before) = (rolled(&t), hp(&t, "caster"));
    allowed(&t, &player, answer(&p, "dodge"));
    assert_eq!(rolled(&t), full / 2);
    assert_eq!(before - hp(&t, "caster"), full / 2);
}

#[test]
fn leaving_the_fight_by_the_stairs_provokes_and_then_goes_on() {
    use rustforge_protocol::zone::{PassageWho, ZoneDraft, ZoneKind, ZoneSpot};
    let (t, _dir, scene, player) = mage(&[]);
    tough(&t, "wizard");
    bandit(&t, &scene, "north", 5, 4);
    let campaign_id = t.snapshot(MASTER_ID, None).content.scene.campaign_id;
    let cellar = ClientMsg::CreateScene {
        campaign_id,
        id: Some("cellar".into()),
        name: "Подвал".into(),
    };
    allowed(&t, MASTER_ID, cellar);
    let (col, row) = cell(&t, "caster");
    let zone = ClientMsg::CreateZone {
        scene_id: scene.clone(),
        id: Some("stairs".into()),
        zone: ZoneDraft {
            name: "Люк".into(),
            col,
            row,
            w: 1,
            h: 1,
            hidden: false,
            off: false,
            back: false,
            what: ZoneKind::Passage {
                to: Some(ZoneSpot {
                    scene_id: "cellar".into(),
                    col: 2,
                    row: 2,
                }),
                who: PassageWho::One,
            },
        },
    };
    allowed(&t, MASTER_ID, zone);
    allowed(
        &t,
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene.clone(),
            group: false,
            surprised: Vec::new(),
        },
    );
    give_turn(&t, "caster");
    let down = ClientMsg::UsePassage {
        zone: "stairs".into(),
        token: "caster".into(),
        party: None,
    };
    allowed(&t, &player, down);
    let here = |t: &Table| {
        let w = t.lock();
        w.scenes[w.find_token("caster").unwrap().0].scene.id.clone()
    };
    assert_eq!(here(&t), scene, "сначала отвечает враг");
    let p = prompt(&t, MASTER_ID).expect("атака по возможности");
    allowed(&t, MASTER_ID, answer(&p, "pass"));
    assert_eq!(here(&t), "cellar");
    assert!(prompt(&t, MASTER_ID).is_none());
    assert!(t.lock().combat.as_ref().unwrap().walk.is_none());
}

/// Зона-событие на клетках (col, row) во весь рост сцены.
fn trigger(t: &Table, scene: &str, col: i32, when: &str, rule: serde_json::Value) {
    let zone = serde_json::json!({
        "name": "Порог", "col": col, "row": 0, "w": 1, "h": 12, "what": {
            "kind": "event", "when": when, "whom": "heroes",
            "acts": [{ "kind": "rule", "rule": rule }],
        },
    });
    let msg = ClientMsg::CreateZone {
        scene_id: scene.into(),
        id: Some("trigger".into()),
        zone: serde_json::from_value(zone).unwrap(),
    };
    allowed(t, MASTER_ID, msg);
}

#[test]
fn a_hero_rolls_the_zone_check_and_falls_only_after_failing_it() {
    let (t, _dir, scene, player) = mage(&[]);
    tough(&t, "wizard");
    let rule = serde_json::json!({
        "kind": "check", "roll": { "kind": "save", "ability": "str" },
        "dc": 30, "condition": "prone",
    });
    trigger(&t, &scene, 7, "enter", rule);
    allowed(&t, &player, walk(9, 5));
    assert_eq!(cell(&t, "caster").0, 7, "встал на краю зоны");
    let down = |t: &Table| {
        let w = t.lock();
        let token = w.token("caster").unwrap();
        token.conditions.iter().any(|c| c == "prone")
    };
    assert!(!down(&t), "сначала бросок");
    let entry = {
        let w = t.lock();
        let asked =
            |e: &&rustforge_protocol::ChatEntry| matches!(&e.body, ChatBody::Request { .. });
        w.chat.iter().find(asked).expect("запрос в летописи").id
    };
    let hero = t.lock().characters[0].id.clone();
    let msg = serde_json::json!({ "type": "answerRequest", "entry": entry, "hero": hero });
    allowed(&t, &player, ClientMsg::System(msg));
    assert!(down(&t), "провал СЛ 30 сбивает с ног");
}

#[test]
fn a_turn_that_starts_in_the_zone_hurts() {
    let (t, _dir, scene, _player) = mage(&[]);
    tough(&t, "wizard");
    bandit(&t, &scene, "north", 5, 1);
    let (col, _) = cell(&t, "caster");
    let rule = serde_json::json!({
        "kind": "damage", "save": null, "dc": 10, "damage": "1d1+6", "damageType": "огонь",
    });
    trigger(&t, &scene, col, "turn", rule);
    let before = hp(&t, "caster");
    allowed(
        &t,
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene,
            group: false,
            surprised: Vec::new(),
        },
    );
    give_turn(&t, "north");
    allowed(&t, MASTER_ID, ClientMsg::NextTurn);
    assert_eq!(hp(&t, "caster"), before - 7);
}

/// Урон зоны приходит, когда токен дошёл: «Отменить» лечит и токен, и лист.
#[tokio::test]
async fn undo_heals_the_sheet_after_a_zone_hurts_on_arrival() {
    let (t, _dir, scene, player) = mage(&[]);
    tough(&t, "wizard");
    foe(&t, &scene, "foe", 5, 11);
    let rule = serde_json::json!({
        "kind": "damage", "save": null, "dc": 10, "damage": "1d1+6", "damageType": "огонь",
    });
    trigger(&t, &scene, 7, "enter", rule);
    let sheet = |t: &Table| t.lock().characters.hero(0).derived.hp;
    let whole = (hp(&t, "caster"), sheet(&t));
    let start = ClientMsg::StartCombat {
        scene_id: scene,
        group: false,
        surprised: Vec::new(),
    };
    allowed(&t, MASTER_ID, start);
    give_turn(&t, "caster");
    allowed(&t, &player, walk(9, 5));
    assert_eq!(hp(&t, "caster"), whole.0, "токен ещё в пути");
    tokio::time::sleep(std::time::Duration::from_millis(800)).await;
    assert_eq!((hp(&t, "caster"), sheet(&t)), (whole.0 - 7, whole.1 - 7));
    allowed(&t, MASTER_ID, ClientMsg::UndoCombat);
    assert_eq!((hp(&t, "caster"), sheet(&t)), whole);
    assert_eq!(cell(&t, "caster").0, 7, "сам шаг отменяют отдельно");
    allowed(&t, MASTER_ID, ClientMsg::UndoCombat);
    assert_eq!(cell(&t, "caster").0, 5);
}

/// То же с ловушкой: она бьёт, когда токен до неё дошёл.
#[tokio::test]
async fn undo_heals_the_sheet_after_a_trap() {
    use rustforge_protocol::{NoteDraft, NoteMechanism};
    let (t, _dir, scene, player) = mage(&[]);
    tough(&t, "wizard");
    foe(&t, &scene, "foe", 5, 11);
    let note = ClientMsg::CreateNote {
        scene_id: scene.clone(),
        id: Some("spikes".into()),
        note: NoteDraft {
            x: 7.5 * 70.,
            y: 5.5 * 70.,
            title: "Шипы".into(),
            text: String::new(),
            mechanism: Some(NoteMechanism::Trap {
                armed: true,
                found: None,
            }),
        },
    };
    allowed(&t, MASTER_ID, note);
    let rule = serde_json::json!({
        "type": "setTrap", "note": "spikes",
        "rule": { "trigger": "heroes", "save": "dex", "dc": 30, "damage": "4d6",
                  "damageType": "колющий", "half": false },
    });
    allowed(&t, MASTER_ID, ClientMsg::System(rule));
    let sheet = |t: &Table| t.lock().characters.hero(0).derived.hp;
    let whole = (hp(&t, "caster"), sheet(&t));
    let start = ClientMsg::StartCombat {
        scene_id: scene,
        group: false,
        surprised: Vec::new(),
    };
    allowed(&t, MASTER_ID, start);
    give_turn(&t, "caster");
    allowed(&t, &player, walk(9, 5));
    tokio::time::sleep(std::time::Duration::from_millis(800)).await;
    assert!(sheet(&t) < whole.1, "ловушка сработала");
    allowed(&t, MASTER_ID, ClientMsg::UndoCombat);
    assert_eq!((hp(&t, "caster"), sheet(&t)), whole);
}
