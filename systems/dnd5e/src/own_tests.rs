//! Своё содержимое: что можно сохранить, как запись попадает в справочник и
//! во что превращаются блоки.

use super::*;

fn damage() -> OwnBlock {
    OwnBlock::Damage {
        count: 2,
        die: 8,
        damage: "излучен".into(),
        modifier: false,
    }
}

fn feature(blocks: Vec<OwnBlock>) -> OwnFeature {
    OwnFeature {
        name: "Луч".into(),
        level: 3,
        blocks,
        ..Default::default()
    }
}

fn subclass(id: &str, features: Vec<OwnFeature>) -> OwnContent {
    OwnContent {
        id: format!("own-{id}"),
        name: "Хранитель".into(),
        class: "cleric".into(),
        open: true,
        features,
        ..Default::default()
    }
}

fn background(id: &str) -> OwnContent {
    OwnContent {
        kind: OwnKind::Background,
        abilities: vec![Ability::Str, Ability::Dex, Ability::Cha],
        skills: vec![Skill::Stealth, Skill::Deception],
        feat: "alert".into(),
        tool: "Воровские инструменты".into(),
        ..subclass(id, Vec::new())
    }
}

fn hero(edit: impl Fn(&mut Sheet)) -> Sheet {
    let mut s = Sheet {
        class: "cleric".into(),
        level: 5,
        ..Default::default()
    };
    edit(&mut s);
    s
}

#[test]
fn features_take_the_levels_of_the_class() {
    assert_eq!(levels("cleric"), [3, 6, 17]);
    assert!(levels("нет такого").is_empty());
    let mut own = feature(vec![damage()]);
    own.level = 5;
    let c = clean(subclass("levels", vec![own])).unwrap();
    assert_eq!(c.features[0].level, 3);
    assert_eq!(c.features[0].id, "f1");
}

#[test]
fn a_draft_may_be_unfinished_but_open_content_may_not() {
    let empty = || subclass("empty", vec![feature(Vec::new())]);
    assert!(clean(empty()).is_err());
    assert!(
        clean(OwnContent {
            open: false,
            ..empty()
        })
        .is_ok()
    );
    assert!(clean(background("full")).is_ok());
    let twice = OwnContent {
        abilities: vec![Ability::Str; 3],
        ..background("twice")
    };
    assert!(clean(twice).is_err());
}

#[test]
fn blocks_are_checked() {
    let bad = [
        OwnBlock::Damage {
            count: 2,
            die: 7,
            damage: "огн".into(),
            modifier: false,
        },
        OwnBlock::Damage {
            count: 2,
            die: 6,
            damage: "любовь".into(),
            modifier: false,
        },
        OwnBlock::Condition {
            id: "sleepy".into(),
            repeat: false,
        },
        OwnBlock::Spell {
            id: "нет".into()
        },
        OwnBlock::Text { text: " ".into() },
    ];
    for block in bad {
        let c = subclass("bad", vec![feature(vec![block.clone()])]);
        assert!(clean(c).is_err(), "{block:?}");
    }
    // «Всегда» не бьёт и не лечит.
    let mut own = feature(vec![damage()]);
    own.when = OwnWhen::Always;
    assert!(clean(subclass("always", vec![own])).is_err());
}

#[test]
fn the_registry_adds_and_removes() {
    let c = clean(subclass("add", vec![feature(vec![damage()])])).unwrap();
    register(&c);
    let listed = || {
        let all = &rules::class("cleric").unwrap().subclasses;
        all.iter().any(|s| s.id == "own-add")
    };
    assert!(listed());
    // Справочник SRD от этого не меняется.
    let srd = rules::srd().classes.iter().find(|c| c.id == "cleric");
    assert_eq!(srd.unwrap().subclasses.len(), 1);
    forget("own-add");
    assert!(!listed());
}

#[test]
fn an_own_species_gives_traits_by_level() {
    let mut late = feature(vec![OwnBlock::Bonus(OwnBonus {
        to: BonusTo::Resist,
        value: 0,
        die: 0,
        ability: None,
        skill: None,
        damage: "холод".into(),
    })]);
    (late.level, late.when) = (5, OwnWhen::Always);
    let c = clean(OwnContent {
        kind: OwnKind::Species,
        speed: 35,
        darkvision: 60,
        ..subclass("species", vec![late])
    })
    .unwrap();
    register(&c);
    let d = crate::hero::derive(&hero(|s| s.species = "own-species".into()));
    assert_eq!((d.speed, d.darkvision), (35, 60));
    let resist = |level| {
        crate::hero::resists(&hero(|s| {
            (s.species, s.level) = ("own-species".into(), level);
        }))
    };
    assert!(resist(4).is_empty());
    assert_eq!(resist(5), ["холод"]);
}

#[test]
fn an_own_background_gives_its_skills_feat_and_tool() {
    register(&clean(background("smuggler")).unwrap());
    let s = hero(|s| s.background = "own-smuggler".into());
    let d = crate::hero::derive(&s);
    assert!(d.tool_prof.contains("Воровские инструменты"));
    let stealth = d.skills.iter().find(|l| l.skill == Skill::Stealth);
    assert_ne!(
        stealth.unwrap().prof,
        crate::sheet::Proficiency::None,
        "навык предыстории"
    );
    // «Бдительный»: мастерство к инициативе.
    assert_eq!(d.initiative, 3);
}

#[test]
fn features_never_reach_the_spell_list() {
    register(&clean(subclass("list", vec![feature(vec![damage()])])).unwrap());
    let all = crate::magic::homebrew_list();
    assert!(all.iter().all(|h| !is(&h.spell.id)));
    let s = hero(|s| s.subclass = "own-list".into());
    assert!(crate::casting::known_spells(&s).iter().all(|id| !is(id)));
    let actions = crate::hero::derive(&s).actions;
    let own = actions.iter().find(|a| a.id == "spell:own-list-f1");
    assert_eq!(own.unwrap().group, crate::casting::ActionGroup::Feature);
}

#[test]
fn a_general_feat_waits_for_the_fourth_level() {
    let c = clean(OwnContent {
        kind: OwnKind::Feat,
        general: true,
        abilities: vec![Ability::Wis],
        ..subclass("feat", vec![feature(vec![damage()])])
    })
    .unwrap();
    register(&c);
    let f = rules::feat("own-feat").unwrap();
    assert_eq!((f.level, f.ability_points), (4, 1));
    let s = hero(|s| {
        s.feats = vec![crate::sheet::FeatPick {
            feat: "own-feat".into(),
            source: "level4".into(),
            ..Default::default()
        }];
    });
    assert_eq!(deeds(&s).count(), 1);
    assert_eq!(used(&s), ["own-feat"]);
}

/// Модуль правил после сбоя начинает с пустой памятью: записи мира
/// возвращаются в справочник вместе с состоянием.
#[test]
fn content_comes_back_with_the_world_state() {
    let c = clean(subclass("again", vec![feature(vec![damage()])])).unwrap();
    let raw = serde_json::json!({
        "recipes": [], "economy_active": false, "level_after_rest": false,
        "own": [c],
    });
    let state: crate::play::Dnd5eState = serde_json::from_value(raw).unwrap();
    assert_eq!(state.own.len(), 1);
    assert_eq!(content("own-again"), Some(&c));
}
