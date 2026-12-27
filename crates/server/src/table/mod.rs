//! Стол: авторитетное состояние мира, права, видимость и сохранение.
//!
//! Все изменения проходят через [`Table::act`]. Результат рассылается как
//! [`Outbound`]; каждый получатель сам вызывает [`Outbound::for_viewer`] и
//! получает ровно то, что ему положено видеть (или ничего).
//!
//! Игроки видят только *активную* сцену. Мастер видит все сцены и сам решает,
//! какую показывать у себя; события несут `scene_id`.

mod atmosphere;
mod campaign;
mod combat;
mod drawings;
mod dungeon;
#[cfg(test)]
mod mechanism_tests;
mod mechanisms;
mod media;
mod movement;
mod prompts;
mod safety;
mod scenes;
mod settings;
#[cfg(test)]
mod settings_tests;
mod tables;
#[cfg(test)]
mod tests;
mod travel;
mod undo;
mod uvtt;
mod vision;
#[cfg(test)]
mod vision_tests;
mod wiki;
#[cfg(test)]
mod zone_tests;
mod zones;

pub use settings::CORE;
pub use vision::FOG_MAP_PREFIX;

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};

use rustforge_core::dice::Formula;
use rustforge_protocol::{
    Audience, Campaign, ChatBody, ChatEntry, ClientMsg, GameSystemInfo, Grid, Layers, Library,
    MASTER_ID, MAX_NAME_LEN, Me, PlayerInfo, RejectReason, RoomInfo, Scene, SceneContent,
    SceneSummary, ServerMsg, TableView,
};
use rustforge_storage::{Store, StoredPlayer};
use rustforge_system_api::{
    CHAT_KEEP, GameSystem, Host, META_ACTIVE, META_SPLIT, Player, SceneData, World, WorldGuard,
    new_id, now_ms,
};
pub use rustforge_system_api::{
    ConnId, MASTER_COLOR, MASTER_NAME, Outbound, Visibility, view_entry,
};
use tokio::sync::{broadcast, watch};

const PLAYER_COLORS: [&str; 8] = [
    "#4f9a5b", "#4a7bc9", "#9a5fc9", "#c9a23a", "#c95a4a", "#3aa6a6", "#c96fa0", "#8a9a3a",
];
const CHAT_ON_JOIN: usize = 100;
const MAX_TEXT: usize = 2000;
const DEFAULT_WORLD_NAME: &str = "Новый мир";

const META_NAME: &str = "name";
/// Картинка мира на главной мастера (имя ассета).
pub const META_PICTURE: &str = "world_picture";

/// Результат успешного входа игрока.
#[derive(Debug, Clone)]
pub struct Admitted {
    pub player: PlayerInfo,
    pub token: String,
    pub conn: ConnId,
}

pub struct Table {
    inner: Mutex<Inner>,
    /// Почему мир открыт только для чтения (`None` — можно играть).
    read_only: Option<String>,
    /// Игровая система мира (та же, что в `Inner`; доступна без замка).
    system: Arc<dyn GameSystem>,
    /// Папка медиатеки и то, что в ней видели в последний раз.
    media_dir: std::path::PathBuf,
    media_seen: Mutex<media::Seen>,
    tx: broadcast::Sender<Arc<Outbound>>,
    online_tx: watch::Sender<Vec<PlayerInfo>>,
    /// Сам стол — для отложенных дел (плита под идущим токеном).
    me: std::sync::Weak<Table>,
}

struct Inner {
    /// Состояние мира, общее для ядра и системы.
    world: World,
    /// Сцены, открытые игрокам, в том виде, в каком они их уже получили.
    shown: HashMap<String, SceneContent>,
    /// Кто на какой сцене был при этой рассылке.
    shown_where: vision::Whereabouts,
    /// Что вдобавок к `shown` видит вблизи каждый игрок: содержимое сундуков.
    shown_close: HashMap<String, HashMap<String, rustforge_protocol::SceneObject>>,
    /// Активная сцена глазами героя, в которого вселился мастер, — как её получил мастер.
    shown_eyes: Option<SceneContent>,
    /// Герой, чьими глазами мастер проверяет сцену («Как видит герой»).
    peek: Option<String>,
    shown_sound: atmosphere::ShownSound,
    /// Бой на каждой такой сцене в том виде, в каком его уже получили игроки.
    shown_combat: HashMap<String, Option<rustforge_protocol::combat::CombatView>>,
    /// Разовые звуки зон: файл, кому он доступен и до какого времени.
    cues: Vec<zones::Cue>,
    shown_movement: movement::ShownMovement,
    /// Реакция, которую сейчас решают.
    shown_prompt: Option<prompts::ShownPrompt>,
    /// Токены, которые ещё идут по маршруту на экране, и когда дойдут:
    /// нажимные плиты их пока не чувствуют.
    walking: HashMap<String, std::time::Instant>,
    /// Ведение кампании: показанное, встречи, задания, заметки, сессия.
    campaign: campaign::CampaignDesk,
    /// Что можно отменить в бою, от старого к новому.
    undo: Vec<undo::UndoPoint>,
    next_conn: ConnId,
    /// Как мастер назвал себя в приложении.
    master_name: String,
    /// Параметры мира.
    settings: rustforge_protocol::settings::SettingValues,
}

impl std::ops::Deref for Inner {
    type Target = World;
    fn deref(&self) -> &World {
        &self.world
    }
}

impl std::ops::DerefMut for Inner {
    fn deref_mut(&mut self) -> &mut World {
        &mut self.world
    }
}

impl Table {
    /// Загрузить мир. Пустой или старый (этап 1) мир дополняется кампанией и сценой.
    pub fn open(store: Store, system: Arc<dyn GameSystem>) -> anyhow::Result<Arc<Self>> {
        Self::open_with(store, system, None)
    }

