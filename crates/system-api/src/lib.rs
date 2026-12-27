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
    combat::{CombatView, Combatant, HpChange, TokenHp, TurnResource},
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
/// Кто из игроков сейчас не на общей сцене (JSON: игрок → сцена).
pub const META_SPLIT: &str = "split_scenes";
/// Какая идёт сессия и её черновик итогов (JSON ядра).
pub const META_SESSION: &str = "session";
/// Токены, поставленные из сохранённых встреч (JSON: токен → встреча).
pub const META_PLACED: &str = "encounter_tokens";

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
        msg: Box<ServerMsg>,
    },
    /// Запись летописи: видимость и маскировка считаются для каждого получателя.
    Chat(ChatEntry),
}

impl Outbound {
    pub fn to(to: Visibility, msg: ServerMsg) -> Self {
        Self::To {
            to,
            msg: Box::new(msg),
        }
    }

    /// Что из этого события видит мастер (ему ничего не скрывается).
    pub fn for_master(&self) -> Option<ServerMsg> {
        match self {
            Self::To { to, msg } => match to {
                Visibility::Players => None,
                Visibility::Only(ids) if !ids.iter().any(|i| i == MASTER_ID) => None,
                _ => Some((**msg).clone()),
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
                    return Some((**msg).clone());
                }
                // Точные хиты врагов игрокам не уходят.
                Some(match &**msg {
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
                buttons: Vec::new(),
                ..entry.clone()
            }),
            _ => None,
        },
        _ => None,
    }
}

/// Токен глазами игрока: точные ресурсы — только у героев и токенов
/// игроков. У остальных система оставляет подпись словом (`health`).
pub fn mask_token(mut t: Token, system: &dyn GameSystem) -> Token {
    system.mask_token(&mut t);
    // Ауру «только мастер» игроки не получают вообще.
    t.aura = t.aura.filter(|a| a.public);
    if t.owner.is_none() && t.character.is_none() {
        t.resources.clear();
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
    /// Механизмы: рычаги, кнопки, нажимные плиты.
    pub mechanisms: Vec<rustforge_protocol::mechanism::Mechanism>,
    /// Зоны: переходы и события.
    pub zones: Vec<rustforge_protocol::zone::Zone>,
    /// Открытые клетки тумана.
    pub revealed: HashSet<[i32; 2]>,
    /// Память тумана: клетки, которые уже видели токены игроков.
    pub explored: HashSet<[i32; 2]>,
    /// Отпечаток вида, по которому память тумана уже обновлена.
    pub explored_key: Option<u64>,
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
            mechanisms: Vec::new(),
            zones: Vec::new(),
            revealed: HashSet::new(),
            explored: HashSet::new(),
            explored_key: None,
            vision_key: None,
            fog_cache: Arc::default(),
        }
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
    /// Ресурсы хода участников (id токена → что осталось).
    #[serde(default)]
    pub budgets: BTreeMap<String, Vec<TurnResource>>,
    #[serde(default)]
    pub starting_defeated: Vec<String>,
    #[serde(default)]
    pub death_saves: HashSet<String>,
    /// Бой ждёт решения по карточке в чате (например, реакции цели):
    /// пока она не решена, ход не передаётся.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting: Option<CombatWait>,
    /// Следующие решения по той же причине (уход сразу от двух врагов).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub queue: Vec<CombatWait>,
    /// Прерванный реакцией переход: ядро продолжит его, когда все решат.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub walk: Option<CombatWalk>,
    /// Кто сейчас ходит вне очереди: система дала ему движение реакцией.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loose: Option<String>,
    /// Ход закончен, но ещё не передан: система решает, кто вмешается.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passing: Option<Passing>,
    /// Застигнутые врасплох: их инициатива бросается с помехой.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub surprised: Vec<String>,
    #[serde(default)]
    pub archived_foes: BTreeMap<String, rustforge_protocol::progress::DefeatedFoe>,
    /// Выведенные мастером из боя: прежняя инициатива и ресурсы хода —
    /// при возврате в тот же бой они восстанавливаются.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub benched: BTreeMap<String, Benched>,
}

