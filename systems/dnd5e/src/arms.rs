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
    /// Пусто — любым простым или воинским, `melee` — любым рукопашным.
    pub bases: &'static [&'static str],
    /// Бонус к атаке и урону.
    pub plus: i8,
    pub bane: Option<Bane>,
    /// Добавочный урон при любом попадании: кости и вид (пусто — как у оружия).
    pub extra: Option<(&'static str, &'static str)>,
}

const fn arm_of(id: &'static str, bases: &'static [&'static str], plus: i8) -> Arm {
    Arm {
        id,
        bases,
        plus,
        bane: None,
        extra: None,
    }
}

impl Arm {
    const fn against(
        self,
        kinds: &'static [CreatureType],
        dice: &'static str,
        kind: &'static str,
    ) -> Arm {
        Arm {
            bane: Some(Bane { kinds, dice, kind }),
            ..self
        }
    }

    const fn also(self, dice: &'static str, kind: &'static str) -> Arm {
        Arm {
            extra: Some((dice, kind)),
            ..self
        }
    }
}

const MELEE: &[&str] = &["melee"];
const STAFF: &[&str] = &["quarterstaff"];
const BOWS: &[&str] = &["longbow", "shortbow"];
const BLADES: &[&str] = &["longsword", "greatsword", "scimitar", "glaive"];
const SWORDS: &[&str] = &[
    "longsword",
    "greatsword",
    "shortsword",
    "rapier",
    "scimitar",
    "glaive",
];

// Урон, который зависит от броска, считает `play::battle::kinds`.
const ARMS: &[Arm] = &[
    arm_of("dragon-slayer", &[], 1).against(&[Dragon], "3d6", ""),
    arm_of("giant-slayer", &[], 1).against(&[Giant], "2d6", ""),
    arm_of("holy-avenger", &[], 3).against(&[Fiend, Undead], "2d10", "излучен"),
    arm_of("mace-of-disruption", &["mace"], 0).against(&[Fiend, Undead], "2d6", "излучен"),
    arm_of("sun-blade", &["longsword"], 2).against(&[Undead], "1d8", "излучен"),
    arm_of("mace-of-smiting", &["mace"], 1),
    arm_of("dwarven-thrower", &["warhammer"], 3),
    arm_of("sword-of-life-stealing", SWORDS, 0),
    // Бонус этого оружия — в варианте.
    arm_of("weapon-1-2-or-3", &[], 0),
    arm_of("vicious-weapon", &[], 0).also("2d6", ""),
    arm_of("nine-lives-stealer", &[], 2),
    arm_of("weapon-of-warning", &[], 0),
    arm_of("berserker-axe", &["battleaxe", "greataxe", "halberd"], 1),
    arm_of("dagger-of-venom", &["dagger"], 1),
    arm_of("dancing-sword", SWORDS_ONLY, 0),
    arm_of("defender", MELEE, 3),
    arm_of("energy-bow", BOWS, 1),
    arm_of("flame-tongue", MELEE, 0),
    arm_of("frost-brand", SWORDS, 0).also("1d6", "холод"),
    arm_of("hammer-of-thunderbolts", &["warhammer", "maul"], 1),
    arm_of("javelin-of-lightning", &["javelin"], 0),
    arm_of(
        "luck-blade",
        &[
            "longsword",
            "greatsword",
            "shortsword",
            "rapier",
            "scimitar",
            "sickle",
            "glaive",
        ],
        1,
    ),
    arm_of("mace-of-terror", &["mace"], 0),
    arm_of("oathbow", BOWS, 0),
    arm_of("quarterstaff-of-the-acrobat", STAFF, 2),
    arm_of("scimitar-of-speed", &["scimitar"], 2),
    arm_of("sword-of-sharpness", BLADES, 0),
    arm_of("sword-of-wounding", SWORDS, 0).also("2d6", "некрот"),
    arm_of("thunderous-greatclub", &["greatclub"], 0).also("1d8", "гром"),
    arm_of("trident-of-fish-command", &["trident"], 0),
    arm_of("vorpal-sword", BLADES, 3),
    // Посохи и жезл, которыми бьют как обычным оружием.
    arm_of("staff-of-power", STAFF, 2),
    arm_of("staff-of-striking", STAFF, 3),
    arm_of("staff-of-the-magi", STAFF, 2),
    arm_of("staff-of-the-woodlands", STAFF, 2),
    arm_of("staff-of-thunder-and-lightning", STAFF, 2),
    arm_of("staff-of-withering", STAFF, 0),
    arm_of("rod-of-lordly-might", &["mace"], 3),
];

const SWORDS_ONLY: &[&str] = &[
    "longsword",
    "greatsword",
    "shortsword",
    "rapier",
    "scimitar",
];

/// Бонус к атаке и урону с учётом варианта («Оружие +2»).
pub fn plus(arm: &Arm, it: &crate::sheet::InventoryItem) -> i8 {
    if arm.id != "weapon-1-2-or-3" {
        return arm.plus;
    }
    let chosen = crate::worn::variant(it).map_or("", |v| v.id.as_str());
    chosen
        .strip_prefix("plus-")
        .and_then(|n| n.parse().ok())
        .unwrap_or(1)
}

/// Варианты магического оружия и боеприпасов: +1, +2 и +3.
pub fn variants(article: &str) -> &'static [crate::worn::Variant] {
    use crate::worn::Variant;
    static ALL: std::sync::OnceLock<[Vec<Variant>; 2]> = std::sync::OnceLock::new();
    let index = match article {
        "magic/weapon-1-2-or-3" => 0,
        "magic/ammunition-1-2-or-3" => 1,
        _ => return &[],
    };
    let make = |name: &str| -> Vec<Variant> {
        (1..=3)
            .map(|n| Variant {
                id: format!("plus-{n}"),
                label: format!("+{n}"),
                name: format!("{name} +{n}"),
                gift: Default::default(),
            })
            .collect()
    };
    &ALL.get_or_init(|| [make("Оружие"), make("Боеприпасы")])[index]
}

