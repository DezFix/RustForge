//! Гостевая сторона полной системы: код, который работает внутри WASM-модуля.
//!
//! Здесь живут замены того, чего в модуле нет: хранилище ([`Store`]) только
//! читает снимок мира и записывает операции, вики ([`Wiki`]) отдаёт статьи
//! по id без поиска, время и новые id приходят от ядра. Модуль объявляет
//! систему макросом [`export_game_system!`](crate::export_game_system).

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use rustforge_protocol::{
    Audience, Campaign, ChatBody, ChatEntry, Grid, ItemRecord, MASTER_ID, Scene, SceneObject,
    Token, TokenDraft, wiki::Article,
};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

use crate::rpc::{
    ArticleSnap, FacetedArticle, PlayerSnap, RestDone, RpcCall, RpcReply, RpcRequest, SceneSnap,
    StoreOp, StoreSnap, SystemInfo, WorldData,
};
use crate::{Changes, GameSystem, Host, Outbound, Player, R, SceneData, World, WorldGuard, entry};

// ---------------------------------------------------------------------------
// Время и id
// ---------------------------------------------------------------------------

thread_local! {
    static NOW: Cell<i64> = const { Cell::new(0) };
    static IDS: RefCell<fastrand::Rng> = const { RefCell::new(fastrand::Rng::with_seed(0)) };
    static SEEN: RefCell<(HashSet<String>, HashSet<String>)> = RefCell::default();
}

/// Новый id: зерно для них присылает ядро в каждом вызове.
pub fn new_id() -> String {
    IDS.with(|r| {
        let mut r = r.borrow_mut();
        format!("{:016x}{:016x}", r.u64(..), r.u64(..))
    })
}

/// Время вызова (присылает ядро), мс.
pub fn now_ms() -> i64 {
    NOW.with(Cell::get)
}

fn sees_token(_: &World, id: &str) -> bool {
    SEEN.with(|s| s.borrow().0.contains(id))
}

fn sees_object(_: &World, object: &SceneObject) -> bool {
    SEEN.with(|s| s.borrow().1.contains(&object.id))
}

// ---------------------------------------------------------------------------
// Хранилище
// ---------------------------------------------------------------------------

/// Игрок мира (без секретного ключа входа).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPlayer {
    pub id: String,
    pub name: String,
    pub token: String,
    pub color: String,
}

/// Статья мира в хранилище.
pub type WorldArticle = ArticleSnap;

/// Хранилище внутри модуля: читает снимок, а записи копит для ядра.
pub struct Store {
    meta: RefCell<BTreeMap<String, String>>,
    recipes: Vec<Value>,
    articles: RefCell<Vec<ArticleSnap>>,
    assets: HashSet<String>,
    ops: RefCell<Vec<StoreOp>>,
}

type Res<T = ()> = anyhow::Result<T>;

impl Store {
    fn new(snap: StoreSnap) -> Self {
        Self {
            meta: RefCell::new(snap.meta),
            recipes: snap.recipes,
            articles: RefCell::new(snap.articles),
            assets: snap.assets.into_iter().collect(),
            ops: RefCell::default(),
        }
    }

    fn op(&self, op: StoreOp) -> Res {
        self.ops.borrow_mut().push(op);
        Ok(())
    }

    /// Записи, сделанные за вызов.
    pub fn take_ops(&self) -> Vec<StoreOp> {
        std::mem::take(&mut self.ops.borrow_mut())
    }

