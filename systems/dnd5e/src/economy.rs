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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "dnd5e/")]
pub struct Shop {
    pub offers: Vec<Offer>,
    /// Скупает у героев любые предметы с ценой за половину (как в правилах
    /// SRD); мастер может выключить, тогда только то, чему задан выкуп.
    #[serde(default = "yes", rename = "buysAll")]
    pub buys_all: bool,
    /// Мастер разрешил торговать издалека; иначе — только рядом с торговцем.
    #[serde(default)]
    pub remote: bool,
    /// Покупки и продажи видны в хронике всем игрокам (мастеру — всегда).
    #[serde(default)]
    pub announce: bool,
}

impl Default for Shop {
    fn default() -> Self {
        Self {
            offers: Vec::new(),
            buys_all: true,
            remote: false,
            announce: false,
        }
    }
}

fn yes() -> bool {
    true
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
    /// Только у игрока: сундук открыт, но его герой далеко и не видит, что внутри.
    #[serde(default)]
    pub unseen: bool,
    /// Замок; нет — обычный (СЛ 15).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub lock: Option<Lock>,
}

/// Замок сундука или двери.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export, export_to = "dnd5e/")]
pub struct Lock {
    /// Сложность вскрытия; у игроков — 0: её знает только мастер.
    pub dc: u8,
    /// В замке отравленная игла (SRD 5.2.1).
    pub needle: bool,
    /// Герои нашли иглу.
    pub found: bool,
}

impl Default for Lock {
    fn default() -> Self {
        Self {
            dc: 15,
            needle: false,
            found: false,
        }
    }
}

impl Lock {
    /// Что о замке знают игроки: только найденную иглу.
    pub fn for_players(self) -> Self {
        Self {
            dc: 0,
            needle: self.found,
            found: self.found,
        }
    }
}

/// Что заперто.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", content = "id", rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub enum LockTarget {
    Chest(String),
    Door(String),
}

/// Что герой делает с замком.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub enum LockTry {
    Pick,
    Break,
    /// Поискать ловушку.
    Look,
    Disarm,
}

/// Общая сумка группы.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export, export_to = "dnd5e/")]
pub struct Stash {
    pub items: Vec<InventoryItem>,
    pub coins: crate::sheet::Coins,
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
