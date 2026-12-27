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
use crate::moving;

/// Событие для окна мастера: сообщение стола (`ServerMsg`).
pub const TABLE_EVENT: &str = "table://msg";
/// Событие: открыт другой мир — окну нужно перезапросить снимок.
pub const WORLD_EVENT: &str = "world://changed";
const DEFAULT_WORLD: &str = "default";

pub struct Worlds {
    /// Общая папка миров; мастер может сменить её на ходу.
    home: RwLock<Place>,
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
    /// Папка миров; нет — миры прежней версии ещё в данных приложения.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    worlds_dir: Option<PathBuf>,
    /// Прежняя папка миров: при запуске из неё доносится изменённое.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    moved_from: Option<PathBuf>,
    /// Миры, для которых мастер выбрал своё место: id → папка мира.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    placed: BTreeMap<String, PathBuf>,
    /// Как мастера видят за столом; пусто — «Мастер».
    #[serde(default, skip_serializing_if = "String::is_empty")]
    master_name: String,
    /// Язык окна мастера; нет — ещё не выбран.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lang: Option<String>,
    /// Приветствие показано (нет поля — настройки прежней версии).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    welcomed: Option<bool>,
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
        let mut saved = read_settings(&settings);
        // Приветствие — только новой установке: у прежних уже есть миры.
        let known = saved.last_world.is_some();
        saved.welcomed.get_or_insert(known);
        let home = choose_place(
            &mut saved,
            data.join("worlds"),
            app.path().document_dir().ok(),
        );
        let root = home.root.clone();
        std::fs::create_dir_all(&root)?;
        write_settings(&settings, &saved)?;
        if let Some(why) = &home.warning {
            tracing::warn!("{why}");
        }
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
            home: RwLock::new(home),
            placed: RwLock::new(placed),
            systems: RwLock::new(systems),
            own_systems,
            settings,
            current: RwLock::new((id.clone(), table.clone())),
            app: app.clone(),
            forwarders: Mutex::new(Vec::new()),
        };
        table.set_master_name(&saved.master_name);
        worlds.forward(&table);
        worlds.remember(&id);
        tracing::info!("мир открыт: {id}");
        Ok(worlds)
    }

    fn home(&self) -> Place {
        self.home.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn root(&self) -> PathBuf {
        self.home().root
    }

    fn shelf(&self) -> Shelf {
        Shelf {
            root: self.root(),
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
        let dest = self.root().join(&id);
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
        let root = self.root();
        let data = root.parent().unwrap_or(&root);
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
        table.set_master_name(&read_settings(&self.settings).master_name);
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
    let own = match place.filter(|p| !p.starts_with(worlds.root())) {
        Some(place) => Some(
            fresh_dir(&place, &name)
                .map_err(|e| format!("В папку {} нельзя писать: {e:#}", place.display()))?,
        ),
        None => None,
    };
    let dir = own.clone().unwrap_or_else(|| worlds.root().join(&id));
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
pub fn copy_world(from: &Path, to: &Path, save_db: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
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
    /// Папка в «Документах», куда предлагается перенести миры.
    offer: Option<String>,
    /// Своя папка миров недоступна — и почему.
    warning: Option<String>,
}

#[tauri::command]
pub fn storage_info(worlds: State<'_, Worlds>) -> StorageInfo {
    let saved = read_settings(&worlds.settings);
    let show = |dir: PathBuf| dir.display().to_string();
    // Мастер уже выбрал: перенёс или оставил на месте.
    let home = worlds.home();
    let offer = home.offer.filter(|_| saved.worlds_dir.is_none());
    StorageInfo {
        worlds: show(home.root),
        media: worlds
            .shelf()
            .dir(&worlds.current_id())
            .join(ASSETS_DIR)
            .display()
            .to_string(),
        offer: offer.map(show),
        warning: home.warning,
    }
}

/// Открыть папку миров (`worlds`) или медиатеки (`media`) в проводнике.
#[tauri::command]
pub fn storage_open(worlds: State<'_, Worlds>, which: String) -> Result<(), String> {
    let dir = match which.as_str() {
        "media" => worlds.shelf().dir(&worlds.current_id()).join(ASSETS_DIR),
        _ => worlds.root(),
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

/// Сколько миров в общей папке, сколько они занимают и сколько места на диске.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageUsage {
    worlds: usize,
    bytes: u64,
    free: Option<u64>,
}

#[tauri::command]
pub async fn storage_usage(worlds: State<'_, Worlds>) -> Result<StorageUsage, String> {
    let root = worlds.root();
    tauri::async_runtime::spawn_blocking(move || StorageUsage {
        worlds: shared(&root).len(),
        bytes: moving::size(&root),
        free: fs4::available_space(&root).ok(),
    })
    .await
    .map_err(err)
}

/// Какой станет папка миров, если мастер выбрал `path`.
#[tauri::command]
pub fn storage_target(path: PathBuf) -> String {
    moving::target_dir(&path).display().to_string()
}

/// Сменить общую папку миров: `carry` — вместе с мирами. Прежние папки миров
/// удаляются после проверки каждой копии. Перезапуск не нужен.
#[tauri::command]
pub async fn storage_move(
    worlds: State<'_, Worlds>,
    gate: State<'_, Gate>,
    path: PathBuf,
    carry: bool,
) -> Result<String, String> {
    if carry {
        relocate(worlds, gate, moving::target_dir(&path)).await
    } else {
        change_home(worlds, gate, moving::target_dir(&path)).await
    }
}

/// Согласие на перенос из данных приложения в «Документы».
#[tauri::command]
pub async fn storage_move_default(
    worlds: State<'_, Worlds>,
    gate: State<'_, Gate>,
) -> Result<String, String> {
    let target = worlds
        .home()
        .offer
        .ok_or("Переносить некуда: папка «Документы» не найдена.")?;
    relocate(worlds, gate, target).await
}

/// Мастер оставляет миры там, где они лежат: больше не спрашивать.
#[tauri::command]
pub fn storage_keep(worlds: State<'_, Worlds>) -> Result<(), String> {
    let mut s = read_settings(&worlds.settings);
    s.worlds_dir = Some(worlds.root());
    write_settings(&worlds.settings, &s).map_err(err)
}

/// Миры самой общей папки: те, что мастер держит в своих местах, не в счёт.
fn shared(root: &Path) -> Vec<String> {
    Shelf {
        root: root.to_owned(),
        placed: BTreeMap::new(),
    }
    .ids()
}

impl Worlds {
    /// Новая общая папка миров.
    fn settle(&self, root: PathBuf) -> Result<()> {
        let mut s = read_settings(&self.settings);
        s.worlds_dir = Some(root.clone());
        s.moved_from = None;
        write_settings(&self.settings, &s)?;
        *self.home.write().unwrap_or_else(|e| e.into_inner()) = Place {
            root,
            offer: None,
            warning: None,
        };
        Ok(())
    }
}

fn other_folder(from: &Path, to: &Path) -> Result<(), String> {
    if to.starts_with(from) || from.starts_with(to) {
        return Err("Выберите папку вне текущей папки миров.".into());
    }
    Ok(())
}

/// Перенести миры в `target` и работать уже там.
async fn relocate(
    worlds: State<'_, Worlds>,
    gate: State<'_, Gate>,
    target: PathBuf,
) -> Result<String, String> {
    let root = worlds.root();
    other_folder(&root, &target)?;
    writable(&target)?;
    let ids = shared(&root);
    let current = worlds.current_id();
    let table = worlds.current();
    let (from, to, moved, open) = (root.clone(), target.clone(), ids.clone(), current.clone());
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        let need = moved.iter().map(|id| moving::size(&from.join(id))).sum();
        if fs4::available_space(&to).is_ok_and(|free| free < need) {
            return Err("На этом диске не хватает места для миров.".into());
        }
        moving::copy_all(&from, &to, &moved, &open, |db| {
            table.with_store(|s| s.backup_to(db))
        })
        .map_err(|e| format!("Миры не перенесены: {e:#}."))
    })
    .await
    .map_err(err)??;

    let here = ids.contains(&current);
    let done = (|| -> Result<()> {
        if here {
            let store = worlds.current().close()?;
            moving::finish_open(&root.join(&current), &target.join(&current), &store)?;
        }
        worlds.settle(target.clone())
    })();
    if here {
        // Стол закрыт: он открывается заново — из новой папки или, если
        // перенос сорвался, из прежней.
        let table = worlds.switch(&current).map_err(err)?;
        gate.reopen_with(table).await?;
    }
    let gone = |root: &Path| ids.iter().map(|id| root.join(id)).collect::<Vec<_>>();
    let discard =
        |dirs: Vec<PathBuf>| tauri::async_runtime::spawn_blocking(move || moving::discard(&dirs));
    if let Err(e) = done {
        let _ = discard(gone(&target)).await;
        return Err(format!("Миры не перенесены: {e:#}."));
    }
    let left = discard(gone(&root)).await.map_err(err)?;
    // Папка удаляется, только если в ней больше ничего нет.
    let _ = std::fs::remove_dir(&root);
    let count = ids.len();
    Ok(if left.is_empty() {
        format!(
            "Миры перенесены: {count}. Новая папка: {}.",
            target.display()
        )
    } else {
        format!(
            "Миры перенесены: {count}. Новая папка: {}. Старые копии заняты другой программой и остались в «{}».",
            target.display(),
            root.display()
        )
    })
}

/// Работать с мирами папки `target`; прежние остаются где были.
async fn change_home(
    worlds: State<'_, Worlds>,
    gate: State<'_, Gate>,
    target: PathBuf,
) -> Result<String, String> {
    let root = worlds.root();
    other_folder(&root, &target)?;
    writable(&target)?;
    let current = worlds.current_id();
    let before = worlds.shelf().dir(&current);
    worlds.settle(target.clone()).map_err(err)?;
    if worlds.shelf().dir(&current) != before {
        let next = match worlds.shelf().ids().into_iter().next() {
            Some(id) => id,
            None => world_create(worlds.clone(), String::new(), None, None, None)?.id,
        };
        let table = worlds.switch(&next).map_err(err)?;
        gate.reopen_with(table).await?;
    }
    Ok(format!(
        "Папка миров: {}. Прежние миры остались в «{}».",
        target.display(),
        root.display()
    ))
}

// ---------------------------------------------------------------------------
// Копии мира
// ---------------------------------------------------------------------------

/// Копия мира в окне «Копии».
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    file: String,
    at: i64,
    heroes: u32,
    scenes: u32,
}

/// Копии мира, свежие первыми.
#[tauri::command]
pub fn world_backups(worlds: State<'_, Worlds>, id: String) -> Result<Vec<BackupInfo>, String> {
    let shelf = worlds.shelf();
    if !shelf.exists(&id) {
        return Err("Такого мира нет.".into());
    }
    Ok(rustforge_storage::backups(&shelf.dir(&id))
        .into_iter()
        .map(|b| BackupInfo {
            file: b.file,
            at: b.at,
            heroes: b.heroes,
            scenes: b.scenes,
        })
        .collect())
}

/// Вернуть мир к копии. Нынешнее состояние само сохраняется ещё одной копией.
#[tauri::command]
pub async fn world_restore(
    worlds: State<'_, Worlds>,
    gate: State<'_, Gate>,
    id: String,
    file: String,
) -> Result<WorldInfo, String> {
    let shelf = worlds.shelf();
    if !shelf.exists(&id) {
        return Err("Такого мира нет.".into());
    }
    let open = worlds.current_id() == id;
    let done = if open {
        worlds.current().close()
    } else {
        Store::open_briefly(&shelf.dir(&id))
    }
    .and_then(|mut store| store.restore(&file));
    if open {
        // Стол закрыт в любом случае: мир открывается заново.
        let table = worlds.switch(&id).map_err(err)?;
        gate.reopen_with(table).await?;
    }
    done.map_err(|e| format!("Мир не возвращён: {e:#}."))?;
    worlds.info(&id).map_err(err)
}

/// Открыть копию отдельным миром с названием `name`; исходный мир не меняется.
#[tauri::command]
pub async fn world_from_backup(
    worlds: State<'_, Worlds>,
    id: String,
    file: String,
    name: String,
) -> Result<WorldInfo, String> {
    let shelf = worlds.shelf();
    if !shelf.exists(&id) {
        return Err("Такого мира нет.".into());
    }
    let new = uuid::Uuid::new_v4().simple().to_string();
    let (from, dest) = (shelf.dir(&id), worlds.root().join(&new));
    tauri::async_runtime::spawn_blocking(move || -> Result<()> {
        rustforge_storage::backup_to_world(&from, &file, &dest)?;
        if !name.trim().is_empty() {
            Store::open_briefly(&dest)?.set_meta("name", name.trim())?;
        }
        Ok(())
    })
    .await
    .map_err(err)?
    .map_err(|e| format!("Копия не открылась: {e:#}."))?;
    worlds.info(&new).map_err(err)
}

// ---------------------------------------------------------------------------
// Настройки мастера и первый запуск
// ---------------------------------------------------------------------------

/// Настройки окна мастера.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Prefs {
    master_name: String,
    lang: Option<String>,
    /// Пора показать приветствие.
    welcome: bool,
}

