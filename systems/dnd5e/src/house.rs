//! Домашние правила мира: всё, чего нет в SRD 5.2.1. По умолчанию выключены.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, export_to = "dnd5e/")]
pub struct HouseRules {
    /// Провал вскрытия на 5 и больше ломает воровские инструменты.
    pub pick_breaks: bool,
    /// Такой же провал запускает ловушку на замке.
    pub fail_springs: bool,
    /// Мультикласс запрещён.
    pub single_class: bool,
}
