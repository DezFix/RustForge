//! Подготовка и ведение кампании: показ выбранным игрокам, сохранённые
//! встречи, задания, общие заметки группы и итоги сессии.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::TokenDraft;
use crate::wiki::Article;

/// Показанное мастером и оставленное в журнале игрока: картинка или статья
/// ровно в том виде, в каком её показали.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Handout {
    pub id: String,
    pub title: String,
    /// Кому оставлено (пусто — всем). Игрокам список адресатов не уходит.
    #[serde(default)]
    pub to: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub asset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub article: Option<Box<Article>>,
}

/// Сохранённая встреча: кто в ней и, если её сняли с карты, где стоял.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Encounter {
    pub id: String,
    pub name: String,
    /// Сцена, для которой встреча готовилась.
    #[serde(default)]
    pub scene: Option<String>,
    /// Места токенов — настоящие клетки сцены (сохранено с карты).
    #[serde(default)]
    pub spots: bool,
    pub tokens: Vec<TokenDraft>,
}

/// Встреча, как её присылает мастер.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EncounterDraft {
    pub name: String,
    #[serde(default)]
    pub scene: Option<String>,
    #[serde(default)]
    pub spots: bool,
    pub tokens: Vec<TokenDraft>,
}

/// Цель задания.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct QuestGoal {
    pub id: String,
    pub text: String,
    /// Игроки видят цель. Закрытые цели им не отправляются.
    #[serde(default)]
    pub open: bool,
    #[serde(default)]
    pub done: bool,
}

/// Задание. Игрокам уходит, только когда открыта хотя бы одна цель или
/// награда, и только с открытым.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Quest {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub goals: Vec<QuestGoal>,
    /// Награда в данных системы (у D&D — монеты и опыт); ядро внутрь не смотрит.
    #[serde(default)]
    #[ts(type = "unknown")]
    pub reward: serde_json::Value,
    /// Награда словами: «200 зм, 450 опыта».
    #[serde(default)]
    pub reward_text: String,
    /// Игроки знают награду.
    #[serde(default)]
    pub reward_open: bool,
    /// Выполнено, награда выдана.
    #[serde(default)]
    pub done: bool,
}

/// Задание, как его присылает мастер.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct QuestDraft {
    pub name: String,
    #[serde(default)]
    pub goals: Vec<QuestGoal>,
    #[serde(default)]
    #[ts(type = "unknown")]
    pub reward: serde_json::Value,
    #[serde(default)]
    pub reward_open: bool,
    #[serde(default)]
    pub done: bool,
}

/// Кто сейчас пишет в заметках группы.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NotesWriter {
    pub id: String,
    pub name: String,
}

/// Общая страница «Заметки группы»: пишут все, но по одному.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PartyNotes {
    pub text: String,
    /// Чья последняя правка и когда (мс с начала эпохи; 0 — ещё никто не писал).
    pub by: String,
    #[ts(type = "number")]
    pub at: i64,
    #[serde(default)]
    pub writer: Option<NotesWriter>,
}

/// Прежняя версия заметок группы.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NotesVersion {
    #[serde(default)]
    pub id: u32,
    pub text: String,
    pub by: String,
    #[ts(type = "number")]
    pub at: i64,
}

/// Итоги сессии: черновик мастера.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SessionRecap {
    pub number: u32,
    /// Начало сессии, мс с начала эпохи.
    #[ts(type = "number")]
    pub since: i64,
    pub text: String,
    /// Мастер правил текст: сам он больше не пересобирается.
    pub edited: bool,
    /// Статья журнала, если итоги уже опубликованы.
    #[serde(default)]
    pub article: Option<String>,
    /// Прошлая сессия осталась без итогов: когда она началась.
    #[serde(default)]
    #[ts(type = "number | null")]
    pub unpublished: Option<i64>,
}

/// Чем закончился бой.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FightEnd {
    Won,
    Lost,
    Stopped,
}

/// Событие сессии для итогов. Живёт только у мастера и клиентам не уходит.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SessionEvent {
    Fight {
        name: String,
        rounds: u32,
        end: FightEnd,
    },
    Xp {
        hero: String,
        amount: u32,
    },
    /// Добыча; у монет `coin` — «45 зм» вместо «зм ×45».
    Loot {
        name: String,
        count: u32,
        #[serde(default)]
        coin: bool,
    },
    Level {
        hero: String,
        level: u8,
    },
    /// Цель задания выполнена (`goal`) или задание закончено.
    Quest {
        quest: String,
        #[serde(default)]
        goal: Option<String>,
        name: String,
        text: String,
    },
    /// Прошло время кампании.
    Time {
        minutes: u32,
    },
}
