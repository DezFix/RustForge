//! Миры мастера: папки `worlds/<id>/` (SQLite + картинки), открытый мир,
//! создание, удаление, экспорт и импорт архивом.

use std::collections::BTreeMap;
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
    placed: RwLock<BTreeMap<String, PathBuf>>,
    /// Установленные игровые системы (пересобираются при установке и удалении).
    systems: RwLock<Arc<rustforge_systems::Registry>>,
    /// Папка систем, установленных мастером.
    own_systems: PathBuf,
    settings: PathBuf,
    current: RwLock<(String, Arc<Table>)>,
    app: AppHandle,
    forwarders: Mutex<Vec<JoinHandle<()>>>,
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Settings {
    last_world: Option<String>,
    /// Папка миров, выбранная мастером; нет — данные приложения.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    worlds_dir: Option<PathBuf>,
    /// Миры, для которых мастер выбрал своё место: id → папка мира.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    placed: BTreeMap<String, PathBuf>,
}

/// Где лежат миры: общая папка и миры, которым мастер выбрал своё место.
#[derive(Clone)]
struct Shelf {
    root: PathBuf,
    placed: BTreeMap<String, PathBuf>,
}

impl Shelf {
    fn dir(&self, id: &str) -> PathBuf {
        self.placed
            .get(id)
            .cloned()
            .unwrap_or_else(|| self.root.join(id))
    }

    fn exists(&self, id: &str) -> bool {
        let dir = self.dir(id);
        valid_id(id) && dir.join(DB_FILE).is_file() && !dir.join(DELETED_MARK).exists()
    }

    /// Миры по дате изменения (свежие первыми). Мир на отключённом диске в
    /// список не попадает и вернётся вместе с диском.
    fn ids(&self) -> Vec<String> {
        let mut ids: Vec<(String, std::time::SystemTime)> = std::fs::read_dir(&self.root)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|id| !self.placed.contains_key(id))
            .chain(self.placed.keys().cloned())
            .filter(|id| self.exists(id))
            .filter_map(|id| {
                let db = std::fs::metadata(self.dir(&id).join(DB_FILE)).ok()?;
                Some((id, db.modified().ok()?))
            })
            .collect();
        ids.sort_by_key(|(_, m)| std::cmp::Reverse(*m));
        ids.into_iter().map(|(id, _)| id).collect()
    }
}

