//! Граница между ядром RustForge и игровой системой.
//!
//! Ядро хранит мир ([`World`]) и рассылает события ([`Outbound`]). Система
//! читает мир, считает правила и возвращает изменения ([`Changes`]); сохраняет
//! и рассылает их ядро. Так же будет устроен вызов WASM-систем: мир на вход,
//! изменения на выход.

pub mod grid;
#[cfg(target_arch = "wasm32")]
pub mod guest;
pub mod rpc;
mod system;
pub mod tokens;

pub use system::{GameSystem, HeroCard, Host, WorldGuard};

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};

#[cfg(target_arch = "wasm32")]
pub use guest::{Store, StoredPlayer, Wiki};
use rustforge_protocol::{
    ActorRecord, Audience, Author, Campaign, ChatBody, ChatEntry, HeroSummary, MASTER_ID, Note,
    PlayerInfo, PlayerPublic, Scene, SceneObject, ServerMsg, Token, TokenTemplate,
    combat::{CombatView, Combatant, HpChange, TokenHp, health_word},
    travel::Calendar,
    vision::{Light, Wall},
};
#[cfg(not(target_arch = "wasm32"))]
pub use rustforge_storage::{Store, StoredPlayer};
/// Вики мира: статьи системы и мастера с поиском.
#[cfg(not(target_arch = "wasm32"))]
pub type Wiki = rustforge_wiki::Wiki;
use serde::{Deserialize, Serialize};

pub type R<T = ()> = Result<T, String>;

/// Номер соединения; нужен, чтобы старое соединение не «выкинуло» новое того же игрока.
pub type ConnId = u64;

pub const MASTER_NAME: &str = "Мастер";
pub const MASTER_COLOR: &str = "#c99a45";
/// Сколько записей летописи держим в памяти.
pub const CHAT_KEEP: usize = 200;
pub const META_ACTIVE: &str = "active_scene";
pub const META_COMBAT: &str = "combat";

// ---------------------------------------------------------------------------
// Рассылка
// ---------------------------------------------------------------------------

/// Кому адресовано событие.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Visibility {
    All,
    Master,
    /// Все, кроме мастера.
    Players,
    Only(Vec<String>),
}

/// Событие стола для рассылки.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Outbound {
    To {
        to: Visibility,
        msg: ServerMsg,
    },
    /// Запись летописи: видимость и маскировка считаются для каждого получателя.
    Chat(ChatEntry),
}

impl Outbound {
    pub fn to(to: Visibility, msg: ServerMsg) -> Self {
        Self::To { to, msg }
    }

    /// Что из этого события видит мастер (ему ничего не скрывается).
    pub fn for_master(&self) -> Option<ServerMsg> {
        match self {
            Self::To { to, msg } => match to {
                Visibility::Players => None,
                Visibility::Only(ids) if !ids.iter().any(|i| i == MASTER_ID) => None,
                _ => Some(msg.clone()),
            },
            Self::Chat(entry) => Some(ServerMsg::Chat {
                entry: entry.clone(),
            }),
        }
    }