#[tauri::command]
pub fn prefs_get(worlds: State<'_, Worlds>) -> Prefs {
    let s = read_settings(&worlds.settings);
    Prefs {
        master_name: s.master_name,
        lang: s.lang,
        welcome: s.welcomed == Some(false),
    }
}

/// Изменить настройки: `None` — оставить как есть.
#[tauri::command]
pub fn prefs_set(
    worlds: State<'_, Worlds>,
    master_name: Option<String>,
    lang: Option<String>,
    welcome: Option<bool>,
) -> Result<(), String> {
    let mut s = read_settings(&worlds.settings);
    if let Some(name) = master_name {
        name.trim().clone_into(&mut s.master_name);
        worlds.current().set_master_name(&s.master_name);
    }
    s.lang = lang.or(s.lang);
    s.welcomed = welcome.map(|w| !w).or(s.welcomed);
    write_settings(&worlds.settings, &s).map_err(err)
}

/// Архив мира-примера: его приносит игровая система (`example-en.zip` для
/// языка, иначе `example.zip`).
fn example(worlds: &Worlds, lang: Option<&str>) -> Option<PathBuf> {
    let registry = worlds.registry();
    let dirs: Vec<PathBuf> = registry.list().into_iter().map(|i| i.source).collect();
    let find = |name: &str| dirs.iter().map(|d| d.join(name)).find(|f| f.is_file());
    lang.filter(|l| valid_id(l))
        .and_then(|l| find(&format!("example-{l}.zip")))
        .or_else(|| find("example.zip"))
}

