//! Своё содержимое мастера за столом: подкласс из блоков в бою, черновики,
//! правка и удаление того, чем уже пользуются.

use super::automation_tests::{HP, allowed, foe};
use super::level_tests::refused;
use super::turn_tests::{Fight, hero};
use super::*;
use rustforge_dnd5e::own::{
    self, BonusTo, OwnAim, OwnBlock, OwnBonus, OwnContent, OwnFeature, OwnKind, OwnProf, OwnUses,
    OwnWhen,
};
use rustforge_dnd5e::srd::{Ability, Skill};

fn feature(name: &str, level: u8, blocks: Vec<OwnBlock>) -> OwnFeature {
    OwnFeature {
        name: name.into(),
        level,
        text: format!("{name}: текст."),
        range: 60,
        rounds: 1,
        blocks,
        ..Default::default()
    }
}

fn subclass(id: &str, class: &str, features: Vec<OwnFeature>) -> OwnContent {
    OwnContent {
        id: format!("own-{id}"),
        kind: OwnKind::Subclass,
        name: "Хранитель маяка".into(),
        class: class.into(),
        open: true,
        features,
        ..Default::default()
    }
}

/// «Луч маяка»: спасбросок Телосложения, 2к8 излучением и слепота.
fn beam() -> OwnFeature {
    let save = OwnBlock::Save {
        ability: Ability::Con,
        half: true,
    };
    let damage = OwnBlock::Damage {
        count: 2,
        die: 8,
        damage: "излучен".into(),
        modifier: false,
    };
    let blind = OwnBlock::Condition {
        id: "blinded".into(),
        repeat: false,
    };
    feature("Луч маяка", 3, vec![save, damage, blind])
}

fn bonus(to: BonusTo, value: i8) -> OwnBonus {
    OwnBonus {
        to,
        value,
        die: 0,
        ability: None,
        skill: None,
        damage: String::new(),
    }
}

fn save(content: &OwnContent) -> Dnd5eMsg {
    Dnd5eMsg::SaveOwn {
        content: Box::new(content.clone()),
    }
}

/// Герой с подклассом мастера, вокруг враги.
fn keeper(content: &OwnContent, level: u8) -> Fight {
    let f = hero(&content.class, level, |s| {
        (s.base, s.bonus) = ([14; 6], [0; 6]);
    });
    allowed(&f.t, MASTER_ID, save(content));
    // Правила стола живут в своём модуле, а лист ниже считает сам тест.
    own::register(&own::clean(content.clone()).unwrap());
    foe(&f.t, &f.scene, "near", 6, 5);
    let mut w = f.t.lock();
    let mut h = w.characters.hero(0);
    h.sheet.subclass.clone_from(&content.id);
    h.derived = rustforge_dnd5e::hero::derive(&h.sheet);
    w.characters[0] = h.to_record().unwrap();
    drop(w);
    f
}

fn hp(f: &Fight, id: &str) -> u16 {
    f.t.lock()
        .token(id)
        .unwrap()
        .resource("hp")
        .unwrap()
        .current
}

fn last(f: &Fight) -> String {
    let w = f.t.lock();
    let text = w.chat.iter().rev().find_map(|e| match &e.body {
        ChatBody::Text { text } => Some(text.clone()),
        _ => None,
    });
    text.unwrap()
}

#[test]
fn an_own_feature_works_in_a_fight() {
    let f = keeper(&subclass("beam", "cleric", vec![beam()]), 5);
    f.start();
    let act = f.find("spell", "Луч маяка");
    f.ok(&act, Some("near"));
    let text = last(&f);
    // СЛ: 8 + 3 мастерства + 2 Мудрости.
    assert!(text.contains("против СЛ 13"), "{text}");
    assert!(hp(&f, "near") < HP);
    assert_eq!(f.left("action"), 0);
    // Запас — бонус мастерства.
    assert_eq!(f.sheet().pool("own-beam-f1"), 2);
}

#[test]
fn an_empty_pool_refuses_the_feature() {
    let mut own = beam();
    (own.uses, own.when) = (OwnUses::One, OwnWhen::Bonus);
    let f = keeper(&subclass("once", "cleric", vec![own]), 5);
    let act = f.find("spell", "Луч маяка");
    f.ok(&act, Some("near"));
    f.refused(&act, Some("near"));
    // И в обход кнопки: сервер проверяет запас сам.
    let msg = Dnd5eMsg::CastTargets {
        hero: "mage".into(),
        spell: "own-once-f1".into(),
        targets: vec!["near".into()],
        center: None,
        circle: None,
        variant: None,
    };
    refused(&f.t, &f.player, msg);
}

#[test]
fn an_own_feature_is_not_a_spell() {
    let f = keeper(&subclass("rage", "barbarian", vec![beam()]), 5);
    f.start();
    f.ok("rage:", None);
    f.again();
    // В ярости заклинаний не творят, а умения работают.
    f.ok(&f.find("spell", "Луч маяка"), Some("near"));
    assert!(hp(&f, "near") < HP);
}

#[test]
fn an_own_feature_hits_everyone_in_the_sphere() {
    let mut own = beam();
    (own.aim, own.radius) = (OwnAim::Sphere, 30);
    let f = keeper(&subclass("sphere", "cleric", vec![own]), 5);
    let act = f.find("spell", "Луч маяка");
    let actions = f.sheet().derived.actions.clone();
    let area = actions.iter().find(|a| a.id == act).unwrap().area;
    assert_eq!(area.map(|a| a.feet), Some(30));
}

