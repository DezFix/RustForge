//! Стол: авторитетное состояние мира, права, видимость и сохранение.
//!
//! Все изменения проходят через [`Table::act`]. Результат рассылается как
//! [`Outbound`]; каждый получатель сам вызывает [`Outbound::for_viewer`] и
//! получает ровно то, что ему положено видеть (или ничего).
//!
//! Игроки видят только *активную* сцену. Мастер видит все сцены и сам решает,
//! какую показывать у себя; события несут `scene_id`.

mod atmosphere;
mod battle;
mod combat;
mod dungeon;
mod economy;
mod heroes;
mod inventory;
mod movement;
mod progress;
mod scenes;
#[cfg(test)]
mod tests;
mod travel;
mod vision;
#[cfg(test)]
mod vision_tests;
mod wiki;

pub use vision::FOG_MAP_PREFIX;

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use rustforge_core::dice::Formula;
use rustforge_protocol::{
    Audience, Author, Campaign, Character, ChatBody, ChatEntry, ClientMsg, Grid, Layers, Library,
    MASTER_ID, MAX_NAME_LEN, Me, Note, PlayerInfo, PlayerPublic, RejectReason, RoomInfo, Scene,
    SceneContent, SceneObject, SceneSummary, ServerMsg, TableView, Token, TokenTemplate,
};
use rustforge_storage::{Store, StoredPlayer};
use tokio::sync::{broadcast, watch};

/// Номер соединения; нужен, чтобы старое соединение не «выкинуло» новое того же игрока.
pub type ConnId = u64;

pub const MASTER_NAME: &str = "Мастер";
pub const MASTER_COLOR: &str = "#c99a45";
const PLAYER_COLORS: [&str; 8] = [
    "#4f9a5b", "#4a7bc9", "#9a5fc9", "#c9a23a", "#c95a4a", "#3aa6a6", "#c96fa0", "#8a9a3a",
];
/// Сколько записей летописи держим в памяти и отдаём при входе.
const CHAT_KEEP: usize = 200;
const CHAT_ON_JOIN: usize = 100;
const MAX_TEXT: usize = 2000;
const DEFAULT_WORLD_NAME: &str = "Новый мир";

const META_NAME: &str = "name";
const META_ACTIVE: &str = "active_scene";

/// Кому адресовано событие.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Visibility {
    All,
    Master,
    /// Все, кроме мастера.
    Players,
    Only(Vec<String>),
}

/// Событие стола для рассылки.
#[derive(Debug, Clone)]
pub enum Outbound {
    To {
        to: Visibility,
        msg: ServerMsg,
    },
    /// Запись летописи: видимость и маскировка считаются для каждого получателя.
    Chat(ChatEntry),
}

impl Outbound {
    fn to(to: Visibility, msg: ServerMsg) -> Self {
        Self::To { to, msg }
    }

    /// Что из этого события видит `viewer` (id игрока или [`MASTER_ID`]).
    pub fn for_viewer(&self, viewer: &str) -> Option<ServerMsg> {
        match self {
            Self::To { to, msg } => {
                let ok = match to {
                    Visibility::All => true,
                    Visibility::Master => viewer == MASTER_ID,
                    Visibility::Players => viewer != MASTER_ID,
                    Visibility::Only(ids) => ids.iter().any(|i| i == viewer),
                };
                if !ok {
                    return None;
                }
                if viewer == MASTER_ID {
                    return Some(msg.clone());
                }
                // Точные хиты врагов игрокам не уходят.
                Some(match msg {
                    ServerMsg::TokenUpsert { scene_id, token } => ServerMsg::TokenUpsert {
                        scene_id: scene_id.clone(),
                        token: combat::mask_token(token.clone()),
                    },
                    ServerMsg::TokenWalk {
                        scene_id,
                        token,
                        path,
                    } => ServerMsg::TokenWalk {
                        scene_id: scene_id.clone(),
                        token: combat::mask_token(token.clone()),
                        path: path.clone(),
                    },
                    ServerMsg::SceneSwitch { content } => {
                        let mut c = (**content).clone();
                        c.tokens = c.tokens.into_iter().map(combat::mask_token).collect();
                        ServerMsg::SceneSwitch {
                            content: Box::new(c),
                        }
                    }
                    other => other.clone(),
                })
            }
            Self::Chat(entry) => view_entry(entry, viewer).map(|entry| ServerMsg::Chat { entry }),
        }
    }
}

