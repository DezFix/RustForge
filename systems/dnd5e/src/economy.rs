//! Рынок, добыча и ремесло. Деньги передаются в медных монетах.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{sheet::InventoryItem, srd::Ability};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct Stock {
    pub article: String,
    pub name: String,
    pub quantity: u16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct Offer {
    pub stock: Stock,
    pub price: u32,
    pub payout: Option<u32>,
    /// Купленные у героев экземпляры сохраняют заряды и картинку.
    pub used: Vec<InventoryItem>,
    /// В правилах цены нет (волшебные предметы): пока мастер её не назначит,
    /// товар не продаётся.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub unpriced: bool,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "dnd5e/")]
pub struct Shop {
    pub offers: Vec<Offer>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct Chest {
    pub name: String,
    pub hidden: bool,
    pub locked: bool,
    pub opened: bool,
    pub loot: Vec<Stock>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "dnd5e/")]
pub struct Ingredient {
    pub article: String,
    pub quantity: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct RecipeDraft {
    pub name: String,
    pub output: String,
    pub quantity: u16,
    pub materials: Vec<Ingredient>,
    pub material_cost: u32,
    pub tool: String,
    pub minutes: u32,
    pub ability: Ability,
    pub dc: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "dnd5e/")]
pub struct Recipe {
    pub id: String,
    pub draft: RecipeDraft,
}
