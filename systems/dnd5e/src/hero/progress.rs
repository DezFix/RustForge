use crate::sheet::{ResourcePool, Sheet};
use crate::srd::Ability;

pub fn next_level_xp(level: u8) -> Option<u32> {
    crate::rules::srd().meta.xp.get(usize::from(level)).copied()
}

/// Драконьи крылья: раз до долгого отдыха.
pub const WINGS: &str = "dragon-wings";

/// Черта «Драконий полёт» драконорождённого с 5 уровня или «Драконьи
/// крылья» чародея с 14.
pub fn has_wings(sheet: &Sheet) -> bool {
    (sheet.species == "dragonborn" && sheet.level >= 5) || sorcerer_wings(sheet)
}

/// Крылья чародея: 60 футов на час, а не скорость ходьбы на 10 минут.
pub fn sorcerer_wings(sheet: &Sheet) -> bool {
    sheet.sub("draconic", 14)
}

/// Запас «Проведения божественной силы»: у жреца и паладина он свой.
pub fn channel(sheet: &Sheet, class: &str) -> &'static str {
    if class == "paladin" && sheet.is("cleric", 2) {
        "channel-oath"
    } else {
        "channel-divinity"
    }
}

/// Ресурсы классов, которые учитывает лист. В последнем числе — восстановление за короткий отдых.
pub(super) fn resources(sheet: &Sheet, mods: &[i8; 6]) -> Vec<ResourcePool> {
    let level = sheet.level;
    let charisma = mods[Ability::Cha.index()];
    let wisdom = mods[Ability::Wis.index()].max(1) as u8;
    let prof = super::prof_bonus(level);
    let mut pools = Vec::new();
    let mut add = |id: &str, name: &str, max: u8, recover_short: u8| {
        let spent = sheet.resources_spent.get(id).copied().unwrap_or(0);
        pools.push(ResourcePool {
            id: id.into(),
            name: name.into(),
            max,
            remaining: max.saturating_sub(spent),
            recover_short,
        });
    };
    // Запасы каждого класса растут с его уровнем, а не с уровнем героя.
    for class in sheet.classes() {
        let level = class.level;
        match class.class {
            "barbarian" => add(
                "rage",
                "Ярость",
                match level {
                    1..=2 => 2,
                    3..=5 => 3,
                    6..=11 => 4,
                    12..=16 => 5,
                    _ => 6,
                },
                1,
            ),
            "bard" => {
                let max = charisma.max(1) as u8;
                add(
                    "bardic-inspiration",
                    "Бардовское вдохновение",
                    max,
                    if level >= 5 { max } else { 0 },
                );
            }
            "cleric" if level >= 2 => add(
                "channel-divinity",
                "Проведение божественной силы",
                if level >= 18 {
                    4
                } else if level >= 6 {
                    3
                } else {
                    2
                },
                1,
            ),
            "druid" if level >= 2 => add(
                "wild-shape",
                "Дикий облик",
                if level >= 17 {
                    4
                } else if level >= 6 {
                    3
                } else {
                    2
                },
                1,
            ),
            "fighter" => {
                add(
                    "second-wind",
                    "Второе дыхание",
                    if level >= 10 {
                        4
                    } else if level >= 4 {
                        3
                    } else {
                        2
                    },
                    1,
                );
                if level >= 2 {
                    let max = if level >= 17 { 2 } else { 1 };
                    add("action-surge", "Всплеск действий", max, max);
                }
                if level >= 9 {
                    add(
                        "indomitable",
                        "Упорный",
                        if level >= 17 {
                            3
                        } else if level >= 13 {
                            2
                        } else {
                            1
                        },
                        0,
                    );
                }
            }
            "monk" if level >= 2 => add("focus", "Очки сосредоточенности", level, level),
            "paladin" => {
                add("lay-on-hands", "Возложение рук", level * 5, 0);
                if level >= 3 {
                    add(
                        channel(sheet, "paladin"),
                        "Проведение божественной силы",
                        if level >= 11 { 3 } else { 2 },
                        1,
                    );
                }
            }
            "sorcerer" if level >= 2 => add("sorcery", "Очки чародейства", level, 0),
            _ => {}
        }
    }
    let sub = |id: &str, from: u8| sheet.sub(id, from);
    let one = |on: bool| u8::from(on);
    // Умения подклассов и старших уровней: id, название, максимум, короткий отдых.
    let is = |class: &str, from: u8| sheet.is(class, from);
    let rare: [(&str, &str, u8, u8); 18] = [
        (
            "relentless-rage",
            "Неукротимая ярость",
            10 * one(is("barbarian", 11)),
            10,
        ),
        (
            "persistent-rage",
            "Постоянная ярость",
            one(is("barbarian", 15)),
            0,
        ),
        (
            "intimidating-presence",
            "Пугающее присутствие",
            one(sub("berserker", 14)),
            0,
        ),
        (
            "divine-intervention",
            "Божественное вмешательство",
            one(is("cleric", 10)),
            0,
        ),
        ("stroke-of-luck", "Удача", one(is("rogue", 20)), 1),
        ("holy-nimbus", "Святой нимб", one(sub("devotion", 20)), 0),
        (
            "wholeness",
            "Целостность тела",
            wisdom * one(sub("open-hand", 6)),
            0,
        ),
        (
            "uncanny-metabolism",
            "Необычный метаболизм",
            one(is("monk", 2)),
            0,
        ),
        ("tireless", "Неутомимый", wisdom * one(is("ranger", 10)), 0),
        (
            "natures-veil",
            "Покров природы",
            wisdom * one(is("ranger", 14)),
            0,
        ),
        (
            "natural-recovery",
            "Естественное восстановление",
            one(sub("land", 6)),
            0,
        ),
        (
            "wild-slot",
            "Дикое возрождение: облик в ячейку",
            one(is("druid", 5)),
            0,
        ),
        (
            "innate-sorcery",
            "Врождённое чародейство",
            2 * one(is("sorcerer", 1)),
            0,
        ),
        (
            "magical-cunning",
            "Магическая хитрость",
            one(is("warlock", 2)),
            0,
        ),
        (
            "dark-luck",
            "Удача тёмного",
            charisma.max(1) as u8 * one(sub("fiend", 6)),
            0,
        ),
        ("hurl", "Бросок в ад", one(sub("fiend", 14)), 0),
        (
            "boon-of-fate",
            "Дар судьбы",
            one(sheet.feats.iter().any(|f| f.feat == "boon-of-fate")),
            1,
        ),
        (
            "overchannel",
            "Перегрузка без урона себе",
            one(sub("evoker", 14)),
            0,
        ),
    ];
    for (id, name, max, short) in rare.into_iter().filter(|r| r.2 > 0) {
        add(id, name, max, short);
    }
    match sheet.species.as_str() {
        "dragonborn" => add("breath", "Оружие дыхания", prof, 0),
        "dwarf" => add("stonecunning", "Знание камня", prof, 0),
        "goliath" => {
            add("giant", "Великаний предок", prof, 0);
            if level >= 5 {
                add("large-form", "Большая форма", 1, 0);
            }
        }
        "orc" => {
            add("adrenaline", "Прилив адреналина", prof, prof);
            add("relentless-endurance", "Неукротимость", 1, 0);
        }
        _ => {}
    }
    if has_wings(sheet) {
        add(WINGS, "Драконьи крылья", 1, 0);
    }
    for o in crate::own::deeds(sheet) {
        if let Some(max) = o.max_uses(sheet) {
            let short = if o.feature.short { max } else { 0 };
            add(&o.key(), &o.feature.name, max, short);
        }
    }
    for p in crate::options::pools(sheet) {
        add(&p.id, &p.name, p.max, p.short);
    }
    pools
}
