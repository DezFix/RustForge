use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum ProgressAction {
    PreviewReward,
    FinishCombat {
        combat: String,
        awards: Vec<XpAward>,
    },
    Rest {
        kind_of_rest: RestKind,
        heroes: Vec<RestTarget>,
    },
    SpendResource {
        hero: String,
        resource: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum RestKind {
    Short,
    Long,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RestTarget {
    pub hero: String,
    pub dice: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct XpAward {
    pub hero: String,
    pub xp: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DefeatedFoe {
    pub name: String,
    pub xp: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CombatReward {
    pub combat: String,
    pub scene_id: String,
    pub foes: Vec<DefeatedFoe>,
    pub awards: Vec<XpAward>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ResourcePool {
    pub id: String,
    pub name: String,
    pub max: u8,
    pub remaining: u8,
    pub recover_short: u8,
}
