use crate::sheet::Sheet;
use crate::sheet::{AbilityMethod, FeatPick, Proficiency};
use crate::srd::{Ability, Skill};

use crate::actions::SheetRoll;

use super::*;

/// Лесной эльф-следопыт, солдат: стандартный набор, Лвк и Мдр — главные.
fn ranger() -> Sheet {
    let mut s = Sheet {
        name: "Лиран".into(),
        species: "elf".into(),
        lineage: "wood".into(),
        class: "ranger".into(),
        background: "soldier".into(),
        method: AbilityMethod::Standard,
        // Сил Лвк Тел Инт Мдр Хар
        base: [12, 15, 13, 8, 14, 10],
        bonus: [0, 2, 1, 0, 0, 0],
        skills: vec![
            Skill::Stealth,
            Skill::Survival,
            Skill::Nature,
            Skill::Perception,
        ],
        class_kit: Some(0),
        background_kit: Some(0),
        masteries: vec!["longbow".into(), "scimitar".into()],
        languages: vec!["Эльфийский".into(), "Драконий".into()],
        kit_picks: [("gaming-set".to_owned(), "dice-set".to_owned())].into(),
        ..Sheet::default()
    };
    s = sanitize(s, &Sheet::default());
    s
}

#[test]
fn ranger_numbers() {
    let s = ranger();
    assert_eq!(s.skills.len(), 4, "3 навыка класса + 1 от эльфа");
    let d = derive(&s);
    assert_eq!(d.scores, [12, 17, 14, 8, 14, 10]);
    assert_eq!(d.mods, [1, 3, 2, -1, 2, 0]);
    assert_eq!(d.prof, 2);
    // Проклёпанная кожа 12 + 3 Лвк.
    assert_eq!(d.ac, 15);
    assert_eq!(d.hp_max, 12, "к10 + 2 Тел");
    assert_eq!(d.speed, 35, "лесной эльф");
    assert_eq!(d.initiative, 3);
    let save = |a: Ability| d.saves.iter().find(|x| x.ability == a).unwrap().bonus;
    assert_eq!(save(Ability::Str), 3);
    assert_eq!(save(Ability::Dex), 5);
    assert_eq!(save(Ability::Wis), 2);
    let skill = |sk: Skill| *d.skills.iter().find(|x| x.skill == sk).unwrap();
    assert_eq!(skill(Skill::Stealth).bonus, 5);
    assert_eq!(
        skill(Skill::Athletics).prof,
        Proficiency::Proficient,
        "навык солдата"
    );
    assert_eq!(skill(Skill::Arcana).bonus, -1);
    assert_eq!(d.passive_perception, 14);
    let bow = d.attacks.iter().find(|a| a.name == "Длинный лук").unwrap();
    assert_eq!(bow.to_hit, 5);
    assert_eq!(bow.damage, "1d8+3");
    let sc = d.spellcasting.as_ref().unwrap();
    assert_eq!(
        (sc.dc, sc.attack, sc.slots[0], sc.prepared_max),
        (12, 4, 2, 2)
    );
    assert!(
        d.explain
            .iter()
            .any(|e| e.label == "КЗ" && e.formula.contains("Лвк"))
    );
    // Не хватает только заклинаний и стиля (стиль — со 2 уровня).
    let steps: Vec<u8> = d.issues.iter().map(|i| i.step).collect();
    assert_eq!(steps, [7], "{:?}", d.issues);
}

#[test]
fn sanitize_rejects_cheats() {
    let mut s = ranger();
    // Два значения 15 в стандартном наборе нельзя.
    s.base = [15, 15, 13, 8, 14, 10];
    // Бонус не к характеристике предыстории и больше положенного.
    s.bonus = [2, 2, 2, 2, 0, 0];
    // Чужой навык класса и лишние навыки.
    s.skills = vec![
        Skill::Arcana,
        Skill::Stealth,
        Skill::Survival,
        Skill::Nature,
        Skill::Insight,
        Skill::Medicine,
    ];
    s.level = 20;
    s.cantrips = vec!["fire-bolt".into()];
    s.spells = vec!["fireball".into(), "cure-wounds".into()];
    s.feats.push(FeatPick {
        feat: "alert".into(),
        source: "level4".into(),
        ..FeatPick::default()
    });
    let prev = ranger();
    let c = sanitize(s, &prev);
    assert_eq!(c.base, [15, 0, 13, 8, 14, 10]);
    assert_eq!(c.bonus, [2, 0, 0, 0, 0, 0], "второй +2 уже не влезает в +3");
    assert_eq!(c.level, 1, "уровень меняет только сервер");
    assert!(!c.skills.contains(&Skill::Arcana));
    assert_eq!(c.skills.len(), 4);
    assert!(c.cantrips.is_empty(), "у следопыта нет заговоров");
    assert_eq!(
        c.spells,
        ["cure-wounds"],
        "огненный шар не из списка и не по кругу"
    );
    assert!(c.feats.is_empty(), "черта 4 уровня на 1 уровне");
}