fn read_settings(path: &Path) -> Settings {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn write_settings(path: &Path, s: &Settings) -> Result<()> {
    std::fs::write(path, serde_json::to_string(s)?)?;
    Ok(())
}

impl Worlds {
    /// Открыть последний мир (или создать первый).
    pub fn init(app: &AppHandle) -> Result<Self> {
        let data = app.path().app_data_dir()?;
        let settings = data.join("settings.json");
        let root = read_settings(&settings)
            .worlds_dir
            .filter(|dir| std::fs::create_dir_all(dir).is_ok())
            .unwrap_or_else(|| data.join("worlds"));
        std::fs::create_dir_all(&root)?;
        let placed = read_settings(&settings).placed;
        purge_deleted(&root, placed.values());
        let shelf = Shelf {
            root: root.clone(),
            placed: placed.clone(),
        };
        let own_systems = data.join("systems");
        let systems = Arc::new(load_systems(app, &own_systems));
        let last = read_settings(&settings)
            .last_world
            .filter(|id| shelf.exists(id));
        let id = last
            .or_else(|| shelf.ids().into_iter().next())
            .unwrap_or_else(|| DEFAULT_WORLD.to_owned());
        let table = open_table(&shelf.dir(&id), &systems)?;
        let worlds = Self {
            root,
            placed: RwLock::new(placed),
            systems: RwLock::new(systems),
            own_systems,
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

    fn shelf(&self) -> Shelf {
        Shelf {
            root: self.root.clone(),
            placed: self
                .placed
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
        }
    }

    /// Запомнить место мира (`None` — забыть).
    fn place(&self, id: &str, dir: Option<PathBuf>) -> Result<()> {
        let mut placed = self.placed.write().unwrap_or_else(|e| e.into_inner());
        match dir {
            Some(dir) => placed.insert(id.to_owned(), dir),
            None => placed.remove(id),
        };
        let mut s = read_settings(&self.settings);
        s.placed = placed.clone();
        write_settings(&self.settings, &s)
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
        let shelf = self.shelf();
        let (current_id, table) = (self.current_id(), self.current());
        let out = dest.clone();
        tauri::async_runtime::spawn_blocking(move || {
            backup_worlds(&shelf, &out, &current_id, |path| {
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

    fn current_id(&self) -> String {
        self.current
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .0
            .clone()
    }

    /// Открыть другой мир. Возвращает новый стол.
    fn switch(&self, id: &str) -> Result<Arc<Table>> {
        let table = open_table(&self.shelf().dir(id), &self.registry())?;
        *self.current.write().unwrap_or_else(|e| e.into_inner()) = (id.to_owned(), table.clone());
        self.forward(&table);
        self.remember(id);
        let _ = self.app.emit(WORLD_EVENT, id);
        Ok(table)
    }

    fn remember(&self, id: &str) {
        let mut s = read_settings(&self.settings);
        s.last_world = Some(id.to_owned());
        if let Err(e) = write_settings(&self.settings, &s) {
            tracing::warn!("последний мир не запомнился: {e:#}");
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
        // Медиатека и папка мира — одно и то же: файл, положенный в папку,
        // появляется в медиатеке, удалённый — пропадает.
        let watched = Arc::downgrade(table);
        handles.push(tauri::async_runtime::spawn(async move {
            while let Some(table) = watched.upgrade() {
                let _ = tauri::async_runtime::spawn_blocking(move || table.sync_media()).await;
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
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
        let dir = self.shelf().dir(id);
        // Свежие записи SQLite лежат в журнале (`-wal`), а у нового мира
        // время создания папки: берётся самое позднее, чтобы «Сначала
        // недавние» ставили новый и только что открытый мир первым.
        let wal = format!("{DB_FILE}-wal");
        let modified = [dir.join(DB_FILE), dir.join(&wal), dir.clone()]
            .iter()
            .filter_map(|p| std::fs::metadata(p).ok())
            .flat_map(|m| [m.modified().ok(), m.created().ok()])
            .flatten()
            .filter_map(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .max()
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
                    .find_map(|s| s.map.as_ref().map(|m| m.picture().to_owned()))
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
            let store = Store::open_briefly(&dir)?;
            let meta = |k: &str| store.meta(k).ok().flatten().filter(|s| !s.is_empty());
            let scenes = store.scenes()?;
            let picture = meta(rustforge_server::META_PICTURE).or_else(|| {
                scenes
                    .iter()
                    .find_map(|s| s.map.as_ref().map(|m| m.picture().to_owned()))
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

fn open_table(dir: &Path, systems: &rustforge_systems::Registry) -> Result<Arc<Table>> {
    rustforge_server::open_world(Store::open(dir)?, systems)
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

/// Каждый мир с полки — архивом `<id>.zip` в `dest`. Открытый мир (`current`)
/// сохраняет `export_current`: его база занята столом.
fn backup_worlds(
    shelf: &Shelf,
    dest: &Path,
    current: &str,
    export_current: impl FnOnce(&Path) -> Result<()>,
) -> Result<usize> {
    std::fs::create_dir_all(dest)?;
    let ids = shelf.ids();
    let mut export_current = Some(export_current);
    for id in &ids {
        let file = dest.join(format!("{id}.zip"));
        match export_current.take_if(|_| id == current) {
            Some(export) => export(&file)?,
            None => {
                rustforge_storage::export_world(&Store::open_briefly(&shelf.dir(id))?, &file)?;
            }
        }
    }
    Ok(ids.len())
}

/// Метка «мир удалён, но база была занята».
const DELETED_MARK: &str = ".deleted";

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Новая папка мира внутри выбранной мастером: зовётся как мир, а если имя
/// занято — с номером.
fn fresh_dir(place: &Path, name: &str) -> Result<PathBuf> {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "\\/:*?\"<>|".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let words = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    // «Мир» в начале: так имя не совпадёт со служебным (CON, NUL).
    let base = format!("Мир {}", words.trim_matches('.').trim());
    let base = base.trim_end();
    for n in 1..1000 {
        let dir = place.join(if n == 1 {
            base.to_owned()
        } else {
            format!("{base} ({n})")
        });
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
    }
    anyhow::bail!("слишком много миров с таким именем")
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
    for id in worlds.shelf().ids() {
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
    place: Option<PathBuf>,
) -> Result<WorldInfo, String> {
    let id = uuid::Uuid::new_v4().simple().to_string();
    let registry = worlds.registry();
    let name = if name.trim().is_empty() {
        "Новый мир".to_owned()
    } else {
        name
    };
    // Папка миров и так общая: своё место нужно только вне её.
    let own = match place.filter(|p| !p.starts_with(&worlds.root)) {
        Some(place) => Some(
            fresh_dir(&place, &name)
                .map_err(|e| format!("В папку {} нельзя писать: {e:#}", place.display()))?,
        ),
        None => None,
    };
    let dir = own.clone().unwrap_or_else(|| worlds.root.join(&id));
    let made = (|| -> Result<Arc<Table>> {
        let store = Store::open_briefly(&dir)?;
        registry.assign(&store, system.as_deref().unwrap_or(LEGACY_SYSTEM))?;
        drop(store);
        let table = open_table(&dir, &registry)?;
        if own.is_some() {
            worlds.place(&id, own.clone())?;
        }
        Ok(table)
    })();
    let table = match made {
        Ok(table) => table,
        Err(e) => {
            // Папку только что создали мы сами.
            let _ = std::fs::remove_dir_all(&dir);
            return Err(format!("Мир не создан: {e:#}"));
        }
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
    if !worlds.shelf().exists(&id) {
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
    if !worlds.shelf().exists(&id) {
        return Err("Такого мира нет.".into());
    }
    if worlds.current_id() == id {
        let next = match worlds.shelf().ids().into_iter().find(|w| *w != id) {
            Some(next) => next,
            None => world_create(worlds.clone(), String::new(), None, None, None)?.id,
        };
        let table = worlds.switch(&next).map_err(err)?;
        gate.reopen_with(table).await?;
    }
    let dir = worlds.shelf().dir(&id);
    for _ in 0..10 {
        if std::fs::remove_dir_all(&dir).is_ok() || !dir.exists() {
            return worlds.place(&id, None).map_err(err);
        }
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
    std::fs::write(dir.join(DELETED_MARK), b"").map_err(err)?;
    tracing::warn!("мир {id} занят — будет удалён при следующем запуске");
    Ok(())
}

/// Удалить миры, помеченные к удалению (их база была занята).
fn purge_deleted<'a>(root: &Path, placed: impl Iterator<Item = &'a PathBuf>) {
    let shared = std::fs::read_dir(root).into_iter().flatten().flatten();
    for dir in shared.map(|e| e.path()).chain(placed.cloned()) {
        if dir.join(DELETED_MARK).is_file() {
            let _ = std::fs::remove_dir_all(dir);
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
    let shelf = worlds.shelf();
    if !shelf.exists(&id) || !rustforge_storage::is_safe_asset_name(&name) {
        return Err("Картинка не найдена.".into());
    }
    let bytes = std::fs::read(shelf.dir(&id).join(ASSETS_DIR).join(&name)).map_err(err)?;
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
                builtin: !i.source.starts_with(&worlds.own_systems),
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
        .map(|i| i.source)
        .filter(|p| p.starts_with(&worlds.own_systems))
        .ok_or("Эту систему удалить нельзя: она пришла с приложением.")?;
    let used: Vec<String> = worlds
        .shelf()
        .ids()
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

/// Скопировать мир `from` в ещё не существующую папку `to`. Базу пишет
/// `save_db` целостной копией: у открытого мира она занята столом, и простое
/// копирование файла могло бы её испортить. Недописанная копия остаётся во
/// временной папке и миром не считается.
fn copy_world(from: &Path, to: &Path, save_db: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let name = to.file_name().unwrap_or_default().to_string_lossy();
    let staging = to.with_file_name(format!(".copy-{name}"));
    if staging.exists() {
        std::fs::remove_dir_all(&staging)?;
    }
    std::fs::create_dir_all(&staging)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        // База и её журналы (`-wal`, `-shm`) — в `save_db`.
        if entry.file_name().to_string_lossy().starts_with(DB_FILE) {
            continue;
        }
        let dest = staging.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &dest)?;
        } else {
            std::fs::copy(entry.path(), dest)?;
        }
    }
    save_db(&staging.join(DB_FILE))?;
    std::fs::rename(staging, to)?;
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
// Место хранения
// ---------------------------------------------------------------------------

/// Где лежат миры и медиатека открытого мира.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageInfo {
    worlds: String,
    media: String,
    /// Выбрана новая папка: заработает после перезапуска.
    pending: Option<String>,
}

#[tauri::command]
pub fn storage_info(worlds: State<'_, Worlds>) -> StorageInfo {
    let pending = read_settings(&worlds.settings)
        .worlds_dir
        .filter(|dir| dir != &worlds.root)
        .map(|dir| dir.display().to_string());
    StorageInfo {
        worlds: worlds.root.display().to_string(),
        media: worlds
            .shelf()
            .dir(&worlds.current_id())
            .join(ASSETS_DIR)
            .display()
            .to_string(),
        pending,
    }
}

/// Открыть папку миров (`worlds`) или медиатеки (`media`) в проводнике.
#[tauri::command]
pub fn storage_open(worlds: State<'_, Worlds>, which: String) -> Result<(), String> {
    let dir = match which.as_str() {
        "media" => worlds.shelf().dir(&worlds.current_id()).join(ASSETS_DIR),
        _ => worlds.root.clone(),
    };
    std::fs::create_dir_all(&dir).map_err(err)?;
    #[cfg(target_os = "windows")]
    let program = "explorer";
    #[cfg(target_os = "macos")]
    let program = "open";
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let program = "xdg-open";
    std::process::Command::new(program)
        .arg(&dir)
        .spawn()
        .map_err(err)?;
    Ok(())
}

/// Новая общая папка миров: миры из прежней копируются туда (старые остаются на месте),
/// приложение берёт её после перезапуска.
#[tauri::command]
pub async fn storage_move(worlds: State<'_, Worlds>, path: PathBuf) -> Result<String, String> {
    let target = path.join("RustForge Миры");
    if target.starts_with(&worlds.root) {
        return Err("Выберите папку вне текущей папки миров.".into());
    }
    std::fs::create_dir_all(&target).map_err(|e| format!("В эту папку нельзя писать: {e}"))?;
    let probe = target.join(".rustforge-probe");
    std::fs::write(&probe, b"ok").map_err(|e| format!("В эту папку нельзя писать: {e}"))?;
    let _ = std::fs::remove_file(probe);
    let (root, dest) = (worlds.root.clone(), target.clone());
    let (current_id, table) = (worlds.current_id(), worlds.current());
    let copied = tauri::async_runtime::spawn_blocking(move || {
        let mut copied = 0;
        // Миры со своим местом остаются там, где их держит мастер.
        let shared = Shelf {
            root: root.clone(),
            placed: BTreeMap::new(),
        };
        for id in shared.ids() {
            let (from, to) = (root.join(&id), dest.join(&id));
            if to.exists() {
                continue;
            }
            copy_world(&from, &to, |db| {
                if id == current_id {
                    table.with_store(|s| s.backup_to(db))
                } else {
                    Store::open_briefly(&from)?.backup_to(db)
                }
            })
            .map_err(|e| format!("Мир «{id}» не скопировался: {e:#}"))?;
            copied += 1;
        }
        Ok::<_, String>(copied)
    })
    .await
    .map_err(err)??;
    let mut s = read_settings(&worlds.settings);
    s.worlds_dir = Some(target.clone());
    write_settings(&worlds.settings, &s)
        .map_err(|e| format!("Миры скопированы, но новая папка не запомнилась: {e:#}"))?;
    Ok(format!(
        "Скопировано миров: {copied}. Новая папка: {}. Перезапустите приложение; старые миры остаются на прежнем месте.",
        target.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_world_is_copied_whole() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("a"), dir.path().join("b"));
        let open = Store::open(&from).unwrap();
        open.set_meta("name", "Открытый").unwrap();
        let asset = open.put_asset(b"map", "png").unwrap();
        // Прерванная попытка миром не стала и не мешает новой.
        assert!(copy_world(&from, &to, |_| anyhow::bail!("диск полон")).is_err());
        assert!(!to.exists());
        copy_world(&from, &to, |db| open.backup_to(db)).unwrap();
        let copy = Store::open(&to).unwrap();
        assert_eq!(copy.meta("name").unwrap().as_deref(), Some("Открытый"));
        assert!(copy.asset_path(&asset).is_some());
    }

    #[test]
    fn world_lives_where_the_master_put_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("worlds");
        let place = dir.path().join("Мои игры");
        std::fs::create_dir_all(&place).unwrap();
        drop(Store::open_briefly(&root.join("shared")).unwrap());
        let own = fresh_dir(&place, "Тень: над/долиной?").unwrap();
        assert_eq!(own, place.join("Мир Тень над долиной"));
        assert_eq!(
            fresh_dir(&place, "Тень над долиной").unwrap(),
            place.join("Мир Тень над долиной (2)")
        );
        drop(Store::open_briefly(&own).unwrap());
        let shelf = Shelf {
            root,
            placed: [
                ("own".to_owned(), own.clone()),
                // Диск отключён: мир не виден, но и полку не ломает.
                ("gone".to_owned(), dir.path().join("нет такой")),
            ]
            .into(),
        };
        let mut ids = shelf.ids();
        ids.sort();
        assert_eq!(ids, ["own", "shared"]);
        assert_eq!(shelf.dir("own"), own);
        assert!(!shelf.exists("gone"));
        // Настройки прежних версий читаются без выбранных мест.
        let old: Settings = serde_json::from_str(r#"{"lastWorld":"shared"}"#).unwrap();
        assert!(old.placed.is_empty());
    }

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
        let shelf = Shelf {
            root,
            placed: BTreeMap::new(),
        };
        let n = backup_worlds(&shelf, &dest, "open-world", |path| {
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
