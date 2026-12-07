//! Миры мастера: папки `worlds/<id>/` (SQLite + картинки), открытый мир,
//! создание, удаление, экспорт и импорт архивом.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::UNIX_EPOCH;

use anyhow::{Context, Result};
use rustforge_protocol::{ClientMsg, MASTER_ID, WorldInfo};
use rustforge_server::Table;
use rustforge_storage::{DB_FILE, Store};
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
    /// Установленные игровые системы.
    systems: Arc<rustforge_systems::Registry>,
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
        let settings = data.join("settings.json");
        let systems = Arc::new(load_systems(app, &data));
        let last = std::fs::read_to_string(&settings)
            .ok()
            .and_then(|s| serde_json::from_str::<Settings>(&s).ok())
            .and_then(|s| s.last_world)
            .filter(|id| world_exists(&root, id));
        let id = last
            .or_else(|| list_ids(&root).into_iter().next())
            .unwrap_or_else(|| DEFAULT_WORLD.to_owned());
        let table = open_table(&root, &systems, &id)?;
        let worlds = Self {
            root,
            systems,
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

    fn current_id(&self) -> String {
        self.current
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .0
            .clone()
    }

    /// Открыть другой мир. Возвращает новый стол.
    fn switch(&self, id: &str) -> Result<Arc<Table>> {
        let table = open_table(&self.root, &self.systems, id)?;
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
        let (name, campaigns, scenes) = if cur_id == id {
            let lib = cur
                .snapshot(MASTER_ID, None)
                .library
                .context("у мастера всегда есть библиотека")?;
            (lib.world_name, lib.campaigns.len(), lib.scenes.len())
        } else {
            let store = Store::open(&dir)?;
            (
                store.meta("name")?.unwrap_or_else(|| "Новый мир".into()),
                store.campaigns()?.len(),
                store.scenes()?.len(),
            )
        };
        Ok(WorldInfo {
            id: id.to_owned(),
            name,
            campaigns: campaigns as u32,
            scenes: scenes as u32,
            modified,
            open: cur_id == id,
        })
    }
}

fn open_table(root: &Path, systems: &rustforge_systems::Registry, id: &str) -> Result<Arc<Table>> {
    rustforge_server::open_world(Store::open(&root.join(id))?, systems)
}

/// Встроенная D&D 5e, системы из поставки (`<ресурсы>/systems`) и
/// установленные мастером (`<данные>/systems`).
fn load_systems(app: &AppHandle, data: &Path) -> rustforge_systems::Registry {
    let mut registry = rustforge_systems::Registry::new();
    registry.add_builtin(Arc::new(rustforge_dnd5e::Dnd5e));
    if let Ok(resources) = app.path().resource_dir() {
        registry.scan(&resources.join("systems"));
    }
    let own = data.join("systems");
    let _ = std::fs::create_dir_all(&own);
    registry.scan(&own);
    for (path, reason) in &registry.broken {
        tracing::warn!("система {} не загружена: {reason}", path.display());
    }
    registry
}

fn world_exists(root: &Path, id: &str) -> bool {
    valid_id(id) && root.join(id).join(DB_FILE).is_file()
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

#[tauri::command]
pub fn world_create(worlds: State<'_, Worlds>, name: String) -> Result<WorldInfo, String> {
    let id = uuid::Uuid::new_v4().simple().to_string();
    let table = open_table(&worlds.root, &worlds.systems, &id).map_err(err)?;
    let name = if name.trim().is_empty() {
        "Новый мир".to_owned()
    } else {
        name
    };
    table.act(MASTER_ID, ClientMsg::RenameWorld { name });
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

#[tauri::command]
pub fn world_delete(worlds: State<'_, Worlds>, id: String) -> Result<(), String> {
    if !world_exists(&worlds.root, &id) {
        return Err("Такого мира нет.".into());
    }
    if worlds.current_id() == id {
        return Err("Нельзя удалить открытый мир — сначала откройте другой.".into());
    }
    std::fs::remove_dir_all(worlds.root.join(&id)).map_err(err)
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
