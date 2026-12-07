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
        "Мёртв"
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
    #[serde(default)]
    pub id: String,
    pub scene_id: String,
    pub round: u32,
    /// Токен, чей сейчас ход (`None` — ход того, кого получатель не видит).
    pub turn: Option<String>,
    #[serde(default)]
    pub death_save_available: bool,
    /// По убыванию инициативы.
    pub order: Vec<Combatant>,
}

/// Доступное перемещение. Получают только мастер и владелец токена.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MovementView {
    pub scene_id: String,
    pub token: String,
    pub origin: [i32; 2],
    pub cells: Vec<[i32; 2]>,
    pub remaining: u16,
    pub limit: u16,
    pub dashed: bool,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", content = "id", rename_all = "camelCase")]
#[ts(export)]
pub enum AttackChoice {
    Weapon(u8),
    Spell(String),
    Monster(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum BattleAction {
    Attack {
        source: String,
        target: String,
        attack: AttackChoice,
    },
    Area {
        source: String,
        spell: String,
        placement: PlacedArea,
    },
    PreviewArea {
        source: String,
        spell: String,
        placement: PlacedArea,
        request: u32,
    },
    ApplyHit {
        entry: u32,
    },
    Effect {
        token: String,
        condition: String,
        rounds: u16,
    },
    EndConcentration {
        token: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TimedEffect {
    pub condition: String,
    pub until_round: u32,
    pub source: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Concentration {
    pub spell: String,
    pub until_round: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StrikeOutcome {
    pub scene_id: String,
    pub source: String,
    pub target: String,
    pub label: String,
    pub roll: crate::RollResult,
    pub hit: bool,
    pub critical: bool,
    pub damage: Option<u16>,
    pub applied: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BattleVisual {
    pub from: [f32; 2],
    pub to: [f32; 2],
    pub area: Option<PlacedArea>,
    pub marks: Vec<BattleMark>,
    #[serde(default)]
    pub blocked: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BattleMark {
    pub point: [f32; 2],
    /// Попадание атаки или провал спасброска.
    pub hit: bool,
}
