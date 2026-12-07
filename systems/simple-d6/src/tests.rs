use rustforge_system_sdk::{CardLine, User, native::fixed_rolls};

use super::*;

fn hero(might: i32, agility: i32, hp: i32) -> ActorView {
    ActorView {
        id: "h1".into(),
        kind: "hero".into(),
        name: "Ира".into(),
        owner: Some("p1".into()),
        data: json!({ "might": might, "agility": agility, "wits": 2, "hp": hp }),
    }
}

fn ctx(actor: ActorView, tokens: Vec<TokenView>) -> Context {
    Context {
        user: User {
            id: "p1".into(),
            master: false,
        },
        token: Some("t-hero".into()),
        actor,
        tokens,
        actors: Vec::new(),
        combat: None,
    }
}

fn hero_token() -> TokenView {
    TokenView {
        id: "t-hero".into(),
        name: "Ира".into(),
        actor: Some("h1".into()),
        ..TokenView::default()
    }
}

fn goblin(hp: u16) -> TokenView {
    TokenView {
        id: "t-gob".into(),
        name: "Гоблин".into(),
        hp: Some(Hp {
            current: hp,
            max: 6,
            temp: 0,
        }),
        data: json!({ "agility": 3 }),
        ..TokenView::default()
    }
}

#[test]
fn sheet_derives_hp_defense_and_initiative() {
    let d = SimpleD6.derive(&hero(3, 2, 5)).unwrap();
    assert_eq!(
        d.card.hp,
        Some(Hp {
            current: 5,
            max: 10,
            temp: 0
        })
    );
    assert_eq!(d.card.initiative, 2);
    assert_eq!(d.values["defense"], 5);
    assert_eq!(d.card.health, None);
    let down = SimpleD6.derive(&hero(3, 2, 0)).unwrap();
    assert_eq!(down.card.health.as_deref(), Some("Выбыл"));
}

#[test]
fn sanitize_clamps_stats_and_hp() {
    let mut a = hero(9, 0, 99);
    a.data["notes"] = json!("x".repeat(3000));
    let clean = SimpleD6.sanitize(&a).unwrap();
    assert_eq!(clean["might"], 6);
    assert_eq!(clean["agility"], 1);
    assert_eq!(clean["hp"], 16);
    assert_eq!(clean["notes"].as_str().unwrap().len(), 2000);
    assert!(
        SimpleD6
            .sanitize(&ActorView {
                data: json!(5),
                ..a
            })
            .is_err()
    );
}

#[test]
fn check_uses_one_d6_plus_stat() {
    fixed_rolls(&[7, 4]);
    let c = ctx(hero(3, 2, 10), vec![hero_token()]);
    let out = SimpleD6.resolve(&c, "check:might", &[]).unwrap();
    assert!(matches!(&out.chat[0], CardLine::Roll { roll: 0, .. }));
    assert_eq!(
        out.chat[1],
        CardLine::Text {
            text: "Ира: успех.".into()
        }
    );
    let out = SimpleD6.resolve(&c, "check:wits", &[]).unwrap();
    assert_eq!(
        out.chat[1],
        CardLine::Text {
            text: "Ира: провал.".into()
        }
    );
}

#[test]
fn attack_hits_by_margin_and_misses_below_defense() {
    // Защита гоблина: 3 + 3 = 6.
    fixed_rolls(&[8, 5]);
    let c = ctx(hero(3, 2, 10), vec![hero_token(), goblin(6)]);
    let hit = SimpleD6
        .resolve(&c, "attack", &["t-gob".to_owned()])
        .unwrap();
    assert_eq!(hit.tokens[0].hp.unwrap().current, 3);
    let miss = SimpleD6
        .resolve(&c, "attack", &["t-gob".to_owned()])
        .unwrap();
    assert!(miss.tokens.is_empty());
    assert!(SimpleD6.resolve(&c, "attack", &[]).is_err());
    assert!(SimpleD6.resolve(&c, "attack", &["t-hero".into()]).is_err());
}

#[test]
fn defeated_creature_is_marked_out() {
    fixed_rolls(&[12]);
    let c = ctx(hero(6, 2, 16), vec![hero_token(), goblin(2)]);
    let out = SimpleD6.resolve(&c, "attack", &["t-gob".into()]).unwrap();
    let patch = &out.tokens[0];
    assert_eq!(patch.hp.unwrap().current, 0);
    assert!(patch.conditions.as_ref().unwrap().iter().any(|c| c == OUT));
}

#[test]
fn defend_lasts_until_own_turn() {
    let c = ctx(hero(3, 2, 10), vec![hero_token()]);
    let out = SimpleD6.resolve(&c, "defend", &[]).unwrap();
    let conditions = out.tokens[0].conditions.clone().unwrap();
    assert_eq!(conditions, vec![DEFENDING.to_owned()]);
    let mut t = hero_token();
    t.conditions = conditions;
    let start = SimpleD6.turn_start(&ctx(hero(3, 2, 10), vec![t])).unwrap();
    assert_eq!(start.tokens[0].conditions, Some(Vec::new()));
}

#[test]
fn rest_restores_hp_and_out_hero_cannot_act() {
    let c = ctx(hero(3, 2, 0), vec![hero_token()]);
    assert!(SimpleD6.actions(&c).unwrap().is_empty());
    assert!(SimpleD6.resolve(&c, "check:might", &[]).is_err());
    let out = SimpleD6.rest(&c, "long").unwrap();
    assert_eq!(out.actors[0].data["hp"], 10);
}

#[test]
fn damage_to_hero_goes_to_sheet() {
    let mut c = ctx(hero(3, 2, 10), vec![hero_token()]);
    c.token = None;
    let out = SimpleD6
        .change_hp(&c, "t-hero", HpChange::Damage(4))
        .unwrap();
    assert_eq!(out.actors[0].data["hp"], 6);
    assert!(out.tokens.is_empty());
}

#[test]
fn hits_are_declined() {
    let words: Vec<_> = [1, 2, 5, 11, 12, 21, 22].map(hits_word).to_vec();
    assert_eq!(
        words,
        ["хит", "хита", "хитов", "хитов", "хитов", "хит", "хита"]
    );
}
