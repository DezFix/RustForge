//! Игровые системы RustForge: пакеты систем (папка или ZIP с `system.json`
//! и `rules.wasm`), песочница для правил и выбор системы для мира.

mod missing;
pub mod package;
pub mod registry;
pub mod sandbox;
pub mod wasm_system;

pub use missing::MissingSystem;
pub use package::{CORE_VERSION, Manifest, SystemPackage};
pub use registry::{Installed, Opened, Registry, compatible};
pub use sandbox::{CallError, Limits, Rules};
pub use wasm_system::{Intent, WasmSystem};
