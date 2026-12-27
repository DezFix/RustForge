//! Мастерская магии: ауры и заклинания вместо атаки по возможности.

use super::automation_tests::{allowed, cast, give_turn, mage, put};
use super::*;
use rustforge_dnd5e::magic::{Homebrew, clean, register};
use rustforge_protocol::combat::TokenHp;
use serde_json::{Value, json};

/// Заклинание мастера из мастерской: черновик формы и рецепт.
fn spell(id: &str, change: Value, recipe: Value) -> Homebrew {
    let mut card = json!({
        "id": id, "name": id, "level": 0, "school": "evocation", "classes": ["wizard"],
        "time": "Действие", "range": "Касание", "components": "В", "duration": "Мгновенная",
        "summary": "—", "save": "con"
    });
    let extra = change.as_object().unwrap().clone();
    card.as_object_mut().unwrap().extend(extra);
    serde_json::from_value(json!({ "spell": card, "recipe": recipe })).unwrap()
}

fn aura(id: &str, recipe: Value) -> Homebrew {
    let focus = json!({ "concentration": true, "duration": "Концентрация, вплоть до 1 минуты" });
    spell(id, focus, recipe)
}

/// Стол с магом, который знает это заклинание. Сохраняет его мастерская:
/// статьёй «Своё» в вики мира.
fn forged(mut h: Homebrew) -> (Arc<Table>, tempfile::TempDir, String, String) {
    let (id, name) = (h.spell.id.clone(), h.spell.name.clone());
    clean(&id, &name, &mut h).unwrap();
    register(&h);
    let made = mage(&[&id]);
    let draft = serde_json::from_value(json!({
        "section": "homebrew", "title": name, "summary": "—", "body": "",
        "visible": false, "pages": [], "homebrewSpell": h
    }))
    .unwrap();
    let save = ClientMsg::WikiSave {
        id: Some(id),
        draft,
    };
    allowed(&made.0, MASTER_ID, save);
    made
}

fn body(t: &Table, scene: &str, id: &str, owner: Option<&str>, col: i32) {
    let mut d = draft(id, owner, false);
    (d.col, d.row) = (col, 5);
    let hp = TokenHp {
        current: 150,
        max: 200,
        temp: 0,
    };
    d.resources.insert("hp".into(), hp);
    put(t, scene, id, d);
}

fn hp(t: &Table, id: &str) -> u16 {
    t.lock().token(id).unwrap().resource("hp").unwrap().current
}

fn step(id: &str, col: i32) -> ClientMsg {
    ClientMsg::MoveToken {
        id: id.into(),
        col,
        row: 5,
    }
}

#[test]
fn hostile_aura_burns_foes_once_a_turn_and_walks_with_the_caster() {
    let (t, _dir, scene, player) = forged(aura(
        "world/ember",
        json!({
            "check": { "kind": "save", "half": false },
            "effects": [{ "kind": "damage", "dice": "2d6", "type": "огн" }],
            "area": { "shape": "sphere", "feet": 10, "aura": { "who": "enemies" },
                "zone": { "enter": true, "end": true } }
        }),
    ));
    body(&t, &scene, "foe", None, 9);
    body(&t, &scene, "pal", Some(&player), 8);
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene,
            group: false,
            surprised: Vec::new(),
        },
    );
    give_turn(&t, "caster");
    allowed(&t, &player, cast("world/ember", None));
    {
        let w = t.lock();
        let focus = w.token("caster").unwrap().concentration.clone().unwrap();
        assert_eq!(focus.area.unwrap().label, "world/ember · 10 фт");
    }
    assert_eq!(hp(&t, "foe"), 150, "ещё далеко");
    // Подошёл: круг накрыл врага, союзника не задел.
    allowed(&t, &player, step("caster", 7));
    let burnt = hp(&t, "foe");
    assert!((138..=148).contains(&burnt), "{burnt}");
    assert_eq!(hp(&t, "pal"), 150);
    // Второй вход за тот же ход не жжёт.
    allowed(&t, &player, step("caster", 6));
    allowed(&t, &player, step("caster", 7));
    assert_eq!(hp(&t, "foe"), burnt);
    // Конец хода врага внутри круга.
    give_turn(&t, "foe");
    let before = hp(&t, "foe");
    allowed(&t, MASTER_ID, ClientMsg::NextTurn);
    assert!(hp(&t, "foe") < before);
}

