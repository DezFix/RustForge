//! «Легендарное сопротивление»: действие ждёт, пока мастер решит, преуспеть
//! ли в проваленном спасброске.

use super::automation_tests::{allowed, foe, give_turn, mage, put};
use super::limits_tests::spent;
use super::*;
use rustforge_dnd5e::actions::BattleAction;
use rustforge_protocol::combat::{CombatPrompt, PlacedArea, TokenHp};
use rustforge_protocol::wiki::AreaShape;

const HP: u16 = 9000;
const THREE: &str = "Легендарное сопротивление (3/день, или 4/день в логове)";

type Stage = (Arc<Table>, tempfile::TempDir, String, String);

fn boss(s: &Stage, id: &str, stat: &str, col: i32, row: i32) {
    let mut d = draft(id, None, false);
    d.stat = Some(stat.into());
    (d.col, d.row) = (col, row);
    let hp = TokenHp {
        current: HP,
        max: HP,
        temp: 0,
    };
    d.resources.insert("hp".into(), hp);
    put(&s.0, &s.2, id, d);
}

fn start(s: &Stage) {
    s.0.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: s.2.clone(),
            group: false,
            surprised: Vec::new(),
        },
    );
    give_turn(&s.0, "caster");
}

fn prompt(s: &Stage, who: &str) -> Option<CombatPrompt> {
    s.0.snapshot(who, None).prompt
}

fn decide(s: &Stage, option: &str) {
    let p = prompt(s, MASTER_ID).expect("мастера спрашивают");
    let msg = ClientMsg::AnswerPrompt {
        id: p.id,
        option: option.into(),
    };
    allowed(&s.0, MASTER_ID, msg);
}

fn lost(s: &Stage, id: &str) -> u16 {
    HP - s
        .0
        .lock()
        .token(id)
        .unwrap()
        .resource("hp")
        .unwrap()
        .current
}

fn action(s: &Stage) -> u16 {
    let w = s.0.lock();
    let c = w.combat.as_ref().unwrap();
    let r = c.resources("caster");
    r.iter().find(|r| r.id == "action").unwrap().left
}

fn slots(s: &Stage) -> u8 {
    s.0.lock().characters.hero(0).sheet.slots_used.iter().sum()
}

