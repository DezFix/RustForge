//! Игровые системы RustForge: пакеты систем (папка или ZIP с `system.json`
//! и `rules.wasm`), песочница для правил и выбор системы для мира.

#[doc(hidden)]
pub mod dev;
mod missing;
pub mod package;
pub mod plugin;
pub mod registry;
pub mod rpc_system;
pub mod sandbox;
pub mod wasm_system;

pub use missing::MissingSystem;
pub use package::{CORE_VERSION, Manifest, SystemPackage};
pub use plugin::{PluginManifest, PluginPackage, Plugins};
pub use registry::{Installed, Opened, Registry, compatible};
pub use rpc_system::{FullRules, RpcSystem};
pub use sandbox::{CallError, Limits, Rules};
pub use wasm_system::{Intent, WasmSystem};
