//! Бой: инициатива, хиты и состояния токенов, урон из летописи, шаблоны областей.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::wiki::AreaShape;

/// Хиты токена.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TokenHp {
    pub current: u16,
    pub max: u16,
    #[serde(default)]
    pub temp: u16,
}

/// Хиты словом — для игроков, которым точные хиты врага не положены.
pub fn health_word(hp: &TokenHp) -> &'static str {
    if hp.max == 0 || hp.current >= hp.max {
        "невредим"
    } else if hp.current == 0 {
        "повержен"
    } else if u32::from(hp.current) * 2 > u32::from(hp.max) {
        "ранен"
    } else if u32::from(hp.current) * 4 > u32::from(hp.max) {
        "тяжело ранен"
    } else {
        "при смерти"
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
#[ts(export)]
pub enum HpChange {
    /// Урон: сначала снимаются временные хиты.
    Damage(u16),
    Heal(u16),
    SetTemp(u16),
    SetMax(u16),
}

/// Что делает бросок, если его «Применить».
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum RollEffect {
    Damage,
    Healing,
}

/// Как применить бросок: целиком, половину (успешный спасбросок), вдвое (уязвимость).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ApplyMode {
    Full,
    Half,
    Double,
}

/// Участник боя.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Combatant {
    pub token: String,
    pub initiative: i32,
}

/// Бой глазами получателя.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CombatView {
    pub scene_id: String,
    pub round: u32,
    /// Токен, чей сейчас ход (`None` — ход того, кого получатель не видит).
    pub turn: Option<String>,
    /// По убыванию инициативы.
    pub order: Vec<Combatant>,
}

/// Шаблон области заклинания на карте; координаты — пиксели сцены.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlacedArea {
    pub shape: AreaShape,
    pub feet: u16,
    pub label: String,
    /// Точка начала (центр сферы и куба).
    pub x: f32,
    pub y: f32,
    /// Направление (для конуса и линии) — точка, куда смотрит шаблон.
    pub tx: f32,
    pub ty: f32,
}
