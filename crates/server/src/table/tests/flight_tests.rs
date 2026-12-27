//! Высота, полёт и падение; ауры и поворот токена.

use super::automation_tests::{allowed, foe, give_turn, mage, put};
use super::*;
use rustforge_dnd5e::actions::AttackChoice;
use rustforge_protocol::combat::TimedEffect;
use rustforge_protocol::{Token, TokenAura};

fn rise(id: &str, feet: u16) -> ClientMsg {
    ClientMsg::SetElevation {
        id: id.into(),
        feet,
        flying: true,
    }
}

fn refused(t: &Table, who: &str, msg: impl Into<ClientMsg>) {
    let mut rx = t.subscribe();
    t.act(who, msg);
    assert!(denied(&seen(&mut rx, who)));
}

fn token(t: &Table, id: &str) -> Token {
    t.lock().token(id).unwrap().clone()
}

/// Наложить эффект в обход действий.
fn effect(t: &Table, id: &str, condition: &str) {
    let mut w = t.lock();
    let (s, i) = w.find_token(id).unwrap();
    w.scenes[s].tokens[i].effects.push(TimedEffect {
        condition: condition.into(),
        source: None,
        until_round: 100,
        drops_temp_hp: false,
        spell: None,
        circle: 0,
    });
}

#[test]
fn a_hero_needs_wings_and_the_climb_costs_movement() {
    let (t, _dir, scene, player) = mage(&[]);
    refused(&t, &player, rise("caster", 10));
    allowed(&t, MASTER_ID, rise("caster", 10));
    allowed(
        &t,
        MASTER_ID,
        ClientMsg::SetElevation {
            id: "caster".into(),
            feet: 0,
            flying: false,
        },
    );
    effect(&t, "caster", "fly");
    foe(&t, &scene, "orc", 9, 9);
    refused(&t, &player, rise("orc", 10));
    allowed(&t, &player, rise("caster", 10));
    assert_eq!(
        (token(&t, "caster").elevation, token(&t, "caster").flying),
        (10, true)
    );
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene,
            group: false,
            surprised: Vec::new(),
        },
    );
    give_turn(&t, "caster");
    let left = || {
        let w = t.lock();
        w.combat.as_ref().unwrap().movement("caster").unwrap().left
    };
    assert_eq!(left(), 60, "в воздухе — скорость полёта");
    allowed(&t, &player, rise("caster", 40));
    assert_eq!(left(), 30);
    refused(&t, &player, rise("caster", 100));
    assert_eq!(token(&t, "caster").elevation, 40);
}

#[test]
fn height_counts_for_reach_and_range() {
    let (t, _dir, scene, _player) = mage(&[]);
    let mut bandit = draft("Бандит", None, false);
    bandit.stat = Some("bandit".into());
    (bandit.col, bandit.row) = (6, 5);
    put(&t, &scene, "bandit", bandit);
    let hit = |attack: &str| Dnd5eMsg::Battle {
        action: Box::new(Battle5e::Attack {
            source: "bandit".into(),
            target: "caster".into(),
            attack: AttackChoice::Monster(attack.into()),
        }),
    };
    allowed(&t, MASTER_ID, rise("caster", 5));
    allowed(&t, MASTER_ID, hit("Скимитар"));
    allowed(&t, MASTER_ID, rise("caster", 30));
    refused(&t, MASTER_ID, hit("Скимитар"));
    allowed(&t, MASTER_ID, rise("caster", 900));
    refused(&t, MASTER_ID, hit("Лёгкий арбалет"));
}

