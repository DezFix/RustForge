//! Безопасность за столом: «границы и вуали». Кто добавил тему, не хранится
//! и никому не отправляется; то же с X-картой (`ClientMsg::XCard`).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum BoundaryKind {
    /// Граница: в игре этого не бывает.
    Line,
    /// Вуаль: только за кадром.
    Veil,
}

/// Тема, о которой договорились за столом.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Boundary {
    pub id: String,
    pub kind: BoundaryKind,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum BoundaryAction {
    /// Добавить тему: любой участник, без имени.
    Add { text: String, level: BoundaryKind },
    /// Убрать тему (мастер).
    Remove { id: String },
}
