//! Плагины: пакет (`module.json`, `plugin.wasm`, клиентский скрипт) и список
//! установленных.
//!
//! Плагин добавляет возможности поверх ядра и системы. Серверная часть
//! работает в той же песочнице, что и правила систем: без файлов и сети,
//! с лимитом памяти и времени на каждый вызов.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, Result, bail, ensure};
use rustforge_plugin_sdk::PLUGIN_ABI_VERSION;
use rustforge_protocol::plugin::{Permission, PluginInfo, SettingDef, ToolDef};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::package::{CORE_VERSION, Files, json, open_files, safe_path};
use crate::sandbox::{Answer, CallError, Limits, Rules, compile};

pub const MANIFEST: &str = "module.json";

/// `module.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginManifest {
    pub id: String,
    pub title: String,
    pub version: String,
    /// С какими версиями ядра работает плагин (`>=0.1.0, <0.2.0`).
    pub core: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub description: String,
    /// Системы, с которыми работает плагин; пусто — любая.
    #[serde(default)]
    pub systems: Vec<String>,
    /// Плагины, без которых этот не работает.
    #[serde(default)]
    pub requires: Vec<String>,
    #[serde(default)]
    pub permissions: Vec<Permission>,
    /// Серверная часть (`plugin.wasm`).
    #[serde(default)]
    pub server: Option<String>,
    /// Клиентский скрипт (выполняется в изолированном iframe).
    #[serde(default)]
    pub client: Option<String>,
    /// Файлы, которые клиентский скрипт может загрузить (картинки, звуки).
    #[serde(default)]
    pub assets: Vec<String>,
    #[serde(default)]
    pub settings: Vec<SettingDef>,
    #[serde(default)]
    pub tools: Vec<ToolDef>,
}

/// Загруженный плагин.
pub struct PluginPackage {
    pub manifest: PluginManifest,
    /// Папка или архив плагина.
    pub source: PathBuf,
    /// Файлы для браузера: клиентский скрипт и `assets`.
    files: BTreeMap<String, Vec<u8>>,
    /// Скомпилированная серверная часть.
    server: Option<Rules>,
}

impl std::fmt::Debug for PluginPackage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PluginPackage")
            .field("manifest", &self.manifest)
            .field("source", &self.source)
            .finish_non_exhaustive()
    }
}

/// Пределы одного вызова плагина: меньше, чем у системы.
pub fn plugin_limits() -> Limits {
    Limits {
        memory: 128 * 1024 * 1024,
        time: Duration::from_secs(3),
    }
}

impl PluginPackage {
    /// Загрузить плагин из папки или ZIP-архива.
    pub fn load(path: &Path) -> Result<Self> {
        open_files(path, MANIFEST)
            .and_then(|mut files| Self::from_files(&mut *files, path))
            .with_context(|| format!("модуль {}", path.display()))
    }

    fn from_files(files: &mut dyn Files, source: &Path) -> Result<Self> {
        let manifest: PluginManifest = json(files, MANIFEST)?;
        check_manifest(&manifest)?;
        let mut browser = BTreeMap::new();
        for path in manifest.client.iter().chain(&manifest.assets) {
            safe_path(path)?;
            browser.insert(path.clone(), files.read(path)?);
        }
        let server = match &manifest.server {
            Some(path) => {
                let module = compile(&files.read(path)?)?;
                Some(
                    Rules::with_abi(&module, plugin_limits(), PLUGIN_ABI_VERSION)
                        .with_context(|| format!("серверная часть {path}"))?,
                )
            }
            None => None,
        };
        Ok(Self {
            manifest,
            source: source.to_path_buf(),
            files: browser,
            server,
        })
    }

    /// Плагин из готовых частей (тесты).
    pub fn from_parts(manifest: PluginManifest, wasm: Option<&[u8]>) -> Result<Self> {
        check_manifest(&manifest)?;
        let server = match wasm {
            Some(bytes) => Some(Rules::with_abi(
                &compile(bytes)?,
                plugin_limits(),
                PLUGIN_ABI_VERSION,
            )?),
            None => None,
        };
        Ok(Self {
            manifest,
            source: PathBuf::new(),
            files: BTreeMap::new(),
            server,
        })
    }

