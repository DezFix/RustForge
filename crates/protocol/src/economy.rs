//! Рынок, добыча и ремесло. Деньги передаются в медных монетах.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{character::InventoryItem, srd::Ability};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Stock {
    pub article: String,
    pub name: String,
    pub quantity: u16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Offer {
    pub stock: Stock,
    pub price: u32,
    pub payout: Option<u32>,
    /// Купленные у героев экземпляры сохраняют заряды и картинку.
    pub used: Vec<InventoryItem>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Shop {
    pub offers: Vec<Offer>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Chest {
    pub name: String,
    pub hidden: bool,
    pub locked: bool,
    pub opened: bool,
    pub loot: Vec<Stock>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Ingredient {
    pub article: String,
    pub quantity: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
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
#[ts(export)]
pub struct Recipe {
    pub id: String,
    pub draft: RecipeDraft,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum EconomyAction {
    SetShop {
        token: String,
        enabled: bool,
    },
    SetOffer {
        token: String,
        article: String,
        quantity: u16,
        price: u32,
        payout: Option<u32>,
    },
    RemoveOffer {
        token: String,
        article: String,
    },
    CreateChest {
        id: Option<String>,
        scene: String,
        x: f32,
        y: f32,
    },
    SetChest {
        chest: String,
        name: String,
        locked: bool,
        hidden: bool,
    },
    SetLoot {
        chest: String,
        article: String,
        quantity: u16,
    },
    OpenChest {
        chest: String,
    },
    Loot {
        chest: String,
        hero: String,
        article: String,
    },
    Buy {
        token: String,
        hero: String,
        article: String,
    },
    Sell {
        token: String,
        hero: String,
        item: String,
    },
    SaveRecipe {
        id: Option<String>,
        draft: RecipeDraft,
    },
    RemoveRecipe {
        id: String,
    },
    Craft {
        hero: String,
        recipe: String,
    },
}