/// Запись летописи глазами `viewer`.
pub fn view_entry(entry: &ChatEntry, viewer: &str) -> Option<ChatEntry> {
    let is_master = viewer == MASTER_ID;
    let is_author = entry.author.id == viewer;
    match &entry.audience {
        Audience::Public => Some(entry.clone()),
        _ if is_master || is_author => Some(entry.clone()),
        Audience::Whisper { to } if to.iter().any(|t| t == viewer) => Some(entry.clone()),
        // Тайный бросок мастера: игроки видят, что бросок был, но не результат.
        Audience::Master if entry.author.id == MASTER_ID => match &entry.body {
            // Подпись тоже скрыта: она выдала бы скрытого монстра или его атаку.
            ChatBody::Roll { .. } => Some(ChatEntry {
                body: ChatBody::SecretRoll { label: None },
                ..entry.clone()
            }),
            _ => None,
        },
        _ => None,
    }
}

/// Результат успешного входа игрока.
#[derive(Debug, Clone)]
pub struct Admitted {
    pub player: PlayerInfo,
    pub token: String,
    pub conn: ConnId,
}

pub struct Table {
    inner: Mutex<Inner>,
    tx: broadcast::Sender<Arc<Outbound>>,
    online_tx: watch::Sender<Vec<PlayerInfo>>,
}

/// Сцена со всем содержимым.
struct SceneData {
    scene: Scene,
    tokens: Vec<Token>,
    objects: Vec<SceneObject>,
    notes: Vec<Note>,
    walls: Vec<rustforge_protocol::vision::Wall>,
    lights: Vec<rustforge_protocol::vision::Light>,
    /// Открытые клетки тумана.
    revealed: HashSet<[i32; 2]>,
    /// Отпечаток последнего вида сцены, отправленного мастеру.
    vision_key: Option<u64>,
    /// Последняя картинка карты под туманом: (имя, JPEG).
    fog_cache: FogCache,
}

/// Последняя отрисованная карта под туманом: (имя, JPEG).
type FogCache = Arc<Mutex<Option<(String, Vec<u8>)>>>;

impl SceneData {
    fn new(scene: Scene) -> Self {
        Self {
            scene,
            tokens: Vec::new(),
            objects: Vec::new(),
            notes: Vec::new(),
            walls: Vec::new(),
            lights: Vec::new(),
            revealed: HashSet::new(),
            vision_key: None,
            fog_cache: Arc::default(),
        }
    }
}

struct Inner {
    store: Store,
    world_name: String,
    password: String,
    campaigns: Vec<Campaign>,
    scenes: Vec<SceneData>,
    active: String,
    templates: Vec<TokenTemplate>,
    characters: Vec<Character>,
    recipes: Vec<rustforge_protocol::economy::Recipe>,
    economy_active: bool,
    wiki: rustforge_wiki::Wiki,
    combat: Option<combat::CombatState>,
    /// Активная сцена в том виде, в каком её уже получили игроки.
    shown: SceneContent,
    shown_sound: atmosphere::ShownSound,
    /// Бой в том виде, в каком его уже получили игроки.
    shown_combat: Option<rustforge_protocol::combat::CombatView>,
    shown_movement: movement::ShownMovement,
    players: Vec<Player>,
    chat: VecDeque<ChatEntry>,
    next_chat: u32,
    next_conn: ConnId,
    rng: fastrand::Rng,
}

struct Player {
    stored: StoredPlayer,
    /// Активное соединение (если онлайн).
    conn: Option<ConnId>,
    client: String,
    ping_ms: Option<u32>,
}

impl Player {
    fn public(&self) -> PlayerPublic {
        PlayerPublic {
            id: self.stored.id.clone(),
            name: self.stored.name.clone(),
            color: self.stored.color.clone(),
            online: self.conn.is_some(),
        }
    }

