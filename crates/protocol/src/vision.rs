//! Туман войны, стены и двери, свет и зрение токенов (этап 6).
//!
//! Координаты стен и источников света — пиксели сцены, радиусы света и
//! тёмного зрения — футы (как в правилах). Что видят игроки, считает сервер
//! и присылает готовым ([`VisionView`]); стены игрокам не отправляются.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Что задерживает стена.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WallBlocks {
    pub movement: bool,
    pub sight: bool,
    pub light: bool,
    pub sound: bool,
}

impl Default for WallBlocks {
    /// Обычная стена задерживает всё.
    fn default() -> Self {
        Self {
            movement: true,
            sight: true,
            light: true,
            sound: true,
        }
    }
}

/// Дверь в стене. Открытая дверь ничего не задерживает.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Door {
    pub open: bool,
    /// Запертую дверь может открыть мастер.
    pub locked: bool,
    /// Тайная: пока её не нашли и не открыли, игроки получают глухую стену.
    #[serde(default)]
    pub secret: bool,
}

/// Отрезок стены (или дверь) на сцене.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Wall {
    pub id: String,
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
    pub blocks: WallBlocks,
    pub door: Option<Door>,
    /// Данные системы (у D&D — кто уже искал тайную дверь).
    /// В JSON лежат на одном уровне с полями ядра.
    #[serde(flatten)]
    #[ts(skip)]
    pub system: crate::SystemData,
}

/// Ключ данных системы на стене, который видят игроки; остальные — мастеру.
pub const KNOWN: &str = "known";

impl Wall {
    /// Что о стене знают игроки.
    pub fn for_players(&self) -> Wall {
        let mut wall = self.clone();
        wall.system.0.retain(|key, _| key == KNOWN);
        wall
    }

    /// Тайная дверь, которую игроки ещё не нашли.
    pub fn hidden_door(&self) -> bool {
        matches!(self.door, Some(Door { secret: true, .. }))
    }

    /// Что стена задерживает сейчас (открытая дверь — ничего).
    pub fn active(&self) -> Option<WallBlocks> {
        match self.door {
            Some(Door { open: true, .. }) => None,
            _ => Some(self.blocks),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WallDraft {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
    pub blocks: WallBlocks,
    pub door: Option<Door>,
}

/// Источник света на сцене (факел на стене, жаровня).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Light {
    pub id: String,
    pub x: f32,
    pub y: f32,
    /// Яркий свет, футы.
    pub bright: u16,
    /// Тусклый свет (дальше яркого), футы.
    pub dim: u16,
    /// Цвет, `#rrggbb`.
    pub color: String,
    /// Живой огонь (факел, свеча, костёр): свет мерцает.
    #[serde(default)]
    pub flame: bool,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub hidden: bool,
    /// Имя для мастера («Факел у входа»); пусто — «Свет N».
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LightDraft {
    pub x: f32,
    pub y: f32,
    pub bright: u16,
    pub dim: u16,
    pub color: String,
    #[serde(default)]
    pub flame: bool,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub hidden: bool,
    /// Имя для мастера («Факел у входа»); пусто — «Свет N».
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
}

/// Зрение и свет токена (футы). У токена героя тёмное зрение берётся и из листа.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TokenVision {
    pub darkvision: u16,
    #[serde(default)]
    pub truesight: u16,
    /// Свет, который токен несёт с собой (факел: 20 / 40).
    pub bright: u16,
    pub dim: u16,
    /// Несомый свет — живой огонь (свеча, факел): мерцает.
    #[serde(default)]
    pub flame: bool,
}

/// Освещение и туман сцены.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Lighting {
    /// Туман войны: игроки видят только открытые клетки.
    pub fog: bool,
    /// Токены игроков сами открывают туман там, куда смотрят (иначе — только мастер).
    #[serde(default = "yes")]
    pub scout: bool,
    /// Динамическое зрение: игроки видят только то, что видят их токены.
    pub vision: bool,
    /// Тьма сцены, 0…1. От 0.5 и выше без света и тёмного зрения ничего не видно.
    pub darkness: f32,
}

fn yes() -> bool {
    true
}

impl Default for Lighting {
    fn default() -> Self {
        Self {
            fog: false,
            scout: true,
            vision: false,
            darkness: 0.0,
        }
    }
}

impl Lighting {
    /// Темно настолько, что без света не видно.
    pub fn is_dark(&self) -> bool {
        self.darkness >= 0.5
    }
}

/// Что видят игроки на сцене — готовое для отрисовки.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct VisionView {
    /// Открытые клетки тумана `[col, row]`.
    pub revealed: Vec<[i32; 2]>,
    /// Глаза токенов игроков (только при динамическом зрении).
    pub eyes: Vec<Eye>,
    /// Освещённые области (игрокам — только там, где не туман).
    pub lights: Vec<LitArea>,
    /// Только интерактивные двери, которые игроки могут видеть.
    #[serde(default)]
    pub doors: Vec<Wall>,
    /// Память тумана: клетки, которые токены игроков уже видели (при динамическом зрении).
    #[serde(default)]
    pub explored: Vec<[i32; 2]>,
}

/// Откуда смотрит токен игрока и докуда ему не мешают стены.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Eye {
    pub x: f32,
    pub y: f32,
    /// Тёмное зрение, пиксели сцены.
    pub darkvision: f32,
    #[serde(default)]
    pub truesight: f32,
    /// Многоугольник видимости: x1, y1, x2, y2…
    pub poly: Vec<f32>,
    /// Чьи это глаза: клиент двигает обзор вместе с шагающим героем.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub token: Option<String>,
}

/// Освещённая область: источник, радиусы (пиксели) и многоугольник до стен.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LitArea {
    pub x: f32,
    pub y: f32,
    pub bright: f32,
    pub dim: f32,
    pub color: String,
    /// Мерцает ли свет (живой огонь).
    pub flame: bool,
    pub poly: Vec<f32>,
    /// Свет несёт токен: клиент двигает его вместе с шагающим героем.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub token: Option<String>,
}
