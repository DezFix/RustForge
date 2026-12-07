//! Шаблоны предметов и намерения для инвентаря.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::combat::RollEffect;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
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
#[ts(export)]
pub struct ItemInstance {
    pub template: ItemTemplate,
    pub description: String,
    pub charges: u16,
    pub attuned: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum InventoryAction {
    Add {
        article: String,
        quantity: u16,
    },
    AddCustom {
        name: String,
        weight: f32,
        cost: String,
        damage: Option<String>,
        armor: Option<u8>,
    },
    Drop {
        item: String,
        quantity: u16,
    },
    DraftQuantity {
        item: String,
        quantity: u16,
    },
    Transfer {
        item: String,
        quantity: u16,
        to: String,
    },
    Equip {
        item: String,
        equipped: bool,
    },
    Attune {
        item: String,
        attuned: bool,
    },
    Image {
        item: String,
        asset: Option<String>,
    },
    Recharge {
        item: String,
    },
    Use {
        item: String,
        spell: Option<String>,
        charges: u16,
    },
}
