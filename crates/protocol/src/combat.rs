//! Бой: инициатива, хиты и состояния токенов, урон из летописи, шаблоны областей.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::wiki::AreaShape;

/// Значение ресурса токена (хиты, мана, броня): сейчас, максимум и временный запас.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ResourceValue {
    pub current: u16,
    pub max: u16,
    #[serde(default)]
    pub temp: u16,
}

/// Хиты — один из ресурсов системы (так их называют системы с хитами).
pub type TokenHp = ResourceValue;

/// Ресурс, который система показывает полосой на токене.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ResourceDef {
    pub id: String,
    pub label: String,
    /// Цвет полосы `#rrggbb`.
    pub color: String,
}

/// Сколько полос показывает токен.
pub const MAX_BARS: usize = 2;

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
    /// Что осталось на ход у текущего участника (мастеру — всегда, игрокам —
    /// у героев и своих токенов).
    #[serde(default)]
    pub resources: Vec<TurnResource>,
    /// Кто-то решает, использовать ли реакцию: ход пока не идёт дальше.
    #[serde(default)]
    pub waiting: bool,
    /// Кто сейчас двигается вне очереди (реакцией).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub loose: Option<String>,
    /// Ход закончен, но ещё не передан: кто-то вмешивается между ходами.
    #[serde(default)]
    pub passing: bool,
    /// Участники, ушедшие на другую сцену: их токенов у получателя нет.
    #[serde(default)]
    pub away: Vec<AwayToken>,
}

/// Участник боя на другой сцене.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AwayToken {
    pub token: String,
    pub name: String,
    /// Название сцены, где он сейчас.
    pub scene: String,
}

/// Бой ждёт решения участника: использовать ли реакцию. Получают только
/// мастер и владелец токена.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CombatPrompt {
    pub id: String,
    /// Чей токен решает.
    pub token: String,
    pub name: String,
    /// Кто вызвал реакцию («Скелет») и что случилось («уходит…»).
    pub who: String,
    pub text: String,
    /// Заголовок карточки и подпись отказа; `None` — «Реакция», «Пропустить».
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub pass: Option<String>,
    /// Своя карточка системы (у 5e — `legendary`); `None` — обычные кнопки.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub kind: Option<String>,
    pub options: Vec<PromptOption>,
    /// Сколько секунд осталось и сколько давалось; `None` — без таймера.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub seconds: Option<u16>,
    #[serde(default)]
    pub total: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PromptOption {
    pub id: String,
    pub label: String,
}

/// Отказ от реакции: этот ответ есть всегда, его же даёт таймер.
pub const PROMPT_PASS: &str = "pass";

/// Ресурс хода, который объявляет система: у 5e — действие, бонусное
/// действие, реакция, движение. Ядро восстанавливает ресурс в начале хода
/// участника и отклоняет намерение, если ресурса не осталось.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TurnResource {
    pub id: String,
    /// Подпись для людей («действие»).
    pub label: String,
    /// Сколько даётся на ход.
    pub max: u16,
    /// Сколько осталось.
    pub left: u16,
    /// Единица измерения («фт»); пусто — штуки.
    #[serde(default)]
    pub unit: String,
    /// Можно тратить и не в свой ход (реакция).
    #[serde(default)]
    pub anytime: bool,
    /// Это движение: его тратит перемещение по карте.
    #[serde(default)]
    pub movement: bool,
}

impl TurnResource {
    /// Ресурс на ход: `amount` штук (или футов), всё доступно.
    pub fn new(id: &str, label: &str, amount: u16) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            max: amount,
            left: amount,
            unit: String::new(),
            anytime: false,
            movement: false,
        }
    }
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
    /// Ещё центры той же фигуры: заклинание из нескольких областей
    /// («Огненная буря» — до десяти кубов, «Метеоритный дождь» — четыре сферы).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub more: Option<Vec<[f32; 2]>>,
    /// Излучение (2024): токен, вокруг которого область; `feet` — от края
    /// существа, область движется вместе с ним.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub follow: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TimedEffect {
    pub condition: String,
    pub until_round: u32,
    pub source: Option<String>,
    /// Временные хиты принадлежат эффекту и пропадают вместе с ним
    /// (например, облик, дающий свои хиты).
    #[serde(default)]
    pub drops_temp_hp: bool,
    /// Заклинание, от которого эффект: потеря концентрации на другом
    /// заклинании его не снимает.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub spell: Option<String>,
    /// Круг ячейки заклинания (0 — не заклинание или не важен): у «Магического
    /// оружия» от него зависит бонус.
    #[serde(default)]
    pub circle: u8,
}

/// Чем область длительного эффекта влияет на стол. Ядро учитывает только
/// эти свойства и не знает, какое заклинание или умение их создало.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AreaTraits {
    /// Труднопроходимая местность: клетка стоит вдвое больше движения.
    #[serde(default)]
    pub difficult: bool,
    /// Сильно заслоняет обзор: сквозь область не видно.
    #[serde(default)]
    pub obscures: bool,
    /// Истинное зрение видит сквозь заслон (магическая тьма).
    #[serde(default)]
    pub truesight_pierces: bool,
    /// Внутри не слышно звуков.
    #[serde(default)]
    pub silences: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Concentration {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub area: Option<PlacedArea>,
    /// Свойства области; без области не действуют.
    #[serde(default)]
    pub traits: AreaTraits,
    pub spell: String,
    pub until_round: u32,
    /// Сила эффекта (у D&D — круг ячейки): от неё зависит урон области.
    #[serde(default)]
    pub level: u8,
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