    pub fn meta(&self, key: &str) -> Res<Option<String>> {
        Ok(self.meta.borrow().get(key).cloned())
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Res {
        self.meta.borrow_mut().insert(key.into(), value.into());
        self.op(StoreOp::SetMeta {
            key: key.into(),
            value: value.into(),
        })
    }

    pub fn recipes<T: DeserializeOwned>(&self) -> Res<Vec<T>> {
        self.recipes
            .iter()
            .map(|r| Ok(serde_json::from_value(r.clone())?))
            .collect()
    }

    pub fn save_recipe<T: Serialize>(&self, id: &str, recipe: &T) -> Res {
        self.op(StoreOp::SaveRecipe {
            id: id.into(),
            value: serde_json::to_value(recipe)?,
        })
    }

    pub fn delete_recipe(&self, id: &str) -> Res {
        self.op(StoreOp::DeleteRecipe { id: id.into() })
    }

    pub fn articles(&self) -> Res<Vec<WorldArticle>> {
        Ok(self.articles.borrow().clone())
    }

    pub fn save_article(&self, a: &WorldArticle) -> Res {
        let mut list = self.articles.borrow_mut();
        match list.iter_mut().find(|x| x.id == a.id) {
            Some(x) => *x = a.clone(),
            None => list.push(a.clone()),
        }
        self.op(StoreOp::SaveArticle { article: a.clone() })
    }

    pub fn save_character<T: Serialize>(&self, id: &str, c: &T) -> Res {
        self.op(StoreOp::SaveCharacter {
            id: id.into(),
            value: serde_json::to_value(c)?,
        })
    }

    pub fn delete_character(&self, id: &str) -> Res {
        self.op(StoreOp::DeleteCharacter { id: id.into() })
    }

    pub fn save_item(&self, item: &ItemRecord) -> Res {
        self.op(StoreOp::SaveItem {
            item: Box::new(item.clone()),
        })
    }

    pub fn save_token(&self, scene_id: &str, token: &Token) -> Res {
        self.op(StoreOp::SaveToken {
            scene: scene_id.into(),
            token: Box::new(token.clone()),
        })
    }

    pub fn delete_token(&self, id: &str) -> Res {
        self.op(StoreOp::DeleteToken { id: id.into() })
    }

    pub fn save_object(&self, scene_id: &str, object: &SceneObject) -> Res {
        self.op(StoreOp::SaveObject {
            scene: scene_id.into(),
            object: Box::new(object.clone()),
        })
    }

    pub fn save_note(&self, scene_id: &str, note: &rustforge_protocol::Note) -> Res {
        self.op(StoreOp::SaveNote {
            scene: scene_id.into(),
            note: Box::new(note.clone()),
        })
    }

    pub fn save_wall(&self, scene_id: &str, wall: &rustforge_protocol::vision::Wall) -> Res {
        self.op(StoreOp::SaveWall {
            scene: scene_id.into(),
            wall: Box::new(wall.clone()),
        })
    }

    pub fn delete_wall(&self, id: &str) -> Res {
        self.op(StoreOp::DeleteWall { id: id.into() })
    }

    pub fn save_scene(&self, scene: &Scene) -> Res {
        self.op(StoreOp::SaveScene {
            scene: Box::new(scene.clone()),
        })
    }

    pub fn save_campaign(&self, campaign: &Campaign) -> Res {
        self.op(StoreOp::SaveCampaign {
            campaign: Box::new(campaign.clone()),
        })
    }

    pub fn log_session(&self, at: i64, event: &rustforge_protocol::campaign::SessionEvent) -> Res {
        self.op(StoreOp::LogSession {
            at,
            event: event.clone(),
        })
    }

    pub fn append_chat(&self, entry: &ChatEntry) -> Res {
        self.op(StoreOp::AppendChat {
            entry: Box::new(entry.clone()),
        })
    }

    pub fn update_chat(&self, entry: &ChatEntry) -> Res {
        self.op(StoreOp::UpdateChat {
            entry: Box::new(entry.clone()),
        })
    }

    /// Всё или ничего: при ошибке записи транзакции отбрасываются.
    pub fn transaction(&self, save: impl FnOnce(&Self) -> Res) -> Res {
        let mark = self.ops.borrow().len();
        let result = save(self);
        if result.is_err() {
            self.ops.borrow_mut().truncate(mark);
        }
        result
    }

    /// Есть ли файл в медиатеке (путь внутри модуля — только имя).
    pub fn asset_path(&self, name: &str) -> Option<PathBuf> {
        self.assets.contains(name).then(|| PathBuf::from(name))
    }
}

// ---------------------------------------------------------------------------
// Вики
// ---------------------------------------------------------------------------

static ARTICLES: OnceLock<HashMap<String, Article>> = OnceLock::new();

/// Вики внутри модуля: статьи системы и мира по id, без поиска.
pub struct Wiki {
    world: HashMap<String, Article>,
}

impl Wiki {
    pub fn get(&self, id: &str) -> Option<&Article> {
        self.world
            .get(id)
            .or_else(|| ARTICLES.get().and_then(|a| a.get(id)))
    }
}

// ---------------------------------------------------------------------------
// Ядро для системы
// ---------------------------------------------------------------------------

struct GuestHost<'a> {
    world: &'a Mutex<World>,
    system: &'a dyn GameSystem,
    outbound: Mutex<Vec<Outbound>>,
    combat: AtomicBool,
    library: AtomicBool,
    start_combat: Mutex<Option<(String, Option<crate::CombatWait>)>>,
}