#[tauri::command]
pub fn example_ready(worlds: State<'_, Worlds>) -> bool {
    example(&worlds, None).is_some()
}

/// Добавить мир-пример на полку (не открывая его).
#[tauri::command]
pub async fn world_example(
    worlds: State<'_, Worlds>,
    lang: Option<String>,
) -> Result<WorldInfo, String> {
    let file = example(&worlds, lang.as_deref()).ok_or("Мира-примера в этой сборке нет.")?;
    worlds.import_archive(file).await
}

/// Убрать пустой мир, который приложение само завело при первом запуске:
/// мастер выбрал другой. Мир, в котором что-то сделано, не трогается.
#[tauri::command]
pub fn world_drop_blank(worlds: State<'_, Worlds>) -> Result<(), String> {
    let shelf = worlds.shelf();
    if worlds.current_id() == DEFAULT_WORLD || !shelf.exists(DEFAULT_WORLD) {
        return Ok(());
    }
    let dir = shelf.dir(DEFAULT_WORLD);
    if blank(&dir).unwrap_or(false) {
        let _ = std::fs::remove_dir_all(dir);
    }
    Ok(())
}

/// В мире ничего не сделано: одна пустая сцена и ни одного своего файла.
fn blank(dir: &Path) -> Result<bool> {
    let store = Store::open_briefly(dir)?;
    let scenes = store.scenes()?;
    let empty = |id: &str| -> Result<bool> {
        Ok(store.tokens(id)?.is_empty()
            && store.objects(id)?.is_empty()
            && store.notes(id)?.is_empty()
            && store.walls(id)?.is_empty())
    };
    Ok(scenes.len() <= 1
        && scenes.iter().all(|s| s.map.is_none())
        && scenes
            .iter()
            .try_fold(true, |ok, s| Ok::<_, anyhow::Error>(ok && empty(&s.id)?))?
        && store.characters::<serde_json::Value>()?.is_empty()
        && store.articles()?.is_empty()
        && store.players()?.is_empty()
        && store.last_chat_id()? == 0
        && moving::size(&dir.join(ASSETS_DIR)) == 0)
}

