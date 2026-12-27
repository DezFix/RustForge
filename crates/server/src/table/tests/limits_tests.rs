//! Умения существ со счётом: «Перезарядка 5–6», «N/день» и отдых.

use super::automation_tests::{allowed, foe, give_turn, put};
use super::turn_tests::{Fight, hero};
use super::*;
use rustforge_dnd5e::actions::{AttackChoice, BattleAction, ProgressAction};
use rustforge_protocol::combat::{PlacedArea, TokenHp};
use rustforge_protocol::progress::{RestKind, RestTarget};
use rustforge_protocol::wiki::AreaShape;

const BREATH: &str = "Огненное дыхание (Перезарядка 5-6)";

fn beast(f: &Fight, id: &str, stat: &str, col: i32, row: i32) {
    let mut token = draft(id, None, false);
    token.stat = Some(stat.into());
    (token.col, token.row) = (col, row);
    let hp = TokenHp {
        current: 9000,
        max: 9000,
        temp: 0,
    };
    token.resources.insert("hp".into(), hp);
    put(&f.t, &f.scene, id, token);
    assert!(f.t.lock().token(id).is_some(), "токена {id} нет");
}

fn battle(action: BattleAction) -> Dnd5eMsg {
    Dnd5eMsg::Battle {
        action: Box::new(action),
    }
}

/// Дыхание дракона вправо, от героев.
fn breath(source: &str) -> Dnd5eMsg {
    battle(BattleAction::Ability {
        source: source.into(),
        name: BREATH.into(),
        placement: PlacedArea {
            shape: AreaShape::Cone,
            feet: 30,
            label: String::new(),
            x: 20. * 70.,
            y: 8. * 70.,
            tx: 20. * 70.,
            ty: 8. * 70.,
            more: None,
            follow: None,
        },
        preview: None,
    })
}

fn no(f: &Fight, who: &str, msg: impl Into<ClientMsg>) -> String {
    let mut rx = f.t.subscribe();
    f.t.act(who, msg);
    seen(&mut rx, who)
        .iter()
        .find_map(|m| match m {
            ServerMsg::Denied { reason } => Some(reason.clone()),
            _ => None,
        })
        .expect("сервер должен отказать")
}

fn rest(f: &Fight, kind: RestKind) {
    allowed(
        &f.t,
        MASTER_ID,
        Dnd5eMsg::Progress {
            action: ProgressAction::Rest {
                kind_of_rest: kind,
                heroes: vec![RestTarget {
                    hero: "mage".into(),
                    dice: 0,
                    recovery: None,
                    other_dice: Default::default(),
                }],
            },
        },
    );
}

/// Сколько раз умение уже потрачено.
pub(super) fn spent(t: &Table, id: &str, name: &str) -> i64 {
    let w = t.lock();
    w.token(id)
        .unwrap()
        .system
        .get::<serde_json::Value>("spent")
        .and_then(|v| v.get(name)?.as_i64())
        .unwrap_or(0)
}

fn dragon() -> Fight {
    let f = hero("fighter", 5, |_| {});
    beast(&f, "dragon", "young-red-dragon", 10, 8);
    f
}

/// Дыхание работает один раз, пока не перезарядится.
#[test]
fn a_recharge_ability_works_once() {
    let f = dragon();
    allowed(&f.t, MASTER_ID, breath("dragon"));
    let why = no(&f, MASTER_ID, breath("dragon"));
    assert!(why.contains("перезаряд"), "{why}");
}

/// В начале своего хода существо бросает к6: 5–6 — умение снова готово.
/// Бросок видит только мастер.
#[test]
fn a_d6_at_the_start_of_the_turn_recharges() {
    let f = dragon();
    f.start();
    give_turn(&f.t, "dragon");
    let (mut ready, mut still) = (0, 0);
    for _ in 0..60 {
        allowed(&f.t, MASTER_ID, breath("dragon"));
        while spent(&f.t, "dragon", BREATH) == 1 {
            give_turn(&f.t, "caster");
            assert_eq!(spent(&f.t, "dragon", BREATH), 1, "к6 — только в свой ход");
            give_turn(&f.t, "dragon");
            let w = f.t.lock();
            let note = w
                .chat
                .iter()
                .rev()
                .find_map(|e| match &e.body {
                    ChatBody::Text { text } if text.contains("к6") => Some((e, text)),
                    _ => None,
                })
                .expect("бросок в летописи");
            assert_eq!(note.0.audience, Audience::Master);
            let die: u8 = note.1.split("к6 = ").nth(1).unwrap()[..1].parse().unwrap();
            drop(w);
            assert_eq!(spent(&f.t, "dragon", BREATH) == 0, die >= 5, "к6 = {die}");
            if die >= 5 { ready += 1 } else { still += 1 }
        }
        if ready > 3 && still > 3 {
            return;
        }
    }
    panic!("к6 однообразен: {ready} / {still}");
}

