//! Плагины (модули): что видит интерфейс и какие намерения шлёт мастер.
//!
//! Плагин — папка в `modules/` с `module.json`. Серверная часть — WASM с
//! хуками, клиентская — скрипт в изолированном iframe. Плагин получает только
//! объявленные права ([`Permission`]).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// Что разрешено плагину.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Permission {
    /// Видеть карту: размер сцены, камеру, открытые токены, атмосферу.
    Board,
    /// Проигрывать звуки у игроков.
    Sound,
    /// Создавать сцены.
    Scenes,
    /// Читать открытые сообщения летописи и писать в неё.
    Chat,
    /// Вмешиваться в правила системы (хуки системы).
    Rules,
}

impl Permission {
    pub fn label(self) -> &'static str {
        match self {
            Self::Board => "доска",
            Self::Sound => "звук",
            Self::Scenes => "сцены",
            Self::Chat => "чат",
            Self::Rules => "правила",
        }
    }
}

/// Параметр плагина или системы в окне «Параметры».
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SettingDef {
    pub key: String,
    pub label: String,
    /// `bool`, `number`, `text` или `choice`; в форме кнопки ещё `campaign`
    /// (выбор кампании), `seed` (число с кнопкой «Другой вариант») и `pick`
    /// (значение выбирают щелчком по точке предпросмотра).
    #[serde(rename = "type")]
    #[ts(rename = "type")]
    pub kind: String,
    #[serde(default)]
    #[ts(type = "unknown")]
    pub default: Value,
    /// Варианты для `choice`: значение и подпись.
    #[serde(default)]
    pub options: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub max: Option<f64>,
}

/// Кнопка плагина в интерфейсе мастера: открывает форму и отправляет команду
/// серверной части плагина.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ToolDef {
    /// Команда серверной части.
    pub command: String,
    pub label: String,
    /// Где кнопка: `scenes` — шапка вкладки «Сцены».
    pub place: String,
    /// Заголовок формы (по умолчанию — подпись кнопки).
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub note: String,
    /// Поля формы. Поле `campaign` типа `campaign` — выбор кампании.
    #[serde(default)]
    pub fields: Vec<SettingDef>,
    /// Команда предпросмотра (пусто — без предпросмотра): форма шлёт её при
    /// каждой правке полей и показывает ответ до «Выполнить».
    #[serde(default)]
    pub preview: String,
}

/// Предпросмотр команды плагина для формы мастера.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PluginPreview {
    /// PNG в base64.
    pub png: String,
    pub width: u32,
    pub height: u32,
    pub spots: Vec<PreviewSpot>,
    pub note: String,
}

/// Точка выбора на предпросмотре: щелчок ставит полю `field` значение `value`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PreviewSpot {
    pub field: String,
    #[ts(type = "unknown")]
    pub value: Value,
    /// Доли ширины и высоты картинки.
    pub x: f32,
    pub y: f32,
    pub label: String,
}

/// Плагин глазами клиента.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PluginInfo {
    pub id: String,
    pub title: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    /// Системы, с которыми работает плагин; пусто — любая.
    #[serde(default)]
    pub systems: Vec<String>,
    /// Плагины, без которых этот не работает.
    #[serde(default)]
    pub requires: Vec<String>,
    pub permissions: Vec<Permission>,
    #[serde(default)]
    pub settings: Vec<SettingDef>,
    #[serde(default)]
    pub tools: Vec<ToolDef>,
    /// Есть клиентский скрипт (`/plugins/<id>/<client>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub client: Option<String>,
    /// Включён в этом мире.
    pub enabled: bool,
    /// Почему плагин нельзя включить или он остановлен (несовместим, нет
    /// зависимости, упал). `None` — всё в порядке.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub problem: Option<String>,
}

/// Значения параметров мира: ядро, система и каждый плагин.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SettingValues {
    /// Раздел (`core`, `system` или id плагина) → ключ → значение.
    #[ts(type = "Record<string, Record<string, unknown>>")]
    pub values: std::collections::BTreeMap<String, std::collections::BTreeMap<String, Value>>,
}

impl SettingValues {
    pub fn get(&self, scope: &str, key: &str) -> Option<&Value> {
        self.values.get(scope).and_then(|s| s.get(key))
    }
}

/// Намерение мастера о плагинах.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum PluginAction {
    /// Включить или выключить плагины в этом мире (окно «Управление модулями»).
    SetEnabled { enabled: Vec<String> },
    /// Изменить параметр (`scope` — `core`, `system` или id плагина).
    SetSetting {
        scope: String,
        key: String,
        #[ts(type = "unknown")]
        value: Value,
    },
    /// Команда серверной части плагина (кнопка плагина).
    Command {
        plugin: String,
        command: String,
        #[ts(type = "unknown")]
        args: Value,
    },
}

/// Установленный модуль на главной мастера (вкладка «Модули»).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ModuleEntry {
    pub id: String,
    pub title: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub systems: Vec<String>,
    #[serde(default)]
    pub permissions: Vec<Permission>,
    /// Пришёл с приложением (удалить нельзя).
    pub builtin: bool,
    /// Почему пакет не загрузился.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub problem: Option<String>,
}
