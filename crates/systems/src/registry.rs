//! Установленные системы и выбор системы для мира.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use anyhow::{Result, bail};
use rustforge_protocol::GameSystemInfo;
use rustforge_storage::Store;
use rustforge_system_api::GameSystem;

use crate::missing::MissingSystem;
use crate::package::SystemPackage;
use crate::rpc_system::{RpcSystem, full_limits};
use crate::sandbox::{Limits, abi_version, compile};
use crate::wasm_system::WasmSystem;

pub const META_SYSTEM_ID: &str = "system_id";
pub const META_SYSTEM_TITLE: &str = "system_title";
pub const META_SYSTEM_VERSION: &str = "system_version";
/// Система миров, созданных до этапа 17.
pub const LEGACY_SYSTEM: &str = "dnd5e";

/// Система в списке установленных.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub id: String,
    pub title: String,
    pub version: String,
    /// Встроена в приложение.
    pub builtin: bool,
    /// Папка или архив пакета.
    pub source: Option<PathBuf>,
}

enum Kind {
    Builtin(Arc<dyn GameSystem>),
    Package(Arc<SystemPackage>),
}

struct Entry {
    info: Installed,
    kind: Kind,
    /// Скомпилированный `rules.wasm` (компилируется при первом открытии мира).
    module: OnceLock<Result<wasmtime::Module, String>>,
}

/// Система, которой открыт мир.
pub struct Opened {
    pub system: Arc<dyn GameSystem>,
    /// Почему мир открыт только для чтения (`None` — можно играть).
    pub read_only: Option<String>,
    pub info: GameSystemInfo,
}

/// Установленные игровые системы.
#[derive(Default)]
pub struct Registry {
    systems: BTreeMap<String, Entry>,
    /// Пакеты, которые не удалось загрузить: путь и причина.
    pub broken: Vec<(PathBuf, String)>,
    pub limits: Limits,
}

