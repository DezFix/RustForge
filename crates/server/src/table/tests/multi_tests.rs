//! Мультикласс за столом: рост нового класса, кости хитов на отдыхе и СЛ
//! заклинаний по классам.

use super::automation_tests::allowed;
use super::level_tests::refused;
use super::turn_tests::{Fight, hero};
use super::*;
use rustforge_dnd5e::actions::ProgressAction;
use rustforge_dnd5e::house::HouseRules;
use rustforge_dnd5e::sheet::{ExtraClass, FeatPick, Sheet};
use rustforge_dnd5e::srd::Skill;
use rustforge_protocol::progress::{RestKind, RestTarget};

/// Герой с двумя классами: `level` — уровень второго.
fn two(first: &str, own: u8, second: &str, level: u8, edit: impl Fn(&mut Sheet)) -> Fight {
    hero(first, own + level, |s| {
        s.base = [14; 6];
        s.xp = 355_000;
        s.multi = vec![ExtraClass {
            class: second.into(),
            level,
            ..Default::default()
        }];
        edit(s);
    })
}

/// Воин 1 уровня с опытом на следующий.
fn fighter(base: [u8; 6]) -> Fight {
    hero("fighter", 1, |s| {
        (s.base, s.xp) = (base, 355_000);
        // Предыстория могла бы поднять характеристику до 13.
        s.bonus = Default::default();
        // Случайный герой меняет класс: навыки — из списка воина.
        (s.species, s.background) = ("orc".into(), "soldier".into());
        s.lineage.clear();
        s.feats.clear();
        s.skills = vec![Skill::Perception, Skill::Survival];
    })
}

fn up(class: &str, edit: impl Fn(&mut Dnd5eMsg)) -> Dnd5eMsg {
    let mut msg = Dnd5eMsg::LevelUp {
        id: "mage".into(),
        roll_hp: false,
        class: class.into(),
        subclass: None,
        cantrips: None,
        spells: None,
        base: None,
        feats: None,
        expertise: None,
        skills: None,
        masteries: None,
        options: None,
    };
    edit(&mut msg);
    msg
}

fn throw(class: &str) -> Dnd5eMsg {
    Dnd5eMsg::RollLevelHp {
        id: "mage".into(),
        class: class.into(),
    }
}

fn house(f: &Fight, single_class: bool) {
    let rules = HouseRules {
        single_class,
        ..Default::default()
    };
    allowed(&f.t, MASTER_ID, Dnd5eMsg::SetHouseRules { rules });
}

#[test]
fn a_fighter_takes_a_level_of_wizard() {
    let f = fighter([15, 10, 13, 14, 8, 8]);
    let names = |list: &[&str]| Some(list.iter().map(|x| (*x).to_owned()).collect());
    let learn = |m: &mut Dnd5eMsg| {
        if let Dnd5eMsg::LevelUp {
            cantrips, spells, ..
        } = m
        {
            *cantrips = names(&["fire-bolt", "light", "mage-hand"]);
            *spells = names(&["shield", "sleep", "magic-missile", "mage-armor"]);
        }
    };
    allowed(&f.t, &f.player, up("wizard", learn));
    let c = f.sheet();
    assert_eq!((c.sheet.level, c.sheet.first_level()), (2, 1));
    let extra = &c.sheet.multi[0];
    assert_eq!((extra.class.as_str(), extra.level), ("wizard", 1));
    assert_eq!((extra.cantrips.len(), extra.spells.len()), (3, 4));
    assert_eq!(c.derived.spellcasting.as_ref().unwrap().slots[0], 2);
    assert!(c.derived.line.contains("Воин 1"), "{}", c.derived.line);
    assert!(c.derived.line.contains("Волшебник 1"), "{}", c.derived.line);
}

#[test]
fn a_new_class_needs_thirteen_in_its_ability() {
    let f = fighter([15, 10, 13, 8, 8, 8]);
    refused(&f.t, &f.player, up("wizard", |_| {}));
    refused(&f.t, &f.player, throw("wizard"));
    refused(&f.t, &f.player, up("dragon", |_| {}));
    assert_eq!(f.sheet().sheet.level, 1);
    // Свой класс растёт при любых характеристиках.
    allowed(&f.t, &f.player, up("fighter", |_| {}));
    assert_eq!(f.sheet().sheet.level, 2);
}

#[test]
fn the_world_can_forbid_multiclassing() {
    let f = fighter([15, 14, 13, 8, 8, 8]);
    house(&f, true);
    refused(&f.t, &f.player, up("rogue", |_| {}));
    refused(&f.t, &f.player, throw("rogue"));
    house(&f, false);
    allowed(&f.t, &f.player, throw("rogue"));
}

/// Запрет не ломает героя, у которого второй класс уже есть.
#[test]
fn an_existing_second_class_still_grows() {
    let f = two("fighter", 1, "rogue", 1, |_| {});
    house(&f, true);
    allowed(&f.t, &f.player, up("rogue", |_| {}));
    assert_eq!(f.sheet().sheet.multi[0].level, 2);
}