/// Промежуток между ходами (у 5e — легендарные действия). Ставит система в
/// `turn_ending`; ядро передаёт ход, когда никто не решает и не движется.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Passing {
    /// Кто сейчас действует между ходами.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mover: Option<String>,
}

/// Участник, временно выведенный из боя.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Benched {
    pub initiative: i32,
    #[serde(default)]
    pub budget: Vec<TurnResource>,
}

/// Ожидание решения участника.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatWait {
    /// Карточка чата, по которой ждут решения; 0 — карточки нет.
    #[serde(default)]
    pub entry: u32,
    /// Что сказать тому, кто пытается передать ход.
    pub reason: String,
    #[serde(default)]
    pub id: String,
    /// Чей токен решает.
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub who: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub options: Vec<rustforge_protocol::combat::PromptOption>,
    /// Свой заголовок карточки и подпись отказа; `None` — обычная реакция.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pass: Option<String>,
    /// Своя карточка системы вместо обычных кнопок.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Ждать без таймера: молчание — не отказ.
    #[serde(default)]
    pub patient: bool,
    /// Что система сделает по решению; ядро внутрь не смотрит.
    #[serde(default)]
    pub data: serde_json::Value,
}

/// Недойденный переход токена.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatWalk {
    pub token: String,
    pub to: [i32; 2],
    /// Кто на этот уход уже ответил.
    #[serde(default)]
    pub passed: Vec<String>,
    /// Токен уходит со сцены через этот переход (id зоны), а не идёт в `to`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passage: Option<String>,
    /// Кто вёл токен: ему покажут карточку перехода в конце пути.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
}

/// Данные системы на токене, пока за него бросают инициативу: застигнут
/// врасплох. В мире эта отметка не хранится.
pub const SURPRISED: &str = "surprised";

impl CombatState {
    /// Чей токен сейчас двигается по карте.
    pub fn mover(&self) -> Option<&str> {
        self.loose.as_deref().or_else(|| match &self.passing {
            Some(between) => between.mover.as_deref(),
            None => self.current(),
        })
    }

    /// Токен, чей сейчас ход.
    pub fn current(&self) -> Option<&str> {
        self.order.get(self.turn).map(|x| x.token.as_str())
    }

    pub fn in_order(&self, token: &str) -> bool {
        self.order.iter().any(|x| x.token == token)
    }

    /// Ресурсы хода участника.
    pub fn resources(&self, token: &str) -> &[TurnResource] {
        self.budgets.get(token).map_or(&[], Vec::as_slice)
    }

    /// Ресурс движения участника (`None` — система движение не ограничивает).
    pub fn movement(&self, token: &str) -> Option<&TurnResource> {
        self.resources(token).iter().find(|r| r.movement)
    }

    /// Проверить ход и потратить ресурс. Мастер действует за любого и в
    /// любой ход; токены вне боя ничего не тратят. Ресурс, которого система
    /// не объявила, не ограничивает.
    pub fn spend(&mut self, master: bool, token: &str, resource: &str, amount: u16) -> R {
        if !self.in_order(token) {
            return Ok(());
        }
        // Законченный ход уже ничей, даже пока его не передали.
        let current = self.passing.is_none() && self.current() == Some(token);
        let Some(res) = self
            .budgets
            .get_mut(token)
            .and_then(|list| list.iter_mut().find(|r| r.id == resource))
        else {
            return if master || current {
                Ok(())
            } else {
                Err("Сейчас не ваш ход.".into())
            };
        };
        if !master && !current && !res.anytime {
            return Err("Сейчас не ваш ход.".into());
        }
        if res.left < amount && !master {
            return Err(if res.movement {
                format!("Не хватает движения: осталось {} {}.", res.left, res.unit)
            } else {
                format!("Нет ресурса «{}»: он уже потрачен в этом ходу.", res.label)
            });
        }
        res.left = res.left.saturating_sub(amount);
        Ok(())
    }

