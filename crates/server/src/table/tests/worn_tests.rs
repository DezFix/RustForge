//! Надетые магические предметы в бою и расход боеприпасов.

use super::automation_tests::{allowed, foe, put};
use super::turn_tests::{Fight, armed, hero, item};
use super::*;
use rustforge_dnd5e::actions::{AttackChoice, BattleAction, SheetRoll};
use rustforge_dnd5e::sheet::{InventoryItem, Sheet};
use rustforge_dnd5e::srd::Skill;
use rustforge_protocol::combat::{StrikeOutcome, TokenHp};

/// Надетый и настроенный магический предмет.
fn magic(id: &str, base: Option<&str>) -> InventoryItem {
    let article = format!("magic/{id}");
    serde_json::from_value(serde_json::json!({
        "id": format!("i-{id}"),
        "item": article,
        "name": id,
        "qty": 1,
        "equipped": true,
        "instance": {
            "article": article,
            "template": {
                "name": id, "kind": "Чудесный предмет", "attunement": true,
                "description": "", "rarity": "", "maxCharges": 0, "initialCharges": null,
                "consumable": false, "formula": null, "effect": null, "image": null,
                "weightTenths": 0, "cost": "", "damage": null, "armor": null,
            },
            "description": "",
            "charges": 0,
            "attuned": true,
            "base": base,
        },
    }))
    .unwrap()
}

fn wearing(items: &[&str]) -> Fight {
    hero("fighter", 5, |s: &mut Sheet| {
        s.base = [16, 14, 10, 10, 10, 10];
        s.bonus = [0; 6];
        s.inventory = items.iter().map(|i| magic(i, None)).collect();
    })
}

/// Чудовище бестиария с 200 хитами рядом с героем.
fn beast(f: &Fight, id: &str, stat: &str) {
    let mut token = draft(id, None, false);
    token.stat = Some(stat.into());
    (token.col, token.row) = (6, 5);
    let hp = TokenHp {
        current: 200,
        max: 200,
        temp: 0,
    };
    token.resources.insert("hp".into(), hp);
    put(&f.t, &f.scene, id, token);
}

/// Удар чудовища по герою.
fn bite(f: &Fight, by: &str, attack: &str) -> StrikeOutcome {
    allowed(
        &f.t,
        MASTER_ID,
        Dnd5eMsg::Battle {
            action: Box::new(BattleAction::Attack {
                source: by.into(),
                target: "caster".into(),
                attack: AttackChoice::Monster(attack.into()),
            }),
        },
    );
    f.strikes().pop().unwrap()
}

/// Вылечить героя и снять с него всё.
fn rested(f: &Fight) {
    let mut w = f.t.lock();
    let mut hero = w.characters.hero(0);
    hero.sheet.hp.current = None;
    hero.sheet.hp.death_failures = 0;
    w.characters[0] = hero.to_record().unwrap();
    let (s, i) = w.find_token("caster").unwrap();
    let t = &mut w.scenes[s].tokens[i];
    t.effects.clear();
    t.conditions.clear();
    let mut hp = t.resource("hp").unwrap();
    hp.current = hp.max;
    t.resources.insert("hp".into(), hp);
}

fn formula(f: &Fight, roll: SheetRoll) -> String {
    allowed(
        &f.t,
        &f.player,
        Dnd5eMsg::SheetRoll {
            id: "mage".into(),
            roll,
            audience: Audience::Public,
        },
    );
    let w = f.t.lock();
    let last = w.chat.iter().rev().find_map(|e| match &e.body {
        ChatBody::Roll { roll, .. } => Some(roll.formula.clone()),
        _ => None,
    });
    last.unwrap()
}

fn left(f: &Fight, ammo: &str) -> Option<u16> {
    let hero = f.t.lock().characters.hero(0);
    let bag = &hero.sheet.inventory;
    bag.iter().find(|i| i.item == ammo).map(|i| i.qty)
}

fn quiver(n: u16) -> InventoryItem {
    let mut i = item("arrows", false);
    i.qty = n;
    i
}

/// Надеть можно и без настройки, а разрыв настройки вещь не снимает.
#[test]
fn an_unattuned_item_can_be_worn() {
    use rustforge_dnd5e::actions::InventoryAction;
    let f = hero("fighter", 5, |s| {
        let mut plate = magic("armor-of-invulnerability", Some("plate-armor"));
        plate.equipped = false;
        plate.instance.as_mut().unwrap().attuned = false;
        s.inventory = vec![plate];
    });
    let act = |action| {
        let hero = "mage".into();
        allowed(&f.t, &f.player, Dnd5eMsg::Inventory { hero, action });
        let hero = f.t.lock().characters.hero(0);
        let it = &hero.sheet.inventory[0];
        (it.equipped, it.instance.as_ref().unwrap().attuned)
    };
    let item = || "i-armor-of-invulnerability".to_owned();
    let on = InventoryAction::Equip {
        item: item(),
        equipped: true,
    };
    assert_eq!(act(on), (true, false));
    let tune = |attuned| InventoryAction::Attune {
        item: item(),
        attuned,
    };
    assert_eq!(act(tune(true)), (true, true));
    assert_eq!(act(tune(false)), (true, false));
}