    /// Файл для браузера: клиентский скрипт или объявленный ресурс.
    pub fn file(&self, path: &str) -> Option<&[u8]> {
        self.files.get(path).map(Vec::as_slice)
    }

    pub fn has_server(&self) -> bool {
        self.server.is_some()
    }

    /// Вызвать серверную часть. Плагин без неё ничего не делает.
    pub fn call(&self, input: &Value, seed: u64) -> Result<Answer, CallError> {
        match &self.server {
            Some(rules) => rules.call_json(input, seed),
            None => Err(CallError::Refused("У модуля нет серверной части.".into())),
        }
    }

    pub fn allows(&self, permission: Permission) -> bool {
        self.manifest.permissions.contains(&permission)
    }

    /// Плагин подходит к системе мира.
    pub fn fits(&self, system: &str) -> bool {
        self.manifest.systems.is_empty() || self.manifest.systems.iter().any(|s| s == system)
    }

    /// Описание для интерфейса (без состояния мира).
    pub fn info(&self) -> PluginInfo {
        let m = &self.manifest;
        PluginInfo {
            id: m.id.clone(),
            title: m.title.clone(),
            version: m.version.clone(),
            description: m.description.clone(),
            systems: m.systems.clone(),
            requires: m.requires.clone(),
            permissions: m.permissions.clone(),
            settings: m.settings.clone(),
            tools: m.tools.clone(),
            client: m.client.clone(),
            enabled: false,
            problem: None,
        }
    }
}

fn check_manifest(m: &PluginManifest) -> Result<()> {
    ensure!(
        rustforge_core::is_simple_id(&m.id),
        "id модуля — строчные латинские буквы, цифры и дефис"
    );
    ensure!(!m.title.trim().is_empty(), "у модуля нет названия");
    semver::Version::parse(&m.version).context("версия модуля не в формате 1.2.3")?;
    let req = semver::VersionReq::parse(&m.core).context("поле core не в формате >=0.1.0")?;
    let core = semver::Version::parse(CORE_VERSION).expect("версия ядра");
    if !req.matches(&core) {
        bail!(
            "модуль рассчитан на ядро {}, а установлено {CORE_VERSION}",
            m.core
        );
    }
    ensure!(
        !m.requires.contains(&m.id),
        "модуль не может зависеть от самого себя"
    );
    if !m.tools.is_empty() {
        ensure!(m.server.is_some(), "кнопкам модуля нужна серверная часть");
    }
    let mut keys: Vec<_> = m.settings.iter().map(|s| s.key.as_str()).collect();
    keys.sort_unstable();
    ensure!(
        keys.windows(2).all(|w| w[0] != w[1]),
        "параметры модуля повторяются"
    );
    Ok(())
}

/// Установленные плагины.
#[derive(Default)]
pub struct Plugins {
    plugins: BTreeMap<String, Arc<PluginPackage>>,
    /// Пакеты, которые не удалось загрузить: путь и причина.
    pub broken: Vec<(PathBuf, String)>,
}

impl std::fmt::Debug for Plugins {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.plugins.keys()).finish()
    }
}

impl Plugins {
    pub fn new() -> Self {
        Self::default()
    }