    /// Добавить ресурс на этот ход (у 5e «Рывок» добавляет движение).
    pub fn grant(&mut self, token: &str, resource: &str, amount: u16) {
        if let Some(res) = self
            .budgets
            .get_mut(token)
            .and_then(|list| list.iter_mut().find(|r| r.id == resource))
        {
            res.left = res.left.saturating_add(amount);
            res.max = res.max.saturating_add(amount);
        }
    }

    /// Восстановить ресурсы участника на его новый ход.
    pub fn reset(&mut self, token: &str, resources: Vec<TurnResource>) {
        self.budgets.insert(token.to_owned(), resources);
    }
}

#[cfg(test)]
mod combat_tests {
    use super::*;
    use rustforge_protocol::combat::Combatant;

    fn fight() -> CombatState {
        let mut c = CombatState {
            id: "c".into(),
            scene_id: "s".into(),
            round: 1,
            turn: 0,
            order: ["a", "b"]
                .map(|t| Combatant {
                    token: t.into(),
                    initiative: 10,
                })
                .into(),
            budgets: BTreeMap::new(),
            starting_defeated: Vec::new(),
            death_saves: HashSet::new(),
            waiting: None,
            queue: Vec::new(),
            walk: None,
            loose: None,
            passing: None,
            surprised: Vec::new(),
            archived_foes: BTreeMap::new(),
            benched: BTreeMap::new(),
        };
        for t in ["a", "b"] {
            let mut reaction = TurnResource::new("reaction", "реакция", 1);
            reaction.anytime = true;
            c.reset(
                t,
                vec![TurnResource::new("action", "действие", 1), reaction],
            );
        }
        c
    }

    #[test]
    fn turn_resources_check_the_turn_and_run_out() {
        let mut c = fight();
        // Не в свой ход игрок не тратит действие, но реакция доступна.
        assert_eq!(
            c.spend(false, "b", "action", 1).unwrap_err(),
            "Сейчас не ваш ход."
        );
        assert!(c.spend(false, "b", "reaction", 1).is_ok());
        assert!(
            c.spend(false, "b", "reaction", 1).is_err(),
            "реакция одна на раунд"
        );
        // В свой ход — одно действие; второе отклоняется.
        assert!(c.spend(false, "a", "action", 1).is_ok());
        assert!(
            c.spend(false, "a", "action", 1)
                .unwrap_err()
                .contains("уже потрачен")
        );
        // Мастер действует за любого и в любой ход.
        assert!(c.spend(true, "b", "action", 1).is_ok());
        assert!(c.spend(true, "a", "action", 1).is_ok());
        // Токен вне боя ничего не тратит.
        assert!(c.spend(false, "x", "action", 1).is_ok());
        // Новый ход — ресурсы снова полные.
        c.reset("a", vec![TurnResource::new("action", "действие", 1)]);
        assert_eq!(c.resources("a")[0].left, 1);
    }
}

/// Состояние мира: всё, что читают ядро и система.
pub struct World {
    pub store: Store,
    pub world_name: String,
    pub password: String,
    pub campaigns: Vec<Campaign>,
    pub scenes: Vec<SceneData>,
    /// Общая сцена игроков.
    pub active: String,
    /// Кто ушёл с общей сцены через переход: игрок → его сцена.
    pub split: BTreeMap<String, String>,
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
    /// Игра на паузе (мастер): система не даёт игрокам действовать.
    pub paused: bool,
    pub rng: fastrand::Rng,
    /// Игровая система мира: правила, листы, бой по правилам.
    pub system: Arc<dyn GameSystem>,
    /// Видят ли токен игроки на его сцене (считает зрение ядра).
    pub sees_token: fn(&World, &str) -> bool,
    /// Видят ли объект игроки на его сцене.
    pub sees_object: fn(&World, &SceneObject) -> bool,
}

impl World {
    /// Тёмное зрение токена, футы: своё или героя.
    pub fn darkvision(&self, t: &Token) -> u16 {
        self.sight(t).0
    }

