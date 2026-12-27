//! Мультикласс по SRD 5.2.1 на листе героя.

use super::*;
use crate::rules;
use crate::sheet::{ExtraClass, HitDice, Proficiency};
use crate::srd::Skill;

fn hero(class: &str, level: u8, more: &[(&str, &str, u8)]) -> Sheet {
    let extra: u8 = more.iter().map(|m| m.2).sum();
    let total = level + extra;
    Sheet {
        class: class.into(),
        level: total,
        base: [14; 6],
        hp_rolls: vec![5; usize::from(total - 1)],
        multi: more
            .iter()
            .map(|(class, subclass, level)| ExtraClass {
                class: (*class).into(),
                subclass: (*subclass).into(),
                level: *level,
                ..Default::default()
            })
            .collect(),
        ..Sheet::default()
    }
}

#[test]
fn class_levels_are_counted_apart_from_the_character_level() {
    let s = hero("rogue", 4, &[("fighter", "", 1)]);
    assert_eq!((s.class_level("rogue"), s.class_level("fighter")), (4, 1));
    assert_eq!(s.class_level("wizard"), 0);
    assert!(s.is("rogue", 4) && !s.is("rogue", 5) && s.is("fighter", 1));
    let d = derive(&s);
    assert!(d.line.contains("Плут 4 / Воин 1"), "{}", d.line);
    // Бонус мастерства — по уровню персонажа: 5-й.
    assert_eq!(d.prof, 3);
    // «Невероятное уклонение» плута — с 5-го уровня плута, а не героя.
    assert!(d.features.iter().any(|f| f.name == "Второе дыхание"));
    assert!(!d.features.iter().any(|f| f.source == "Плут 5"));
    let wind = d.resources.iter().find(|r| r.id == "second-wind").unwrap();
    assert_eq!(wind.max, 2);
}

#[test]
fn slots_follow_the_multiclass_table() {
    // Пример SRD: следопыт 4 и чародей 3 — пятый уровень заклинателя.
    let s = hero("ranger", 4, &[("sorcerer", "", 3)]);
    let d = derive(&s);
    let sc = d.spellcasting.unwrap();
    assert_eq!(sc.slots, [4, 3, 2, 0, 0, 0, 0, 0, 0]);
    // А готовит он по каждому классу отдельно.
    let of = |id: &str| d.casters.iter().find(|c| c.class == id).unwrap();
    assert_eq!((of("ranger").prepared_max, of("ranger").max_level), (5, 1));
    assert_eq!(
        (of("sorcerer").prepared_max, of("sorcerer").max_level),
        (6, 2)
    );
    assert_eq!(of("sorcerer").cantrips_max, 4);
    // Один класс с заклинаниями считается по своей таблице.
    let one = derive(&hero("paladin", 5, &[("fighter", "", 3)]));
    assert_eq!(
        one.spellcasting.unwrap().slots,
        derive(&hero("paladin", 5, &[])).spellcasting.unwrap().slots
    );
}

#[test]
fn pact_slots_stay_beside_the_common_ones() {
    let d = derive(&hero("wizard", 3, &[("warlock", "", 3)]));
    let sc = d.spellcasting.unwrap();
    // Волшебник 3: 4 и 2; договор колдуна 3: две ячейки 2 круга.
    assert_eq!(sc.slots[..3], [4, 4, 0]);
    assert_eq!((sc.pact_level, sc.pact), (2, 2));
}

#[test]
fn each_class_casts_with_its_own_ability() {
    let mut s = hero("cleric", 1, &[("wizard", "", 1)]);
    s.base = [10, 10, 10, 18, 14, 10];
    s.spells = vec!["bless".into()];
    s.multi[0].spells = vec!["magic-missile".into(), "sleep".into()];
    let d = derive(&s);
    assert_eq!(crate::casting::stats(&s, &d, "bless").unwrap().dc, 12);
    assert_eq!(crate::casting::stats(&s, &d, "sleep").unwrap().dc, 14);
    assert!(crate::casting::known_spells(&s).contains(&"sleep".to_owned()));
}

#[test]
fn hit_dice_of_one_kind_are_pooled() {
    let d = derive(&hero("fighter", 5, &[("paladin", "", 5)]));
    assert_eq!(
        d.hit_dice,
        [HitDice {
            die: 10,
            max: 10,
            left: 10
        }]
    );
    let mut s = hero("cleric", 5, &[("paladin", "", 5)]);
    s.hp.dice_used = 2;
    s.hp.dice_other.insert("10".into(), 1);
    let d = derive(&s);
    assert_eq!(d.dice_text, "3 из 5 к8, 4 из 5 к10");
    assert_eq!(
        d.magic_text,
        "Жрец: СЛ 14 · атака +6; Паладин: СЛ 14 · атака +6"
    );
    assert_eq!(
        d.hit_dice,
        [
            HitDice {
                die: 8,
                max: 5,
                left: 3
            },
            HitDice {
                die: 10,
                max: 5,
                left: 4
            },
        ]
    );
}

