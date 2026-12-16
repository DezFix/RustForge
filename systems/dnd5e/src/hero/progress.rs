use crate::sheet::{ResourcePool, Sheet};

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
    sheet.class == "sorcerer" && sheet.subclass == "draconic" && sheet.level >= 14
}

/// Ресурсы классов, которые учитывает лист. В последнем числе — восстановление за короткий отдых.
pub(super) fn resources(sheet: &Sheet, charisma: i8) -> Vec<ResourcePool> {
    let level = sheet.level;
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
    match sheet.class.as_str() {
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
                "Вдохновение барда",
                max,
                if level >= 5 { max } else { 0 },
            );
        }
        "cleric" if level >= 2 => add(
            "channel-divinity",
            "Божественный канал",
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
                    "Несгибаемый",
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
        "monk" if level >= 2 => add("focus", "Очки концентрации", level, level),
        "paladin" => {
            add("lay-on-hands", "Наложение рук", level * 5, 0);
            if level >= 3 {
                add(
                    "channel-divinity",
                    "Божественный канал",
                    if level >= 11 { 3 } else { 2 },
                    1,
                );
            }
        }
        "sorcerer" if level >= 2 => add("sorcery", "Единицы чародейства", level, 0),
        _ => {}
    }
    if has_wings(sheet) {
        add(WINGS, "Драконьи крылья", 1, 0);
    }
    pools
}
