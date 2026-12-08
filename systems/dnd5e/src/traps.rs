//! Правила ловушки D&D 5e. Ловушку ставит ядро (заметка мастера, которая
//! останавливает ход); система хранит на заметке, на кого она срабатывает,
//! какой спасбросок, СЛ и урон.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::srd::{Ability, Skill};

/// На кого срабатывает ловушка.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub enum TrapTrigger {
    /// На любое существо.
    #[default]
    Anyone,
    /// Только на героев игроков (токены с владельцем или листом героя).
    Heroes,
    /// Только на существ мастера (монстры, НИП).
    Others,
}

/// Правила ловушки.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct TrapRule {
    /// Условие срабатывания.
    #[serde(default)]
    pub trigger: TrapTrigger,
    /// Спасбросок жертвы.
    pub save: Ability,
    /// Сложность спасброска.
    pub dc: u8,
    /// Урон: формула костей («2d10»); пусто — без урона.
    #[serde(default)]
    pub damage: String,
    /// Вид урона («колющий», «огонь»): учитывает сопротивления.
    #[serde(default)]
    pub damage_type: String,
    /// При успехе — половина урона, иначе урона нет.
    #[serde(default)]
    pub half: bool,
    /// СЛ тихой проверки, чтобы заметить ловушку; `None` — её не заметить.
    #[serde(default)]
    pub detect_dc: Option<u8>,
    /// Навык тихой проверки (обычно Восприятие).
    #[serde(default = "perception")]
    pub detect_skill: Skill,
    /// Радиус вокруг героя в футах: ловушка в нём — герой бросает проверку.
    #[serde(default = "ten_feet")]
    pub detect_radius: u16,
}

fn perception() -> Skill {
    Skill::Perception
}

fn ten_feet() -> u16 {
    10
}

impl Default for TrapRule {
    fn default() -> Self {
        Self {
            trigger: TrapTrigger::Anyone,
            save: Ability::Dex,
            dc: 13,
            damage: "2d10".into(),
            damage_type: "колющий".into(),
            half: true,
            detect_dc: Some(15),
            detect_skill: Skill::Perception,
            detect_radius: 10,
        }
    }
}