    /// Загрузить мир; `read_only` — причина, по которой в нём нельзя ничего менять
    /// (система мира не установлена или несовместима).
    pub fn open_with(
        store: Store,
        system: Arc<dyn GameSystem>,
        read_only: Option<String>,
    ) -> anyhow::Result<Arc<Self>> {
        let world_name = store
            .meta(META_NAME)?
            .unwrap_or_else(|| DEFAULT_WORLD_NAME.to_owned());
        let mut campaigns = store.campaigns()?;
        if campaigns.is_empty() {
            let c = Campaign {
                id: new_id(),
                name: "Первая кампания".into(),
                calendar: Default::default(),
                detour: None,
                scene_folders: Vec::new(),
                scene_order: Vec::new(),
                long_rests: Default::default(),
            };
            store.save_campaign(&c)?;
            campaigns.push(c);
        }
        let mut scenes = Vec::new();
        for mut scene in store.scenes()? {
            if !campaigns.iter().any(|c| c.id == scene.campaign_id) {
                scene.campaign_id = campaigns[0].id.clone();
                store.save_scene(&scene)?;
            }
            scenes.push(SceneData {
                tokens: store.tokens(&scene.id)?,
                objects: store.objects(&scene.id)?,
                notes: store.notes(&scene.id)?,
                walls: store.walls(&scene.id)?,
                lights: store.lights(&scene.id)?,
                drawings: store.drawings(&scene.id)?,
                mechanisms: store.mechanisms(&scene.id)?,
                zones: store.zones(&scene.id)?,
                revealed: store.fog(&scene.id)?.into_iter().collect(),
                explored: store.explored(&scene.id)?.into_iter().collect(),
                ..SceneData::new(scene)
            });
        }
        if scenes.is_empty() {
            let scene = new_scene(&campaigns[0].id, None, "Первая сцена");
            store.save_scene(&scene)?;
            scenes.push(SceneData::new(scene));
        }
        let active = store
            .meta(META_ACTIVE)?
            .filter(|id| scenes.iter().any(|s| &s.scene.id == id))
            .unwrap_or_else(|| scenes[0].scene.id.clone());
        let templates = store.templates()?;
        let characters = store.characters()?;
        let items = store.items()?;
        let roll_tables = store.roll_tables()?;
        // Вики собирается после подготовки мира системой: она может перенести
        // данные из старых статей в записи предметов.
        let wiki = rustforge_wiki::Wiki::new(Vec::new(), Vec::new(), system.search_facets());
        let combat = store
            .meta(combat::META_COMBAT)?
            .and_then(|j| serde_json::from_str(&j).ok());
        let players: Vec<Player> = store
            .players()?
            .into_iter()
            .map(|stored| Player {
                stored,
                conn: None,
                client: String::new(),
                ping_ms: None,
            })
            .collect();
        let chat: VecDeque<_> = store.chat_tail(CHAT_KEEP as u32)?.into();
        let next_chat = store.last_chat_id()? + 1;
        // Кто ушёл через переход, там и остаётся — если сцена и игрок ещё есть.
        let mut split: std::collections::BTreeMap<String, String> = store
            .meta(META_SPLIT)?
            .and_then(|j| serde_json::from_str(&j).ok())
            .unwrap_or_default();
        split.retain(|player, scene| {
            *scene != active
                && scenes.iter().any(|s| s.scene.id == *scene)
                && players.iter().any(|p| p.stored.id == *player)
        });
        let mut world = World {
            store,
            world_name,
            password: String::new(),
            campaigns,
            scenes,
            active,
            split,
            templates,
            characters,
            items,
            roll_tables,
            system_state: Box::new(()),
            wiki,
            combat,
            chat,
            next_chat,
            paused: false,
            rng: fastrand::Rng::new(),
            players,
            system: system.clone(),
            sees_token: vision::sees_token,
            sees_object: vision::sees_object,
        };
        system.prepare(&mut world)?;
        // Статьи до журнала переносятся в записи со страницами.
        let mut stored = world.store.articles()?;
        for a in &mut stored {
            if a.draft.pages.is_empty() && !a.draft.body.trim().is_empty() {
                if let Err(e) = wiki::journal_draft(&mut a.draft) {
                    tracing::warn!("статья {} не перенесена в журнал: {e}", a.id);
                    continue;
                }
                world.store.save_article(a)?;
            }
        }
        let world_articles = stored
            .iter()
            .map(|a| world_entry(&world, &a.id, &a.draft))
            .collect();
        world.wiki =
            rustforge_wiki::Wiki::new(system.articles(), world_articles, system.search_facets());
        for pack in system.packs() {
            if let Err(e) = rustforge_wiki::check_pack(&pack) {
                tracing::warn!("компендиум системы {}: {e}", pack.id);
                continue;
            }
            world
                .wiki
                .put_pack(rustforge_protocol::wiki::PackSource::System, &pack);
        }
        for pack in world.store.packs()? {
            world
                .wiki
                .put_pack(rustforge_protocol::wiki::PackSource::World, &pack);
        }
        for (id, asset) in world.store.wiki_art()? {
            if world.store.asset_path(&asset).is_some() {
                world.wiki.set_art(&id, Some(asset));
            }
        }
        let settings = settings::load(&world.store);
        let campaign = campaign::CampaignDesk::load(&world.store)?;
        let mut inner = Inner {
            world,
            settings,
            shown: HashMap::new(),
            shown_where: Default::default(),
            shown_close: HashMap::new(),
            shown_eyes: None,
            peek: None,
            shown_sound: HashMap::new(),
            shown_combat: HashMap::new(),
            cues: Vec::new(),
            shown_movement: Default::default(),
            shown_prompt: None,
            walking: Default::default(),
            campaign,
            undo: Vec::new(),
            next_conn: 0,
            master_name: MASTER_NAME.to_owned(),
        };
        // Бой из сохранения до ресурсов хода: участникам без них — полный ход.
        if let Some(mut c) = inner.combat.clone()
            && c.order.iter().any(|x| !c.budgets.contains_key(&x.token))
        {
            for id in c.order.iter().map(|x| x.token.clone()).collect::<Vec<_>>() {
                if !c.budgets.contains_key(&id) {
                    let resources = inner.turn_resources(&id);
                    c.reset(&id, resources);
                }
            }
            inner.combat = Some(c);
        }
        for id in inner
            .watched_scenes()
            .map(|sd| sd.scene.id.clone())
            .collect::<Vec<_>>()
        {
            let Some(sd) = inner.scene(&id) else { continue };
            let content = inner.content_for(sd, false, None);
            let fight = inner.combat_on(Some(&id));
            inner.shown.insert(id.clone(), content);
            inner.shown_combat.insert(id, fight);
        }
        inner.shown_where = vision::Whereabouts::of(&inner);
        inner.shown_eyes = inner.possessed_view();
        if read_only.is_none() {
            inner.touch_session(now_ms());
        }
        Ok(Arc::new_cyclic(|me| Self {
            read_only,
            media_dir: inner.store.dir().join(rustforge_storage::ASSETS_DIR),
            media_seen: Default::default(),
            inner: Mutex::new(inner),
            system,
            tx: broadcast::Sender::new(1024),
            online_tx: watch::Sender::new(Vec::new()),
            me: me.clone(),
        }))
    }