    /// Что из этого события видит `viewer` (id игрока или [`MASTER_ID`]).
    /// Данные системы на токенах для игроков маскирует `system`.
    pub fn for_viewer(&self, viewer: &str, system: &dyn GameSystem) -> Option<ServerMsg> {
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
                        token: mask_token(token.clone(), system),
                    },
                    ServerMsg::TokenWalk {
                        scene_id,
                        token,
                        path,
                    } => ServerMsg::TokenWalk {
                        scene_id: scene_id.clone(),
                        token: mask_token(token.clone(), system),
                        path: path.clone(),
                    },
                    ServerMsg::SceneSwitch { content } => {
                        let mut c = (**content).clone();
                        c.tokens = c
                            .tokens
                            .into_iter()
                            .map(|t| mask_token(t, system))
                            .collect();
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
    // Скрытая сложность запроса броска игрокам не уходит, как и успех
    // или провал ответов: по ним сложность угадывается.
    if !is_master
        && let ChatBody::Request {
            hide_dc: true,
            dc,
            answers,
            ..
        } = &entry.body
        && (dc.is_some() || answers.iter().any(|a| a.success.is_some()))
    {
        let mut masked = entry.clone();
        if let ChatBody::Request { dc, answers, .. } = &mut masked.body {
            *dc = None;
            for a in answers {
                a.success = None;
            }
        }
        return view_entry(&masked, viewer);
    }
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

/// Токен глазами игрока: точные хиты — только у героев и токенов игроков,
/// у остальных — словом.
pub fn mask_token(mut t: Token, system: &dyn GameSystem) -> Token {
    system.mask_token(&mut t);
    if t.owner.is_none()
        && t.character.is_none()
        && let Some(hp) = t.hp.take()
    {
        t.health = Some(health_word(&hp).to_owned());
    }
    t
}

// ---------------------------------------------------------------------------
// Мир
// ---------------------------------------------------------------------------

/// Последняя отрисованная карта под туманом: (имя, JPEG).
pub type FogCache = Arc<Mutex<Option<(String, Vec<u8>)>>>;

/// Сцена со всем содержимым.
pub struct SceneData {
    pub scene: Scene,
    pub tokens: Vec<Token>,
    pub objects: Vec<SceneObject>,
    pub notes: Vec<Note>,
    /// Рисунки участников.
    pub drawings: Vec<rustforge_protocol::drawing::Drawing>,
    pub walls: Vec<Wall>,
    pub lights: Vec<Light>,
    /// Открытые клетки тумана.
    pub revealed: HashSet<[i32; 2]>,
    /// Отпечаток последнего вида сцены, отправленного мастеру.
    pub vision_key: Option<u64>,
    /// Последняя картинка карты под туманом: (имя, JPEG).
    pub fog_cache: FogCache,
}

impl SceneData {
    pub fn new(scene: Scene) -> Self {
        Self {
            scene,
            tokens: Vec::new(),
            objects: Vec::new(),
            notes: Vec::new(),
            drawings: Vec::new(),
            walls: Vec::new(),
            lights: Vec::new(),
            revealed: HashSet::new(),
            vision_key: None,
            fog_cache: Arc::default(),
        }
    }
}

/// Пройденное за ход расстояние.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct TurnMovement {
    pub used: u16,
    pub dashed: bool,
}

impl TurnMovement {
    pub fn limit(self, speed: u16) -> u16 {
        if self.dashed { speed * 2 } else { speed }
    }
}

/// Бой, как он хранится на сервере.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CombatState {
    #[serde(default = "new_id")]
    pub id: String,
    pub scene_id: String,
    pub round: u32,
    /// Индекс в `order`, чей сейчас ход.
    pub turn: usize,
    pub order: Vec<Combatant>,
    #[serde(default)]
    pub movement: TurnMovement,
    #[serde(default)]
    pub starting_defeated: Vec<String>,
    #[serde(default)]
    pub death_saves: HashSet<String>,
    #[serde(default)]
    pub archived_foes: BTreeMap<String, rustforge_protocol::progress::DefeatedFoe>,
}

/// Состояние мира: всё, что читают ядро и система.
pub struct World {
    pub store: Store,
    pub world_name: String,
    pub password: String,
    pub campaigns: Vec<Campaign>,
    pub scenes: Vec<SceneData>,
    pub active: String,
    pub templates: Vec<TokenTemplate>,
    pub characters: Vec<ActorRecord>,
    /// Предметы мира (данные системы — JSON).
    pub items: Vec<rustforge_protocol::ItemRecord>,
    /// Таблицы случайных результатов мира.
    pub roll_tables: Vec<rustforge_protocol::tables::RollTable>,
    /// Состояние игровой системы в памяти (у D&D — рецепты и экономика).
    /// Заводит его [`GameSystem::prepare`]; ядро его не читает.
    pub system_state: Box<dyn std::any::Any + Send>,
    pub wiki: Wiki,
    pub combat: Option<CombatState>,
    pub players: Vec<Player>,
    pub chat: VecDeque<ChatEntry>,
    pub next_chat: u32,
    pub rng: fastrand::Rng,
    /// Игровая система мира: правила, листы, бой по правилам.
    pub system: Arc<dyn GameSystem>,
    /// Видит ли игрок токен на активной сцене (считает зрение ядра).
    pub sees_token: fn(&World, &str) -> bool,
    /// Видит ли игрок объект на активной сцене.
    pub sees_object: fn(&World, &SceneObject) -> bool,
}