/// Можно ли писать в папку (создаётся, если её нет).
fn writable(dir: &Path) -> Result<(), String> {
    let refuse = |e: std::io::Error| format!("В папку «{}» нельзя писать: {e}", dir.display());
    std::fs::create_dir_all(dir).map_err(refuse)?;
    let probe = dir.join(".rustforge-probe");
    std::fs::write(&probe, b"ok").map_err(refuse)?;
    let _ = std::fs::remove_file(probe);
    Ok(())
}

/// Где приложение берёт миры.
#[derive(Clone)]
struct Place {
    root: PathBuf,
    /// Куда предложить перенести миры из данных приложения.
    offer: Option<PathBuf>,
    /// Почему миры лежат не там, где должны.
    warning: Option<String>,
}

/// Папка миров при запуске: выбранная мастером, иначе «Документы» для новой
/// установки. Миры прежних версий остаются в `old`, пока мастер не согласится
/// на перенос.
fn choose_place(settings: &mut Settings, old: PathBuf, documents: Option<PathBuf>) -> Place {
    let default = documents.map(|d| d.join("RustForge").join("Миры"));
    let fallback = |old: PathBuf, why: String| Place {
        warning: Some(format!("{why} Сейчас миры берутся из «{}».", old.display())),
        root: old,
        offer: None,
    };
    if let Some(dir) = settings.worlds_dir.clone() {
        if let Err(why) = writable(&dir) {
            return fallback(old, format!("{why}."));
        }
        // Мастер мог играть и после копирования, до перезапуска.
        if let Some(from) = settings.moved_from.clone() {
            if let Err(e) = catch_up(&from, &dir) {
                return fallback(from, format!("Перенос миров не закончен: {e:#}."));
            }
            settings.moved_from = None;
        }
        return Place {
            root: dir,
            offer: None,
            warning: None,
        };
    }
    let shelf = Shelf {
        root: old.clone(),
        placed: BTreeMap::new(),
    };
    let Some(default) = default else {
        return Place {
            root: old,
            offer: None,
            warning: None,
        };
    };
    if !shelf.ids().is_empty() {
        return Place {
            root: old,
            offer: Some(default),
            warning: None,
        };
    }
    match writable(&default) {
        Ok(()) => {
            settings.worlds_dir = Some(default.clone());
            Place {
                root: default,
                offer: None,
                warning: None,
            }
        }
        Err(why) => fallback(old, format!("{why}.")),
    }
}

