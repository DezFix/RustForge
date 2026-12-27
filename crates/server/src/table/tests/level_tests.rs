//! Пошаговая прокачка: бросок хитов, боевой стиль, навыки. И «вселиться»:
//! мастер играет только за одного героя.

use super::automation_tests::{allowed, mage};
use super::*;
use rustforge_dnd5e::sheet::{FeatPick, Sheet};
use rustforge_dnd5e::srd::Skill;

/// Сделать мага из заготовки героем `class` уровня `level` с опытом на следующий.
fn become_class(t: &Table, class: &str, level: u8) {
    let mut w = t.lock();
    let mut hero = w.characters.hero(0);
    let s = &mut hero.sheet;
    (s.class, s.level, s.xp) = (class.into(), level, 355_000);
    s.subclass.clear();
    s.hp_rolls = vec![1; usize::from(level) - 1];
    s.feats.retain(|f| f.source == "species");
    (s.skills, s.expertise) = (Vec::new(), Vec::new());
    (s.cantrips, s.spells) = (Vec::new(), Vec::new());
    s.masteries.clear();
    hero.derived = rustforge_dnd5e::hero::derive(&hero.sheet);
    w.characters[0] = hero.to_record().unwrap();
}

fn sheet(t: &Table) -> Sheet {
    t.lock().characters.hero(0).sheet.clone()
}

fn level_up() -> Dnd5eMsg {
    Dnd5eMsg::LevelUp {
        id: "mage".into(),
        roll_hp: false,
        class: String::new(),
        subclass: None,
        cantrips: None,
        spells: None,
        base: None,
        feats: None,
        expertise: None,
        skills: None,
        masteries: None,
        options: None,
    }
}

pub(super) fn refused(t: &Table, actor: &str, msg: Dnd5eMsg) {
    let mut rx = t.subscribe();
    t.act(actor, msg);
    assert!(denied(&seen(&mut rx, actor)));
}

#[test]
fn the_hit_die_of_a_level_is_thrown_once() {
    let (t, _dir, _scene, player) = mage(&[]);
    become_class(&t, "fighter", 1);
    let roll = || Dnd5eMsg::RollLevelHp {
        id: "mage".into(),
        class: String::new(),
    };
    allowed(&t, &player, roll());
    let thrown = sheet(&t).level_hp.expect("бросок не записан");
    assert_eq!(sheet(&t).level, 1, "до «Повысить» уровень прежний");
    refused(&t, &player, roll());
    // Подменить бросок правкой листа нельзя.
    let mut forged = sheet(&t);
    forged.level_hp = None;
    allowed(
        &t,
        MASTER_ID,
        Dnd5eMsg::UpdateCharacter {
            id: "mage".into(),
            sheet: Box::new(forged),
        },
    );
    assert_eq!(sheet(&t).level_hp, Some(thrown));
    // «Среднее» после броска не взять: входит выпавшее.
    allowed(&t, &player, level_up());
    let s = sheet(&t);
    assert_eq!((s.level, s.level_hp), (2, None));
    assert_eq!(s.hp_rolls, [thrown]);
    // Без опыта кость не бросить.
    {
        let mut w = t.lock();
        let mut hero = w.characters.hero(0);
        hero.sheet.xp = 0;
        w.characters[0] = hero.to_record().unwrap();
    }
    refused(&t, &player, roll());
}

#[test]
fn paladin_takes_a_fighting_style_at_second_level() {
    let (t, _dir, _scene, player) = mage(&[]);
    become_class(&t, "paladin", 1);
    let up = |source: &str, feat: &str| {
        let mut msg = level_up();
        if let Dnd5eMsg::LevelUp { feats, .. } = &mut msg {
            let mut all = sheet(&t).feats;
            all.push(FeatPick {
                source: source.into(),
                feat: feat.into(),
                ..Default::default()
            });
            *feats = Some(all);
        }
        msg
    };
    refused(&t, &player, up("style", "alert"));
    refused(&t, &player, up("level2", "alert"));
    allowed(&t, &player, up("style", "defense"));
    let s = sheet(&t);
    assert_eq!(s.level, 2);
    assert!(
        s.feats
            .iter()
            .any(|f| f.source == "style" && f.feat == "defense")
    );
}

#[test]
fn new_skills_come_with_the_level() {
    // Варвар 3 («Знание дикости»): ещё один навык из списка класса.
    let (t, _dir, _scene, player) = mage(&[]);
    become_class(&t, "barbarian", 2);
    let background = rustforge_dnd5e::rules::background(&sheet(&t).background)
        .unwrap()
        .skills
        .clone();
    let class = rustforge_dnd5e::rules::class("barbarian").unwrap();
    let mut own = class.skills.from.clone();
    own.retain(|s| !background.contains(s));
    {
        let mut w = t.lock();
        let mut hero = w.characters.hero(0);
        hero.sheet.skills = own[..2].to_vec();
        hero.sheet.species = "dwarf".into();
        hero.sheet.lineage.clear();
        hero.sheet.feats.clear();
        hero.derived = rustforge_dnd5e::hero::derive(&hero.sheet);
        w.characters[0] = hero.to_record().unwrap();
    }
    let up = |list: &[Skill], sub: &str| {
        let mut msg = level_up();
        if let Dnd5eMsg::LevelUp {
            skills, subclass, ..
        } = &mut msg
        {
            *skills = Some(list.to_vec());
            *subclass = Some(sub.into());
        }
        msg
    };
    let path = class.subclasses[0].id.as_str();
    refused(&t, &player, up(&own[..4], path));
    refused(&t, &player, up(&own[1..4], path));
    refused(&t, &player, up(&[own[0], own[1], Skill::Arcana], path));
    allowed(&t, &player, up(&own[..3], path));
    assert_eq!(sheet(&t).skills, own[..3]);
}

#[test]
fn the_master_plays_for_one_hero_at_a_time() {
    let (t, _dir, _scene, _player) = mage(&[]);
    let other = t.join("Боря", "", "y").unwrap().player.id;
    let second = ready_hero(&t, &other);
    t.act(
        MASTER_ID,
        Dnd5eMsg::ApproveCharacter {
            id: second.id.clone(),
        },
    );
    let control = |id: &str| Dnd5eMsg::SetCharacterControl {
        id: id.into(),
        master_controlled: true,
    };
    allowed(&t, MASTER_ID, control("mage"));
    allowed(&t, MASTER_ID, control(&second.id));
    let w = t.lock();
    let under: Vec<_> = w
        .characters
        .heroes()
        .into_iter()
        .filter(|c| c.master_controlled)
        .map(|c| c.id.clone())
        .collect();
    assert_eq!(under, [second.id]);
}

#[test]
fn only_the_master_corrects_death_saves() {
    let (t, _dir, _scene, player) = mage(&[]);
    let mark = |actor: &str, current: u16| {
        let mut s = sheet(&t);
        s.hp.current = Some(current);
        s.hp.death_failures = 2;
        t.act(
            actor,
            Dnd5eMsg::UpdateCharacter {
                id: "mage".into(),
                sheet: Box::new(s),
            },
        );
        sheet(&t).hp.death_failures
    };
    assert_eq!(mark(&player, 0), 0);
    assert_eq!(mark(MASTER_ID, 0), 2);
    assert_eq!(mark(MASTER_ID, 5), 0, "поднялся — отметки сняты");
}