    /// Событие глазами `viewer`: данные системы для игроков маскирует система мира.
    pub fn view(&self, event: &Outbound, viewer: &str) -> Option<ServerMsg> {
        event.for_viewer(viewer, &*self.system)
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Arc<Outbound>> {
        self.tx.subscribe()
    }

    /// Игроки онлайн (для панели «Врата»).
    pub fn online(&self) -> watch::Receiver<Vec<PlayerInfo>> {
        self.online_tx.subscribe()
    }

    pub fn set_password(&self, password: &str) {
        self.lock().password = password.trim().to_owned();
    }

    pub fn room_info(&self) -> RoomInfo {
        let inner = self.lock();
        RoomInfo {
            title: inner.world_name.clone(),
            has_password: !inner.password.is_empty(),
            system: inner.system.title().to_owned(),
            scene: inner.active_scene().scene.name.clone(),
        }
    }

    pub fn world_name(&self) -> String {
        self.lock().world_name.clone()
    }

    /// Кампании мира (окно «Новый мир» переименовывает первую).
    pub fn campaigns(&self) -> Vec<Campaign> {
        self.lock().campaigns.clone()
    }

    /// Папка мира на диске.
    pub fn dir(&self) -> std::path::PathBuf {
        self.lock().store.dir().to_owned()
    }

    /// Выполнить что-то с хранилищем под замком (экспорт мира).
    pub fn with_store<R>(&self, f: impl FnOnce(&Store) -> R) -> R {
        f(&self.lock().store)
    }

    /// Закрыть стол: хранилище отдаётся, а запоздавшие записи стола больше
    /// никуда не попадают. Нужно, когда файлы мира заменяют или переносят.
    pub fn close(&self) -> anyhow::Result<Store> {
        let mut inner = self.lock();
        let empty = inner.store.detached()?;
        Ok(std::mem::replace(&mut inner.store, empty))
    }

    /// Назвать мастера (пусто — «Мастер»): имя видят все за столом.
    pub fn set_master_name(&self, name: &str) {
        let name: String = name.trim().chars().take(MAX_NAME_LEN).collect();
        let name = if name.trim().is_empty() {
            MASTER_NAME.to_owned()
        } else {
            name.trim_end().to_owned()
        };
        self.lock().master_name.clone_from(&name);
        self.send(Outbound::to(
            Visibility::All,
            ServerMsg::MasterName { name },
        ));
    }

    pub fn asset_path(&self, name: &str) -> Option<std::path::PathBuf> {
        self.lock().store.asset_path(name)
    }

    pub fn put_asset(&self, bytes: &[u8], ext: &str) -> anyhow::Result<String> {
        self.lock().store.put_asset(bytes, ext)
    }

    /// Видео и его неподвижный кадр (картинку уже загрузили).
    pub fn put_video(
        &self,
        bytes: &[u8],
        still: &str,
    ) -> Result<rustforge_protocol::MapImage, String> {
        let asset = self
            .lock()
            .store
            .put_video(bytes)
            .map_err(|e| e.to_string())?;
        self.video_map(asset, still.to_owned())
    }

    pub fn put_sound(&self, bytes: &[u8]) -> anyhow::Result<String> {
        self.lock().store.put_sound(bytes)
    }

    /// id игрока по токену сессии (для загрузки портрета из браузера).
    pub fn player_by_token(&self, token: &str) -> Option<String> {
        self.lock()
            .players
            .iter()
            .find(|p| p.stored.token == token)
            .map(|p| p.stored.id.clone())
    }

    // ------------------------------------------------------------------
    // Вход и выход игроков
    // ------------------------------------------------------------------

    /// Вход по имени и паролю. Если игрок с таким именем уже был за столом и
    /// сейчас не в сети — это он же (новый браузер, потерял токен).
    pub fn join(&self, name: &str, password: &str, client: &str) -> Result<Admitted, RejectReason> {
        let mut inner = self.lock();
        if !inner.password.is_empty() && password.trim() != inner.password {
            return Err(RejectReason::WrongPassword);
        }
        let name = name.trim();
        if name.is_empty() {
            return Err(RejectReason::NameEmpty);
        }
        if name.chars().count() > MAX_NAME_LEN {
            return Err(RejectReason::NameTooLong);
        }
        let lower = name.to_lowercase();
        if lower == MASTER_NAME.to_lowercase() || lower == inner.master_name.to_lowercase() {
            return Err(RejectReason::NameTaken);
        }
        let idx = match inner
            .players
            .iter()
            .position(|p| p.stored.name.to_lowercase() == lower)
        {
            Some(i) if inner.players[i].conn.is_some() => return Err(RejectReason::NameTaken),
            Some(i) => i,
            None => {
                let color = PLAYER_COLORS[inner.players.len() % PLAYER_COLORS.len()].to_owned();
                let stored = StoredPlayer {
                    id: uuid::Uuid::new_v4().to_string(),
                    name: name.to_owned(),
                    token: uuid::Uuid::new_v4().simple().to_string(),
                    color,
                };
                if let Err(e) = inner.store.add_player(&stored, now_ms()) {
                    tracing::error!("не удалось сохранить игрока: {e:#}");
                }
                inner.players.push(Player {
                    stored,
                    conn: None,
                    client: String::new(),
                    ping_ms: None,
                });
                inner.players.len() - 1
            }
        };
        let admitted = inner.go_online(idx, client);
        drop(inner);
        self.roster_changed();
        Ok(admitted)
    }

    /// Повторный вход по токену. Новое соединение заменяет старое.
    pub fn resume(&self, token: &str, client: &str) -> Result<Admitted, RejectReason> {
        let mut inner = self.lock();
        let idx = inner
            .players
            .iter()
            .position(|p| p.stored.token == token)
            .ok_or(RejectReason::UnknownToken)?;
        let admitted = inner.go_online(idx, client);
        drop(inner);
        self.roster_changed();
        Ok(admitted)
    }

    /// Соединение закрылось. Если его уже заменили новым — ничего не делаем.
    pub fn leave(&self, id: &str, conn: ConnId) {
        let mut inner = self.lock();
        let active = inner.scene_id_for(id).to_owned();
        let Some(p) = inner.player_mut(id) else {
            return;
        };
        if p.conn != Some(conn) {
            return;
        }
        p.conn = None;
        p.ping_ms = None;
        drop(inner);
        self.drop_pen(id);
        self.roster_changed();
        // Убрать его линейку и шаблон у остальных.
        self.send(Outbound::to(
            Visibility::All,
            ServerMsg::Ruler {
                by: id.to_owned(),
                color: String::new(),
                scene_id: active.clone(),
                points: None,
            },
        ));
        self.send(Outbound::to(
            Visibility::All,
            ServerMsg::AreaTemplate {
                by: id.to_owned(),
                color: String::new(),
                scene_id: active,
                template: None,
            },
        ));
    }

    pub fn is_current(&self, id: &str, conn: ConnId) -> bool {
        self.lock()
            .players
            .iter()
            .any(|p| p.stored.id == id && p.conn == Some(conn))
    }

    pub fn set_ping(&self, id: &str, conn: ConnId, ms: u32) {
        let mut inner = self.lock();
        let Some(p) = inner.player_mut(id) else {
            return;
        };
        if p.conn != Some(conn) || p.ping_ms == Some(ms) {
            return;
        }
        p.ping_ms = Some(ms);
        let online = inner.online_list();
        drop(inner);
        self.online_tx.send_replace(online);
    }

    // ------------------------------------------------------------------
    // Состояние
    // ------------------------------------------------------------------

    /// Полное состояние глазами `viewer`: игроку — активная сцена,
    /// мастеру — `scene_id` (или активная, если такой нет).
    pub fn snapshot(&self, viewer: &str, scene_id: Option<&str>) -> TableView {
        let mut inner = self.lock();
        let is_master = viewer == MASTER_ID;
        let close = if is_master {
            HashMap::new()
        } else {
            let close = inner.close_objects(viewer);
            inner.shown_close.insert(viewer.to_owned(), close.clone());
            close
        };
        let me = if is_master {
            Me {
                id: MASTER_ID.into(),
                name: inner.master_name.clone(),
                color: MASTER_COLOR.into(),
                is_master: true,
            }
        } else {
            let p = inner.players.iter().find(|p| p.stored.id == viewer);
            Me {
                id: viewer.to_owned(),
                name: p.map(|p| p.stored.name.clone()).unwrap_or_default(),
                color: p.map(|p| p.stored.color.clone()).unwrap_or_default(),
                is_master: false,
            }
        };
        let sd = match scene_id.filter(|_| is_master) {
            Some(id) => inner.scene(id).unwrap_or_else(|| inner.active_scene()),
            None => inner.scene_for(viewer),
        };
        let chat: Vec<_> = inner
            .chat
            .iter()
            .filter_map(|e| view_entry(e, viewer))
            .collect();
        let skip = chat.len().saturating_sub(CHAT_ON_JOIN);
        let mut content = inner.content_for(sd, is_master, None);
        vision::look_closer(&mut content.objects, close);
        TableView {
            paused: inner.paused,
            me,
            content,
            // Вселившийся мастер получает и всю сцену, и вид глазами героя:
            // обзор переключается у него на экране без запросов.
            eyes: is_master
                .then(|| inner.possessed_view())
                .flatten()
                .map(Box::new),
            notes: if is_master {
                sd.notes.clone()
            } else {
                Vec::new()
            },
            master_name: inner.master_name.clone(),
            library: is_master.then(|| inner.library()),
            templates: if is_master {
                inner.templates.clone()
            } else {
                Vec::new()
            },
            roll_tables: if is_master {
                inner.roll_tables.clone()
            } else {
                Vec::new()
            },
            encounters: inner.encounters_for(viewer),
            quests: inner.quests_for(viewer),
            handouts: inner.handouts_for(viewer),
            party_notes: inner.party_notes(),
            roster: inner.players.iter().map(Player::public).collect(),
            heroes: inner.heroes(),
            characters: inner.system.characters_for(&inner.world, viewer),
            combat: inner.combat_on((!is_master).then(|| inner.scene_id_for(viewer))),
            movement: inner.movement_for(viewer),
            prompt: inner.prompt_for(viewer),
            monster_art: inner.wiki.monster_art(),
            shown_image: inner.shown_to(viewer),
            boundaries: safety::load(&inner.store),
            sound_mix: if is_master {
                Vec::new()
            } else {
                inner.sound_mix(viewer)
            },
            system: inner.system.view_for(&inner.world, viewer),
            chat: chat.into_iter().skip(skip).collect(),
            settings: inner.settings.clone(),
            media: is_master.then(|| inner.media()),
            game_system: GameSystemInfo {
                id: inner.system.id().to_owned(),
                title: inner.system.title().to_owned(),
                version: inner.system.version().to_owned(),
                read_only: self.read_only.clone(),
                sheets: inner.system.sheets(),
                resources: inner.system.resources(),
            },
        }
    }

    /// Применить намерение участника. Отказ уходит самому участнику как `Denied`.
    pub fn act(&self, actor: &str, msg: impl Into<ClientMsg>) {
        let msg = msg.into();
        if let Some(reason) = &self.read_only
            && !read_only_allows(&msg)
        {
            self.deny(actor, Err(reason.clone()));
            return;
        }
        let is_master = actor == MASTER_ID;
        if !is_master && paused_blocks(&msg) && self.lock().paused {
            self.deny(actor, Err("Игра на паузе.".into()));
            return;
        }
        // Переход рассылает видимое сам, отчёт о музыке ничего не меняет.
        let quiet = matches!(
            &msg,
            ClientMsg::MoveToken { .. }
                | ClientMsg::QuietMove { .. }
                | ClientMsg::PlaybackReport { .. }
        );
        if is_master && self.read_only.is_none() {
            self.lock().touch_session(now_ms());
        }
        let before = self.before();
        let point = self.undo_point(&msg);
        let combat_switch = matches!(&msg, ClientMsg::StartCombat { .. } | ClientMsg::EndCombat);
        let result = match msg {
            ClientMsg::Macro { name, steps } => self.run_macro(actor, &name, steps),
            ClientMsg::UndoCombat if is_master => self.undo_combat(),
            ClientMsg::UndoCombat => Err("Это может только мастер.".into()),
            msg => self.perform(actor, msg),
        };
        if combat_switch && result.is_ok() {
            self.forget_undo();
        } else if let Some(point) = point
            && result.is_ok()
        {
            self.keep_undo(point);
        }
        self.note_session(before);
        // Что бы ни изменилось — игроки получают ровно то, что теперь видят.
        if self.settle_prompt() || !quiet {
            self.sync_players();
        }
        self.deny(actor, result);
    }

    /// Макрос: шаги по порядку, первый отказ останавливает остальные.
    fn run_macro(&self, actor: &str, name: &str, steps: Vec<ClientMsg>) -> Result<(), String> {
        const MAX_STEPS: usize = 10;
        if steps.is_empty() || steps.len() > MAX_STEPS {
            return Err(format!("В макросе от 1 до {MAX_STEPS} шагов."));
        }
        let name: String = name.trim().chars().take(40).collect();
        for (i, step) in steps.into_iter().enumerate() {
            let result = match step {
                ClientMsg::Say { .. } | ClientMsg::Roll { .. } | ClientMsg::System(_) => {
                    self.perform(actor, step)
                }
                _ => Err("Такого шага в макросе быть не может.".into()),
            };
            result.map_err(|e| format!("Макрос «{name}», шаг {}: {e}", i + 1))?;
        }
        Ok(())
    }

    /// Выполнить одно намерение.
    fn perform(&self, actor: &str, msg: ClientMsg) -> Result<(), String> {
        let is_master = actor == MASTER_ID;
        match msg {
            ClientMsg::Macro { .. } => Err("Макрос не запускает макросы.".into()),
            ClientMsg::Join { .. } | ClientMsg::Resume { .. } | ClientMsg::Pong { .. } => Ok(()),
            ClientMsg::MoveToken { id, col, row } => self.move_token(actor, &id, col, row, false),
            ClientMsg::QuietMove { id, col, row } if is_master => {
                self.move_token(actor, &id, col, row, true)
            }
            ClientMsg::UsePassage { zone, token, party } => {
                self.use_passage(actor, &zone, &token, party)
            }
            ClientMsg::AskPassage { zone, token } => self.ask_passage(actor, &zone, &token),
            ClientMsg::PreviewPath { id, col, row } => self.preview_path(actor, &id, col, row),
            ClientMsg::Say { text, audience } => self.say(actor, text, audience),
            ClientMsg::Roll {
                formula,
                label,
                audience,
                effect,
            } => self.roll(actor, &formula, label, audience, effect),
            ClientMsg::Ruler { scene_id, points } => {
                let points = points.filter(|p| p.iter().all(|v| v.is_finite()));
                self.marker(actor, &scene_id, |by, color, scene_id| ServerMsg::Ruler {
                    by,
                    color,
                    scene_id,
                    points,
                })
            }
            ClientMsg::MapPing { scene_id, x, y } if x.is_finite() && y.is_finite() => {
                self.marker(actor, &scene_id, |by, color, scene_id| ServerMsg::MapPing {
                    by,
                    color,
                    scene_id,
                    x,
                    y,
                })
            }
            ClientMsg::MapPing { .. } => Ok(()),
            ClientMsg::Draw {
                scene_id,
                id,
                drawing,
            } => self.draw(actor, &scene_id, id, drawing),
            ClientMsg::EraseDrawing { id } => self.erase_drawing(actor, &id),
            ClientMsg::ClearDrawings { scene_id, all } => {
                self.clear_drawings(actor, &scene_id, all)
            }
            ClientMsg::SetElevation { id, feet, flying } => {
                self.set_elevation(actor, &id, feet, flying)
            }
            ClientMsg::AnswerPrompt { id, option } => self.answer_prompt(actor, &id, &option),
            ClientMsg::TurnToken { id, facing } => self.turn_token(actor, &id, facing),
            ClientMsg::XCard if is_master => Ok(()),
            ClientMsg::XCard => self.x_card(),
            ClientMsg::Boundary { action } => self.boundary_act(actor, action),
            ClientMsg::ToggleDoor { id } => self.toggle_door(actor, &id),
            ClientMsg::PeekEyes { hero } if is_master => {
                let mut inner = self.lock();
                inner.peek = hero;
                self.sync_players_locked(&mut inner, None);
                Ok(())
            }
            ClientMsg::PeekEyes { .. } => Err("Это может только мастер.".into()),
            ClientMsg::UseMechanism { id, token } => {
                self.use_mechanism(actor, &id, token.as_deref())
            }
            ClientMsg::PlaybackReport {
                scene_id,
                playback,
                status,
            } => {
                let inner = self.lock();
                let scene = &inner.scene_for(actor).scene;
                if !is_master
                    && scene.id == scene_id
                    && scene.audio.as_ref().and_then(|a| a.playback.as_ref()) == Some(&playback)
                {
                    self.send(Outbound::to(
                        Visibility::Master,
                        ServerMsg::PlaybackReport {
                            scene_id,
                            player: actor.into(),
                            playback,
                            status,
                        },
                    ));
                }
                Ok(())
            }
            ClientMsg::Travel { action } => self.travel_act(actor, *action),
            msg @ (ClientMsg::WikiCatalog
            | ClientMsg::WikiSearch { .. }
            | ClientMsg::WikiOpen { .. }
            | ClientMsg::WikiSave { .. }
            | ClientMsg::WikiArtwork { .. }
            | ClientMsg::WikiDelete { .. }
            | ClientMsg::WikiShow { .. }
            | ClientMsg::WikiImport { .. }
            | ClientMsg::PackSave { .. }
            | ClientMsg::PackDelete { .. }) => self.wiki_act(actor, msg),
            msg @ (ClientMsg::StartCombat { .. }
            | ClientMsg::EndCombat
            | ClientMsg::RollInitiative
            | ClientMsg::NextTurn
            | ClientMsg::SetInitiative { .. }
            | ClientMsg::JoinCombat { .. }
            | ClientMsg::LeaveCombat { .. }
            | ClientMsg::ChangeHp { .. }
            | ClientMsg::SetCondition { .. }
            | ClientMsg::ChatButton { .. }
            | ClientMsg::AreaTemplate { .. }) => self.combat_act(actor, msg),
            ClientMsg::System(msg) => self.system.act(self, actor, msg),
            msg @ (ClientMsg::NotesTake
            | ClientMsg::NotesSave { .. }
            | ClientMsg::NotesRelease
            | ClientMsg::NotesHistory
            | ClientMsg::NotesRestore { .. }) => self.notes_act(actor, msg),
            _ if !is_master => Err("Это может только мастер.".to_owned()),
            ClientMsg::ClearPlayers => self.clear_players(),
            msg @ (ClientMsg::ShowImage { .. }
            | ClientMsg::DeleteHandout { .. }
            | ClientMsg::SaveEncounter { .. }
            | ClientMsg::DeleteEncounter { .. }
            | ClientMsg::PlaceEncounter { .. }
            | ClientMsg::SaveQuest { .. }
            | ClientMsg::DeleteQuest { .. }
            | ClientMsg::FinishQuest { .. }
            | ClientMsg::RecapOpen
            | ClientMsg::RecapSetup { .. }
            | ClientMsg::RecapFresh
            | ClientMsg::RecapText { .. }
            | ClientMsg::RecapPublish { .. }) => self.campaign_act(msg),
            ClientMsg::SetMasterName { name } => {
                self.set_master_name(&name);
                Ok(())
            }
            ClientMsg::SetPaused { paused } => {
                self.lock().paused = paused;
                self.send(Outbound::to(Visibility::All, ServerMsg::Paused { paused }));
                Ok(())
            }
            ClientMsg::SetAtmosphere {
                scene_id,
                atmosphere,
                darkness,
            } => self.set_atmosphere(&scene_id, atmosphere, darkness),
            ClientMsg::Audio { scene_id, action } => self.audio_act(&scene_id, *action),
            ClientMsg::SetSetting { scope, key, value } => self.set_setting(scope, key, value),
            ClientMsg::Dungeon { args, preview } => self.dungeon(args, preview),
            ClientMsg::Media { action } => self.media_act(action),
            msg @ (ClientMsg::CreateWall { .. }
            | ClientMsg::UpdateWall { .. }
            | ClientMsg::DeleteWall { .. }
            | ClientMsg::CreateLight { .. }
            | ClientMsg::UpdateLight { .. }
            | ClientMsg::DeleteLight { .. }
            | ClientMsg::SetLighting { .. }
            | ClientMsg::Fog { .. }
            | ClientMsg::FogAll { .. }
            | ClientMsg::ResetExplored { .. }) => self.vision_act(msg),
            msg @ (ClientMsg::CreateMechanism { .. }
            | ClientMsg::UpdateMechanism { .. }
            | ClientMsg::DeleteMechanism { .. }
            | ClientMsg::CheckMechanism { .. }) => self.mechanism_act(msg),
            msg @ (ClientMsg::CreateZone { .. }
            | ClientMsg::UpdateZone { .. }
            | ClientMsg::DeleteZone { .. }
            | ClientMsg::CheckZone { .. }) => self.zone_act(msg),
            msg @ (ClientMsg::SaveRollTable { .. }
            | ClientMsg::DeleteRollTable { .. }
            | ClientMsg::RollOnTable { .. }) => self.tables_act(msg),
            msg => self.master_act(msg),
        }
    }

    /// Игра на паузе.
    pub fn paused(&self) -> bool {
        self.lock().paused
    }

    /// Мир открыт только для чтения.
    pub fn read_only(&self) -> Option<&str> {
        self.read_only.as_deref()
    }

    /// Отказ уходит самому участнику как `Denied`.
    fn deny(&self, actor: &str, result: Result<(), String>) {
        if let Err(reason) = result {
            self.send(Outbound::to(
                Visibility::Only(vec![actor.to_owned()]),
                ServerMsg::Denied { reason },
            ));
        }
    }

    /// Линейка и пинг: игрок всегда на своей сцене; видят все, кто на ней.
    fn marker(
        &self,
        actor: &str,
        scene_id: &str,
        make: impl FnOnce(String, String, String) -> ServerMsg,
    ) -> Result<(), String> {
        let inner = self.lock();
        let scene_id = if actor == MASTER_ID && inner.scene(scene_id).is_some() {
            scene_id.to_owned()
        } else {
            inner.scene_id_for(actor).to_owned()
        };
        let to = inner.vis(&scene_id);
        let color = inner.author(actor).color;
        drop(inner);
        self.send(Outbound::to(to, make(actor.to_owned(), color, scene_id)));
        Ok(())
    }

    fn say(&self, actor: &str, text: String, audience: Audience) -> Result<(), String> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(());
        }
        if text.chars().count() > MAX_TEXT {
            return Err(format!("Сообщение длиннее {MAX_TEXT} символов."));
        }
        self.post_as(
            actor,
            audience,
            ChatBody::Text {
                text: text.to_owned(),
            },
            true,
        )
    }

    fn roll(
        &self,
        actor: &str,
        formula: &str,
        label: Option<String>,
        audience: Audience,
        effect: Option<rustforge_protocol::combat::RollEffect>,
    ) -> Result<(), String> {
        let formula = Formula::parse(formula)?;
        let roll = formula.roll(&mut self.lock().rng);
        let label = label
            .map(|l| l.trim().chars().take(80).collect::<String>())
            .filter(|l| !l.is_empty());
        self.post(
            actor,
            audience,
            ChatBody::Roll {
                label,
                roll,
                effect,
            },
        )
    }

    fn post(&self, actor: &str, audience: Audience, body: ChatBody) -> Result<(), String> {
        self.post_as(actor, audience, body, false)
    }

    fn post_as(
        &self,
        actor: &str,
        audience: Audience,
        body: ChatBody,
        said: bool,
    ) -> Result<(), String> {
        let mut inner = self.lock();
        if let Audience::Whisper { to } = &audience {
            if to.is_empty() {
                return Err("Кому шептать?".into());
            }
            let known =
                |id: &String| id == MASTER_ID || inner.players.iter().any(|p| &p.stored.id == id);
            if !to.iter().all(known) {
                return Err("Нет такого участника.".into());
            }
        }
        let buttons = inner.system.card_buttons(&body);
        self.post_entry(&mut inner, actor, audience, body, buttons, said);
        Ok(())
    }

    // ------------------------------------------------------------------

    /// Убрать из списка игроков всех, кто не в сети. Их герои становятся
    /// свободными, а токены — без владельца.
    fn clear_players(&self) -> Result<(), String> {
        let mut inner = self.lock();
        let gone: Vec<String> = inner
            .players
            .iter()
            .filter(|p| p.conn.is_none())
            .map(|p| p.stored.id.clone())
            .collect();
        if gone.is_empty() {
            return Err("Все игроки сейчас в сети.".into());
        }
        for id in &gone {
            inner.store.delete_player(id).map_err(|e| e.to_string())?;
        }
        inner.players.retain(|p| p.conn.is_some());
        let mut heroes = Vec::new();
        for c in &mut inner.characters {
            if c.owner
                .as_deref()
                .is_some_and(|owner| gone.iter().any(|id| id == owner))
            {
                c.owner = None;
                c.master_controlled = false;
                heroes.push(c.clone());
            }
        }
        for c in &heroes {
            inner
                .store
                .save_character(&c.id, c)
                .map_err(|e| e.to_string())?;
        }
        let mut tokens = Vec::new();
        for sd in &mut inner.scenes {
            for t in &mut sd.tokens {
                if t.owner
                    .as_deref()
                    .is_some_and(|owner| gone.iter().any(|id| id == owner))
                {
                    t.owner = None;
                    tokens.push((sd.scene.id.clone(), t.clone()));
                }
            }
        }
        for (scene_id, token) in &tokens {
            inner
                .store
                .save_token(scene_id, token)
                .map_err(|e| e.to_string())?;
        }
        let summary = inner.heroes();
        drop(inner);
        for c in heroes {
            self.send(Outbound::to(
                Visibility::Master,
                ServerMsg::CharacterUpsert {
                    character: Box::new(c),
                },
            ));
        }
        // Игрокам токены уходят из `sync_players` — только те, что они видят.
        for (scene_id, token) in tokens {
            self.send(Outbound::to(
                Visibility::Master,
                ServerMsg::TokenUpsert { scene_id, token },
            ));
        }
        self.send(Outbound::to(
            Visibility::All,
            ServerMsg::Heroes { heroes: summary },
        ));
        self.roster_changed();
        Ok(())
    }

    fn roster_changed(&self) {
        let inner = self.lock();
        let players = inner.players.iter().map(Player::public).collect();
        let online = inner.online_list();
        drop(inner);
        self.online_tx.send_replace(online);
        self.send(Outbound::to(Visibility::All, ServerMsg::Roster { players }));
    }

    fn send(&self, out: Outbound) {
        // Нет подписчиков — не ошибка.
        let _ = self.tx.send(Arc::new(out));
    }

    /// Сохранить изменения одной транзакцией, применить и разослать.
    fn commit_changes(
        &self,
        inner: &mut Inner,
        edits: rustforge_system_api::Changes,
        records: &[ChatEntry],
        updated: Option<ChatEntry>,
        end_combat: bool,
    ) -> Result<(), String> {
        inner
            .world
            .commit(&|out| self.send(out), edits, records, updated, end_combat)
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Что можно делать в мире, открытом только для чтения: смотреть и показывать.
fn read_only_allows(msg: &ClientMsg) -> bool {
    matches!(
        msg,
        ClientMsg::Join { .. }
            | ClientMsg::Resume { .. }
            | ClientMsg::Pong { .. }
            | ClientMsg::Ruler { .. }
            | ClientMsg::MapPing { .. }
            | ClientMsg::XCard
            | ClientMsg::PlaybackReport { .. }
            | ClientMsg::WikiCatalog
            | ClientMsg::WikiSearch { .. }
            | ClientMsg::WikiOpen { .. }
    )
}

/// Мир под замком стола — то, что видит система.
struct WorldLock<'a>(MutexGuard<'a, Inner>);