impl GuestHost<'_> {
    fn world(&self) -> std::sync::MutexGuard<'_, World> {
        self.world.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Host for GuestHost<'_> {
    fn lock(&self) -> WorldGuard<'_> {
        Box::new(self.world())
    }

    fn send(&self, out: Outbound) {
        self.outbound
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(out);
    }

    fn post(&self, actor: &str, audience: Audience, body: ChatBody) -> R {
        let mut w = self.world();
        if let Audience::Whisper { to } = &audience {
            if to.is_empty() {
                return Err("Кому шептать?".into());
            }
            let known =
                |id: &String| id == MASTER_ID || w.players.iter().any(|p| &p.stored.id == id);
            if !to.iter().all(known) {
                return Err("Нет такого участника.".into());
            }
        }
        let record = entry(&w, actor, audience, body, 0);
        let _ = w.store.append_chat(&record);
        w.remember_chat(&record);
        drop(w);
        self.send(Outbound::Chat(record));
        Ok(())
    }

    fn send_combat(&self) {
        self.combat.store(true, Ordering::Relaxed);
    }

    fn send_library(&self) {
        self.library.store(true, Ordering::Relaxed);
    }

    fn make_token(&self, world: &World, id: String, draft: TokenDraft, grid: &Grid) -> R<Token> {
        crate::tokens::make_token(world, self.system, id, draft, grid)
    }

    fn ensure_combat(&self, scene_id: &str, first: Option<crate::CombatWait>) -> R {
        *self.start_combat.lock().unwrap_or_else(|e| e.into_inner()) =
            Some((scene_id.to_owned(), first));
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Вызов
// ---------------------------------------------------------------------------

/// Как система хранит своё состояние мира в JSON.
pub struct StateCodec {
    pub load: fn(Value) -> Box<dyn Any + Send>,
    pub save: fn(&(dyn Any + Send)) -> Value,
}

pub fn load_state<T: DeserializeOwned + Send + 'static>(v: Value) -> Box<dyn Any + Send> {
    match serde_json::from_value::<T>(v) {
        Ok(state) => Box::new(state),
        Err(_) => Box::new(()),
    }
}

pub fn save_state<T: Serialize + 'static>(state: &(dyn Any + Send)) -> Value {
    (state as &dyn Any)
        .downcast_ref::<T>()
        .and_then(|s| serde_json::to_value(s).ok())
        .unwrap_or(Value::Null)
}

fn build_world(data: WorldData, system: &Arc<dyn GameSystem>, codec: &StateCodec) -> World {
    NOW.with(|n| n.set(data.now));
    IDS.with(|r| *r.borrow_mut() = fastrand::Rng::with_seed(data.ids));
    SEEN.with(|s| {
        *s.borrow_mut() = (
            data.seen_tokens.into_iter().collect(),
            data.seen_objects.into_iter().collect(),
        )
    });
    let store = Store::new(data.store);
    let world_articles = store
        .articles
        .borrow()
        .iter()
        .map(|a| {
            (
                a.id.clone(),
                system.world_article(&data.items, &a.id, &a.draft),
            )
        })
        .collect();
    let state = if data.system_state.is_null() {
        Box::new(())
    } else {
        (codec.load)(data.system_state)
    };
    World {
        store,
        world_name: data.world_name,
        password: String::new(),
        campaigns: data.campaigns,
        scenes: data
            .scenes
            .into_iter()
            .map(|s| {
                let mut sd = SceneData::new(s.scene);
                sd.tokens = s.tokens;
                sd.objects = s.objects;
                sd.walls = s.walls;
                sd.lights = s.lights;
                sd.notes = s.notes;
                sd
            })
            .collect(),
        active: data.active,
        split: data.split,
        templates: data.templates,
        characters: data.characters,
        items: data.items,
        // Таблицы случайных результатов — забота ядра, системе не передаются.
        roll_tables: Vec::new(),
        system_state: state,
        wiki: Wiki {
            world: world_articles,
        },
        combat: data.combat,
        players: data
            .players
            .into_iter()
            .map(|p: PlayerSnap| Player {
                stored: StoredPlayer {
                    id: p.id,
                    name: p.name,
                    token: String::new(),
                    color: p.color,
                },
                conn: None,
                client: String::new(),
                ping_ms: None,
            })
            .collect(),
        chat: VecDeque::from(data.chat),
        next_chat: data.next_chat,
        paused: data.paused,
        rng: fastrand::Rng::with_seed(data.rng),
        system: system.clone(),
        sees_token,
        sees_object,
    }
}