    /// Тёмное зрение и зрение сквозь магическую тьму, футы.
    pub fn sight(&self, t: &Token) -> (u16, u16) {
        let own = t.vision.map_or(0, |v| v.darkvision);
        let (hero, pierces) = self
            .hero_at(t)
            .map(|c| self.system.hero_card(c))
            .map_or((0, 0), |c| (c.darkvision, c.pierces_darkness));
        let magic = if t.effects.iter().any(|e| e.condition == "darkvision") {
            150
        } else {
            0
        };
        (own.max(hero).max(magic), pierces)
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

    /// Сцена, которую видит участник: ушедший через переход — свою, остальные
    /// (и мастер) — общую.
    pub fn scene_id_for(&self, actor: &str) -> &str {
        self.split
            .get(actor)
            .filter(|id| self.scene(id).is_some())
            .unwrap_or(&self.active)
    }

    pub fn scene_for(&self, actor: &str) -> &SceneData {
        self.scene(self.scene_id_for(actor))
            .unwrap_or_else(|| self.active_scene())
    }

    /// Открыта ли сцена хоть кому-то из игроков.
    pub fn watched(&self, scene_id: &str) -> bool {
        scene_id == self.active || self.split.values().any(|id| id == scene_id)
    }

    /// Сцены, открытые игрокам: общая и те, куда ушла часть группы.
    pub fn watched_scenes(&self) -> impl Iterator<Item = &SceneData> {
        self.scenes.iter().filter(|s| self.watched(&s.scene.id))
    }

    /// Кому слать линейку, пинг, шаблон: мастеру и тем, кто на этой сцене.
    /// Содержимое сцен игрокам рассылает только [`Table::sync_players`].
    pub fn vis(&self, scene_id: &str) -> Visibility {
        if !self.watched(scene_id) {
            return Visibility::Master;
        }
        if self.split.is_empty() {
            return Visibility::All;
        }
        let mut ids = self.players_on(scene_id);
        ids.push(MASTER_ID.to_owned());
        Visibility::Only(ids)
    }

    /// Игроки, которые сейчас на сцене.
    pub fn players_on(&self, scene_id: &str) -> Vec<String> {
        self.players
            .iter()
            .map(|p| p.stored.id.clone())
            .filter(|id| self.scene_id_for(id) == scene_id)
            .collect()
    }

    /// Идёт ли на сцене бой: он начат здесь или сюда перешёл его участник.
    pub fn fight_here(&self, scene_id: &str) -> bool {
        self.combat.as_ref().is_some_and(|c| {
            c.scene_id == scene_id
                || self
                    .scene(scene_id)
                    .is_some_and(|sd| sd.tokens.iter().any(|t| c.in_order(&t.id)))
        })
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
                || s.mechanisms.iter().any(|m| m.id == id)
                || s.zones.iter().any(|z| z.id == id)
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

    /// Решение, которого сейчас ждёт бой. Карточка могла исчезнуть из чата, а
    /// токен — со сцены: тогда ждать нечего.
    pub fn awaiting(&self) -> Option<&CombatWait> {
        self.combat.as_ref()?.waiting.as_ref().filter(|w| {
            (w.entry == 0 || self.chat.iter().any(|e| e.id == w.entry))
                && (w.token.is_empty() || self.token(&w.token).is_some())
        })
    }

    /// Бой целиком (мастеру) или глазами игроков на общей сцене.
    pub fn combat_view(&self, master: bool) -> Option<CombatView> {
        self.combat_on((!master).then_some(self.active.as_str()))
    }

    /// Бой глазами игроков на сцене `viewed`; `None` — глазами мастера.
    pub fn combat_on(&self, viewed: Option<&str>) -> Option<CombatView> {
        let c = self.combat.as_ref()?;
        // Игрокам — только бой, который идёт на их сцене, без скрытых токенов.
        if viewed.is_some_and(|scene| !self.fight_here(scene)) {
            return None;
        }
        let master = viewed.is_none();
        let here = viewed.unwrap_or(&c.scene_id);
        // Ушедшего на другую сцену спутника помнят и те, кто остался.
        let visible = |id: &str| {
            master
                || self.find_token(id).is_some_and(|(si, ti)| {
                    let sd = &self.scenes[si];
                    let t = &sd.tokens[ti];
                    if sd.scene.id == here {
                        self.player_sees(id)
                    } else {
                        !t.hidden && (t.owner.is_some() || t.character.is_some())
                    }
                })
        };
        let current = c.order.get(c.turn).map(|x| x.token.clone());
        Some(CombatView {
            id: c.id.clone(),
            scene_id: here.to_owned(),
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
            resources: current
                .as_ref()
                .filter(|id| visible(id))
                .filter(|id| {
                    master
                        || self
                            .token(id)
                            .is_some_and(|t| t.owner.is_some() || t.character.is_some())
                })
                .map(|id| c.resources(id).to_vec())
                .unwrap_or_default(),
            waiting: self.awaiting().is_some_and(|w| visible(&w.token)),
            loose: c
                .loose
                .clone()
                .or_else(|| c.passing.as_ref()?.mover.clone())
                .filter(|id| visible(id)),
            passing: c.passing.is_some(),
            turn: current.filter(|id| visible(id)),
            order: c
                .order
                .iter()
                .filter(|x| visible(&x.token))
                .cloned()
                .collect(),
            away: c
                .order
                .iter()
                .filter(|x| visible(&x.token))
                .filter_map(|x| {
                    let (si, ti) = self.find_token(&x.token)?;
                    let scene = &self.scenes[si].scene;
                    (scene.id != here).then(|| rustforge_protocol::combat::AwayToken {
                        token: x.token.clone(),
                        name: self.scenes[si].tokens[ti].name.clone(),
                        scene: scene.name.clone(),
                    })
                })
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
        // Токен героя слушается владельца героя, даже если сам токен
        // поставили до того, как игрок взял героя (у токена нет владельца).
        actor == MASTER_ID
            || match self.hero_at(token) {
                Some(hero) => {
                    !hero.master_controlled
                        && self.system.hero_card(hero).summary.approved
                        && (token.owner.as_deref() == Some(actor)
                            || hero.owner.as_deref() == Some(actor))
                }
                None => token.owner.as_deref() == Some(actor),
            }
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
                for (&(si, _), wall) in &edits.walls {
                    store.save_wall(&self.scenes[si].scene.id, wall)?;
                }
                for (si, wall) in &edits.added_walls {
                    store.save_wall(&self.scenes[*si].scene.id, wall)?;
                }
                for (_, id) in &edits.removed_walls {
                    store.delete_wall(id)?;
                }
                for (si, object) in &edits.objects {
                    store.save_object(&self.scenes[*si].scene.id, object)?;
                }
                for (&(si, _), token) in &edits.tokens {
                    store.save_token(&self.scenes[si].scene.id, token)?;
                }
                for (_, id) in &edits.removed_tokens {
                    store.delete_token(id)?;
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
                    if !self.split.is_empty() {
                        store.set_meta(META_SPLIT, "")?;
                    }
                }
                for record in records {
                    store.append_chat(record)?;
                }
                if let Some(entry) = &updated {
                    store.update_chat(entry)?;
                }
                for (key, value) in &edits.meta {
                    store.set_meta(key, value)?;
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
        let combat_changed = edits.combat.is_some();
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
            self.split.clear();
            send(Outbound::to(
                Visibility::Master,
                ServerMsg::TravelSwitch { scene_id: active },
            ));
        }
        for ((si, wi), wall) in edits.walls {
            let scene = &mut self.scenes[si];
            scene.walls[wi] = wall.clone();
            send(Outbound::to(
                Visibility::Master,
                ServerMsg::WallUpsert {
                    scene_id: scene.scene.id.clone(),
                    wall,
                },
            ));
        }
        for (si, id) in edits.removed_walls {
            let scene = &mut self.scenes[si];
            scene.walls.retain(|w| w.id != id);
            send(Outbound::to(
                Visibility::Master,
                ServerMsg::WallRemove {
                    scene_id: scene.scene.id.clone(),
                    id,
                },
            ));
        }
        for (si, wall) in edits.added_walls {
            let scene = &mut self.scenes[si];
            scene.walls.retain(|w| w.id != wall.id);
            scene.walls.push(wall.clone());
            send(Outbound::to(
                Visibility::Master,
                ServerMsg::WallUpsert {
                    scene_id: scene.scene.id.clone(),
                    wall,
                },
            ));
        }
        for (si, object) in edits.objects {
            let scene = &mut self.scenes[si];
            if let Some(old) = scene.objects.iter_mut().find(|o| o.id == object.id) {
                *old = object.clone();
            } else {
                scene.objects.push(object.clone());
            }
            send(Outbound::to(
                Visibility::Master,
                ServerMsg::ObjectUpsert {
                    scene_id: scene.scene.id.clone(),
                    object,
                },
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
        // После правок по индексам: удаление сдвигает токены сцены.
        for (si, id) in edits.removed_tokens {
            let scene = &mut self.scenes[si];
            scene.tokens.retain(|t| t.id != id);
            send(Outbound::to(
                Visibility::Master,
                ServerMsg::TokenRemove {
                    scene_id: scene.scene.id.clone(),
                    id,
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
        // Мастеру — бой целиком (ресурсы хода, хиты в порядке); игрокам его
        // рассылает ядро по разнице видимого.
        if (has_heroes || combat_changed) && self.combat.is_some() {
            send(Outbound::to(
                Visibility::Master,
                ServerMsg::Combat {
                    combat: self.combat_view(true),
                },
            ));
        }
        if has_heroes {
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
    pub walls: HashMap<(usize, usize), Wall>,
    /// Новые стены сцены (стены заклинаний).
    pub added_walls: Vec<(usize, Wall)>,
    /// Убрать стены сцены по id.
    pub removed_walls: Vec<(usize, String)>,
    /// Убрать токены по id (призванные существа после конца заклинания).
    pub removed_tokens: Vec<(usize, String)>,
    pub objects: Vec<(usize, SceneObject)>,
    pub tokens: HashMap<(usize, usize), Token>,
    pub heroes: HashMap<usize, ActorRecord>,
    pub scene: Option<(usize, Scene)>,
    pub campaign: Option<(usize, Campaign)>,
    pub active: Option<String>,
    pub combat: Option<CombatState>,
    /// Данные системы о мире: ключ и значение.
    pub meta: Vec<(String, String)>,
}

impl Changes {
    /// Вне боя шкала сроков начинается с первого раунда следующего боя.
    /// Меняем только копии токенов, чтобы время и эффекты сохранялись атомарно.
    pub fn elapse_rounds(&mut self, w: &World, scene: usize, rounds: u32) {
        if rounds == 0 {
            return;
        }
        for (ti, original) in w.scenes[scene].tokens.iter().enumerate() {
            let pos = (scene, ti);
            let current = self.tokens.get(&pos).unwrap_or(original);
            if current.effects.is_empty() && current.concentration.is_none() {
                continue;
            }
            let t = self.token(w, pos);
            if let Some(c) = &mut t.concentration {
                c.until_round = c.until_round.saturating_sub(rounds);
                if c.until_round <= 1 {
                    t.concentration = None;
                }
            }
            let mut drop_temp = false;
            t.effects.retain_mut(|e| {
                if e.until_round != u32::MAX {
                    e.until_round = e.until_round.saturating_sub(rounds);
                }
                let keep = e.until_round > 1;
                drop_temp |= !keep && e.drops_temp_hp;
                keep
            });
            if drop_temp && let Some(hp) = t.resources.get_mut("hp") {
                hp.temp = 0;
            }
        }
    }

    pub fn elapse_minutes(&mut self, w: &World, campaign: &str, minutes: u32) {
        for (si, sd) in w.scenes.iter().enumerate() {
            if sd.scene.campaign_id == campaign {
                self.elapse_rounds(w, si, minutes.saturating_mul(10));
            }
        }
    }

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
        buttons: inner.system.card_buttons(&body),
        body,
        said: false,
    }
}