/// Оружие по статье инвентаря («magic/dragon-slayer»).
pub fn arm(article: &str) -> Option<&'static Arm> {
    let id = article.strip_prefix("magic/")?;
    ARMS.iter().find(|a| a.id == id)
}

/// Каким обычным оружием может быть это магическое.
pub fn bases(arm: &Arm) -> Vec<&'static Item> {
    if arm.bases.is_empty() || arm.bases == MELEE {
        let melee = arm.bases == MELEE;
        let mut all: Vec<_> = crate::rules::srd()
            .items
            .iter()
            .filter(|i| i.weapon.as_ref().is_some_and(|w| !melee || !w.ranged))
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

/// Вид оружия или доспеха, который надо запомнить в предмете: есть только у
/// того, что бывает разным («любое простое или воинское»).
pub fn default_base(article: &str) -> Option<String> {
    let all = all_bases(article);
    (all.len() > 1).then(|| all[0].id.clone())
}

/// Всё, чем может быть магическое оружие или доспех.
pub fn all_bases(article: &str) -> Vec<&'static Item> {
    match (arm(article), crate::worn::worn(article)) {
        (Some(a), _) => bases(a),
        (None, Some(w)) => crate::worn::bases(w),
        _ => crate::ammo::bases(article),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arms_match_srd_articles() {
        for a in ARMS {
            let m = crate::content::magic_items().iter().find(|m| m.id == a.id);
            let text = &m.unwrap_or_else(|| panic!("нет статьи {}", a.id)).text;
            if a.plus > 0 {
                assert!(text.contains(&format!("+{}", a.plus)), "{}", a.id);
            }
            if let Some(b) = a.bane {
                assert!(text.contains(b.dice), "{}", a.id);
            }
            if let Some((dice, _)) = a.extra {
                assert!(text.contains(dice), "{}", a.id);
            }
            assert!(!bases(a).is_empty(), "{}", a.id);
        }
        assert_eq!(
            bases(arm("magic/dragon-slayer").unwrap())[0].id,
            "longsword"
        );
    }
}