fn export_world(world: World, codec: &StateCodec) -> (WorldData, Vec<StoreOp>) {
    let ops = world.store.take_ops();
    let data = WorldData {
        world_name: world.world_name,
        campaigns: world.campaigns,
        scenes: world
            .scenes
            .into_iter()
            .map(|s| SceneSnap {
                scene: s.scene,
                tokens: s.tokens,
                objects: s.objects,
                walls: s.walls,
                lights: s.lights,
                notes: s.notes,
            })
            .collect(),
        active: world.active,
        split: world.split,
        templates: world.templates,
        characters: world.characters,
        items: world.items,
        system_state: (codec.save)(&*world.system_state),
        combat: world.combat,
        players: Vec::new(),
        chat: world.chat.into(),
        next_chat: world.next_chat,
        paused: world.paused,
        rng: world.rng.get_seed(),
        ..WorldData::default()
    };
    (data, ops)
}

fn to_json<T: Serialize>(value: T) -> R<Value> {
    serde_json::to_value(value).map_err(|e| e.to_string())
}

/// Выполнить вызов ядра.
pub fn handle(system: &Arc<dyn GameSystem>, codec: &StateCodec, req: RpcRequest) -> RpcReply {
    let sys = &**system;
    ARTICLES.get_or_init(|| {
        sys.articles()
            .into_iter()
            .map(|a| (a.meta.id.clone(), a))
            .collect()
    });
    let mut reply = RpcReply::default();
    let changes = req.call.changes_world();
    let mut world = req.world.map(|w| build_world(*w, system, codec));
    let result: R<Value> = match (req.call, world.as_mut()) {
        (RpcCall::Info, _) => to_json(SystemInfo {
            id: sys.id().into(),
            title: sys.title().into(),
            version: sys.version().into(),
        }),
        (RpcCall::IsCondition { id }, _) => to_json(sys.is_condition(&id)),
        (RpcCall::CardButtons { body }, _) => to_json(sys.card_buttons(&body)),
        (RpcCall::Resources, _) => to_json(sys.resources()),
        (RpcCall::IsDown { token }, _) => to_json(sys.is_down(&token)),
        (RpcCall::TrapFires { note, token }, _) => to_json(sys.trap_fires(&note, &token)),
        (RpcCall::QuestReward { reward }, _) => sys.quest_reward(&reward).and_then(to_json),
        (RpcCall::ZoneRule { rule }, _) => sys.zone_rule(&rule).and_then(to_json),
        (RpcCall::EmptyContainer, _) => to_json(sys.empty_container()),
        (RpcCall::CanAct { token }, _) => to_json(sys.can_act(&token)),
        (RpcCall::HeroCard { hero }, _) => to_json(sys.hero_card(&hero)),
        (RpcCall::MaskToken { mut token }, _) => {
            sys.mask_token(&mut token);
            to_json(token)
        }
        (RpcCall::MaskObject { mut object }, _) => {
            let seen = sys.mask_object(&mut object);
            to_json((seen, object))
        }
        (
            RpcCall::ObjectUpClose {
                object,
                tokens,
                grid,
            },
            _,
        ) => to_json(sys.object_up_close(&object, &tokens, &grid)),
        (RpcCall::CheckToken { token }, _) => sys.check_token(&token).map(|()| Value::Null),
        (RpcCall::Articles, _) => {
            let facets = sys.search_facets();
            let mut list: Vec<FacetedArticle> = ARTICLES
                .get()
                .into_iter()
                .flat_map(|a| a.values())
                .map(|a| FacetedArticle {
                    filters: facets(a),
                    article: a.clone(),
                })
                .collect();
            list.sort_by(|a, b| a.article.meta.id.cmp(&b.article.meta.id));
            to_json(list)
        }
        (RpcCall::Facets { article }, _) => to_json((sys.search_facets())(&article)),
        (RpcCall::WorldArticle { items, id, draft }, _) => {
            to_json(sys.world_article(&items, &id, &draft))
        }
        (RpcCall::DefeatedFoe { combat, token }, _) => to_json(sys.defeated_foe(&combat, &token)),
        (_, None) => Err("Вызову нужен мир.".into()),
        (RpcCall::Prepare, Some(w)) => sys
            .prepare(w)
            .map(|()| Value::Null)
            .map_err(|e| format!("{e:#}")),
        (RpcCall::InitiativeFormula { token }, Some(w)) => {
            to_json(sys.initiative_formula(w, &token))
        }
        (RpcCall::Speed { token }, Some(w)) => to_json(sys.speed(w, &token)),
        (RpcCall::TurnResources { token }, Some(w)) => to_json(sys.turn_resources(w, &token)),
        (RpcCall::CharactersFor { viewer }, Some(w)) => to_json(sys.characters_for(w, &viewer)),
        (RpcCall::ViewFor { viewer }, Some(w)) => to_json(sys.view_for(w, &viewer)),
        (RpcCall::NewToken { mut token }, Some(w)) => {
            sys.new_token(w, &mut token);
            to_json(token)
        }
        (RpcCall::ArticleInEconomy { id }, Some(w)) => to_json(sys.article_in_economy(w, &id)),
        (RpcCall::CleanArticle { id, mut draft }, Some(w)) => sys
            .clean_article(w, &id, &mut draft)
            .and_then(|item| to_json((item, draft))),
        (
            RpcCall::PlanRest {
                campaign,
                kind,
                heroes,
            },
            Some(w),
        ) => sys.plan_rest(w, &campaign, kind, &heroes).and_then(to_json),
        (
            RpcCall::FinishRest {
                mut campaign,
                kind,
                heroes,
                edits,
                mut records,
            },
            Some(w),
        ) => {
            let mut edits: Changes = (*edits).into();
            sys.finish_rest(w, &mut campaign, kind, &heroes, &mut edits, &mut records)
                .and_then(|()| {
                    to_json(RestDone {
                        campaign: *campaign,
                        edits: edits.into(),
                        records,
                    })
                })
        }
        (call, Some(_)) => {
            // Вызовы с ядром: мир под «замком» гостевого ядра.
            let w = world.take().expect("мир есть");
            let cell = Mutex::new(w);
            let host = GuestHost {
                world: &cell,
                system: sys,
                outbound: Mutex::default(),
                combat: AtomicBool::new(false),
                library: AtomicBool::new(false),
                start_combat: Mutex::default(),
            };
            let mut value = Value::Null;
            let result = match call {
                RpcCall::Act { actor, msg } => sys.act(&host, &actor, msg),
                RpcCall::EndCombat => sys.end_combat(&host, &mut host.world()),
                RpcCall::NewRound { scene, round } => {
                    sys.new_round(&host, &mut host.world(), &scene, round)
                }
                RpcCall::TurnEnding { ended } => sys.turn_ending(&host, &mut host.world(), &ended),
                RpcCall::TurnChanged { ended, started } => sys.turn_changed(
                    &host,
                    &mut host.world(),
                    ended.as_deref(),
                    started.as_deref(),
                ),
                RpcCall::TrapSprung { scene, note, token } => {
                    sys.trap_sprung(&host, &mut host.world(), &scene, &note, &token)
                }
                RpcCall::QuestDone {
                    title,
                    reward,
                    heroes,
                } => sys.quest_done(&host, &mut host.world(), &title, &reward, &heroes),
                RpcCall::ZoneFires {
                    scene,
                    token,
                    title,
                    rule,
                } => sys.zone_fires(&host, &mut host.world(), &scene, &token, &title, &rule),
                RpcCall::Leaving { token } => sys
                    .leaving(&host, &mut host.world(), &token)
                    .map(|asked| value = Value::Bool(asked)),
                RpcCall::Arrived { token, from, far } => {
                    sys.arrived(&host, &mut host.world(), &token, from, far)
                }
                RpcCall::TokenMoved { scene, token, path } => {
                    sys.token_moved(&host, &mut host.world(), &scene, &token, &path)
                }
                RpcCall::Elevate {
                    actor,
                    token,
                    feet,
                    flying,
                } => sys.elevate(&host, &mut host.world(), &actor, &token, feet, flying),
                RpcCall::TokenEdited { before } => {
                    sys.token_edited(&host, &mut host.world(), &before)
                }
                RpcCall::ChangeHp { token, change } => {
                    sys.change_hp(&host, &mut host.world(), &token, change)
                }
                RpcCall::ChatButton {
                    actor,
                    entry,
                    button,
                    tokens,
                } => sys.chat_button(&host, &actor, &entry, &button, &tokens),
                RpcCall::AnswerPrompt { actor, option } => {
                    sys.answer_prompt(&host, &actor, &option)
                }
                _ => Err("Неизвестный вызов.".into()),
            };
            reply.outbound = host
                .outbound
                .into_inner()
                .unwrap_or_else(|e| e.into_inner());
            reply.send_combat = host.combat.load(Ordering::Relaxed);
            reply.send_library = host.library.load(Ordering::Relaxed);
            reply.start_combat = host
                .start_combat
                .into_inner()
                .unwrap_or_else(|e| e.into_inner());
            world = Some(cell.into_inner().unwrap_or_else(|e| e.into_inner()));
            result.map(|()| value)
        }
    };
    if let Some(w) = world {
        let (data, ops) = export_world(w, codec);
        reply.ops = ops;
        if changes {
            reply.world = Some(Box::new(data));
        }
    }
    match result {
        Ok(v) => reply.ok = Some(v),
        Err(e) => reply.err = Some(e),
    }
    reply
}

