//! Зоны на карте: переход (лестница, люк, портал) и событие, которое
//! срабатывает на вошедшего, вышедшего или начавшего в зоне ход. Куда ведёт
//! переход и что делает событие, игрокам не отправляется; скрытые зоны им не
//! отправляются совсем.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::mechanism::LinkAction;

/// Сколько зон может быть на сцене.
pub const MAX_ZONES: usize = 200;
/// Сколько действий может быть у одной зоны.
pub const MAX_ACTS: usize = 12;

/// Точка сцены, куда ведёт переход.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ZoneSpot {
    pub scene_id: String,
    pub col: i32,
    pub row: i32,
}

/// Кто проходит через переход.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PassageWho {
    /// Тот, кто встал в зону.
    #[default]
    One,
    /// Все герои игроков на сцене.
    Party,
    /// Каждый раз решает мастер.
    Ask,
}

/// Когда срабатывает событие.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ZoneWhen {
    #[default]
    Enter,
    Leave,
    /// Токен начал в зоне свой ход.
    Turn,
}

/// На кого срабатывает событие.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ZoneWhom {
    /// На токены игроков.
    #[default]
    Heroes,
    Any,
    /// На токены мастера.
    Foes,
}

/// Кто прочитает текст.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ZoneReader {
    /// Игрок, чей токен задел зону.
    #[default]
    Walker,
    Everyone,
    Master,
}

/// Одно действие события.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum ZoneAct {
    /// Запись в летописи.
    Text {
        text: String,
        #[serde(default)]
        to: ZoneReader,
    },
    /// Звук медиатеки, один раз — всем, кто на этой сцене.
    Sound {
        asset: String,
        #[serde(default)]
        name: String,
        /// Громкость, 0–100.
        volume: u8,
    },
    /// Источники света: «вкл» — зажечь.
    Light { ids: Vec<String>, set: LinkAction },
    /// Двери: «вкл» — открыть.
    Door { ids: Vec<String>, set: LinkAction },
    /// Действие системы (у D&D — проверка или урон); ядро внутрь не смотрит.
    Rule {
        #[ts(type = "unknown")]
        rule: serde_json::Value,
    },
}

/// Что это за зона.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum ZoneKind {
    Passage {
        /// Куда ведёт; `None` — мастер ещё не выбрал.
        #[serde(default)]
        to: Option<ZoneSpot>,
        #[serde(default)]
        who: PassageWho,
    },
    Event {
        #[serde(default)]
        when: ZoneWhen,
        #[serde(default)]
        whom: ZoneWhom,
        /// Сработать один раз и замолчать.
        #[serde(default)]
        once: bool,
        #[serde(default)]
        acts: Vec<ZoneAct>,
    },
}

/// Зона: прямоугольник клеток сцены.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Zone {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub col: i32,
    pub row: i32,
    pub w: i32,
    pub h: i32,
    /// Не показывать игрокам.
    #[serde(default)]
    pub hidden: bool,
    /// Выключена мастером: не срабатывает.
    #[serde(default)]
    pub off: bool,
    /// Событие «один раз» уже случилось.
    #[serde(default)]
    pub spent: bool,
    /// Парный переход на другом конце.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub pair: Option<String>,
    pub what: ZoneKind,
}

/// Зона, как её задаёт мастер.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ZoneDraft {
    #[serde(default)]
    pub name: String,
    pub col: i32,
    pub row: i32,
    pub w: i32,
    pub h: i32,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub off: bool,
    /// Обратный переход на другом конце: создать или убрать.
    #[serde(default)]
    pub back: bool,
    pub what: ZoneKind,
}

/// Ответ на «Проверить»: что произойдёт и чего не хватает.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ZoneCheck {
    pub id: String,
    pub lines: Vec<String>,
    pub broken: Vec<String>,
}

/// Карточка «Спуститься / Остаться» тому, кто дошёл до перехода.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PassageCard {
    pub zone: String,
    pub token: String,
    /// Имя токена.
    pub who: String,
    /// Название перехода.
    pub title: String,
    /// Название места, куда он ведёт.
    pub to: String,
    /// Пройдёт один, все или решит мастер. В бою каждый идёт сам.
    pub mode: PassageWho,
}

impl Zone {
    /// Задевает ли зону токен шириной `size`, стоящий в клетке.
    pub fn touches(&self, [col, row]: [i32; 2], size: i32) -> bool {
        col < self.col + self.w
            && self.col < col + size
            && row < self.row + self.h
            && self.row < row + size
    }

    pub fn cells(&self) -> impl Iterator<Item = [i32; 2]> + '_ {
        (self.col..self.col + self.w)
            .flat_map(move |col| (self.row..self.row + self.h).map(move |row| [col, row]))
    }

    pub fn title(&self) -> String {
        match (self.name.trim(), &self.what) {
            ("", ZoneKind::Passage { .. }) => "Переход".into(),
            ("", ZoneKind::Event { .. }) => "Зона".into(),
            (name, _) => name.into(),
        }
    }

    /// Для игроков — без цели, условий и действий.
    pub fn public(&self) -> Self {
        Self {
            spent: false,
            pair: None,
            what: match self.what {
                ZoneKind::Passage { .. } => ZoneKind::Passage {
                    to: None,
                    who: PassageWho::One,
                },
                ZoneKind::Event { .. } => ZoneKind::Event {
                    when: ZoneWhen::Enter,
                    whom: ZoneWhom::Heroes,
                    once: false,
                    acts: Vec::new(),
                },
            },
            ..self.clone()
        }
    }
}