#[test]
fn thirteen_is_needed_in_both_classes() {
    let mut s = hero("rogue", 4, &[]);
    s.name = "Лира".into();
    s.base = [8, 16, 14, 10, 14, 14];
    let grow = |s: &Sheet, id: &str| {
        let d = derive(s);
        d.growth.into_iter().find(|g| g.class == id).unwrap()
    };
    assert_eq!(
        (grow(&s, "rogue").level, grow(&s, "rogue").why),
        (5, String::new())
    );
    // Воину хватает Силы или Ловкости.
    let fighter = grow(&s, "fighter");
    assert_eq!(
        (fighter.level, fighter.die, fighter.why.as_str()),
        (1, 10, "")
    );
    assert_eq!(grow(&s, "wizard").why, "нужен Интеллект 13, сейчас 10");
    assert_eq!(grow(&s, "barbarian").why, "нужна Сила 13, сейчас 8");
    // Монаху нужны обе: Ловкость и Мудрость.
    assert_eq!(grow(&s, "monk").why, "");
    s.base[4] = 12;
    assert_eq!(grow(&s, "monk").why, "нужна Мудрость 13, сейчас 12");
    // И своя основная характеристика тоже.
    s.base[1] = 12;
    assert_eq!(
        grow(&s, "bard").why,
        "для плута нужна Ловкость 13, сейчас 12"
    );
    // Уже взятый класс растёт без проверки.
    assert_eq!(grow(&s, "rogue").why, "");
}

#[test]
fn a_second_class_gives_only_part_of_its_training() {
    let d = derive(&hero("wizard", 1, &[("fighter", "", 1)]));
    assert_eq!(d.armor_prof, "лёгкие, средние, щиты");
    assert_eq!(d.weapon_prof, "простое и воинское оружие");
    // Спасброски — только первого класса.
    let saves: Vec<_> = d
        .saves
        .iter()
        .filter(|s| s.proficient)
        .map(|s| s.ability)
        .collect();
    assert_eq!(saves, [Ability::Int, Ability::Wis]);
    // Навык второго класса дают бард, плут и следопыт.
    let picks = |more: &str| derive(&hero("wizard", 1, &[(more, "", 1)])).skill_picks;
    assert_eq!(picks("fighter") + 1, picks("rogue"));
}

#[test]
fn features_that_do_not_stack_take_the_best() {
    // Дополнительная атака двух классов — всё равно две атаки.
    let s = hero("fighter", 5, &[("barbarian", "", 5)]);
    assert_eq!(attacks_per_action(&s), 2);
    // Защита без доспехов — одна, та, что выгоднее.
    let mut s = hero("barbarian", 1, &[("monk", "", 1)]);
    s.base = [14, 14, 18, 10, 14, 10];
    assert_eq!(derive(&s).ac, 10 + 2 + 4);
    // У жреца-паладина два своих запаса «Проведения божественной силы».
    let d = derive(&hero("cleric", 2, &[("paladin", "", 3)]));
    let pools: Vec<_> = d
        .resources
        .iter()
        .filter(|r| r.name.starts_with("Проведение"))
        .map(|r| r.max)
        .collect();
    assert_eq!(pools, [2, 2]);
}

#[test]
fn growing_a_new_class_keeps_what_the_player_chose() {
    let mut s = hero("rogue", 4, &[]);
    s.skills = vec![Skill::Stealth, Skill::Acrobatics];
    level_up(&mut s, "bard", 5).unwrap();
    assert_eq!(
        (s.level, s.class_level("rogue"), s.class_level("bard")),
        (5, 4, 1)
    );
    let mut next = s.clone();
    next.multi[0].cantrips = vec!["vicious-mockery".into(), "fire-bolt".into()];
    next.multi[0].spells = vec!["healing-word".into(), "magic-missile".into()];
    next.multi[0].level = 9;
    let s = sanitize(next, &s);
    // Чужие заклинания и приписанный уровень отброшены.
    assert_eq!(s.multi[0].level, 1);
    assert_eq!(s.multi[0].cantrips, ["vicious-mockery"]);
    assert_eq!(s.multi[0].spells, ["healing-word"]);
    let d = derive(&s);
    let stealth = d.skills.iter().find(|x| x.skill == Skill::Stealth).unwrap();
    assert_eq!(stealth.prof, Proficiency::Proficient);
}

#[test]
fn feats_and_styles_belong_to_their_class() {
    let mut s = hero("fighter", 4, &[("ranger", "hunter", 4)]);
    let asi = |source: &str| crate::sheet::FeatPick {
        feat: "ability-score-improvement".into(),
        source: source.into(),
        abilities: [2, 0, 0, 0, 0, 0],
        ..Default::default()
    };
    let style = |source: &str, feat: &str| crate::sheet::FeatPick {
        feat: feat.into(),
        source: source.into(),
        ..Default::default()
    };
    s.feats = vec![
        asi("level4"),
        asi("ranger:level4"),
        asi("ranger:level8"),
        asi("rogue:level4"),
        style("style", "defense"),
        style("ranger:style", "archery"),
    ];
    let prev = s.clone();
    let s = sanitize(s, &prev);
    let kept: Vec<_> = s.feats.iter().map(|f| f.source.as_str()).collect();
    assert_eq!(kept, ["level4", "ranger:level4", "style", "ranger:style"]);
    assert_eq!(Ctx::new(&s).scores()[0], 18);
}

/// Данные SRD: чему учит каждый класс, взятый вторым.
#[test]
fn every_class_knows_what_it_gives_as_a_second_one() {
    let skills: Vec<_> = rules::srd()
        .classes
        .iter()
        .filter(|c| c.multiclass.skills > 0)
        .map(|c| c.id.as_str())
        .collect();
    assert_eq!(skills, ["bard", "ranger", "rogue"]);
    let martial: Vec<_> = rules::srd()
        .classes
        .iter()
        .filter(|c| c.multiclass.martial)
        .map(|c| c.id.as_str())
        .collect();
    assert_eq!(martial, ["barbarian", "fighter", "paladin", "ranger"]);
}