impl std::ops::Deref for WorldLock<'_> {
    type Target = World;
    fn deref(&self) -> &World {
        &self.0.world
    }
}

impl std::ops::DerefMut for WorldLock<'_> {
    fn deref_mut(&mut self) -> &mut World {
        &mut self.0.world
    }
}

impl Host for Table {
    fn lock(&self) -> WorldGuard<'_> {
        Box::new(WorldLock(Table::lock(self)))
    }

    fn send(&self, out: Outbound) {
        Table::send(self, out);
    }

    fn post(&self, actor: &str, audience: Audience, body: ChatBody) -> Result<(), String> {
        Table::post(self, actor, audience, body)
    }

    fn send_combat(&self) {
        Table::send_combat(self);
    }

    fn send_library(&self) {
        Table::send_library(self);
    }

    fn make_token(
        &self,
        world: &World,
        id: String,
        draft: rustforge_protocol::TokenDraft,
        grid: &Grid,
    ) -> Result<rustforge_protocol::Token, String> {
        rustforge_system_api::tokens::make_token(world, &*self.system, id, draft, grid)
    }

    fn ensure_combat(
        &self,
        scene_id: &str,
        first: Option<rustforge_system_api::CombatWait>,
    ) -> Result<(), String> {
        if self.lock().combat.is_none() {
            self.start_combat(scene_id)?;
        }
        let mut inner = self.lock();
        if let Some(wait) = first
            && let Some(combat) = &mut inner.world.combat
        {
            combat.waiting = Some(wait);
            inner.save_combat();
        }
        Ok(())
    }
}

