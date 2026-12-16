//! Магическое оружие SRD, у которого урон зависит от типа цели.

use crate::creature::CreatureType::{self, *};
use crate::srd::Item;

/// Добавочный урон при попадании по существу этих типов.
#[derive(Debug, Clone, Copy)]
pub struct Bane {
    pub kinds: &'static [CreatureType],
    pub dice: &'static str,
    /// Вид урона; пусто — как у самого оружия.
    pub kind: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct Arm {
    /// id статьи без приставки `magic/`.
    pub id: &'static str,
    /// Каким оружием оно может быть; первое — если владелец не выбрал.
    /// Пусто — любым простым или воинским.
    pub bases: &'static [&'static str],
    /// Бонус к атаке и урону.
    pub plus: i8,
    pub bane: Option<Bane>,
}

const ARMS: [Arm; 8] = [
    Arm {
        id: "dragon-slayer",
        bases: &[],
        plus: 1,
        bane: Some(Bane {
            kinds: &[Dragon],
            dice: "3d6",
            kind: "",
        }),
    },
    Arm {
        id: "giant-slayer",
        bases: &[],
        plus: 1,
        bane: Some(Bane {
            kinds: &[Giant],
            dice: "2d6",
            kind: "",
        }),
    },
    Arm {
        id: "holy-avenger",
        bases: &[],
        plus: 3,
        bane: Some(Bane {
            kinds: &[Fiend, Undead],
            dice: "2d10",
            kind: "излучен",
        }),
    },
    Arm {
        id: "mace-of-disruption",
        bases: &["mace"],
        plus: 0,
        bane: Some(Bane {
            kinds: &[Fiend, Undead],
            dice: "2d6",
            kind: "излучен",
        }),
    },
    Arm {
        id: "sun-blade",
        bases: &["longsword"],
        plus: 2,
        bane: Some(Bane {
            kinds: &[Undead],
            dice: "1d8",
            kind: "излучен",
        }),
    },
    // У остальных урон считает `play::battle::kinds`: он зависит от броска.
    Arm {
        id: "mace-of-smiting",
        bases: &["mace"],
        plus: 1,
        bane: None,
    },
    Arm {
        id: "dwarven-thrower",
        bases: &["warhammer"],
        plus: 3,
        bane: None,
    },
    Arm {
        id: "sword-of-life-stealing",
        bases: &[
            "longsword",
            "greatsword",
            "shortsword",
            "rapier",
            "scimitar",
            "glaive",
        ],
        plus: 0,
        bane: None,
    },
];

/// Оружие по статье инвентаря («magic/dragon-slayer»).
pub fn arm(article: &str) -> Option<&'static Arm> {
    let id = article.strip_prefix("magic/")?;
    ARMS.iter().find(|a| a.id == id)
}

/// Каким обычным оружием может быть это магическое.
pub fn bases(arm: &Arm) -> Vec<&'static Item> {
    if arm.bases.is_empty() {
        let mut all: Vec<_> = crate::rules::srd()
            .items
            .iter()
            .filter(|i| i.weapon.is_some())
            .collect();
        // Длинный меч первым: он и берётся, если не выбрано другое.
        all.sort_by_key(|i| i.id != "longsword");
        return all;
    }
    arm.bases
        .iter()
        .filter_map(|id| crate::rules::item(id))
        .collect()
}

/// Вид оружия, который надо запомнить в предмете: есть только у того, что
/// бывает разным («любое простое или воинское»).
pub fn default_base(article: &str) -> Option<String> {
    let all = bases(arm(article)?);
    (all.len() > 1).then(|| all[0].id.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arms_match_srd_articles() {
        for a in &ARMS {
            let m = crate::content::magic_items().iter().find(|m| m.id == a.id);
            let text = &m.unwrap_or_else(|| panic!("нет статьи {}", a.id)).text;
            if a.plus > 0 {
                assert!(text.contains(&format!("+{}", a.plus)), "{}", a.id);
            }
            if let Some(b) = a.bane {
                assert!(text.contains(b.dice), "{}", a.id);
            }
            assert!(!bases(a).is_empty(), "{}", a.id);
        }
        assert_eq!(
            bases(arm("magic/dragon-slayer").unwrap())[0].id,
            "longsword"
        );
    }
}