#[test]
fn a_text_only_feature_is_told_in_the_chat() {
    let told = OwnBlock::Text {
        text: "Маяк отвечает на один вопрос.".into(),
    };
    let f = keeper(
        &subclass("text", "cleric", vec![feature("Зов", 3, vec![told])]),
        5,
    );
    f.ok(&f.find("spell", "Зов"), None);
    assert!(last(&f).contains("Зов: текст."), "{}", last(&f));
}

#[test]
fn passive_blocks_change_the_sheet() {
    let mut skilled = bonus(BonusTo::Skill, 2);
    skilled.skill = Some(Skill::Perception);
    let mut own = feature(
        "Сквозь туман",
        3,
        vec![
            OwnBlock::Bonus(bonus(BonusTo::Ac, 1)),
            OwnBlock::Bonus(bonus(BonusTo::Saves, 1)),
            OwnBlock::Bonus(bonus(BonusTo::Speed, 10)),
            OwnBlock::Bonus(bonus(BonusTo::Hp, 1)),
            OwnBlock::Bonus(skilled),
            OwnBlock::Prof {
                what: OwnProf::Martial,
            },
        ],
    );
    own.when = OwnWhen::Always;
    let f = keeper(&subclass("mist", "cleric", vec![own]), 5);
    let after = f.sheet().derived.clone();
    // Тот же герой без подкласса.
    let mut bare = f.sheet().sheet.clone();
    bare.subclass.clear();
    let before = rustforge_dnd5e::hero::derive(&bare);
    assert_eq!(after.ac, before.ac + 1);
    assert_eq!(after.speed, before.speed + 10);
    assert_eq!(after.hp_max, before.hp_max + 5);
    assert_eq!(after.saves[0].bonus, before.saves[0].bonus + 1);
    let see = |d: &rustforge_dnd5e::sheet::Derived| {
        let line = d.skills.iter().find(|s| s.skill == Skill::Perception);
        line.unwrap().bonus
    };
    assert_eq!(see(&after), see(&before) + 2);
    assert!(after.weapon_prof.contains("воинское"));
}

#[test]
fn a_granted_spell_is_free_once_a_day() {
    let gift = OwnBlock::Spell {
        id: "misty-step".into(),
    };
    let mut own = feature("Шаг", 3, vec![gift]);
    (own.when, own.ability) = (OwnWhen::Always, Some(Ability::Wis));
    let f = keeper(&subclass("step", "fighter", vec![own]), 5);
    let step = |f: &Fight, col| {
        let mut msg = f.action("spell:misty-step", None);
        if let Dnd5eMsg::UseAction { cell, .. } = &mut msg {
            *cell = Some([col, 3]);
        }
        msg
    };
    allowed(&f.t, &f.player, step(&f, 3));
    refused(&f.t, &f.player, step(&f, 4));
}

#[test]
fn a_draft_is_hidden_from_players() {
    let mut own = subclass("draft", "cleric", vec![beam()]);
    own.open = false;
    let f = hero("cleric", 2, |s| {
        s.xp = 355_000;
    });
    allowed(&f.t, MASTER_ID, save(&own));
    let seen = |who: &str| {
        let shot = serde_json::to_value(f.t.snapshot(who, None)).unwrap();
        shot.to_string().contains("own-draft")
    };
    assert!(seen(MASTER_ID));
    assert!(!seen(&f.player));
    let up = |id: &str| Dnd5eMsg::LevelUp {
        id: "mage".into(),
        roll_hp: false,
        class: "cleric".into(),
        subclass: Some(id.into()),
        cantrips: None,
        spells: None,
        base: None,
        feats: None,
        expertise: None,
        skills: None,
        masteries: None,
        options: None,
    };
    refused(&f.t, &f.player, up("own-draft"));
    own.open = true;
    allowed(&f.t, MASTER_ID, save(&own));
    assert!(seen(&f.player));
    allowed(&f.t, &f.player, up("own-draft"));
    assert_eq!(f.sheet().sheet.subclass, "own-draft");
}

#[test]
fn an_edit_changes_the_hero_at_once() {
    let mut own = subclass("edit", "cleric", vec![beam()]);
    let f = keeper(&own, 5);
    own.features[0].id = "f1".into();
    own.features[0].uses = OwnUses::Two;
    own.features[0].name = "Свет маяка".into();
    allowed(&f.t, MASTER_ID, save(&own));
    assert_eq!(f.sheet().pool("own-edit-f1"), 2);
    f.find("spell", "Свет маяка");
}

#[test]
fn used_content_cannot_be_deleted() {
    let own = subclass("keep", "cleric", vec![beam()]);
    let f = keeper(&own, 5);
    let gone = |id: &str| Dnd5eMsg::DeleteOwn { id: id.into() };
    refused(&f.t, MASTER_ID, gone("own-keep"));
    let spare = subclass("spare", "wizard", vec![beam()]);
    allowed(&f.t, MASTER_ID, save(&spare));
    refused(&f.t, &f.player, gone("own-spare"));
    allowed(&f.t, MASTER_ID, gone("own-spare"));
    let shot = serde_json::to_string(&f.t.snapshot(MASTER_ID, None)).unwrap();
    assert!(shot.contains("own-keep") && !shot.contains("own-spare"));
}

#[test]
fn a_player_cannot_write_content() {
    let f = hero("cleric", 3, |_| ());
    refused(
        &f.t,
        &f.player,
        save(&subclass("theft", "cleric", vec![beam()])),
    );
}