    /// Загрузить все плагины из папки: подпапки с `module.json` и ZIP-архивы.
    /// Плагин с уже занятым id пропускается.
    pub fn scan(&mut self, dir: &Path) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut paths: Vec<_> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
        paths.sort();
        for path in paths {
            let is_zip = path.extension().is_some_and(|e| e == "zip");
            if !(path.join(MANIFEST).is_file() || (path.is_file() && is_zip)) {
                continue;
            }
            if let Err(e) = self.install(&path) {
                tracing::warn!("модуль {} не загружен: {e:#}", path.display());
                self.broken.push((path, format!("{e:#}")));
            }
        }
    }

    /// Загрузить один плагин.
    pub fn install(&mut self, path: &Path) -> Result<String> {
        let package = PluginPackage::load(path)?;
        self.add(package)
    }

    pub fn add(&mut self, package: PluginPackage) -> Result<String> {
        let id = package.manifest.id.clone();
        ensure!(
            !self.plugins.contains_key(&id),
            "модуль «{id}» уже установлен"
        );
        self.plugins.insert(id.clone(), Arc::new(package));
        Ok(id)
    }

    pub fn get(&self, id: &str) -> Option<&Arc<PluginPackage>> {
        self.plugins.get(id)
    }

    pub fn list(&self) -> impl Iterator<Item = &Arc<PluginPackage>> {
        self.plugins.values()
    }

    /// Почему плагин нельзя включить в мире с системой `system` вместе с
    /// включёнными `enabled`. `None` — можно.
    pub fn problem(&self, id: &str, system: &str, enabled: &[String]) -> Option<String> {
        let Some(p) = self.get(id) else {
            return Some("Модуль не установлен.".into());
        };
        if !p.fits(system) {
            let names = p.manifest.systems.join(", ");
            return Some(format!(
                "Не подходит к системе этого мира (нужна: {names})."
            ));
        }
        let missing: Vec<_> = p
            .manifest
            .requires
            .iter()
            .filter(|r| !enabled.contains(r))
            .map(|r| match self.get(r) {
                Some(dep) => format!("«{}» — не включён", dep.manifest.title),
                None => format!("«{r}» — не установлен"),
            })
            .collect();
        (!missing.is_empty()).then(|| format!("Требует: {}.", missing.join(", ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(id: &str) -> PluginManifest {
        serde_json::from_value(serde_json::json!({
            "id": id, "title": "Тест", "version": "1.0.0", "core": ">=0.1.0",
        }))
        .unwrap()
    }

    #[test]
    fn compatibility_and_dependencies() {
        let mut plugins = Plugins::new();
        let mut cyber = manifest("nets");
        cyber.systems = vec!["cyber".into()];
        plugins
            .add(PluginPackage::from_parts(cyber, None).unwrap())
            .unwrap();
        let mut floors = manifest("floors");
        floors.requires = vec!["layers".into()];
        plugins
            .add(PluginPackage::from_parts(floors, None).unwrap())
            .unwrap();
        assert!(plugins.problem("nets", "dnd5e", &[]).is_some());
        assert!(plugins.problem("nets", "cyber", &[]).is_none());
        let p = plugins.problem("floors", "dnd5e", &[]).unwrap();
        assert!(p.contains("не установлен"), "{p}");
        assert!(
            plugins
                .add(PluginPackage::from_parts(manifest("nets"), None).unwrap())
                .is_err()
        );
    }

    #[test]
    fn bad_manifests_are_rejected() {
        let mut m = manifest("Bad Id");
        assert!(PluginPackage::from_parts(m.clone(), None).is_err());
        m.id = "ok".into();
        m.core = ">=9.0.0".into();
        let e = PluginPackage::from_parts(m, None).unwrap_err().to_string();
        assert!(e.contains("ядро"), "{e}");
        let mut m = manifest("self");
        m.requires = vec!["self".into()];
        assert!(PluginPackage::from_parts(m, None).is_err());
    }

    #[test]
    fn system_module_is_not_a_plugin() {
        // Модуль правил системы (интерфейс v1) нельзя загрузить как плагин.
        let wat = r#"(module (memory (export "memory") 1)
            (func (export "rf_abi_version") (result i32) i32.const 1)
            (func (export "rf_alloc") (param i32) (result i32) i32.const 0)
            (func (export "rf_call") (param i32 i32) (result i64) i64.const 0))"#;
        let e = PluginPackage::from_parts(manifest("sys"), Some(wat.as_bytes()))
            .unwrap_err()
            .to_string();
        assert!(e.contains("1001"), "{e}");
    }
}