/// Бросили к8 плута — воином с его к10 уже не вырасти.
#[test]
fn the_thrown_die_fixes_the_class() {
    let f = fighter([15, 14, 13, 8, 8, 8]);
    allowed(&f.t, &f.player, throw("rogue"));
    let s = f.sheet().sheet.clone();
    let thrown = s.level_hp.expect("бросок записан");
    assert!((1..=8).contains(&thrown));
    refused(&f.t, &f.player, throw("fighter"));
    refused(&f.t, &f.player, up("fighter", |_| {}));
    let class = rustforge_dnd5e::rules::class("rogue").unwrap();
    // Навык мог прийти и от предыстории случайного героя.
    let known = f.sheet().derived.skills.clone();
    let new = |k: &&Skill| {
        let line = known.iter().find(|l| l.skill == **k).unwrap();
        line.prof == rustforge_dnd5e::sheet::Proficiency::None
    };
    let free = class.skills.from.iter().find(new);
    let skill: Skill = *free.unwrap();
    let learn = |m: &mut Dnd5eMsg| {
        if let Dnd5eMsg::LevelUp { skills, .. } = m {
            *skills = Some([s.skills.clone(), vec![skill]].concat());
        }
    };
    allowed(&f.t, &f.player, up("rogue", learn));
    let s = f.sheet().sheet.clone();
    assert_eq!(s.hp_rolls, [thrown]);
    assert_eq!((s.level_hp, s.level_class.as_str()), (None, ""));
}

/// Черта 4 уровня приходит с четвёртым уровнем класса, а не героя.
#[test]
fn a_feat_comes_with_the_class_level() {
    let feat = |source: &'static str| {
        move |m: &mut Dnd5eMsg| {
            if let Dnd5eMsg::LevelUp { feats, .. } = m {
                *feats = Some(vec![FeatPick {
                    source: source.into(),
                    feat: "ability-score-improvement".into(),
                    abilities: [2, 0, 0, 0, 0, 0],
                    ..Default::default()
                }]);
            }
        }
    };
    let f = two("fighter", 2, "rogue", 1, |_| {});
    refused(&f.t, &f.player, up("fighter", feat("level4")));
    let f = two("fighter", 1, "rogue", 3, |s| {
        s.multi[0].subclass = "thief".into();
    });
    refused(&f.t, &f.player, up("rogue", feat("level4")));
    allowed(&f.t, &f.player, up("rogue", feat("rogue:level4")));
    assert_eq!(f.sheet().sheet.feats[0].source, "rogue:level4");
}

fn rest(kind: RestKind, dice: u8, other: &[(&str, u8)], recovery: Option<Vec<u8>>) -> Dnd5eMsg {
    Dnd5eMsg::Progress {
        action: ProgressAction::Rest {
            kind_of_rest: kind,
            heroes: vec![RestTarget {
                hero: "mage".into(),
                dice,
                recovery,
                other_dice: other.iter().map(|(d, n)| ((*d).into(), *n)).collect(),
            }],
        },
    }
}

#[test]
fn a_short_rest_spends_dice_of_both_sizes() {
    let f = two("fighter", 2, "rogue", 1, |s| s.hp.current = Some(1));
    refused(&f.t, MASTER_ID, rest(RestKind::Short, 0, &[("8", 2)], None));
    refused(&f.t, MASTER_ID, rest(RestKind::Short, 0, &[("6", 1)], None));
    allowed(&f.t, MASTER_ID, rest(RestKind::Short, 1, &[("8", 1)], None));
    let c = f.sheet();
    assert!(c.derived.hp > 1, "хиты восстановлены");
    let left: Vec<_> = c.derived.hit_dice.iter().map(|d| (d.die, d.left)).collect();
    assert_eq!(left, [(10, 1), (8, 0)]);
    allowed(&f.t, MASTER_ID, rest(RestKind::Long, 0, &[], None));
    let dice = f.sheet().derived.hit_dice.clone();
    assert!(dice.iter().all(|d| d.left == d.max), "{dice:?}");
}

/// Короткий отдых возвращает ячейки договора, а общие остаются потраченными;
/// «Магическое восстановление» считается от уровня волшебника.
#[test]
fn a_short_rest_returns_only_pact_slots() {
    let f = two("wizard", 3, "warlock", 1, |s| {
        s.slots_used = [4, 1, 0, 0, 0, 0, 0, 0, 0];
    });
    // Волшебник 3: не больше двух кругов, хотя у героя четвёртый уровень.
    let greedy = Some(vec![1, 1, 0, 0, 0]);
    refused(&f.t, MASTER_ID, rest(RestKind::Short, 0, &[], greedy));
    allowed(&f.t, MASTER_ID, rest(RestKind::Short, 0, &[], None));
    assert_eq!(f.sheet().sheet.slots_used[..2], [3, 1]);
}

/// Жрец 1 с Мудростью 14 и волшебник 5 с Интеллектом 18: у каждого
/// заклинания своя СЛ.
#[test]
fn spells_use_the_ability_of_their_class() {
    let f = two("wizard", 5, "cleric", 1, |s| {
        s.base = [10, 10, 10, 18, 14, 10];
        s.bonus = Default::default();
        s.spells = vec!["fireball".into()];
        s.multi[0].cantrips = vec!["sacred-flame".into()];
    });
    let hero = f.sheet();
    let dc = |spell: &str| hero.system.stats(spell).unwrap().dc;
    assert_eq!((dc("fireball"), dc("sacred-flame")), (15, 13));
    super::automation_tests::foe(&f.t, &f.scene, "near", 6, 5);
    f.start();
    f.ok("spell:sacred-flame", Some("near"));
    let chat = format!("{:?}", f.t.lock().chat);
    assert!(chat.contains("СЛ 13"), "{chat}");
}