/// Разобрать запрос, выполнить и упаковать ответ.
pub fn call_json(system: &Arc<dyn GameSystem>, codec: &StateCodec, input: &[u8]) -> Vec<u8> {
    let reply = match serde_json::from_slice::<RpcRequest>(input) {
        Ok(req) => handle(system, codec, req),
        Err(e) => RpcReply {
            err: Some(format!("Некорректный вызов системы: {e}")),
            ..RpcReply::default()
        },
    };
    serde_json::to_vec(&reply).unwrap_or_else(|e| {
        serde_json::to_vec(&json!({ "err": format!("Ответ системы не собран: {e}") }))
            .unwrap_or_default()
    })
}

// ---------------------------------------------------------------------------
// Память модуля
// ---------------------------------------------------------------------------

/// Буфер для ядра длиной `len`.
pub fn alloc(len: u32) -> u32 {
    let buf = vec![0u8; len as usize].into_boxed_slice();
    Box::into_raw(buf) as *mut u8 as usize as u32
}

/// Освободить буфер из [`alloc`] или ответа [`pack`].
///
/// # Safety
/// `ptr` и `len` — буфер, выделенный этим модулем и больше никем не занятый.
pub unsafe fn free(ptr: u32, len: u32) {
    let slice = std::ptr::slice_from_raw_parts_mut(ptr as usize as *mut u8, len as usize);
    // SAFETY: см. договор функции.
    drop(unsafe { Box::from_raw(slice) });
}

