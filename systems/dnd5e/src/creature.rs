//! Тип существа (SRD 5.2.1) и правила заклинаний, которые от него зависят.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub enum CreatureType {
    Aberration,
    Beast,
    Celestial,
    Construct,
    Dragon,
    Elemental,
    Fey,
    Fiend,
    Giant,
    Humanoid,
    Monstrosity,
    Ooze,
    Plant,
    Undead,
}

use CreatureType::*;

/// Существа других планов: их касаются «Защита от добра и зла» и родственные
/// заклинания.
pub const OTHERWORLDLY: [CreatureType; 6] = [Aberration, Celestial, Elemental, Fey, Fiend, Undead];

impl CreatureType {
    /// Тип из строки бестиария: «средний или маленький гуманоид (жрец)»,
    /// «рой крошечных зверей».
    pub fn parse(text: &str) -> Option<Self> {
        const STEMS: [(&str, CreatureType); 14] = [
            ("аберрац", Aberration),
            ("звер", Beast),
            ("небожител", Celestial),
            ("конструкт", Construct),
            ("дракон", Dragon),
            ("элементал", Elemental),
            ("фея", Fey),
            ("исчади", Fiend),
            ("великан", Giant),
            ("гуманоид", Humanoid),
            ("чудовищ", Monstrosity),
            ("слиз", Ooze),
            ("растени", Plant),
            ("нежит", Undead),
        ];
        // В скобках — подвид: он тип не меняет.
        let text = text.to_lowercase();
        let main = text.split('(').next().unwrap_or(&text);
        STEMS
            .into_iter()
            .find(|(stem, _)| main.contains(stem))
            .map(|(_, kind)| kind)
    }

    pub fn title(self) -> &'static str {
        match self {
            Aberration => "Аберрация",
            Beast => "Зверь",
            Celestial => "Небожитель",
            Construct => "Конструкт",
            Dragon => "Дракон",
            Elemental => "Элементаль",
            Fey => "Фея",
            Fiend => "Исчадие",
            Giant => "Великан",
            Humanoid => "Гуманоид",
            Monstrosity => "Чудовище",
            Ooze => "Слизь",
            Plant => "Растение",
            Undead => "Нежить",
        }
    }
}

/// Кого заклинание не затрагивает вовсе. Списки собранных в конструкторе
/// заклинаний лежат в рецепте, остальных — здесь.
pub fn affects(spell: &str, kind: Option<CreatureType>) -> bool {
    // Тип неизвестен (пустой токен мастера) — решает мастер.
    let Some(kind) = kind else { return true };
    if spell == "hold-person" {
        return kind == Humanoid;
    }
    crate::magic::recipe(spell)
        .is_none_or(|r| (r.only.is_empty() || r.only.contains(&kind)) && !r.except.contains(&kind))
}

/// Есть ли у заклинания ограничение по типу: тогда чат не показывает числа,
/// по которым игрок угадал бы тип цели.
pub fn limited(spell: &str) -> bool {
    spell == "hold-person"
        || crate::magic::recipe(spell).is_some_and(|r| !r.only.is_empty() || !r.except.is_empty())
}

/// Как тип цели меняет её спасбросок от заклинания.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveTwist {
    Normal,
    Disadvantage,
    Fails,
    Succeeds,
}

pub fn save_twist(spell: &str, kind: Option<CreatureType>) -> SaveTwist {
    match (spell, kind) {
        ("blight", Some(Plant)) => SaveTwist::Fails,
        ("shatter", Some(Construct)) => SaveTwist::Disadvantage,
        ("flesh-to-stone", Some(Construct)) => SaveTwist::Succeeds,
        _ => SaveTwist::Normal,
    }
}

/// Заклинания, от которых спасаются с преимуществом, если заклинатель или
/// его союзники сражаются с целью.
pub fn wary_in_combat(spell: &str) -> bool {
    matches!(
        spell,
        "charm-person"
            | "charm-monster"
            | "dominate-beast"
            | "dominate-person"
            | "dominate-monster"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_monster_has_a_type() {
        for m in crate::content::monsters() {
            assert!(
                CreatureType::parse(&m.kind).is_some(),
                "{}: {}",
                m.name,
                m.kind
            );
        }
        assert_eq!(CreatureType::parse("рой крошечной нежити"), Some(Undead));
        assert_eq!(CreatureType::parse("фея (гоблиноид)"), Some(Fey));
        assert_eq!(CreatureType::parse("чудовище (титан)"), Some(Monstrosity));
    }

    #[test]
    fn spells_know_their_targets() {
        assert!(affects("charm-person", Some(Humanoid)));
        assert!(!affects("charm-person", Some(Dragon)));
        assert!(!affects("hold-person", Some(Undead)));
        assert!(affects("hold-monster", Some(Dragon)));
        assert!(affects("charm-person", None));
        assert!(!affects("raise-dead", Some(Undead)));
        assert_eq!(save_twist("blight", Some(Plant)), SaveTwist::Fails);
    }
}
