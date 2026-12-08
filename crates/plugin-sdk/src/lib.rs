//! Набор для авторов плагинов RustForge.
//!
//! Серверная часть плагина — крейт Rust с `crate-type = ["cdylib", "rlib"]`,
//! который реализует [`Plugin`] и вызывает [`export_plugin!`]. Собранный
//! `wasm32-unknown-unknown` модуль кладётся в папку плагина как `plugin.wasm`.
//!
//! Плагин не получает ни файлов, ни сети. Ядро вызывает хуки в свежем
//! экземпляре с лимитом памяти и времени и выполняет только те эффекты,
//! на которые у плагина есть права (`permissions` в `module.json`).

use serde::{Deserialize, Serialize};
pub use serde_json::{self, Value, json};

/// Версия интерфейса плагинов (`rf_abi_version`). Отличается от версий
/// интерфейса систем, чтобы плагин нельзя было подсунуть вместо системы.
pub const PLUGIN_ABI_VERSION: u32 = 1001;

/// Вызов ядра.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "hook",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Call {
    /// Мастер нажал кнопку плагина и заполнил форму.
    Command {
        ctx: Ctx,
        command: String,
        args: Value,
    },
    /// В летописи появилось открытое сообщение (нужно право `chat`).
    Chat { ctx: Ctx, entry: Value },
}

/// Что знает плагин о мире. Скрытого здесь нет.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Ctx {
    /// id системы мира.
    pub system: String,
    pub campaigns: Vec<CampaignRef>,
    /// Параметры плагина.
    pub settings: serde_json::Map<String, Value>,
    /// Случайное зерно вызова.
    pub seed: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CampaignRef {
    pub id: String,
    pub name: String,
}

/// Ответ плагина.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Reply {
    Ok(Value),
    Err(String),
}

/// Что сделать ядру. Каждый эффект требует права.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Effect {
    /// Сообщение в летопись от имени плагина (право `chat`).
    Chat { text: String },
    /// Новая тактическая сцена (право `scenes`).
    CreateScene(NewScene),
    /// Событие клиентским скриптам плагина у всех за столом.
    Client { event: Value },
    /// Предпросмотр в форме кнопки плагина (только тому, кто нажал).
    Preview(Preview),
}

/// Предпросмотр результата команды: картинка и точки выбора на ней.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    /// PNG в base64.
    pub png: String,
    pub width: u32,
    pub height: u32,
    /// Точки на картинке: щелчок ставит значение поля формы.
    #[serde(default)]
    pub spots: Vec<PreviewSpot>,
    /// Подпись под картинкой.
    #[serde(default)]
    pub note: String,
}

/// Точка выбора на предпросмотре (координаты — доли ширины и высоты).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewSpot {
    pub field: String,
    pub value: Value,
    pub x: f32,
    pub y: f32,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewScene {
    pub campaign_id: String,
    pub name: String,
    /// Размер клетки в пикселях карты.
    pub cell: u32,
    pub cols: u32,
    pub rows: u32,
    /// Включить зрение и туман.
    #[serde(default)]
    pub vision: bool,
    #[serde(default)]
    pub walls: Vec<NewWall>,
    #[serde(default)]
    pub map: Option<NewMap>,
    /// Источники света (факелы).
    #[serde(default)]
    pub lights: Vec<NewLight>,
    /// Картинки, на которые ссылаются объекты.
    #[serde(default)]
    pub images: Vec<NewImage>,
    /// Объекты на карте (картинки, у системы — сундуки).
    #[serde(default)]
    pub objects: Vec<NewObject>,
    /// Клетки, открытые от тумана сразу (комната входа).
    #[serde(default)]
    pub reveal: Vec<[u32; 2]>,
}

/// Источник света в пикселях карты.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewLight {
    pub x: f32,
    pub y: f32,
    /// Яркий и тусклый свет, футы.
    pub bright: u16,
    pub dim: u16,
    pub color: String,
    #[serde(default)]
    pub flame: bool,
}

/// Картинка из пакета плагина: base64 и расширение (`png`, `webp`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewImage {
    pub key: String,
    pub data: String,
    pub ext: String,
}

/// Объект на карте в пикселях; `image` — ключ из `images` (пусто — без
/// картинки), `system` — данные игровой системы (у D&D — сундук).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewObject {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    #[serde(default)]
    pub image: String,
    #[serde(default)]
    pub system: serde_json::Map<String, Value>,
}

/// Стена в пикселях карты; `door` — дверь.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NewWall {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
    #[serde(default)]
    pub door: bool,
    /// Тайная дверь: игроки видят стену, пока её не найдут.
    #[serde(default)]
    pub secret: bool,
}

/// Картинка карты: PNG в base64 и её размер на доске.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewMap {
    pub png: String,
    pub width: u32,
    pub height: u32,
}

/// Серверная часть плагина.
pub trait Plugin {
    fn command(&self, ctx: &Ctx, command: &str, args: &Value) -> Result<Vec<Effect>, String>;

    fn chat(&self, _ctx: &Ctx, _entry: &Value) -> Result<Vec<Effect>, String> {
        Ok(Vec::new())
    }
}

/// Выполнить вызов ядра. Его вызывает код, который создаёт [`export_plugin!`].
pub fn dispatch<P: Plugin>(plugin: &P, input: &[u8]) -> Vec<u8> {
    let result = match serde_json::from_slice::<Call>(input) {
        Err(e) => Err(format!("Непонятный вызов: {e}")),
        Ok(Call::Command { ctx, command, args }) => plugin.command(&ctx, &command, &args),
        Ok(Call::Chat { ctx, entry }) => plugin.chat(&ctx, &entry),
    };
    let reply = match result.and_then(|e| serde_json::to_value(e).map_err(|e| e.to_string())) {
        Ok(v) => Reply::Ok(v),
        Err(e) => Reply::Err(e),
    };
    serde_json::to_vec(&reply).unwrap_or_else(|_| br#"{"err":"serialize"}"#.to_vec())
}

#[doc(hidden)]
pub fn __alloc(len: u32) -> u32 {
    let mut buf = Vec::<u8>::with_capacity(len as usize);
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr as usize as u32
}

#[doc(hidden)]
pub fn __leak(out: Vec<u8>) -> u64 {
    let out = out.into_boxed_slice();
    let len = out.len() as u64;
    let ptr = Box::into_raw(out) as *mut u8 as usize as u64;
    ((ptr & 0xffff_ffff) << 32) | len
}

/// Экспортировать плагин в `plugin.wasm`: `rf_abi_version`, `rf_alloc`, `rf_call`.
#[macro_export]
macro_rules! export_plugin {
    ($plugin:expr) => {
        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        pub extern "C" fn rf_abi_version() -> u32 {
            $crate::PLUGIN_ABI_VERSION
        }

        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        pub extern "C" fn rf_alloc(len: u32) -> u32 {
            $crate::__alloc(len)
        }

        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        pub extern "C" fn rf_call(ptr: u32, len: u32) -> u64 {
            // SAFETY: ядро записало запрос длиной `len` в буфер из `rf_alloc`.
            let input =
                unsafe { ::core::slice::from_raw_parts(ptr as usize as *const u8, len as usize) };
            $crate::__leak($crate::dispatch(&$plugin, input))
        }
    };
}
