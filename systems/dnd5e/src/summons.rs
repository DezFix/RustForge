//! Призыв существ по заклинаниям SRD 5.2: какое заклинание кого призывает,
//! на какое расстояние и на какой срок. Призванный — токен существа бестиария,
//! связанный с героем (данные `summon` в токене): его видит мастер, водит
//! владелец героя.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::casting::ActionChoice;
use crate::content;

/// Правило заклинания призыва.
#[derive(Debug, Clone, Copy)]
pub struct SummonRule {
    pub spell: &'static str,
    /// id существ бестиария на выбор.
    pub creatures: &'static [&'static str],
    /// Дальность от героя, фт.
    pub range: u16,
    /// Срок в минутах игрового времени; `None` — пока не отпустят.
    pub minutes: Option<u32>,
    /// Вне боя можно ритуалом, без ячейки.
    pub ritual: bool,
    /// Сколько существ встаёт на карту (заклинания мастера).
    pub count: u8,
}

/// Заклинания, которые ставят существо на карту. Остальные призывы SRD 5.2
/// («Призыв животных» и т. п.) создают области духов, а не существ.
const RULES: &[SummonRule] = &[
    SummonRule {
        spell: "find-familiar",
        creatures: &[
            "owl", "cat", "bat", "raven", "hawk", "frog", "lizard", "octopus", "rat", "spider",
            "weasel",
        ],
        range: 10,
        minutes: None,
        ritual: true,
        count: 1,
    },
    SummonRule {
        spell: "find-steed",
        // Большое ездовое животное; блока «Потусторонний скакун» в бестиарии
        // нет, поэтому берутся характеристики выбранного животного.
        creatures: &["warhorse", "riding-horse", "camel", "dire-wolf", "elk"],
        range: 30,
        minutes: None,
        ritual: false,
        count: 1,
    },
    SummonRule {
        spell: "phantom-steed",
        creatures: &["riding-horse"],
        range: 30,
        minutes: Some(60),
        ritual: true,
        count: 1,
    },
    // Дух дракона: хиты 50 + 10 за круг выше 5-го, держится концентрацией.
    SummonRule {
        spell: "summon-dragon",
        creatures: &["draconic-spirit"],
        range: 60,
        minutes: Some(60),
        ritual: false,
        count: 1,
    },
    SummonRule {
        spell: "animate-dead",
        creatures: &["skeleton", "zombie"],
        range: 10,
        minutes: Some(24 * 60),
        ritual: false,
        count: 1,
    },
    SummonRule {
        spell: "create-undead",
        creatures: &["ghoul"],
        range: 10,
        minutes: Some(24 * 60),
        ritual: false,
        count: 3,
    },
    SummonRule {
        spell: "giant-insect",
        creatures: &[
            "giant-spider",
            "giant-wasp",
            "giant-centipede",
            "giant-scorpion",
        ],
        range: 60,
        minutes: Some(10),
        ritual: false,
        count: 1,
    },
];

/// Хиты призванного существа с учётом круга ячейки.
pub fn hit_points(spell: &str, base: u16, circle: u8) -> u16 {
    match spell {
        "summon-dragon" => base + 10 * u16::from(circle.saturating_sub(5)),
        _ => base,
    }
}

pub fn rule(spell: &str) -> Option<&'static SummonRule> {
    RULES
        .iter()
        .find(|r| r.spell == spell)
        .or_else(|| crate::magic::summon_rule(spell))
}

pub fn permitted(rule: &SummonRule, m: &content::Monster) -> bool {
    rule.creatures.contains(&m.id.as_str())
        || (rule.spell == "find-familiar" && m.kind.to_lowercase() == "зверь" && m.cr == "0")
}