#[test]
fn point_buy_budget() {
    let mut s = ranger();
    s.method = AbilityMethod::PointBuy;
    s.base = [15, 15, 15, 15, 8, 8];
    let c = sanitize(s, &ranger());
    // 9 + 9 + 9 = 27, четвёртая 15 уже не влезает.
    assert_eq!(c.base, [15, 15, 15, 0, 8, 8]);
}

/// «Первобытный чемпион» и «Тело и разум»: +4 к двум характеристикам, до 25.
#[test]
fn the_twentieth_level_raises_two_abilities() {
    let scores = |class: &str, level: u8| {
        derive(&Sheet {
            class: class.into(),
            level,
            base: [20, 14, 23, 10, 16, 10],
            ..Sheet::default()
        })
        .scores
    };
    assert_eq!(scores("barbarian", 19), [20, 14, 23, 10, 16, 10]);
    assert_eq!(scores("barbarian", 20), [24, 14, 25, 10, 16, 10]);
    assert_eq!(scores("monk", 20), [20, 18, 23, 10, 20, 10]);
}

#[test]
fn barbarian_unarmored_and_levels() {
    let mut s = Sheet {
        name: "Ульф".into(),
        species: "dwarf".into(),
        class: "barbarian".into(),
        background: "soldier".into(),
        base: [15, 13, 14, 8, 12, 10],
        bonus: [2, 0, 1, 0, 0, 0],
        background_kit: Some(1),
        class_kit: Some(1),
        ..Sheet::default()
    };
    s = sanitize(s, &Sheet::default());
    assert!(s.inventory.is_empty(), "набор Б — только золото");
    assert_eq!(s.coins.gp, 75 + 50);
    let d = derive(&s);
    // 10 + 1 Лвк + 2 Тел.
    assert_eq!(d.ac, 13);
    // к12 + 2 Тел + 1 дварф.
    assert_eq!(d.hp_max, 15);
    for _ in 0..4 {
        level_up(&mut s, "barbarian", average_hp(12)).unwrap();
    }
    let d = derive(&s);
    assert_eq!(s.level, 5);
    assert_eq!(d.prof, 3);
    // 15 + 4 × (7 + 2) + 4 дварф.
    assert_eq!(d.hp_max, 15 + 36 + 4);
    assert_eq!(d.speed, 40, "быстрое передвижение");
    assert!(d.issues.iter().any(|i| i.text.contains("путь")));
    assert!(d.issues.iter().any(|i| i.text.contains("черту 4 уровня")));
    s.subclass = "berserker".into();
    // «Оружейное мастерство» варвара 4+ уровня — три вида оружия.
    s.masteries = vec!["greataxe".into(), "handaxe".into(), "javelin".into()];
    s.feats.push(FeatPick {
        feat: "ability-score-improvement".into(),
        source: "level4".into(),
        abilities: [2, 0, 0, 0, 0, 0],
        ..FeatPick::default()
    });
    let s = sanitize(s.clone(), &s);
    let d = derive(&s);
    assert_eq!(d.scores[0], 19);
    assert!(d.features.iter().any(|f| f.name == "Бешенство"));
    assert!(!d.issues.iter().any(|i| i.step == 2), "{:?}", d.issues);
}

