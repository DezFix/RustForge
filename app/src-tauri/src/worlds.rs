//! Миры мастера: папки `worlds/<id>/` (SQLite + картинки), открытый мир,
//! создание, удаление, экспорт и импорт архивом.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::UNIX_EPOCH;

use anyhow::{Context, Result};
use rustforge_protocol::{ClientMsg, MASTER_ID, SystemEntry, WorldInfo};
use rustforge_server::Table;
use rustforge_storage::{ASSETS_DIR, DB_FILE, Store};
use rustforge_systems::registry::{LEGACY_SYSTEM, META_SYSTEM_ID, META_SYSTEM_TITLE};
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::gate::{Gate, PLAYERS_EVENT};

/// Событие для окна мастера: сообщение стола (`ServerMsg`).
pub const TABLE_EVENT: &str = "table://msg";
/// Событие: открыт другой мир — окну нужно перезапросить снимок.
pub const WORLD_EVENT: &str = "world://changed";
const DEFAULT_WORLD: &str = "default";

pub struct Worlds {
    root: PathBuf,
    /// Установленные игровые системы (пересобираются при установке и удалении).
    systems: RwLock<Arc<rustforge_systems::Registry>>,
    /// Папка систем, установленных мастером.
    own_systems: PathBuf,
    /// Установленные плагины (модули) и папка модулей мастера.
    plugins: RwLock<Arc<rustforge_systems::Plugins>>,
    own_modules: PathBuf,
    settings: PathBuf,
    current: RwLock<(String, Arc<Table>)>,
    app: AppHandle,
    forwarders: Mutex<Vec<JoinHandle<()>>>,
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Settings {
    last_world: Option<String>,
}

impl Worlds {
    /// Открыть последний мир (или создать первый).
    pub fn init(app: &AppHandle) -> Result<Self> {
        let data = app.path().app_data_dir()?;
        let root = data.join("worlds");
        std::fs::create_dir_all(&root)?;
        purge_deleted(&root);
        let settings = data.join("settings.json");
        let own_systems = data.join("systems");
        let systems = Arc::new(load_systems(app, &own_systems));
        let own_modules = data.join("modules");
        let plugins = Arc::new(load_plugins(app, &own_modules));
        let last = std::fs::read_to_string(&settings)
            .ok()
            .and_then(|s| serde_json::from_str::<Settings>(&s).ok())
            .and_then(|s| s.last_world)
            .filter(|id| world_exists(&root, id));
        let id = last
            .or_else(|| list_ids(&root).into_iter().next())
            .unwrap_or_else(|| DEFAULT_WORLD.to_owned());
        let table = open_table(&root, &systems, &id)?;
        table.attach_plugins(plugins.clone());
        let worlds = Self {
            root,
            systems: RwLock::new(systems),
            own_systems,
            plugins: RwLock::new(plugins),
            own_modules,
            settings,
            current: RwLock::new((id.clone(), table.clone())),
            app: app.clone(),
            forwarders: Mutex::new(Vec::new()),
        };
        worlds.forward(&table);
        worlds.remember(&id);
        tracing::info!("мир открыт: {id}");
        Ok(worlds)
    }

    pub fn current(&self) -> Arc<Table> {
        self.current
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .1
            .clone()
    }

    pub async fn import_archive(&self, path: PathBuf) -> Result<WorldInfo, String> {
        let id = uuid::Uuid::new_v4().simple().to_string();
        let dest = self.root.join(&id);
        tauri::async_runtime::spawn_blocking(move || rustforge_storage::import_world(&path, &dest))
            .await
            .map_err(err)?
            .map_err(|e| format!("Не удалось открыть архив: {e:#}"))?;
        self.info(&id).map_err(err)
    }

