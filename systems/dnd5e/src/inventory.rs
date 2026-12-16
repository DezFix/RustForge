//! Шаблоны предметов и намерения для инвентаря.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use rustforge_protocol::combat::RollEffect;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct ItemTemplate {
    pub kind: String,
    pub rarity: String,
    pub attunement: bool,
    pub max_charges: u16,
    pub initial_charges: Option<String>,
    pub consumable: bool,
    pub formula: Option<String>,
    pub effect: Option<RollEffect>,
    pub image: Option<String>,
    pub weight_tenths: u16,
    pub cost: String,
    pub damage: Option<String>,
    pub armor: Option<u8>,
}

/// Снимок свойств при выдаче предмета. Сохраняется вместе с героем.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct ItemInstance {
    pub template: ItemTemplate,
    pub description: String,
    pub charges: u16,
    pub attuned: bool,
    /// Заклинание, вписанное в свиток (id SRD).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub spell: Option<String>,
    /// Каким обычным оружием является это магическое (id SRD).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub base: Option<String>,
}

/// Свиток заклинания SRD.
pub const SPELL_SCROLL: &str = "magic/spell-scroll";