impl Inner {
    fn player_mut(&mut self, id: &str) -> Option<&mut Player> {
        self.players.iter_mut().find(|p| p.stored.id == id)
    }

    fn go_online(&mut self, idx: usize, client: &str) -> Admitted {
        self.next_conn += 1;
        let conn = self.next_conn;
        let p = &mut self.players[idx];
        p.conn = Some(conn);
        p.client = client.to_owned();
        p.ping_ms = None;
        Admitted {
            player: p.info(),
            token: p.stored.token.clone(),
            conn,
        }
    }

    fn online_list(&self) -> Vec<PlayerInfo> {
        self.players
            .iter()
            .filter(|p| p.conn.is_some())
            .map(Player::info)
            .collect()
    }

    /// Сцены по кампаниям в порядке мастера (`Campaign::scene_order`).
    fn ordered_scenes(&self) -> Vec<&SceneData> {
        let mut list: Vec<&SceneData> = self.scenes.iter().collect();
        list.sort_by_key(|s| {
            let c = self
                .campaigns
                .iter()
                .position(|c| c.id == s.scene.campaign_id);
            let at = c
                .and_then(|c| {
                    self.campaigns[c]
                        .scene_order
                        .iter()
                        .position(|id| *id == s.scene.id)
                })
                .unwrap_or(usize::MAX);
            (c.unwrap_or(usize::MAX), at)
        });
        list
    }