impl Registry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Система, встроенная в приложение (D&D 5e до этапа 18).
    pub fn add_builtin(&mut self, system: Arc<dyn GameSystem>) {
        let info = Installed {
            id: system.id().to_owned(),
            title: system.title().to_owned(),
            version: system.version().to_owned(),
            builtin: true,
            source: None,
        };
        self.systems.insert(
            info.id.clone(),
            Entry {
                info,
                kind: Kind::Builtin(system),
                module: OnceLock::new(),
            },
        );
    }

    /// Загрузить систему из папки или ZIP. Более новая версия заменяет старую.
    pub fn install(&mut self, path: &Path) -> Result<Installed> {
        let package = SystemPackage::load(path)?;
        let m = &package.manifest;
        let info = Installed {
            id: m.id.clone(),
            title: m.title.clone(),
            version: m.version.clone(),
            builtin: false,
            source: Some(path.to_path_buf()),
        };
        if let Some(old) = self.systems.get(&info.id)
            && newer(&old.info.version, &info.version)
        {
            return Ok(old.info.clone());
        }
        self.systems.insert(
            info.id.clone(),
            Entry {
                info: info.clone(),
                kind: Kind::Package(Arc::new(package)),
                module: OnceLock::new(),
            },
        );
        Ok(info)
    }

    /// Загрузить все системы из папки: подпапки с `system.json` и `*.zip`.
    pub fn scan(&mut self, dir: &Path) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();
        for path in paths {
            let is_system = path.join("system.json").is_file()
                || path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
            if !is_system {
                continue;
            }
            if let Err(e) = self.install(&path) {
                tracing::warn!("{e:#}");
                self.broken.push((path, format!("{e:#}")));
            }
        }
    }

    pub fn list(&self) -> Vec<Installed> {
        self.systems.values().map(|e| e.info.clone()).collect()
    }

    pub fn package(&self, id: &str) -> Option<Arc<SystemPackage>> {
        match &self.systems.get(id)?.kind {
            Kind::Package(p) => Some(p.clone()),
            Kind::Builtin(_) => None,
        }
    }

    /// Правила пакета: система по листам (ABI v1) или полная система (ABI v2).
    fn load(&self, entry: &Entry, package: &Arc<SystemPackage>) -> Result<Arc<dyn GameSystem>> {
        let module = entry
            .module
            .get_or_init(|| compile(&package.rules).map_err(|e| format!("{e:#}")))
            .clone()
            .map_err(anyhow::Error::msg)?;
        Ok(match abi_version(&module)? {
            rustforge_system_sdk::ABI_VERSION => Arc::new(WasmSystem::from_module(
                package.clone(),
                &module,
                self.limits,
            )?),
            rustforge_system_api::rpc::ABI_VERSION => {
                Arc::new(RpcSystem::new(package.clone(), &module, full_limits())?)
            }
            v => bail!("модуль собран для интерфейса v{v}, ядро понимает v1 и v2"),
        })
    }

    /// Записать в новый мир его систему.
    pub fn assign(&self, store: &Store, id: &str) -> Result<()> {
        let entry = self
            .systems
            .get(id)
            .ok_or_else(|| anyhow::anyhow!("система {id} не установлена"))?;
        write_meta(store, &entry.info)
    }

    /// Система для мира. Мир без записи о системе создан до этапа 17 —
    /// он играется в D&D 5e. Мир с неустановленной или несовместимой
    /// системой открывается только для чтения.
    pub fn open(&self, store: &Store) -> Result<Opened> {
        let id = store
            .meta(META_SYSTEM_ID)?
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| LEGACY_SYSTEM.to_owned());
        let wanted = store.meta(META_SYSTEM_VERSION)?.filter(|s| !s.is_empty());
        let title = store
            .meta(META_SYSTEM_TITLE)?
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| id.clone());
        let read_only = |reason: String, installed: Option<&Installed>| -> Opened {
            let version = wanted.clone().unwrap_or_default();
            Opened {
                system: Arc::new(MissingSystem::new(&id, &title, &version, &reason)),
                info: GameSystemInfo {
                    id: id.clone(),
                    title: installed.map_or_else(|| title.clone(), |i| i.title.clone()),
                    version,
                    read_only: Some(reason.clone()),
                    sheets: None,
                    resources: Vec::new(),
                },
                read_only: Some(reason),
            }
        };
        let Some(entry) = self.systems.get(&id) else {
            let version = wanted.as_deref().unwrap_or("?");
            return Ok(read_only(
                format!(
                    "Мир создан в системе «{title}» ({id} {version}), она не установлена. \
                     Установите её в окне «Игровые системы»; пока мир открыт только для чтения."
                ),
                None,
            ));
        };
        let info = &entry.info;
        if let Some(wanted) = &wanted
            && !compatible(wanted, &info.version)
        {
            return Ok(read_only(
                format!(
                    "Мир создан в «{}» {wanted}, а установлена версия {}. \
                     Установите совместимую версию ({}); пока мир открыт только для чтения.",
                    info.title,
                    info.version,
                    requirement(wanted)
                ),
                Some(info),
            ));
        }
        let system: Arc<dyn GameSystem> = match &entry.kind {
            Kind::Builtin(s) => s.clone(),
            Kind::Package(p) => match self.load(entry, p) {
                Ok(s) => s,
                Err(e) => {
                    return Ok(read_only(
                        format!(
                            "Правила системы «{}» не загрузились: {e:#}. Мир открыт только для чтения.",
                            info.title
                        ),
                        Some(info),
                    ));
                }
            },
        };
        write_meta(store, info)?;
        let sheets = system.sheets();
        let resources = system.resources();
        Ok(Opened {
            system,
            read_only: None,
            info: GameSystemInfo {
                id: info.id.clone(),
                title: info.title.clone(),
                version: info.version.clone(),
                read_only: None,
                sheets,
                resources,
            },
        })
    }
}

fn write_meta(store: &Store, info: &Installed) -> Result<()> {
    store.set_meta(META_SYSTEM_ID, &info.id)?;
    store.set_meta(META_SYSTEM_TITLE, &info.title)?;
    store.set_meta(META_SYSTEM_VERSION, &info.version)
}

/// `new` новее `old`.
fn newer(new: &str, old: &str) -> bool {
    match (semver::Version::parse(new), semver::Version::parse(old)) {
        (Ok(a), Ok(b)) => a > b,
        _ => false,
    }
}

/// Какие версии подходят миру, созданному в `wanted`.
fn requirement(wanted: &str) -> String {
    format!("^{wanted}")
}

/// Подходит ли установленная версия миру: та же старшая версия и не старее.
pub fn compatible(wanted: &str, installed: &str) -> bool {
    let (Ok(req), Ok(have)) = (
        semver::VersionReq::parse(&requirement(wanted)),
        semver::Version::parse(installed),
    ) else {
        return false;
    };
    req.matches(&have)
}