#[test]
fn friendly_aura_buffs_inside_and_heals_at_the_start_of_the_turn() {
    let (t, _dir, scene, player) = forged(aura(
        "world/shelter",
        json!({
            "effects": [{ "kind": "buff", "ac": 2 }, { "kind": "heal", "dice": "5" }],
            "area": { "shape": "sphere", "feet": 10, "aura": { "who": "allies" },
                "zone": { "start": true } }
        }),
    ));
    body(&t, &scene, "pal", Some(&player), 7);
    body(&t, &scene, "far", Some(&player), 9);
    body(&t, &scene, "foe", None, 6);
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene,
            group: false,
            surprised: Vec::new(),
        },
    );
    give_turn(&t, "caster");
    allowed(&t, &player, cast("world/shelter", None));
    let on = |id: &str| {
        let w = t.lock();
        let t = w.token(id).unwrap();
        t.effects.iter().any(|e| e.condition == "world/shelter")
    };
    assert!(on("pal") && !on("far") && !on("foe"));
    assert!(!on("caster"), "заклинатель не отмечен");
    give_turn(&t, "pal");
    assert_eq!(hp(&t, "pal"), 155);
    assert_eq!(hp(&t, "foe"), 150);
    // Вышел — бафф пропал.
    t.act(MASTER_ID, step("pal", 10));
    assert!(!on("pal"));
}

#[test]
fn forge_rejects_auras_and_reactions_that_cannot_work() {
    let refuse = |mut h: Homebrew| {
        let (id, name) = (h.spell.id.clone(), h.spell.name.clone());
        clean(&id, &name, &mut h).unwrap_err()
    };
    let damage = json!([{ "kind": "damage", "dice": "1d6", "type": "огн" }]);
    let ring = json!({ "shape": "sphere", "feet": 10, "aura": { "who": "all" } });
    let quiet = json!({ "effects": damage, "area": ring });
    assert!(refuse(aura("world/quiet", quiet.clone())).contains("когда аура действует"));
    assert!(refuse(spell("world/flash", json!({}), quiet)).contains("концентрацией"));
    let react = |change: Value| {
        let mut r = json!({ "effects": damage, "opportunity": true });
        let extra = change.as_object().unwrap().clone();
        r.as_object_mut().unwrap().extend(extra);
        r
    };
    let slow = spell(
        "world/slow",
        json!({ "time": "Бонусное действие" }),
        react(json!({})),
    );
    assert!(refuse(slow).contains("одной целью"));
    let many = react(json!({ "target": "many", "count": 2 }));
    assert!(refuse(spell("world/many", json!({}), many)).contains("одной целью"));
}

#[test]
fn marked_spell_answers_a_leaving_foe_only_under_the_house_rule() {
    let (t, _dir, scene, player) = forged(spell(
        "world/jab",
        json!({}),
        json!({
            "check": { "kind": "save", "half": false },
            "effects": [{ "kind": "damage", "dice": "2d6", "type": "холод" }],
            "opportunity": true
        }),
    ));
    body(&t, &scene, "foe", None, 6);
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene,
            group: false,
            surprised: Vec::new(),
        },
    );
    let leave = || {
        give_turn(&t, "foe");
        allowed(&t, MASTER_ID, step("foe", 9));
        t.snapshot(&player, None).prompt.expect("герой решает")
    };
    let offers = |p: &rustforge_protocol::combat::CombatPrompt| {
        p.options.iter().any(|o| o.id == "cast:world/jab")
    };
    let p = leave();
    assert!(!offers(&p), "по правилам — только удар");
    t.prompt_timeout(p.id);

    // Правило включает только мастер.
    t.act(&player, Dnd5eMsg::SetSpellOpportunity { enabled: true });
    let rule = || t.snapshot(MASTER_ID, None).system.0["spellOpportunity"] == true;
    assert!(!rule());
    t.act(MASTER_ID, Dnd5eMsg::SetSpellOpportunity { enabled: true });
    assert!(rule());

    t.act(MASTER_ID, step("foe", 6));
    give_turn(&t, "caster");
    let p = leave();
    assert!(offers(&p), "{p:?}");
    let before = hp(&t, "foe");
    allowed(
        &t,
        &player,
        ClientMsg::AnswerPrompt {
            id: p.id,
            option: "cast:world/jab".into(),
        },
    );
    assert!(hp(&t, "foe") < before);
    let w = t.lock();
    let left = w.combat.as_ref().unwrap().resources("caster");
    assert_eq!(left.iter().find(|r| r.id == "reaction").unwrap().left, 0);
    assert_eq!(w.token("foe").unwrap().col, 9, "враг дошёл");
}