    fn library(&self) -> Library {
        Library {
            world_name: self.world_name.clone(),
            world_picture: self
                .store
                .meta(META_PICTURE)
                .ok()
                .flatten()
                .filter(|s| !s.is_empty()),
            campaigns: self.campaigns.clone(),
            scenes: self
                .ordered_scenes()
                .into_iter()
                .map(|s| SceneSummary {
                    map_kind: s.scene.map_kind,
                    id: s.scene.id.clone(),
                    campaign_id: s.scene.campaign_id.clone(),
                    name: s.scene.name.clone(),
                    map: s.scene.map.clone(),
                    grid: s.scene.grid.clone(),
                    tokens: s.tokens.len() as u32,
                    folder: s.scene.folder.clone(),
                })
                .collect(),
            active_scene_id: self.active.clone(),
        }
    }
}

fn new_scene(campaign_id: &str, id: Option<String>, name: &str) -> Scene {
    Scene {
        id: id.unwrap_or_else(new_id),
        campaign_id: campaign_id.to_owned(),
        name: name.to_owned(),
        map: None,
        grid: Grid::default(),
        layers: Layers::default(),
        lighting: Default::default(),
        atmosphere: Default::default(),
        audio: None,
        map_kind: Default::default(),
        world_map: None,
        folder: None,
        surfaces: Vec::new(),
    }
}

