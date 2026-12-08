//! Таблицы случайных результатов: мастер бросает таблицу, результат — в чат.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Таблица случайных результатов мира.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RollTable {
    pub id: String,
    pub name: String,
    /// Формула броска: `1d8`, `2d6`, `1d100`.
    pub formula: String,
    pub rows: Vec<TableRow>,
    /// Папка в каталоге таблиц.
    #[serde(default)]
    pub folder: Option<String>,
}

/// Строка таблицы: результат при выпадении от `from` до `to` включительно.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TableRow {
    pub from: i32,
    pub to: i32,
    pub text: String,
}

/// Таблица, как её присылает мастер.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RollTableDraft {
    pub name: String,
    pub formula: String,
    pub rows: Vec<TableRow>,
}

impl RollTable {
    /// Строка таблицы для выпавшего числа.
    pub fn row(&self, total: i32) -> Option<&TableRow> {
        self.rows.iter().find(|r| (r.from..=r.to).contains(&total))
    }
}