impl World {
    /// Тёмное зрение токена, футы: своё или героя.
    pub fn darkvision(&self, t: &Token) -> u16 {
        let own = t.vision.map_or(0, |v| v.darkvision);
        let hero = self
            .hero_at(t)
            .map_or(0, |c| self.system.hero_card(c).darkvision);
        own.max(hero)
    }

    pub fn player_sees(&self, id: &str) -> bool {
        (self.sees_token)(self, id)
    }

    pub fn player_sees_object(&self, object: &SceneObject) -> bool {
        (self.sees_object)(self, object)
    }

    pub fn author(&self, actor: &str) -> Author {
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

    pub fn scene(&self, id: &str) -> Option<&SceneData> {
        self.scenes.iter().find(|s| s.scene.id == id)
    }

    pub fn scene_mut(&mut self, id: &str) -> Option<&mut SceneData> {
        self.scenes.iter_mut().find(|s| s.scene.id == id)
    }

    pub fn active_scene(&self) -> &SceneData {
        self.scene(&self.active).unwrap_or_else(|| &self.scenes[0])
    }

    /// Кому слать линейку, пинг, шаблон: с активной сцены — всем, с другой — мастеру.
    /// Содержимое сцен игрокам рассылает только [`Table::sync_players`].
    pub fn vis(&self, scene_id: &str) -> Visibility {
        if scene_id != self.active {
            Visibility::Master
        } else {
            Visibility::All
        }
    }

    pub fn find_token(&self, id: &str) -> Option<(usize, usize)> {
        self.scenes
            .iter()
            .enumerate()
            .find_map(|(si, s)| s.tokens.iter().position(|t| t.id == id).map(|ti| (si, ti)))
    }

    /// id от клиента (для отмены/повтора) или новый.
    pub fn fresh_id(&self, id: Option<String>) -> Result<String, String> {
        let Some(id) = id else {
            return Ok(new_id());
        };
        let ok = !id.is_empty()
            && id.len() <= 64
            && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        if !ok {
            return Err("Некорректный id.".into());
        }
        let taken = self.scenes.iter().any(|s| {
            s.scene.id == id
                || s.tokens.iter().any(|t| t.id == id)
                || s.objects.iter().any(|o| o.id == id)
                || s.notes.iter().any(|n| n.id == id)
                || s.walls.iter().any(|w| w.id == id)
                || s.lights.iter().any(|l| l.id == id)
                || s.drawings.iter().any(|d| d.id == id)
        }) || self.templates.iter().any(|t| t.id == id)
            || self.characters.iter().any(|c| c.id == id);
        if taken {
            return Err("Такой id уже занят.".into());
        }
        Ok(id)
    }

    pub fn save_token(&self, scene_id: &str, token: &Token) {
        self.persist(|s| s.save_token(scene_id, token));
    }

    /// Записать изменение; ошибку диска — в журнал (состояние в памяти уже верное).
    pub fn persist(&self, f: impl FnOnce(&Store) -> anyhow::Result<()>) {
        if let Err(e) = f(&self.store) {
            tracing::error!("не удалось сохранить мир: {e:#}");
        }
    }

    pub fn token(&self, id: &str) -> Option<&Token> {
        self.scenes
            .iter()
            .flat_map(|s| s.tokens.iter())
            .find(|t| t.id == id)
    }

    pub fn combat_view(&self, master: bool) -> Option<CombatView> {
        let c = self.combat.as_ref()?;
        // Игрокам — только бой на активной сцене и без скрытых токенов.
        if !master && c.scene_id != self.active {
            return None;
        }
        let visible = |id: &str| master || self.player_sees(id);
        let current = c.order.get(c.turn).map(|x| x.token.clone());
        Some(CombatView {
            id: c.id.clone(),
            scene_id: c.scene_id.clone(),
            round: c.round,
            death_save_available: current
                .as_ref()
                .filter(|id| visible(id))
                .and_then(|id| self.token(id))
                .and_then(|t| t.character.as_ref())
                .is_some_and(|id| {
                    !c.death_saves.contains(id)
                        && self
                            .characters
                            .iter()
                            .any(|h| h.id == *id && self.system.hero_card(h).death_save)
                }),
            turn: current.filter(|id| visible(id)),
            order: c
                .order
                .iter()
                .filter(|x| visible(&x.token))
                .cloned()
                .collect(),
        })
    }

    pub fn remember_chat(&mut self, entry: &ChatEntry) {
        self.next_chat += 1;
        self.chat.push_back(entry.clone());
        while self.chat.len() > CHAT_KEEP {
            self.chat.pop_front();
        }
    }

    pub fn controls_token(&self, actor: &str, token: &rustforge_protocol::Token) -> bool {
        actor == MASTER_ID
            || (token.owner.as_deref() == Some(actor)
                && self
                    .hero_at(token)
                    .is_none_or(|hero| !hero.master_controlled))
    }

    pub fn heroes(&self) -> Vec<HeroSummary> {
        self.characters
            .iter()
            .map(|c| HeroSummary {
                folder: c.folder.clone(),
                ..self.system.hero_card(c).summary
            })
            .collect()
    }

    pub fn hero_at(&self, t: &Token) -> Option<&ActorRecord> {
        self.characters
            .iter()
            .find(|c| t.character.as_deref() == Some(&c.id))
    }

    pub fn campaign_clock(&self, id: &str) -> R<(usize, Campaign)> {
        self.campaigns
            .iter()
            .enumerate()
            .find(|(_, c)| c.id == id)
            .map(|(index, campaign)| (index, campaign.clone()))
            .ok_or_else(|| "Кампания не найдена.".into())
    }

    /// Сохранить изменения одной транзакцией, применить к миру и разослать.
    pub fn commit(
        &mut self,
        send: &dyn Fn(Outbound),
        edits: Changes,
        records: &[ChatEntry],
        updated: Option<ChatEntry>,
        end_combat: bool,
    ) -> R {
        self.store
            .transaction(|store| {
                for (&(si, _), token) in &edits.tokens {
                    store.save_token(&self.scenes[si].scene.id, token)?;
                }
                for hero in edits.heroes.values() {
                    store.save_character(&hero.id, hero)?;
                }
                if let Some((_, scene)) = &edits.scene {
                    store.save_scene(scene)?;
                }
                if let Some((_, campaign)) = &edits.campaign {
                    store.save_campaign(campaign)?;
                }
                if let Some(active) = &edits.active {
                    store.set_meta(META_ACTIVE, active)?;
                }
                for record in records {
                    store.append_chat(record)?;
                }
                if let Some(entry) = &updated {
                    store.update_chat(entry)?;
                }
                if let Some(combat) = &edits.combat {
                    store.set_meta(META_COMBAT, &serde_json::to_string(combat)?)?;
                }
                if end_combat {
                    store.set_meta(META_COMBAT, "")?;
                }
                Ok(())
            })
            .map_err(|e| {
                tracing::error!("не удалось сохранить изменения стола: {e:#}");
                "Не удалось сохранить изменения стола.".to_owned()
            })?;
        if let Some(combat) = edits.combat {
            self.combat = Some(combat);
        }
        if end_combat {
            self.combat = None;
        }
        if let Some((index, scene)) = edits.scene {
            self.scenes[index].scene = scene.clone();
            send(Outbound::to(Visibility::Master, ServerMsg::Scene { scene }));
        }
        if let Some((index, campaign)) = edits.campaign {
            send(Outbound::to(
                Visibility::Master,
                ServerMsg::Calendar {
                    campaign_id: campaign.id.clone(),
                    calendar: campaign.calendar.clone(),
                },
            ));
            self.campaigns[index] = campaign;
        }
        if let Some(active) = edits.active {
            self.active = active.clone();
            send(Outbound::to(
                Visibility::Master,
                ServerMsg::TravelSwitch { scene_id: active },
            ));
        }
        for ((si, ti), token) in edits.tokens {
            self.scenes[si].tokens[ti] = token.clone();
            send(Outbound::to(
                Visibility::Master,
                ServerMsg::TokenUpsert {
                    scene_id: self.scenes[si].scene.id.clone(),
                    token,
                },
            ));
        }
        let has_heroes = !edits.heroes.is_empty();
        for (i, hero) in edits.heroes {
            self.characters[i] = hero.clone();
            send(Outbound::to(
                character_vis(&hero),
                ServerMsg::CharacterUpsert {
                    character: Box::new(hero),
                },
            ));
        }
        if has_heroes {
            if self.combat.is_some() {
                send(Outbound::to(
                    Visibility::Master,
                    ServerMsg::Combat {
                        combat: self.combat_view(true),
                    },
                ));
            }
            send(Outbound::to(
                Visibility::All,
                ServerMsg::Heroes {
                    heroes: self.heroes(),
                },
            ));
        }
        for record in records {
            self.remember_chat(record);
            send(Outbound::Chat(record.clone()));
        }
        if let Some(entry) = updated {
            if let Some(old) = self.chat.iter_mut().find(|e| e.id == entry.id) {
                *old = entry.clone();
            }
            send(Outbound::Chat(entry));
        }
        Ok(())
    }
}

/// Кому виден лист героя: владельцу и мастеру.
pub fn character_vis<S>(c: &rustforge_protocol::Actor<S>) -> Visibility {
    let mut ids = vec![MASTER_ID.to_owned()];
    ids.extend(c.owner.clone());
    Visibility::Only(ids)
}

pub struct Player {
    pub stored: StoredPlayer,
    /// Активное соединение (если онлайн).
    pub conn: Option<ConnId>,
    pub client: String,
    pub ping_ms: Option<u32>,
}

impl Player {
    pub fn public(&self) -> PlayerPublic {
        PlayerPublic {
            id: self.stored.id.clone(),
            name: self.stored.name.clone(),
            color: self.stored.color.clone(),
            online: self.conn.is_some(),
        }
    }