#[test]
fn a_shot_spends_one_arrow_and_the_last_one_leaves_the_bag() {
    let f = hero("fighter", 5, |s| {
        s.inventory = vec![item("longbow", true), quiver(2)];
    });
    foe(&f.t, &f.scene, "near", 8, 5);
    f.start();
    f.ok("weapon:0", Some("near"));
    assert_eq!(left(&f, "arrows"), Some(1));
    f.ok("weapon:0", Some("near"));
    assert_eq!(left(&f, "arrows"), None);
    f.t.act(MASTER_ID, ClientMsg::NextTurn);
    super::automation_tests::give_turn(&f.t, "caster");
    f.refused("weapon:0", Some("near"));
    let hero = f.t.lock().characters.hero(0);
    let bow = &hero.derived.actions[0];
    assert!(bow.unavailable.is_some(), "{bow:?}");
}

#[test]
fn a_sword_needs_no_ammunition() {
    let f = armed("fighter", 5, &["longsword"], &[]);
    f.start();
    f.ok("weapon:0", Some("near"));
}

#[test]
fn cloak_of_displacement_hinders_attackers_until_it_is_hit() {
    let f = wearing(&["cloak-of-displacement"]);
    beast(&f, "ogre", "ogre");
    let mut blurred = 0;
    for _ in 0..40 {
        f.t.lock().combat = None;
        let clean = {
            let w = f.t.lock();
            let t = w.token("caster").unwrap();
            t.effects.iter().all(|e| e.condition != "displacement-off")
        };
        let o = bite(&f, "ogre", "Палица");
        assert_eq!(o.roll.formula.starts_with("2d20kl1"), clean, "{o:?}");
        blurred += u32::from(clean);
        rested(&f);
    }
    assert_eq!(blurred, 40);
}

#[test]
fn adamantine_armor_turns_a_critical_into_a_hit() {
    let f = hero("fighter", 5, |s| {
        s.inventory = vec![magic("adamantine-armor", Some("plate-armor"))];
    });
    beast(&f, "ogre", "ogre");
    for _ in 0..80 {
        f.t.lock().combat = None;
        assert!(!bite(&f, "ogre", "Палица").critical);
        rested(&f);
    }
}

#[test]
fn heavy_armor_is_noisy_and_elven_boots_are_not() {
    let stealth = SheetRoll::Skill {
        skill: Skill::Stealth,
    };
    let f = hero("fighter", 5, |s| {
        s.inventory = vec![item("chain-mail", true)];
    });
    assert!(formula(&f, stealth.clone()).starts_with("2d20kl1"));
    // Преимущество сапог и помеха кольчуги гасят друг друга.
    let f = hero("fighter", 5, |s| {
        s.inventory = vec![item("chain-mail", true), magic("boots-of-elvenkind", None)];
    });
    assert!(formula(&f, stealth.clone()).starts_with("1d20"));
    let f = wearing(&["boots-of-elvenkind"]);
    assert!(formula(&f, stealth).starts_with("2d20kh1"));
}

/// «Сопротивление магии» существа: бес чаще спасается от заговора, чем без
/// этой черты (300 спасбросков, Мудрость +1).
#[test]
fn magic_resistance_gives_advantage_against_spells() {
    let f = hero("bard", 5, |s| {
        s.base = [10, 10, 10, 10, 10, 16];
        s.bonus = [0; 6];
        s.cantrips = vec!["vicious-mockery".into()];
    });
    beast(&f, "imp", "imp");
    let dc = f.t.lock().characters.hero(0).derived.spellcasting.clone();
    let dc = i32::from(dc.unwrap().dc);
    let mut passed = 0;
    for _ in 0..300 {
        f.t.lock().combat = None;
        f.ok("spell:vicious-mockery", Some("imp"));
        let mut w = f.t.lock();
        let text = w.chat.iter().rev().find_map(|e| match &e.body {
            ChatBody::Roll { label, .. } => label.clone().filter(|l| l.contains("против СЛ")),
            _ => None,
        });
        passed += u32::from(text.unwrap().contains("успех"));
        let (s, i) = w.find_token("imp").unwrap();
        let t = &mut w.scenes[s].tokens[i];
        t.effects.clear();
        let mut hp = t.resource("hp").unwrap();
        hp.current = hp.max;
        t.resources.insert("hp".into(), hp);
    }
    // Один кубик: (21 − (СЛ − 1)) / 20.
    let single = f64::from(22 - dc) / 20.;
    let both = 1. - (1. - single) * (1. - single);
    let middle = 300. * (single + both) / 2.;
    assert!(f64::from(passed) > middle, "{passed} из 300 при СЛ {dc}");
}

#[test]
fn ring_of_free_action_ignores_difficult_terrain() {
    let price = |items: &[&str]| {
        let f = wearing(items);
        {
            let mut w = f.t.lock();
            let s = w.scenes.iter().position(|s| s.scene.id == f.scene).unwrap();
            for col in 6..9 {
                w.scenes[s]
                    .scene
                    .surfaces
                    .push(rustforge_protocol::Surface {
                        col,
                        row: 5,
                        kind: rustforge_protocol::SurfaceKind::Ice,
                    });
            }
        }
        let w = f.t.lock();
        let card = w.system.hero_card(&w.characters[0]);
        card.sure_footed
    };
    assert!(price(&["ring-of-free-action"]));
    assert!(!price(&[]));
}