/// Отдать ответ ядру: указатель и длина упакованы в u64.
pub fn pack(out: Vec<u8>) -> u64 {
    let out = out.into_boxed_slice();
    let len = out.len() as u64;
    let ptr = Box::into_raw(out) as *mut u8 as usize as u64;
    ((ptr & 0xffff_ffff) << 32) | len
}

/// Объявить полную систему в `rules.wasm` (ABI v2):
/// `export_game_system!(MySystem, MyState)`.
#[macro_export]
macro_rules! export_game_system {
    ($system:expr, $state:ty) => {
        fn __rf_system() -> &'static ::std::sync::Arc<dyn $crate::GameSystem> {
            static SYSTEM: ::std::sync::OnceLock<::std::sync::Arc<dyn $crate::GameSystem>> =
                ::std::sync::OnceLock::new();
            SYSTEM.get_or_init(|| ::std::sync::Arc::new($system))
        }

        #[unsafe(no_mangle)]
        pub extern "C" fn rf_abi_version() -> u32 {
            $crate::rpc::ABI_VERSION
        }

        #[unsafe(no_mangle)]
        pub extern "C" fn rf_alloc(len: u32) -> u32 {
            $crate::guest::alloc(len)
        }

        #[unsafe(no_mangle)]
        pub extern "C" fn rf_free(ptr: u32, len: u32) {
            // SAFETY: ядро освобождает только буферы, выданные модулем.
            unsafe { $crate::guest::free(ptr, len) }
        }

        #[unsafe(no_mangle)]
        pub extern "C" fn rf_call(ptr: u32, len: u32) -> u64 {
            let codec = $crate::guest::StateCodec {
                load: $crate::guest::load_state::<$state>,
                save: $crate::guest::save_state::<$state>,
            };
            // SAFETY: ядро записало запрос длиной `len` в буфер из `rf_alloc`.
            let input =
                unsafe { ::core::slice::from_raw_parts(ptr as usize as *const u8, len as usize) };
            let out = $crate::guest::call_json(__rf_system(), &codec, input);
            // SAFETY: запрос прочитан, буфер больше не нужен.
            unsafe { $crate::guest::free(ptr, len) };
            $crate::guest::pack(out)
        }
    };
}