    pub fn info(&self) -> PlayerInfo {
        PlayerInfo {
            id: self.stored.id.clone(),
            name: self.stored.name.clone(),
            client: self.client.clone(),
            ping_ms: self.ping_ms,
        }
    }
}

// ---------------------------------------------------------------------------
// Изменения
// ---------------------------------------------------------------------------

/// Набор изменений, который ядро сохраняет одной транзакцией и рассылает.
#[derive(Default, Clone)]
pub struct Changes {
    pub tokens: HashMap<(usize, usize), Token>,
    pub heroes: HashMap<usize, ActorRecord>,
    pub scene: Option<(usize, Scene)>,
    pub campaign: Option<(usize, Campaign)>,
    pub active: Option<String>,
    pub combat: Option<CombatState>,
}

impl Changes {
    /// Изменяемая копия токена (берётся из мира при первом обращении).
    pub fn token<'a>(&'a mut self, w: &World, pos: (usize, usize)) -> &'a mut Token {
        self.tokens
            .entry(pos)
            .or_insert_with(|| w.scenes[pos.0].tokens[pos.1].clone())
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn now_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(target_arch = "wasm32")]
pub use guest::{new_id, now_ms};

/// Применить изменение к хитам.
pub fn change_hp(hp: &mut TokenHp, c: HpChange) {
    match c {
        HpChange::Damage(n) => {
            let from_temp = n.min(hp.temp);
            hp.temp -= from_temp;
            hp.current = hp.current.saturating_sub(n - from_temp);
        }
        HpChange::Heal(n) => hp.current = hp.current.saturating_add(n).min(hp.max),
        HpChange::SetTemp(n) => hp.temp = n,
        HpChange::SetMax(n) => {
            if hp.max == 0 {
                hp.current = n.max(1);
            }
            hp.max = n.max(1);
            hp.current = hp.current.min(hp.max);
        }
    }
}

/// Предел часов кампании в минутах.
pub const MAX_MINUTE: u32 = 10_000_000;

pub fn forward(calendar: &mut Calendar, minutes: u32) -> R {
    calendar.minute = calendar
        .minute
        .checked_add(minutes)
        .filter(|n| *n <= MAX_MINUTE)
        .ok_or("Достигнут предел календаря.")?;
    Ok(())
}

/// Запись летописи от имени `actor`; `offset` — номер среди записей одной транзакции.
pub fn entry(
    inner: &World,
    actor: &str,
    audience: Audience,
    body: ChatBody,
    offset: u32,
) -> ChatEntry {
    ChatEntry {
        id: inner.next_chat.saturating_add(offset),
        at: now_ms(),
        author: inner.author(actor),
        audience,
        body,
    }
}