#[test]
fn knocked_prone_in_the_air_means_a_fall() {
    let (t, _dir, scene, _player) = mage(&[]);
    foe(&t, &scene, "harpy", 9, 9);
    allowed(&t, MASTER_ID, rise("harpy", 40));
    let prone = |id: &str, on| ClientMsg::SetCondition {
        id: id.into(),
        condition: "prone".into(),
        on,
    };
    let before = token(&t, "harpy").resource("hp").unwrap().current;
    allowed(&t, MASTER_ID, prone("harpy", true));
    let fallen = token(&t, "harpy");
    assert_eq!((fallen.elevation, fallen.flying), (0, false));
    let lost = before - fallen.resource("hp").unwrap().current;
    assert!((4..=24).contains(&lost), "4к6, а вышло {lost}");
    assert!(t.lock().chat.iter().any(
        |e| matches!(&e.body, ChatBody::Text { text } if text.contains("падает с высоты 40 фт"))
    ));
    // «Полёт» позволяет парить: сбитый с ног маг не падает.
    effect(&t, "caster", "fly");
    allowed(&t, MASTER_ID, rise("caster", 40));
    allowed(&t, MASTER_ID, prone("caster", true));
    assert_eq!(token(&t, "caster").elevation, 40);
    // Токен на крыше не летит и не падает.
    foe(&t, &scene, "archer", 2, 2);
    allowed(
        &t,
        MASTER_ID,
        ClientMsg::SetElevation {
            id: "archer".into(),
            feet: 20,
            flying: false,
        },
    );
    allowed(&t, MASTER_ID, prone("archer", true));
    assert_eq!(token(&t, "archer").elevation, 20);
}

#[test]
fn the_end_of_fly_drops_the_target() {
    let (t, _dir, _scene, _player) = mage(&[]);
    effect(&t, "caster", "fly");
    allowed(&t, MASTER_ID, rise("caster", 60));
    allowed(
        &t,
        MASTER_ID,
        Dnd5eMsg::Battle {
            action: Box::new(Battle5e::Effect {
                token: "caster".into(),
                condition: "fly".into(),
                rounds: 0,
            }),
        },
    );
    let fallen = token(&t, "caster");
    assert_eq!((fallen.elevation, fallen.flying), (0, false));
    assert!(fallen.conditions.iter().any(|c| c == "prone"));
}

#[test]
fn a_master_only_aura_never_reaches_players() {
    let (t, _dir, scene, player) = mage(&[]);
    let mut d = draft("Лич", None, false);
    (d.col, d.row) = (7, 5);
    d.aura = Some(TokenAura {
        feet: 10,
        color: "#c9aa71".into(),
        public: false,
    });
    d.facing = Some(370);
    put(&t, &scene, "lich", d.clone());
    let find = |viewer: &str| {
        let view = t.snapshot(viewer, None);
        view.content.tokens.into_iter().find(|t| t.id == "lich")
    };
    assert!(find(MASTER_ID).unwrap().aura.is_some());
    assert!(find(&player).unwrap().aura.is_none());
    assert_eq!(find(&player).unwrap().facing, Some(10));
    let mut rx = t.subscribe();
    d.aura.as_mut().unwrap().feet = 30;
    t.act(
        MASTER_ID,
        ClientMsg::UpdateToken {
            id: "lich".into(),
            token: d.clone(),
        },
    );
    let msgs = seen(&mut rx, &player);
    assert!(!format!("{msgs:?}").contains("TokenAura"), "{msgs:?}");
    d.aura.as_mut().unwrap().public = true;
    t.act(
        MASTER_ID,
        ClientMsg::UpdateToken {
            id: "lich".into(),
            token: d,
        },
    );
    assert_eq!(find(&player).unwrap().aura.unwrap().feet, 30);
}

#[test]
fn only_the_owner_turns_a_token() {
    let (t, _dir, scene, player) = mage(&[]);
    foe(&t, &scene, "orc", 9, 9);
    let turn = |id: &str| ClientMsg::TurnToken {
        id: id.into(),
        facing: 405,
    };
    refused(&t, &player, turn("caster"));
    for id in ["caster", "orc"] {
        let mut w = t.lock();
        let (s, i) = w.find_token(id).unwrap();
        w.scenes[s].tokens[i].facing = Some(0);
    }
    allowed(&t, &player, turn("caster"));
    assert_eq!(token(&t, "caster").facing, Some(45));
    refused(&t, &player, turn("orc"));
}