/// Статья мира из черновика: данные системы, папка предмета, страницы журнала.
pub(super) fn world_entry(
    world: &rustforge_system_api::World,
    id: &str,
    draft: &rustforge_protocol::wiki::WikiDraft,
) -> rustforge_protocol::wiki::Article {
    let mut article = with_folder(
        &world.items,
        world.system.world_article(&world.items, id, draft),
    );
    wiki::journal_article(&mut article, draft);
    article
}

/// Статья мира с папкой её предмета (для каталога «Предметы»).
pub(super) fn with_folder(
    items: &[rustforge_protocol::ItemRecord],
    mut article: rustforge_protocol::wiki::Article,
) -> rustforge_protocol::wiki::Article {
    article.meta.folder = items
        .iter()
        .find(|i| i.id == article.meta.id)
        .and_then(|i| i.folder.clone());
    article
}

/// Что игроку нельзя, пока игра на паузе: двигать токены и действовать.
/// Чат, кубики, линейка, пинг и рисунки остаются. Свои намерения система
/// проверяет сама по `World::paused`.
fn paused_blocks(msg: &ClientMsg) -> bool {
    matches!(
        msg,
        ClientMsg::MoveToken { .. }
            | ClientMsg::PreviewPath { .. }
            | ClientMsg::SetElevation { .. }
            | ClientMsg::ToggleDoor { .. }
            | ClientMsg::UseMechanism { .. }
            | ClientMsg::UsePassage { .. }
            | ClientMsg::ChatButton { .. }
            | ClientMsg::AnswerPrompt { .. }
            | ClientMsg::AreaTemplate { .. }
            | ClientMsg::JoinCombat { .. }
            | ClientMsg::Travel { .. }
    )
}
