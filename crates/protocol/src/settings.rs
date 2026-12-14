//! Параметры мира и генератор подземелий: что видит интерфейс и какие
//! намерения шлёт мастер.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// Значения параметров мира по разделам.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SettingValues {
    /// Раздел (`core`) → ключ → значение.
    #[ts(type = "Record<string, Record<string, unknown>>")]
    pub values: std::collections::BTreeMap<String, std::collections::BTreeMap<String, Value>>,
}

impl SettingValues {
    pub fn get(&self, scope: &str, key: &str) -> Option<&Value> {
        self.values.get(scope).and_then(|s| s.get(key))
    }
}

/// Что мастер выбрал в форме генератора подземелий.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DungeonArgs {
    /// Название сцены (пусто — «Подземелье»).
    #[serde(default)]
    pub name: String,
    /// Код карты: одинаковый код и число комнат дают одну карту.
    /// `None` — случайный.
    #[serde(default)]
    pub seed: Option<u32>,
    pub rooms: u8,
    pub torches: bool,
    pub chests: bool,
    /// Одна-две тайные комнаты за тайными дверями.
    pub secrets: bool,
    /// Номер комнаты входа.
    pub entrance: u32,
    /// Кампания новой сцены (`None` — первая).
    #[serde(default)]
    pub campaign: Option<String>,
}

/// Предпросмотр подземелья для формы мастера.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DungeonPreview {
    /// PNG в base64.
    pub png: String,
    pub width: u32,
    pub height: u32,
    /// Центры комнат (доли ширины и высоты): щелчок выбирает вход.
    pub rooms: Vec<RoomSpot>,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RoomSpot {
    pub index: u32,
    pub x: f32,
    pub y: f32,
}
