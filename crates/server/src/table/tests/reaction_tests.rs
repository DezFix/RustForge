//! Реакции: атака по возможности, «Контрзаклинание», «Адское возмездие»,
//! «Невероятное уклонение», таймер и очередь решений.

use super::automation_tests::{allowed, foe, give_turn, mage, put};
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

/// Хитов хватит на любой удар; класс задан, чтобы случайный герой не
/// оказался плутом или знатоком «Щита».
fn tough(t: &Table, class: &str) {
    let mut w = t.lock();
    let mut hero = w.characters.hero(0);
    hero.sheet.class = class.into();
    hero.sheet.subclass.clear();
    hero.sheet.spells.retain(|s| s != "shield");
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
    let (t, _dir, scene, player) = mage(&["hellish-rebuke"]);
    tough(&t, "wizard");
    bandit(&t, &scene, "north", 5, 4);
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene,
            group: false,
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