/// Донести в новую папку то, что изменилось в старой после копирования.
/// Более свежий мир в новой папке не трогается.
fn catch_up(from_root: &Path, to_root: &Path) -> Result<()> {
    let shelf = Shelf {
        root: from_root.to_owned(),
        placed: BTreeMap::new(),
    };
    for id in shelf.ids() {
        let (from, to) = (from_root.join(&id), to_root.join(&id));
        let save = |db: &Path| Store::open_briefly(&from)?.backup_to(db);
        if !to.exists() {
            copy_world(&from, &to, save)?;
        } else if changed(&from) > changed(&to) {
            copy_missing(&from, &to)?;
            let fresh = to.join(".moved.db");
            save(&fresh)?;
            for tail in ["-wal", "-shm"] {
                let _ = std::fs::remove_file(to.join(format!("{DB_FILE}{tail}")));
            }
            std::fs::rename(fresh, to.join(DB_FILE))?;
        }
    }
    Ok(())
}

/// Когда мир последний раз менялся: последние записи могут быть в журнале.
fn changed(dir: &Path) -> Option<std::time::SystemTime> {
    [DB_FILE.to_owned(), format!("{DB_FILE}-wal")]
        .iter()
        .filter_map(|f| std::fs::metadata(dir.join(f)).ok()?.modified().ok())
        .max()
}