    /// Копия всех миров архивами в `<данные>/backups/перед-<версия>-<время>`.
    /// Открытый мир сохраняется через свой стол, остальные открываются на время.
    pub async fn backup_all(&self, version: &str) -> Result<PathBuf, String> {
        let stamp = std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let data = self.root.parent().unwrap_or(&self.root);
        let dest = data
            .join("backups")
            .join(format!("перед-{version}-{stamp}"));
        let root = self.root.clone();
        let (current_id, table) = (self.current_id(), self.current());
        let out = dest.clone();
        tauri::async_runtime::spawn_blocking(move || {
            backup_worlds(&root, &out, &current_id, |path| {
                table.with_store(|s| rustforge_storage::export_world(s, path))
            })
        })
        .await
        .map_err(err)?
        .map_err(|e| format!("Не удалось сохранить копию миров: {e:#}"))?;
        Ok(dest)
    }

    fn registry(&self) -> Arc<rustforge_systems::Registry> {
        self.systems
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn plugin_registry(&self) -> Arc<rustforge_systems::Plugins> {
        self.plugins
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn current_id(&self) -> String {
        self.current
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .0
            .clone()
    }

    /// Открыть другой мир. Возвращает новый стол.
    fn switch(&self, id: &str) -> Result<Arc<Table>> {
        let table = open_table(&self.root, &self.registry(), id)?;
        table.attach_plugins(self.plugin_registry());
        *self.current.write().unwrap_or_else(|e| e.into_inner()) = (id.to_owned(), table.clone());
        self.forward(&table);
        self.remember(id);
        let _ = self.app.emit(WORLD_EVENT, id);
        Ok(table)
    }

    fn remember(&self, id: &str) {
        let s = Settings {
            last_world: Some(id.to_owned()),
        };
        if let Ok(json) = serde_json::to_string(&s) {
            let _ = std::fs::write(&self.settings, json);
        }
    }

    /// Пересылать события стола и список игроков онлайн в окно мастера.
    fn forward(&self, table: &Arc<Table>) {
        let mut handles = self.forwarders.lock().unwrap_or_else(|e| e.into_inner());
        for h in handles.drain(..) {
            h.abort();
        }
        let mut events = table.subscribe();
        let app = self.app.clone();
        handles.push(tauri::async_runtime::spawn(async move {
            use tokio::sync::broadcast::error::RecvError;
            loop {
                match events.recv().await {
                    Ok(ev) => {
                        if let Some(msg) = ev.for_master() {
                            let _ = app.emit(TABLE_EVENT, msg);
                        }
                    }
                    // Окно отстало — пусть перезапросит снимок.
                    Err(RecvError::Lagged(_)) => {
                        let _ = app.emit(TABLE_EVENT, serde_json::json!({ "type": "resync" }));
                    }
                    Err(RecvError::Closed) => break,
                }
            }
        }));
        let mut online = table.online();
        let app = self.app.clone();
        let _ = app.emit(PLAYERS_EVENT, online.borrow().clone());
        handles.push(tauri::async_runtime::spawn(async move {
            while online.changed().await.is_ok() {
                let list = online.borrow_and_update().clone();
                let _ = app.emit(PLAYERS_EVENT, list);
            }
        }));
    }

    fn info(&self, id: &str) -> Result<WorldInfo> {
        let dir = self.root.join(id);
        let modified = std::fs::metadata(dir.join(DB_FILE))
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let (cur_id, cur) = self
            .current
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let (name, campaigns, scenes, picture, system_id, system) = if cur_id == id {
            let view = cur.snapshot(MASTER_ID, None);
            let lib = view.library.context("у мастера всегда есть библиотека")?;
            let picture = lib.world_picture.clone().or_else(|| {
                lib.scenes
                    .iter()
                    .find_map(|s| s.map.as_ref().map(|m| m.asset.clone()))
            });
            (
                lib.world_name,
                lib.campaigns.len(),
                lib.scenes.len(),
                picture,
                view.game_system.id,
                view.game_system.title,
            )
        } else {
            let store = Store::open(&dir)?;
            let meta = |k: &str| store.meta(k).ok().flatten().filter(|s| !s.is_empty());
            let scenes = store.scenes()?;
            let picture = meta(rustforge_server::META_PICTURE).or_else(|| {
                scenes
                    .iter()
                    .find_map(|s| s.map.as_ref().map(|m| m.asset.clone()))
            });
            let system_id = meta(META_SYSTEM_ID).unwrap_or_else(|| LEGACY_SYSTEM.to_owned());
            (
                meta("name").unwrap_or_else(|| "Новый мир".into()),
                store.campaigns()?.len(),
                scenes.len(),
                picture,
                system_id.clone(),
                meta(META_SYSTEM_TITLE).unwrap_or(system_id),
            )
        };
        Ok(WorldInfo {
            id: id.to_owned(),
            name,
            campaigns: campaigns as u32,
            scenes: scenes as u32,
            modified,
            open: cur_id == id,
            system_id,
            system,
            picture,
        })
    }
}

fn open_table(root: &Path, systems: &rustforge_systems::Registry, id: &str) -> Result<Arc<Table>> {
    rustforge_server::open_world(Store::open(&root.join(id))?, systems)
}

/// Системы из поставки (`<ресурсы>/systems`, среди них D&D 5e) и
/// установленные мастером (`<данные>/systems`). Все они — WASM-модули.
fn load_systems(app: &AppHandle, own: &Path) -> rustforge_systems::Registry {
    let mut registry = rustforge_systems::Registry::new();
    if let Ok(resources) = app.path().resource_dir() {
        registry.scan(&resources.join("systems"));
    }
    let _ = std::fs::create_dir_all(own);
    registry.scan(own);
    for (path, reason) in &registry.broken {
        tracing::warn!("система {} не загружена: {reason}", path.display());
    }
    registry
}

/// Модули из поставки (`<ресурсы>/modules`) и установленные мастером
/// (`<данные>/modules`).
fn load_plugins(app: &AppHandle, own: &Path) -> rustforge_systems::Plugins {
    let mut plugins = rustforge_systems::Plugins::new();
    if let Ok(resources) = app.path().resource_dir() {
        plugins.scan(&resources.join("modules"));
    }
    let _ = std::fs::create_dir_all(own);
    plugins.scan(own);
    for (path, reason) in &plugins.broken {
        tracing::warn!("модуль {} не загружен: {reason}", path.display());
    }
    plugins
}

/// Каждый мир из `root` — архивом `<id>.zip` в `dest`. Открытый мир (`current`)
/// сохраняет `export_current`: его база занята столом.
fn backup_worlds(
    root: &Path,
    dest: &Path,
    current: &str,
    export_current: impl FnOnce(&Path) -> Result<()>,
) -> Result<usize> {
    std::fs::create_dir_all(dest)?;
    let ids = list_ids(root);
    let mut export_current = Some(export_current);
    for id in &ids {
        let file = dest.join(format!("{id}.zip"));
        match export_current.take_if(|_| id == current) {
            Some(export) => export(&file)?,
            None => rustforge_storage::export_world(&Store::open(&root.join(id))?, &file)?,
        }
    }
    Ok(ids.len())
}

/// Метка «мир удалён, но база была занята».
const DELETED_MARK: &str = ".deleted";

fn world_exists(root: &Path, id: &str) -> bool {
    valid_id(id)
        && root.join(id).join(DB_FILE).is_file()
        && !root.join(id).join(DELETED_MARK).exists()
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Миры по дате изменения (свежие первыми).
fn list_ids(root: &Path) -> Vec<String> {
    let mut ids: Vec<(String, std::time::SystemTime)> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let id = e.file_name().to_string_lossy().into_owned();
            if e.path().join(DELETED_MARK).exists() {
                return None;
            }
            let db = e.path().join(DB_FILE);
            let m = std::fs::metadata(&db).and_then(|m| m.modified()).ok()?;
            valid_id(&id).then_some((id, m))
        })
        .collect();
    ids.sort_by_key(|(_, m)| std::cmp::Reverse(*m));
    ids.into_iter().map(|(id, _)| id).collect()
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

// ---------------------------------------------------------------------------
// Команды окна мастера
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn worlds_list(worlds: State<'_, Worlds>) -> Result<Vec<WorldInfo>, String> {
    let mut out = Vec::new();
    for id in list_ids(&worlds.root) {
        match worlds.info(&id) {
            Ok(i) => out.push(i),
            Err(e) => tracing::warn!("мир {id} не читается: {e:#}"),
        }
    }
    Ok(out)
}

/// Создать мир в выбранной системе (`None` — D&D 5e).
#[tauri::command]
pub fn world_create(
    worlds: State<'_, Worlds>,
    name: String,
    system: Option<String>,
    campaign: Option<String>,
) -> Result<WorldInfo, String> {
    let id = uuid::Uuid::new_v4().simple().to_string();
    let registry = worlds.registry();
    {
        let store = Store::open(&worlds.root.join(&id)).map_err(err)?;
        let system = system.unwrap_or_else(|| LEGACY_SYSTEM.to_owned());
        if let Err(e) = registry.assign(&store, &system) {
            drop(store);
            let _ = std::fs::remove_dir_all(worlds.root.join(&id));
            return Err(format!("{e:#}"));
        }
    }
    let table = open_table(&worlds.root, &registry, &id).map_err(err)?;
    let name = if name.trim().is_empty() {
        "Новый мир".to_owned()
    } else {
        name
    };
    table.act(MASTER_ID, ClientMsg::RenameWorld { name });
    let campaign = campaign
        .map(|c| c.trim().to_owned())
        .filter(|c| !c.is_empty());
    if let (Some(name), Some(first)) = (campaign, table.campaigns().into_iter().next()) {
        table.act(MASTER_ID, ClientMsg::RenameCampaign { id: first.id, name });
    }
    drop(table);
    worlds.info(&id).map_err(err)
}

/// Открыть мир. Если врата открыты — они переоткрываются уже для нового мира.
#[tauri::command]
pub async fn world_open(
    worlds: State<'_, Worlds>,
    gate: State<'_, Gate>,
    id: String,
) -> Result<WorldInfo, String> {
    if !world_exists(&worlds.root, &id) {
        return Err("Такого мира нет.".into());
    }
    if worlds.current_id() == id {
        return worlds.info(&id).map_err(err);
    }
    let table = worlds.switch(&id).map_err(err)?;
    gate.reopen_with(table).await?;
    worlds.info(&id).map_err(err)
}

/// Удалить мир. Открытый мир сначала закрывается: открывается другой (или
/// создаётся пустой, если миров больше нет). Если Windows ещё держит файл
/// базы, папка помечается и удаляется при следующем запуске.
#[tauri::command]
pub async fn world_delete(
    worlds: State<'_, Worlds>,
    gate: State<'_, Gate>,
    id: String,
) -> Result<(), String> {
    if !world_exists(&worlds.root, &id) {
        return Err("Такого мира нет.".into());
    }
    if worlds.current_id() == id {
        let next = match list_ids(&worlds.root).into_iter().find(|w| *w != id) {
            Some(next) => next,
            None => world_create(worlds.clone(), String::new(), None, None)?.id,
        };
        let table = worlds.switch(&next).map_err(err)?;
        gate.reopen_with(table).await?;
    }
    let dir = worlds.root.join(&id);
    for _ in 0..10 {
        if std::fs::remove_dir_all(&dir).is_ok() || !dir.exists() {
            return Ok(());
        }
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
    std::fs::write(dir.join(DELETED_MARK), b"").map_err(err)?;
    tracing::warn!("мир {id} занят — будет удалён при следующем запуске");
    Ok(())
}

/// Удалить миры, помеченные к удалению (их база была занята).
fn purge_deleted(root: &Path) {
    for e in std::fs::read_dir(root).into_iter().flatten().flatten() {
        if e.path().join(DELETED_MARK).is_file() {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// Сохранить открытый мир архивом.
#[tauri::command]
pub async fn world_export(
    worlds: State<'_, Worlds>,
    path: String,
    campaign_id: Option<String>,
) -> Result<(), String> {
    let table = worlds.current();
    tauri::async_runtime::spawn_blocking(move || {
        table
            .with_store(|s| match campaign_id {
                Some(id) => rustforge_storage::export_campaign(s, &id, Path::new(&path)),
                None => rustforge_storage::export_world(s, Path::new(&path)),
            })
            .map_err(|e| format!("Не удалось сохранить архив: {e:#}"))
    })
    .await
    .map_err(err)?
}

/// Добавить мир из архива (не открывая его).
#[tauri::command]
pub async fn world_import(worlds: State<'_, Worlds>, path: String) -> Result<WorldInfo, String> {
    worlds.import_archive(PathBuf::from(path)).await
}

/// Картинка карточки мира (ассет любого мира на полке).
#[tauri::command]
pub fn world_picture(
    worlds: State<'_, Worlds>,
    id: String,
    name: String,
) -> Result<tauri::ipc::Response, String> {
    if !world_exists(&worlds.root, &id) || !rustforge_storage::is_safe_asset_name(&name) {
        return Err("Картинка не найдена.".into());
    }
    let bytes = std::fs::read(worlds.root.join(&id).join(ASSETS_DIR).join(&name)).map_err(err)?;
    Ok(tauri::ipc::Response::new(bytes))
}

// ---------------------------------------------------------------------------
// Игровые системы
// ---------------------------------------------------------------------------

/// Установленные системы и пакеты, которые не загрузились.
#[tauri::command]
pub fn systems_list(worlds: State<'_, Worlds>) -> Vec<SystemEntry> {
    let registry = worlds.registry();
    let mut out: Vec<SystemEntry> = registry
        .list()
        .into_iter()
        .map(|i| {
            let manifest = registry.package(&i.id).map(|p| p.manifest.clone());
            SystemEntry {
                builtin: i.builtin
                    || !i
                        .source
                        .as_deref()
                        .is_some_and(|p| p.starts_with(&worlds.own_systems)),
                description: manifest
                    .as_ref()
                    .map(|m| m.description.clone())
                    .unwrap_or_default(),
                author: manifest.map(|m| m.author).unwrap_or_default(),
                id: i.id,
                title: i.title,
                version: i.version,
                problem: None,
            }
        })
        .collect();
    out.extend(registry.broken.iter().map(|(path, reason)| {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        SystemEntry {
            id: name.clone(),
            title: name,
            version: String::new(),
            description: String::new(),
            author: String::new(),
            builtin: !path.starts_with(&worlds.own_systems),
            problem: Some(reason.clone()),
        }
    }));
    out
}

/// Установить систему из папки с `system.json` или из ZIP-архива: пакет
/// копируется в папку систем мастера, реестр перечитывается.
#[tauri::command]
pub async fn system_install(
    app: AppHandle,
    worlds: State<'_, Worlds>,
    path: String,
) -> Result<SystemEntry, String> {
    let src = PathBuf::from(path);
    let own = worlds.own_systems.clone();
    let id = tauri::async_runtime::spawn_blocking(move || -> Result<String, String> {
        let package = rustforge_systems::SystemPackage::load(&src)
            .map_err(|e| format!("Это не пакет системы: {e:#}"))?;
        let id = package.manifest.id.clone();
        if !valid_id(&id) {
            return Err(format!("Недопустимый id системы «{id}»."));
        }
        let zip = src.is_file();
        let dest = own.join(if zip { format!("{id}.zip") } else { id.clone() });
        for old in [own.join(&id), own.join(format!("{id}.zip"))] {
            if old.is_dir() {
                std::fs::remove_dir_all(&old).map_err(err)?;
            } else if old.is_file() {
                std::fs::remove_file(&old).map_err(err)?;
            }
        }
        if zip {
            std::fs::copy(&src, &dest).map_err(err)?;
        } else {
            copy_dir(&src, &dest).map_err(err)?;
        }
        Ok(id)
    })
    .await
    .map_err(err)??;
    let registry = Arc::new(load_systems(&app, &worlds.own_systems));
    *worlds.systems.write().unwrap_or_else(|e| e.into_inner()) = registry;
    systems_list(worlds)
        .into_iter()
        .find(|s| s.id == id)
        .ok_or_else(|| "Система скопирована, но не загрузилась.".into())
}

/// Удалить систему, установленную мастером. Систему, в которой есть миры, удалить нельзя.
#[tauri::command]
pub fn system_remove(app: AppHandle, worlds: State<'_, Worlds>, id: String) -> Result<(), String> {
    let registry = worlds.registry();
    let source = registry
        .list()
        .into_iter()
        .find(|i| i.id == id)
        .and_then(|i| i.source)
        .filter(|p| p.starts_with(&worlds.own_systems))
        .ok_or("Эту систему удалить нельзя: она пришла с приложением.")?;
    let used: Vec<String> = list_ids(&worlds.root)
        .iter()
        .filter_map(|w| worlds.info(w).ok())
        .filter(|w| w.system_id == id)
        .map(|w| w.name)
        .collect();
    if !used.is_empty() {
        return Err(format!("Систему используют миры: {}.", used.join(", ")));
    }
    if source.is_dir() {
        std::fs::remove_dir_all(&source).map_err(err)?;
    } else {
        std::fs::remove_file(&source).map_err(err)?;
    }
    let registry = Arc::new(load_systems(&app, &worlds.own_systems));
    *worlds.systems.write().unwrap_or_else(|e| e.into_inner()) = registry;
    Ok(())
}

fn copy_dir(src: &Path, dest: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dest)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let to = dest.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &to)?;
        } else {
            std::fs::copy(entry.path(), to)?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Модули (плагины)
// ---------------------------------------------------------------------------

/// Установленные модули и пакеты, которые не загрузились.
#[tauri::command]
pub fn modules_list(worlds: State<'_, Worlds>) -> Vec<rustforge_protocol::plugin::ModuleEntry> {
    use rustforge_protocol::plugin::ModuleEntry;
    let plugins = worlds.plugin_registry();
    let mut out: Vec<ModuleEntry> = plugins
        .list()
        .map(|p| {
            let m = &p.manifest;
            ModuleEntry {
                id: m.id.clone(),
                title: m.title.clone(),
                version: m.version.clone(),
                description: m.description.clone(),
                author: m.author.clone(),
                systems: m.systems.clone(),
                permissions: m.permissions.clone(),
                builtin: !p.source.starts_with(&worlds.own_modules),
                problem: None,
            }
        })
        .collect();
    out.extend(plugins.broken.iter().map(|(path, reason)| {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        ModuleEntry {
            id: name.clone(),
            title: name,
            version: String::new(),
            description: String::new(),
            author: String::new(),
            systems: Vec::new(),
            permissions: Vec::new(),
            builtin: !path.starts_with(&worlds.own_modules),
            problem: Some(reason.clone()),
        }
    }));
    out
}

/// Перечитать модули и подключить их к открытому миру.
fn reload_plugins(app: &AppHandle, worlds: &Worlds) {
    let plugins = Arc::new(load_plugins(app, &worlds.own_modules));
    *worlds.plugins.write().unwrap_or_else(|e| e.into_inner()) = plugins.clone();
    worlds.current().attach_plugins(plugins);
}

/// Установить модуль из папки с `module.json` или из ZIP-архива: пакет
/// копируется в папку модулей мастера. В мирах он выключен, пока мастер не
/// включит его в «Управлении модулями».
#[tauri::command]
pub async fn module_install(
    app: AppHandle,
    worlds: State<'_, Worlds>,
    path: String,
) -> Result<rustforge_protocol::plugin::ModuleEntry, String> {
    let src = PathBuf::from(path);
    let own = worlds.own_modules.clone();
    let current = worlds.plugin_registry();
    let id = tauri::async_runtime::spawn_blocking(move || -> Result<String, String> {
        let package = rustforge_systems::PluginPackage::load(&src)
            .map_err(|e| format!("Это не пакет модуля: {e:#}"))?;
        let id = package.manifest.id.clone();
        if !valid_id(&id) {
            return Err(format!("Недопустимый id модуля «{id}»."));
        }
        if current
            .get(&id)
            .is_some_and(|p| !p.source.starts_with(&own))
        {
            return Err(format!(
                "Модуль «{id}» пришёл с приложением, заменить его нельзя."
            ));
        }
        let zip = src.is_file();
        let dest = own.join(if zip { format!("{id}.zip") } else { id.clone() });
        for old in [own.join(&id), own.join(format!("{id}.zip"))] {
            if old.is_dir() {
                std::fs::remove_dir_all(&old).map_err(err)?;
            } else if old.is_file() {
                std::fs::remove_file(&old).map_err(err)?;
            }
        }
        if zip {
            std::fs::copy(&src, &dest).map_err(err)?;
        } else {
            copy_dir(&src, &dest).map_err(err)?;
        }
        Ok(id)
    })
    .await
    .map_err(err)??;
    reload_plugins(&app, &worlds);
    modules_list(worlds)
        .into_iter()
        .find(|m| m.id == id)
        .ok_or_else(|| "Модуль скопирован, но не загрузился.".into())
}

/// Удалить модуль, установленный мастером. В мирах, где он был включён,
/// он просто перестаёт работать — данные мира не теряются.
#[tauri::command]
pub fn module_remove(app: AppHandle, worlds: State<'_, Worlds>, id: String) -> Result<(), String> {
    let source = worlds
        .plugin_registry()
        .get(&id)
        .map(|p| p.source.clone())
        .filter(|p| p.starts_with(&worlds.own_modules))
        .ok_or("Этот модуль удалить нельзя: он пришёл с приложением.")?;
    if source.is_dir() {
        std::fs::remove_dir_all(&source).map_err(err)?;
    } else {
        std::fs::remove_file(&source).map_err(err)?;
    }
    reload_plugins(&app, &worlds);
    Ok(())
}

/// Клиентский скрипт включённого модуля (окно мастера грузит его в iframe).
#[tauri::command]
pub fn plugin_file(worlds: State<'_, Worlds>, id: String, path: String) -> Result<String, String> {
    let bytes = worlds
        .current()
        .plugin_file(&id, &path)
        .ok_or("Модуль не включён или файла нет.")?;
    String::from_utf8(bytes).map_err(|_| "Файл модуля — не текст.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_world_is_saved_before_update() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("worlds");
        let open = Store::open(&root.join("open-world")).unwrap();
        open.set_meta("name", "Открытый").unwrap();
        let other = Store::open(&root.join("closed-world")).unwrap();
        other.set_meta("name", "Закрытый").unwrap();
        drop(other);

        let dest = dir.path().join("backups/перед-0.2.0");
        let n = backup_worlds(&root, &dest, "open-world", |path| {
            rustforge_storage::export_world(&open, path)
        })
        .unwrap();
        assert_eq!(n, 2);
        for (id, name) in [("open-world", "Открытый"), ("closed-world", "Закрытый")]
        {
            let back = dir.path().join("restored").join(id);
            std::fs::create_dir_all(back.parent().unwrap()).unwrap();
            rustforge_storage::import_world(&dest.join(format!("{id}.zip")), &back).unwrap();
            let store = Store::open(&back).unwrap();
            assert_eq!(store.meta("name").unwrap().as_deref(), Some(name));
        }
    }
}
