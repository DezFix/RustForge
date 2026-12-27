//! Что зона делает с существом по правилам D&D 5e: проверка с состоянием при
//! провале или урон со спасброском. Саму зону и условие срабатывания хранит
//! ядро; содержимое действия понимает только система.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::actions::SheetRoll;
use crate::srd::Ability;

/// Действие зоны.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, export_to = "dnd5e/")]
pub enum ZoneRule {
    /// Проверка характеристики, навыка или спасбросок. Герой игрока бросает
    /// сам кнопкой в летописи, за остальных — сервер.
    Check {
        roll: SheetRoll,
        dc: u8,
        /// Не показывать игроку СЛ.
        #[serde(default)]
        hide_dc: bool,
        /// Состояние при провале; пусто — только бросок.
        #[serde(default)]
        condition: String,
    },
    /// Урон, если задан спасбросок — с ним.
    Damage {
        /// `None` — урон без спасброска.
        #[serde(default)]
        save: Option<Ability>,
        dc: u8,
        /// Формула костей («2d10»).
        damage: String,
        /// Вид урона («огонь»): учитывает сопротивления.
        #[serde(default)]
        damage_type: String,
        /// При успехе — половина урона, иначе урона нет.
        #[serde(default)]
        half: bool,
    },
}