/// Файлы мира, которых в копии ещё нет (база — отдельно).
pub fn copy_missing(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let dest = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_missing(&entry.path(), &dest)?;
        } else if !dest.exists() && !entry.file_name().to_string_lossy().starts_with(DB_FILE) {
            std::fs::copy(entry.path(), dest)?;
        }
    }
    Ok(())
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
    fn new_installs_keep_worlds_in_documents_and_old_ones_are_asked() {
        let dir = tempfile::tempdir().unwrap();
        let (old, docs) = (dir.path().join("worlds"), dir.path().join("Документы"));
        let default = docs.join("RustForge").join("Миры");

        // Новая установка: сразу «Документы», выбор запоминается.
        let mut fresh = Settings::default();
        let place = choose_place(&mut fresh, old.clone(), Some(docs.clone()));
        assert_eq!((place.root, place.offer), (default.clone(), None));
        assert_eq!(fresh.worlds_dir.as_ref(), Some(&default));

        // Миры прежней версии остаются на месте, пока мастер не согласится.
        drop(Store::open_briefly(&old.join("mine")).unwrap());
        let mut settings = Settings::default();
        let place = choose_place(&mut settings, old.clone(), Some(docs));
        assert_eq!((place.root, place.offer), (old.clone(), Some(default)));
        assert!(settings.worlds_dir.is_none());

        // Папки нет и создать её нельзя (на её пути файл): предупреждение.
        let file = dir.path().join("файл");
        std::fs::write(&file, b"").unwrap();
        settings.worlds_dir = Some(file.join("Миры"));
        let place = choose_place(&mut settings, old.clone(), None);
        assert_eq!(place.root, old);
        assert!(place.warning.unwrap().contains("нельзя писать"));
        assert!(settings.worlds_dir.is_some(), "выбор мастера не забыт");
    }

    #[test]
    fn play_after_the_copy_is_not_lost() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join("a"), dir.path().join("b"));
        let open = Store::open(&old.join("game")).unwrap();
        open.set_meta("name", "До переноса").unwrap();
        copy_world(&old.join("game"), &new.join("game"), |db| {
            open.backup_to(db)
        })
        .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        // Мастер ещё играет в старой папке: правка, картинка и новый мир.
        open.set_meta("name", "После переноса").unwrap();
        let asset = open.put_asset(b"late", "png").unwrap();
        drop(open);
        drop(Store::open_briefly(&old.join("late")).unwrap());

        let mut settings = Settings {
            worlds_dir: Some(new.clone()),
            moved_from: Some(old.clone()),
            ..Settings::default()
        };
        let place = choose_place(&mut settings, dir.path().join("worlds"), None);
        assert_eq!(place.root, new);
        assert!(settings.moved_from.is_none());
        let copy = Store::open(&new.join("game")).unwrap();
        assert_eq!(
            copy.meta("name").unwrap().as_deref(),
            Some("После переноса")
        );
        assert!(copy.asset_path(&asset).is_some());
        assert!(new.join("late").join(DB_FILE).is_file());

        // Свежий мир новой папки старым не затирается.
        std::thread::sleep(std::time::Duration::from_millis(30));
        copy.set_meta("name", "Новая папка").unwrap();
        drop(copy);
        catch_up(&old, &new).unwrap();
        let copy = Store::open(&new.join("game")).unwrap();
        assert_eq!(copy.meta("name").unwrap().as_deref(), Some("Новая папка"));
    }

    #[test]
    fn only_an_untouched_world_is_blank() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        assert!(blank(dir.path()).unwrap());
        store
            .save_character("a", &serde_json::json!({ "id": "a" }))
            .unwrap();
        assert!(!blank(dir.path()).unwrap());
        store.delete_character("a").unwrap();
        store.put_asset(b"map", "png").unwrap();
        assert!(!blank(dir.path()).unwrap());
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