fn last(s: &Stage, word: &str) -> (Audience, String) {
    let w = s.0.lock();
    w.chat
        .iter()
        .rev()
        .find_map(|e| match &e.body {
            ChatBody::Text { text } if text.contains(word) => {
                Some((e.audience.clone(), text.clone()))
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("в летописи нет «{word}»"))
}

/// «Огненный шар» между двумя клетками справа от мага; СЛ 40 не осилить.
fn fireball() -> Dnd5eMsg {
    let (x, y) = (9.5 * 70., 5.5 * 70.);
    Dnd5eMsg::UseAction {
        hero: "mage".into(),
        action: "spell:fireball".into(),
        target: None,
        placement: Some(PlacedArea {
            shape: AreaShape::Sphere,
            feet: 20,
            label: String::new(),
            x,
            y,
            tx: x,
            ty: y,
            more: None,
            follow: None,
        }),
        cell: None,
        choice: None,
    }
}

/// До ответа ничего не происходит: ни урона, ни ячейки, ни действия.
/// Игрок карточки не видит, таймера у неё нет.
#[test]
fn the_master_may_turn_a_failure_into_a_success() {
    let s = mage(&["fireball"]);
    boss(&s, "fish", "aboleth", 9, 5);
    foe(&s.0, &s.2, "near", 10, 5);
    start(&s);
    allowed(&s.0, &s.3, fireball());
    let p = prompt(&s, MASTER_ID).expect("провал — спросить мастера");
    assert_eq!((p.token.as_str(), p.seconds), ("fish", None));
    assert!(p.text.contains("Осталось: 3"), "{}", p.text);
    assert_eq!(p.title.as_deref(), Some("Легендарное сопротивление"));
    assert!(prompt(&s, &s.3).is_none());
    assert_eq!((lost(&s, "fish"), slots(&s), action(&s)), (0, 0, 1));
    decide(&s, "resist");
    assert!(prompt(&s, MASTER_ID).is_none());
    assert_eq!(spent(&s.0, "fish", THREE), 1);
    assert_eq!((slots(&s), action(&s)), (1, 0));
    let hurt = lost(&s, "fish");
    // 8к6 пополам: не больше 24.
    assert!((4..=24).contains(&hurt), "{hurt}");
    assert_eq!(last(&s, "Легендарное сопротивление").0, Audience::Public);
}

/// Отказ — обычный провал, использование цело.
#[test]
fn a_pass_keeps_the_failure() {
    let s = mage(&["fireball"]);
    boss(&s, "fish", "aboleth", 9, 5);
    start(&s);
    allowed(&s.0, &s.3, fireball());
    decide(&s, "pass");
    assert_eq!(spent(&s.0, "fish", THREE), 0);
    assert!(lost(&s, "fish") >= 8);
    assert_eq!(slots(&s), 1);
}

/// Два босса в одной области решаются по очереди, урон у всех один.
#[test]
fn two_bosses_decide_in_turn() {
    let s = mage(&["fireball"]);
    boss(&s, "one", "aboleth", 9, 4);
    boss(&s, "two", "aboleth", 9, 8);
    foe(&s.0, &s.2, "near", 13, 5);
    start(&s);
    allowed(&s.0, &s.3, fireball());
    assert_eq!(prompt(&s, MASTER_ID).unwrap().token, "one");
    decide(&s, "pass");
    assert_eq!(prompt(&s, MASTER_ID).unwrap().token, "two");
    assert_eq!(lost(&s, "one"), 0);
    decide(&s, "resist");
    assert!(prompt(&s, MASTER_ID).is_none());
    assert_eq!(lost(&s, "two"), lost(&s, "one") / 2, "бросок урона один");
    assert_eq!(spent(&s.0, "one", THREE), 0);
    assert_eq!(spent(&s.0, "two", THREE), 1);
}

/// Нечем — не спрашивают.
#[test]
fn nothing_left_means_no_question() {
    let s = mage(&["fireball"]);
    boss(&s, "fish", "aboleth", 9, 5);
    start(&s);
    let empty = Dnd5eMsg::Battle {
        action: Box::new(BattleAction::SetUses {
            token: "fish".into(),
            ability: THREE.into(),
            left: 0,
        }),
    };
    allowed(&s.0, MASTER_ID, empty);
    allowed(&s.0, &s.3, fireball());
    assert!(prompt(&s, MASTER_ID).is_none());
    assert!(lost(&s, "fish") >= 8);
}

/// Первый удар вне боя: бой начинается, решение ждёт, заклинание доводится
/// до конца, даже если ход уже не заклинателя.
#[test]
fn the_first_spell_starts_the_combat_and_waits() {
    for _ in 0..4 {
        let s = mage(&["fireball"]);
        boss(&s, "fish", "aboleth", 9, 5);
        allowed(&s.0, &s.3, fireball());
        assert!(s.0.lock().combat.is_some());
        assert_eq!(lost(&s, "fish"), 0);
        decide(&s, "resist");
        assert!(lost(&s, "fish") >= 4);
        assert_eq!(slots(&s), 1);
        assert_eq!(action(&s), 1, "начало боя ничего не тратит");
    }
}

/// Босс застрял в чарах: спасбросок в конце хода тоже можно спасти, и ход
/// доводится до конца один раз.
#[test]
fn the_save_at_the_end_of_the_turn_is_asked_too() {
    let s = mage(&["hold-monster"]);
    boss(&s, "fish", "aboleth", 9, 5);
    start(&s);
    let cast = Dnd5eMsg::CastTargets {
        hero: "mage".into(),
        spell: "hold-monster".into(),
        targets: vec!["fish".into()],
        circle: None,
        center: None,
        variant: None,
    };
    allowed(&s.0, &s.3, cast);
    decide(&s, "pass");
    let held = || {
        let w = s.0.lock();
        let t = w.token("fish").unwrap();
        t.effects.iter().any(|e| e.condition == "paralyzed")
    };
    assert!(held());
    give_turn(&s.0, "fish");
    allowed(&s.0, MASTER_ID, ClientMsg::NextTurn);
    assert!(held());
    decide(&s, "resist");
    assert!(!held());
    assert!(prompt(&s, MASTER_ID).is_none());
    allowed(&s.0, MASTER_ID, ClientMsg::NextTurn);
}

/// «Контрзаклинание» героя: лич проваливает Телосложение и может устоять.
#[test]
fn counterspell_waits_for_the_lich() {
    let s = mage(&["counterspell"]);
    boss(&s, "lich", "lich", 9, 5);
    start(&s);
    give_turn(&s.0, "lich");
    let spell = Dnd5eMsg::Battle {
        action: Box::new(BattleAction::Declare {
            source: "lich".into(),
            spell: "lightning-bolt".into(),
        }),
    };
    allowed(&s.0, MASTER_ID, spell);
    let p = prompt(&s, &s.3).expect("герой может сорвать");
    let counter = ClientMsg::AnswerPrompt {
        id: p.id,
        option: "counter".into(),
    };
    allowed(&s.0, &s.3, counter);
    assert_eq!(slots(&s), 0);
    decide(&s, "resist");
    assert_eq!(slots(&s), 1);
    assert!(last(&s, "Контрзаклинание").1.contains("успех"));
    assert!(prompt(&s, &s.3).is_none());
}

/// Мастер вошёл в зону боссом: переход закончен, урон ждёт решения.
#[test]
fn walking_into_a_zone_is_asked() {
    let s = mage(&["moonbeam"]);
    boss(&s, "fish", "aboleth", 9, 8);
    start(&s);
    {
        use rustforge_protocol::combat::Concentration;
        let mut w = s.0.lock();
        let (si, ci) = w.find_token("caster").unwrap();
        let name = rustforge_dnd5e::rules::spell("moonbeam")
            .unwrap()
            .name
            .clone();
        w.scenes[si].tokens[ci].concentration = Some(Concentration {
            area: Some(PlacedArea {
                shape: AreaShape::Cylinder,
                feet: 5,
                label: name.clone(),
                x: 14. * 70.,
                y: 9. * 70.,
                tx: 15. * 70.,
                ty: 9. * 70.,
                more: None,
                follow: None,
            }),
            traits: Default::default(),
            spell: name,
            until_round: 100,
            level: 2,
        });
    }
    give_turn(&s.0, "fish");
    let step = |col: i32| ClientMsg::MoveToken {
        id: "fish".into(),
        col,
        row: 8,
    };
    // Аболет ползает 10 футов за ход: ставим его у самого луча.
    {
        let mut w = s.0.lock();
        let (si, ti) = w.find_token("fish").unwrap();
        w.scenes[si].tokens[ti].col = 11;
    }
    allowed(&s.0, MASTER_ID, step(13));
    assert_eq!(lost(&s, "fish"), 0);
    decide(&s, "resist");
    let hurt = lost(&s, "fish");
    assert!((1..=10).contains(&hurt), "{hurt}");
    assert_eq!(spent(&s.0, "fish", THREE), 1);
}