/// Существа на выбор с русскими именами из бестиария.
pub fn choices(rule: &SummonRule) -> Vec<ActionChoice> {
    if rule.spell == "summon-dragon" {
        return rule
            .creatures
            .iter()
            .filter_map(|id| creature(id))
            .flat_map(|m| {
                ELEMENTS.iter().map(|(id, name)| ActionChoice {
                    id: format!("{}|{id}", m.id),
                    name: format!("{} · {name}", m.name),
                })
            })
            .collect();
    }
    rule.creatures
        .iter()
        .filter_map(|id| creature(id))
        .chain(
            content::monsters()
                .iter()
                .filter(|m| !rule.creatures.contains(&m.id.as_str()) && permitted(rule, m)),
        )
        .map(|m| ActionChoice {
            id: m.id.clone(),
            name: m.name.clone(),
        })
        .collect()
}

pub fn creature(id: &str) -> Option<&'static content::Monster> {
    content::monsters().iter().find(|m| m.id == id)
}

/// Призывы старых миров круг не помнят: у духа дракона он не ниже пятого.
fn dragon_circle() -> u8 {
    5
}

/// Стихии духа дракона на выбор при призыве.
const ELEMENTS: [(&str, &str); 5] = [
    ("огн", "огонь"),
    ("холод", "холод"),
    ("электр", "электричество"),
    ("кислот", "кислота"),
    ("яд", "яд"),
];

/// Выбор при призыве: существо и, у духа дракона, стихия («существо|огн»).
pub fn parse_choice<'a>(spell: &str, choice: &'a str) -> (&'a str, Option<&'static str>) {
    let (creature, picked) = choice.split_once('|').unwrap_or((choice, ""));
    let element = (spell == "summon-dragon").then(|| {
        ELEMENTS
            .iter()
            .find(|(id, _)| *id == picked)
            .unwrap_or(&ELEMENTS[0])
            .0
    });
    (creature, element)
}

/// Разделяет ли существо инициативу призывателя, действуя сразу после него.
pub fn shares_initiative(spell: &str) -> bool {
    matches!(spell, "summon-dragon" | "find-steed" | "giant-insect")
}

/// Ключ данных призыва в токене.
pub const SUMMON: &str = "summon";

/// Кто и чем призвал существо (данные системы в токене).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct Summon {
    /// id героя-призывателя.
    pub hero: String,
    pub hero_name: String,
    /// id заклинания.
    pub spell: String,
    pub spell_name: String,
    /// Круг ячейки: от него зависят КЗ и урон духа дракона.
    #[serde(default = "dragon_circle")]
    pub circle: u8,
    /// Стихия дыхания духа дракона (слово-тип урона).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub element: Option<String>,
    /// Минута календаря кампании, когда существо исчезнет; `None` — пока не отпустят.
    #[serde(default)]
    pub until: Option<u32>,
    /// «до отмены», «до 09:30, день 2».
    pub term: String,
}

/// Чем оплачен призыв.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Means {
    /// Заклинание за ячейку.
    Slot,
    /// Заклинание ритуалом: без ячейки.
    Ritual,
    /// Умение («Дикий спутник»): знать заклинание не нужно, цену берёт умение.
    Feature,
}

/// Срок словами по минуте календаря кампании.
pub fn term(until: Option<u32>) -> String {
    match until {
        None => "пока не отпустят".into(),
        Some(m) => format!(
            "до {:02}:{:02}, день {}",
            (m / 60) % 24,
            m % 60,
            m / (24 * 60) + 1
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_summon_creature_is_in_the_bestiary() {
        for r in RULES {
            assert!(crate::rules::spell(r.spell).is_some(), "{}", r.spell);
            for id in r.creatures {
                assert!(creature(id).is_some());
            }
            let options = choices(r);
            assert!(
                options
                    .iter()
                    .all(|c| permitted(r, creature(parse_choice(r.spell, &c.id).0).unwrap()))
            );
            if r.spell == "find-familiar" {
                assert!(options.iter().any(|m| m.id == "badger"));
                assert!(!options.iter().any(|m| m.id == "wolf"));
            } else if r.spell == "summon-dragon" {
                assert_eq!(options.len(), ELEMENTS.len());
            } else {
                assert_eq!(options.len(), r.creatures.len());
            }
        }
        assert_eq!(term(Some(9 * 60 + 30)), "до 09:30, день 1");
        assert_eq!(term(Some(24 * 60 + 5)), "до 00:05, день 2");
    }
}
