//! Механизмы на карте: рычаг, кнопка и нажимная плита. Механизм стоит в
//! клетке сцены и связан с дверями и светом. Что делает каждая связь при
//! включении и выключении, задаёт мастер; связи игрокам не отправляются.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Сколько связей может быть у одного механизма.
pub const MAX_LINKS: usize = 16;

/// Вид механизма.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum MechanismKind {
    /// Держит положение: каждое нажатие переключает «вкл» и «выкл».
    #[default]
    Lever,
    /// Срабатывает при нажатии и сразу возвращается: только действия «вкл».
    Button,
    /// Включена, пока на ней стоит токен; герой её не нажимает.
    Plate,
}

/// Что сделать с целью связи. Для двери «вкл» — открыть, для света — зажечь.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum LinkAction {
    /// Ничего не делать.
    #[default]
    Nothing,
    /// Открыть дверь или зажечь свет.
    On,
    /// Закрыть дверь или погасить свет.
    Off,
    /// Переключить.
    Toggle,
}

/// Цель связи.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum LinkTarget {
    /// Дверь (id стены с дверью).
    Door { id: String },
    /// Источник света.
    Light { id: String },
    /// Ловушка (id заметки-ловушки): «вкл» срабатывает на того, кто задействовал механизм.
    Trap { id: String },
}

/// Связь механизма с дверью или светом.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MechanismLink {
    pub target: LinkTarget,
    /// Что сделать при включении (у кнопки — при нажатии).
    #[serde(default)]
    pub on: LinkAction,
    /// Что сделать при выключении.
    #[serde(default)]
    pub off: LinkAction,
}

/// Механизм на сцене.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Mechanism {
    pub id: String,
    pub kind: MechanismKind,
    /// Клетка, где стоит механизм.
    pub col: i32,
    pub row: i32,
    /// Подпись для мастера и игроков («Рычаг у ворот»); пусто — по виду.
    #[serde(default)]
    pub label: String,
    /// Включён: рычаг повёрнут, на плите стоят.
    #[serde(default)]
    pub on: bool,
    /// Скрытый механизм игрокам не отправляется (тайная плита).
    #[serde(default)]
    pub hidden: bool,
    /// Связи (игрокам — пусто).
    #[serde(default)]
    pub links: Vec<MechanismLink>,
}

/// Поля механизма, которые задаёт мастер.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MechanismDraft {
    pub kind: MechanismKind,
    pub col: i32,
    pub row: i32,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub links: Vec<MechanismLink>,
}

impl Mechanism {
    /// Подпись для людей: заданная мастером или по виду.
    pub fn title(&self) -> String {
        if !self.label.trim().is_empty() {
            return self.label.trim().to_owned();
        }
        match self.kind {
            MechanismKind::Lever => "Рычаг",
            MechanismKind::Button => "Кнопка",
            MechanismKind::Plate => "Нажимная плита",
        }
        .to_owned()
    }

    /// Что видит игрок: механизм без связей.
    pub fn public(&self) -> Self {
        Self {
            links: Vec::new(),
            ..self.clone()
        }
    }
}

/// Итог проверки связей мастером.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MechanismCheck {
    pub id: String,
    /// Что случится при включении и выключении, по строке на связь.
    pub lines: Vec<String>,
    /// Связи, которые никуда не ведут (цель удалена или не на этой сцене).
    pub broken: Vec<String>,
}