#[test]
fn slots_tables() {
    use crate::srd::CasterKind;
    assert_eq!(slots(CasterKind::Full, 5).0[..3], [4, 3, 2]);
    assert_eq!(slots(CasterKind::Half, 5).0[..2], [4, 2]);
    assert_eq!(slots(CasterKind::Half, 1).0[0], 2);
    let (s, l) = slots(CasterKind::Pact, 11);
    assert_eq!((s[4], l), (3, 5));
}

#[test]
fn random_heroes_are_complete() {
    let mut rng = fastrand::Rng::with_seed(7);
    for _ in 0..4000 {
        let s = random_sheet(&mut rng, &[]);
        let d = derive(&s);
        assert!(
            d.issues.is_empty(),
            "{} {} {}: {:?}",
            s.species,
            s.class,
            s.background,
            d.issues
        );
        assert!(d.hp_max > 0 && d.ac >= 8);
        assert!(matches!(
            s.portrait,
            Some(rustforge_protocol::Portrait::Gallery { .. })
        ));
        // Случайный лист проходит проверку без изменений.
        assert_eq!(sanitize(s.clone(), &s), s);
    }
}

#[test]
fn roll_formulas() {
    let s = ranger();
    let d = derive(&s);
    let (f, label) = sheet_formula(
        &s,
        &d,
        &SheetRoll::Skill {
            skill: Skill::Stealth,
        },
    )
    .unwrap();
    assert_eq!(
        (f.as_str(), label.as_str()),
        ("1d20+5", "Лиран: Скрытность")
    );
    let (f, _) = sheet_formula(&s, &d, &SheetRoll::Damage { index: 0 }).unwrap();
    assert!(crate::dice::Formula::parse(&f).is_ok());
    let (f, _) = sheet_formula(&s, &d, &SheetRoll::HitDie).unwrap();
    assert_eq!(f, "1d10+2");
    assert!(
        sheet_formula(
            &s,
            &d,
            &SheetRoll::SpellEffect {
                spell: "fireball".into()
            }
        )
        .is_err()
    );
}

#[test]
fn inventory_items_get_ids_and_weight() {
    use crate::sheet::InventoryItem;
    let mut s = ranger();
    assert!(
        s.inventory.iter().all(|it| !it.id.is_empty()),
        "у предметов набора есть id"
    );
    let mine = |id: &str, name: &str| InventoryItem {
        id: id.into(),
        item: String::new(),
        name: name.into(),
        qty: 2,
        equipped: true,
        weight: Some(1.5),
        kind: None,
        damage: None,
        armor: None,
        cost: None,
        image: None,
        instance: None,
    };
    // Два одинаковых своих предмета и подделанный повтор id.
    let dup = s.inventory[0].id.clone();
    s.inventory.push(mine("", "Меч"));
    s.inventory.push(mine(&dup, "Меч"));
    let before = carried_weight(&s);
    let c = sanitize(s.clone(), &s);
    let ids: std::collections::HashSet<_> = c.inventory.iter().map(|it| it.id.clone()).collect();
    assert_eq!(ids.len(), c.inventory.len(), "id не повторяются");
    assert_eq!(derive(&c).carried, before);
    assert!(
        (before - carried_weight(&ranger()) - 6.0).abs() < 0.01,
        "свой предмет: 1,5 × 2 × 2"
    );
    assert_eq!(derive(&c).capacity, u16::from(derive(&c).scores[0]) * 15);
}

#[test]
fn old_saved_derived_still_loads() {
    // Мир, сохранённый до полей веса: в `derived` нет `carried` и `capacity`.
    let mut v = serde_json::to_value(derive(&ranger())).unwrap();
    let o = v.as_object_mut().unwrap();
    o.remove("carried");
    o.remove("capacity");
    let d: crate::sheet::Derived = serde_json::from_value(v).unwrap();
    assert_eq!(d.carried, 0.0);
}

#[test]
fn a_monk_is_proficient_with_the_chosen_tool() {
    let mut s = Sheet {
        class: "monk".into(),
        background: "acolyte".into(),
        class_kit: Some(0),
        ..Sheet::default()
    };
    assert!(derive(&s).tool_prof.contains("Один ремесленный инструмент"));
    s.kit_picks
        .insert("artisans-tools".into(), "smiths-tools".into());
    let tools = derive(&s).tool_prof;
    assert!(tools.starts_with("Инструменты кузнеца"), "{tools}");
}