    fn info(&self) -> PlayerInfo {
        PlayerInfo {
            id: self.stored.id.clone(),
            name: self.stored.name.clone(),
            client: self.client.clone(),
            ping_ms: self.ping_ms,
        }
    }
}

impl Table {
    /// Загрузить мир. Пустой или старый (этап 1) мир дополняется кампанией и сценой.
    pub fn open(store: Store) -> anyhow::Result<Arc<Self>> {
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
                revealed: store.fog(&scene.id)?.into_iter().collect(),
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
        // Расчёты листа пересчитываем: правила могли обновиться.
        let characters = store
            .characters()?
            .into_iter()
            .map(|mut c| {
                rustforge_core::hero::assign_item_ids(&mut c.sheet.inventory);
                c.derived = rustforge_core::hero::derive(&c.sheet);
                c
            })
            .collect();
        let world_articles = store
            .articles()?
            .iter()
            .map(|a| rustforge_wiki::world_article(&a.id, &a.draft))
            .collect();
        let mut wiki = rustforge_wiki::Wiki::new(world_articles);
        for (id, asset) in store.wiki_art()? {
            if store.asset_path(&asset).is_some() {
                wiki.set_art(&id, Some(asset));
            }
        }
        // Токены героев показывают хиты из листа (миры до этапа 5 их не хранили).
        let characters: Vec<Character> = characters;
        for sd in &mut scenes {
            for t in &mut sd.tokens {
                if let Some(c) = t
                    .character
                    .as_ref()
                    .and_then(|h| characters.iter().find(|c| &c.id == h))
                {
                    t.health = c.sheet.hp.life_status().map(str::to_owned);
                    t.hp = Some(rustforge_protocol::combat::TokenHp {
                        current: c.derived.hp,
                        max: c.derived.hp_max,
                        temp: c.sheet.hp.temp,
                    });
                }
            }
        }
        let combat = store
            .meta(combat::META_COMBAT)?
            .and_then(|j| serde_json::from_str(&j).ok());
        let players = store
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
        let shown = SceneContent {
            scene: scenes[0].scene.clone(),
            calendar: Default::default(),
            tokens: Vec::new(),
            objects: Vec::new(),
            walls: Vec::new(),
            lights: Vec::new(),
            vision: Default::default(),
        };
        let recipes = store.recipes()?;
        let economy_active = store.meta(economy::META_ECONOMY)?.is_some();
        let mut inner = Inner {
            store,
            world_name,
            password: String::new(),
            campaigns,
            scenes,
            active,
            templates,
            characters,
            recipes,
            economy_active,
            wiki,
            combat,
            shown,
            shown_sound: HashMap::new(),
            shown_combat: None,
            shown_movement: Default::default(),
            players,
            chat,
            next_chat,
            next_conn: 0,
            rng: fastrand::Rng::new(),
        };
        inner.shown = inner.content_for(inner.active_scene(), false);
        inner.shown_combat = inner.combat_view(false);
        Ok(Arc::new(Self {
            inner: Mutex::new(inner),
            tx: broadcast::Sender::new(1024),
            online_tx: watch::Sender::new(Vec::new()),
        }))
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
        }
    }

    pub fn world_name(&self) -> String {
        self.lock().world_name.clone()
    }

    /// Папка мира на диске.
    pub fn dir(&self) -> std::path::PathBuf {
        self.lock().store.dir().to_owned()
    }

    /// Выполнить что-то с хранилищем под замком (экспорт мира).
    pub fn with_store<R>(&self, f: impl FnOnce(&Store) -> R) -> R {
        f(&self.lock().store)
    }

    pub fn asset_path(&self, name: &str) -> Option<std::path::PathBuf> {
        self.lock().store.asset_path(name)
    }

    pub fn put_asset(&self, bytes: &[u8], ext: &str) -> anyhow::Result<String> {
        self.lock().store.put_asset(bytes, ext)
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
        if lower == MASTER_NAME.to_lowercase() {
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
        let active = inner.active.clone();
        let Some(p) = inner.player_mut(id) else {
            return;
        };
        if p.conn != Some(conn) {
            return;
        }
        p.conn = None;
        p.ping_ms = None;
        drop(inner);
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
        let inner = self.lock();
        let is_master = viewer == MASTER_ID;
        let me = if is_master {
            Me {
                id: MASTER_ID.into(),
                name: MASTER_NAME.into(),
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
            None => inner.active_scene(),
        };
        let chat: Vec<_> = inner
            .chat
            .iter()
            .filter_map(|e| view_entry(e, viewer))
            .collect();
        let skip = chat.len().saturating_sub(CHAT_ON_JOIN);
        TableView {
            me,
            content: inner.content_for(sd, is_master),
            notes: if is_master {
                sd.notes.clone()
            } else {
                Vec::new()
            },
            library: is_master.then(|| inner.library()),
            templates: if is_master {
                inner.templates.clone()
            } else {
                Vec::new()
            },
            roster: inner.players.iter().map(Player::public).collect(),
            heroes: inner.heroes(),
            characters: inner.characters_for(viewer),
            combat: inner.combat_view(is_master),
            movement: inner.movement_for(viewer),
            monster_art: inner.wiki.monster_art(),
            sound_mix: if is_master {
                Vec::new()
            } else {
                inner.sound_mix(viewer)
            },
            recipes: inner.recipes_for_play(),
            economy_active: inner.economy_active,
            chat: chat.into_iter().skip(skip).collect(),
        }
    }

    /// Применить намерение участника. Отказ уходит самому участнику как `Denied`.
    pub fn act(&self, actor: &str, msg: ClientMsg) {
        let is_master = actor == MASTER_ID;
        let move_token = matches!(&msg, ClientMsg::MoveToken { .. });
        let result = match msg {
            ClientMsg::Join { .. } | ClientMsg::Resume { .. } | ClientMsg::Pong { .. } => Ok(()),
            ClientMsg::MoveToken { id, col, row } => self.move_token(actor, &id, col, row),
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
            msg @ (ClientMsg::CreateCharacter { .. }
            | ClientMsg::UpdateCharacter { .. }
            | ClientMsg::RerollCharacter { .. }
            | ClientMsg::RollAbilities { .. }
            | ClientMsg::FinishCharacter { .. }
            | ClientMsg::DeleteCharacter { .. }
            | ClientMsg::ClaimCharacter { .. }
            | ClientMsg::ReleaseCharacter { .. }
            | ClientMsg::AssignCharacter { .. }
            | ClientMsg::SetCharacterControl { .. }
            | ClientMsg::LevelUp { .. }
            | ClientMsg::SheetRoll { .. }) => self.hero_act(actor, msg),
            ClientMsg::Inventory { hero, action } => self.inventory_act(actor, &hero, action),
            ClientMsg::Economy { action } => self.economy_act(actor, *action),
            ClientMsg::ToggleDoor { id } => self.toggle_door(actor, &id),
            ClientMsg::PlaybackReport {
                scene_id,
                playback,
                status,
            } => {
                let inner = self.lock();
                let scene = &inner.active_scene().scene;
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
                return;
            }
            ClientMsg::Battle { action } => self.battle_act(actor, *action),
            ClientMsg::Progress { action } => self.progress_act(actor, action),
            ClientMsg::Travel { action } => self.travel_act(actor, *action),
            msg @ (ClientMsg::WikiCatalog
            | ClientMsg::WikiSearch { .. }
            | ClientMsg::WikiOpen { .. }
            | ClientMsg::WikiSave { .. }
            | ClientMsg::WikiArtwork { .. }
            | ClientMsg::WikiDelete { .. }
            | ClientMsg::WikiShow { .. }) => self.wiki_act(actor, msg),
            msg @ (ClientMsg::StartCombat { .. }
            | ClientMsg::EndCombat
            | ClientMsg::RollInitiative
            | ClientMsg::NextTurn
            | ClientMsg::Dash { .. }
            | ClientMsg::SetInitiative { .. }
            | ClientMsg::JoinCombat { .. }
            | ClientMsg::LeaveCombat { .. }
            | ClientMsg::ChangeHp { .. }
            | ClientMsg::SetCondition { .. }
            | ClientMsg::ApplyRoll { .. }
            | ClientMsg::AreaTemplate { .. }) => self.combat_act(actor, msg),
            _ if !is_master => Err("Это может только мастер.".to_owned()),
            ClientMsg::PlaceLibraryHero {
                scene_id,
                id,
                sheet,
                token,
            } => self.place_library_hero(&scene_id, id, *sheet, token),
            ClientMsg::SetAtmosphere {
                scene_id,
                atmosphere,
                darkness,
            } => self.set_atmosphere(&scene_id, atmosphere, darkness),
            ClientMsg::Audio { scene_id, action } => self.audio_act(&scene_id, *action),
            msg @ (ClientMsg::CreateWall { .. }
            | ClientMsg::UpdateWall { .. }
            | ClientMsg::DeleteWall { .. }
            | ClientMsg::CreateLight { .. }
            | ClientMsg::UpdateLight { .. }
            | ClientMsg::DeleteLight { .. }
            | ClientMsg::SetLighting { .. }
            | ClientMsg::Fog { .. }
            | ClientMsg::FogAll { .. }) => self.vision_act(msg),
            msg => self.master_act(msg),
        };
        // Что бы ни изменилось — игроки получают ровно то, что теперь видят.
        if !move_token {
            self.sync_players();
        }
        if let Err(reason) = result {
            self.send(Outbound::to(
                Visibility::Only(vec![actor.to_owned()]),
                ServerMsg::Denied { reason },
            ));
        }
    }

    /// Линейка и пинг: игрок всегда на активной сцене; видят все, кто на ней.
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
            inner.active.clone()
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
        self.post(
            actor,
            audience,
            ChatBody::Text {
                text: text.to_owned(),
            },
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
        let author = inner.author(actor);
        let entry = ChatEntry {
            id: inner.next_chat,
            at: now_ms(),
            author,
            audience,
            body,
        };
        if let Err(e) = inner.store.append_chat(&entry) {
            tracing::error!("не удалось сохранить запись летописи: {e:#}");
        }
        inner.remember_chat(&entry);
        drop(inner);
        self.send(Outbound::Chat(entry));
        Ok(())
    }

    // ------------------------------------------------------------------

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

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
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

    fn author(&self, actor: &str) -> Author {
        if actor == MASTER_ID {
            return Author {
                id: MASTER_ID.into(),
                name: MASTER_NAME.into(),
                color: MASTER_COLOR.into(),
            };
        }
        let p = self.players.iter().find(|p| p.stored.id == actor);
        Author {
            id: actor.to_owned(),
            name: p
                .map(|p| p.stored.name.clone())
                .unwrap_or_else(|| "?".into()),
            color: p
                .map(|p| p.stored.color.clone())
                .unwrap_or_else(|| "#888888".into()),
        }
    }

    fn scene(&self, id: &str) -> Option<&SceneData> {
        self.scenes.iter().find(|s| s.scene.id == id)
    }

    fn scene_mut(&mut self, id: &str) -> Option<&mut SceneData> {
        self.scenes.iter_mut().find(|s| s.scene.id == id)
    }

    fn active_scene(&self) -> &SceneData {
        self.scene(&self.active).unwrap_or_else(|| &self.scenes[0])
    }

    /// Кому слать линейку, пинг, шаблон: с активной сцены — всем, с другой — мастеру.
    /// Содержимое сцен игрокам рассылает только [`Table::sync_players`].
    fn vis(&self, scene_id: &str) -> Visibility {
        if scene_id != self.active {
            Visibility::Master
        } else {
            Visibility::All
        }
    }

    fn library(&self) -> Library {
        Library {
            world_name: self.world_name.clone(),
            campaigns: self.campaigns.clone(),
            scenes: self
                .scenes
                .iter()
                .map(|s| SceneSummary {
                    map_kind: s.scene.map_kind,
                    id: s.scene.id.clone(),
                    campaign_id: s.scene.campaign_id.clone(),
                    name: s.scene.name.clone(),
                    map: s.scene.map.clone(),
                    grid: s.scene.grid.clone(),
                    tokens: s.tokens.len() as u32,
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
    }
}

fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