/// Короткий отдых возвращает перезарядку, но не «N/день».
#[test]
fn rests_restore_abilities() {
    let f = dragon();
    beast(&f, "fish", "aboleth", 6, 5);
    let mind = "Подчинение разума (2/день)";
    let dominate = || {
        battle(BattleAction::Attack {
            source: "fish".into(),
            target: "caster".into(),
            attack: AttackChoice::Monster(mind.into()),
        })
    };
    allowed(&f.t, MASTER_ID, breath("dragon"));
    allowed(&f.t, MASTER_ID, dominate());
    allowed(&f.t, MASTER_ID, dominate());
    let why = no(&f, MASTER_ID, dominate());
    assert!(why.contains("долгого отдыха"), "{why}");
    rest(&f, RestKind::Short);
    allowed(&f.t, MASTER_ID, breath("dragon"));
    no(&f, MASTER_ID, dominate());
    rest(&f, RestKind::Long);
    allowed(&f.t, MASTER_ID, breath("dragon"));
    allowed(&f.t, MASTER_ID, dominate());
}

/// Счётчик у каждого токена свой, игрокам он не приходит.
#[test]
fn every_token_counts_for_itself_and_players_do_not_know() {
    let f = dragon();
    beast(&f, "other", "young-red-dragon", 10, 12);
    allowed(&f.t, MASTER_ID, breath("dragon"));
    allowed(&f.t, MASTER_ID, breath("other"));
    foe(&f.t, &f.scene, "near", 6, 5);
    let w = f.t.lock();
    let mut t = w.token("dragon").unwrap().clone();
    assert!(t.system.0.contains_key("spent"));
    w.system.mask_token(&mut t);
    assert!(!t.system.0.contains_key("spent"));
}

/// Отказ (стена, нет цели) умение не тратит, предпросмотр — тоже.
#[test]
fn a_refused_ability_is_not_spent() {
    let f = dragon();
    let ClientMsg::System(mut v) = ClientMsg::from(breath("dragon")) else {
        unreachable!()
    };
    v["action"]["preview"] = 1.into();
    allowed(&f.t, MASTER_ID, ClientMsg::System(v));
    assert_eq!(spent(&f.t, "dragon", BREATH), 0);
}

fn uses(f: &Fight, who: &str, id: &str) -> Vec<rustforge_dnd5e::actions::AbilityUses> {
    let mut rx = f.t.subscribe();
    f.t.act(who, Dnd5eMsg::TokenDefense { token: id.into() });
    seen(&mut rx, who)
        .iter()
        .find_map(|m| match m {
            ServerMsg::System(v) => {
                let v = v.get("defense")?;
                Some(serde_json::from_value(v.get("uses")?.clone()).unwrap())
            }
            _ => None,
        })
        .unwrap_or_default()
}

fn left(f: &Fight, id: &str, key: &str) -> u8 {
    let list = uses(f, MASTER_ID, id);
    list.iter().find(|u| u.key == key).expect("счётчик").left
}

/// Мастер видит остаток и может его поправить; в логове — на одно больше.
#[test]
fn the_master_corrects_the_counter() {
    let f = dragon();
    beast(&f, "fish", "aboleth", 6, 5);
    let legend = "Легендарное сопротивление (3/день, или 4/день в логове)";
    let set = |ability: &str, left: u8| {
        battle(BattleAction::SetUses {
            token: "fish".into(),
            ability: ability.into(),
            left,
        })
    };
    assert_eq!(left(&f, "fish", legend), 3);
    // Четвёртое — только в логове.
    no(&f, MASTER_ID, set(legend, 4));
    let lair = |on: bool| {
        let token = "fish".into();
        battle(BattleAction::Lair { token, on })
    };
    no(&f, &f.player, lair(true));
    allowed(&f.t, MASTER_ID, lair(true));
    assert_eq!(left(&f, "fish", legend), 4);
    allowed(&f.t, MASTER_ID, set(legend, 0));
    assert_eq!(left(&f, "fish", legend), 0);
    no(&f, MASTER_ID, set(legend, 5));
    no(&f, MASTER_ID, set("Щупальце", 1));
    no(&f, &f.player, set(legend, 3));
    rest(&f, RestKind::Long);
    assert_eq!(left(&f, "fish", legend), 4);
    allowed(&f.t, MASTER_ID, lair(false));
    assert_eq!(left(&f, "fish", legend), 3);
}

/// Заклинания блока: «1/день каждое» — у каждого свой счёт, «по желанию» —
/// без счёта, «Защитная магия (3/день)» — общий на оба заклинания.
#[test]
fn creature_spells_are_counted() {
    let f = hero("fighter", 5, |_| {});
    beast(&f, "wizard", "archmage", 10, 8);
    f.start();
    let declare = |spell: &str| {
        battle(BattleAction::Declare {
            source: "wizard".into(),
            spell: spell.into(),
        })
    };
    let turn = || {
        give_turn(&f.t, "caster");
        give_turn(&f.t, "wizard");
    };
    turn();
    allowed(&f.t, MASTER_ID, declare("cone-of-cold"));
    turn();
    no(&f, MASTER_ID, declare("cone-of-cold"));
    allowed(&f.t, MASTER_ID, declare("mind-blank"));
    for _ in 0..3 {
        turn();
        allowed(&f.t, MASTER_ID, declare("invisibility"));
    }
    allowed(&f.t, MASTER_ID, declare("shield"));
    let list = uses(&f, MASTER_ID, "wizard");
    let ward = list
        .iter()
        .find(|u| u.spells.iter().any(|s| s == "counterspell"))
        .unwrap();
    assert_eq!((ward.left, ward.max), (2, 3));
    assert!(
        !list
            .iter()
            .any(|u| u.spells.iter().any(|s| s == "invisibility"))
    );
    assert!(uses(&f, &f.player, "wizard").is_empty());
}
