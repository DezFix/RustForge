//! Полная игровая система в WASM (ABI v2).
//!
//! Модуль — та же система, что могла бы быть встроенной: ядро передаёт ему
//! снимок мира и вызов метода [`GameSystem`], модуль возвращает мир после
//! вызова, записи в хранилище и события. Ядро сохраняет записи одной
//! транзакцией и рассылает события. Модуль живёт между вызовами (кэш
//! контента правил), а после сбоя создаётся заново.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use anyhow::{Result, anyhow, ensure};
use rustforge_protocol::{
    ActorRecord, Campaign, ChatEntry, ItemRecord, SceneObject, SystemData, Token,
    combat::HpChange,
    progress::{DefeatedFoe, RestKind, RestTarget},
    wiki::{Article, WikiDraft},
};
use rustforge_system_api::rpc::{
    FacetedArticle, RestDone, RpcCall, RpcReply, RpcRequest, SystemInfo, WorldData,
};
use rustforge_system_api::{Changes, CombatState, GameSystem, HeroCard, Host, R, World};
use serde::de::DeserializeOwned;
use serde_json::Value;
use wasmtime::{Instance, InstancePre, Linker, Module, Store, StoreLimits, StoreLimitsBuilder};

use crate::SystemPackage;
use crate::sandbox::{CallError, Limits, describe, engine, read_packed_max};

/// Самый длинный ответ полной системы.
const MAX_REPLY: usize = 256 * 1024 * 1024;
/// Шаг часов песочницы (как у `sandbox`).
const TICK: Duration = Duration::from_millis(5);

/// Пределы полной системы: ей нужен весь мир и контент правил в памяти.
pub fn full_limits() -> Limits {
    Limits {
        memory: 1024 * 1024 * 1024,
        time: Duration::from_secs(20),
    }
}

struct State {
    limits: StoreLimits,
}

/// Живой экземпляр модуля.
struct Live {
    store: Store<State>,
    instance: Instance,
}

/// Модуль полной системы.
pub struct FullRules {
    pre: InstancePre<State>,
    limits: Limits,
    live: Mutex<Option<Live>>,
}

impl FullRules {
    pub fn from_module(module: &Module, limits: Limits) -> Result<Self> {
        let linker = Linker::new(engine());
        let pre = linker.instantiate_pre(module).map_err(|e| {
            let wanted: Vec<_> = module
                .imports()
                .map(|i| format!("{}.{}", i.module(), i.name()))
                .collect();
            anyhow!(
                "модуль просит недоступное ядру: {} ({e:#})",
                wanted.join(", ")
            )
        })?;
        let rules = Self {
            pre,
            limits,
            live: Mutex::new(None),
        };
        let live = rules.instantiate().map_err(|e| anyhow!("{e:#}"))?;
        rules.finish_check(live)
    }

    fn finish_check(self, mut live: Live) -> Result<Self> {
        for name in ["rf_alloc", "rf_free", "rf_call", "memory"] {
            ensure!(
                live.instance.get_export(&mut live.store, name).is_some(),
                "нет экспорта {name}"
            );
        }
        *self.live.lock().unwrap_or_else(|e| e.into_inner()) = Some(live);
        Ok(self)
    }

    fn instantiate(&self) -> wasmtime::Result<Live> {
        let limits = StoreLimitsBuilder::new()
            .memory_size(self.limits.memory)
            .trap_on_grow_failure(true)
            .instances(1)
            .memories(1)
            .tables(4)
            .build();
        let mut store = Store::new(engine(), State { limits });
        store.limiter(|s| &mut s.limits);
        store.set_epoch_deadline(u64::MAX / 2);
        store.epoch_deadline_trap();
        let instance = self.pre.instantiate(&mut store)?;
        Ok(Live { store, instance })
    }

    /// Вызвать модуль. Сбой или зависание сбрасывают экземпляр.
    pub fn call(&self, req: &RpcRequest) -> Result<RpcReply, CallError> {
        let input = serde_json::to_vec(req).map_err(|e| CallError::Crashed(e.to_string()))?;
        let mut slot = self.live.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_none() {
            *slot = Some(
                self.instantiate()
                    .map_err(|e| CallError::Crashed(describe(&e)))?,
            );
        }
        let live = slot.as_mut().expect("экземпляр есть");
        let ticks = (self.limits.time.as_millis() / TICK.as_millis()).max(1) as u64;
        live.store.set_epoch_deadline(ticks);
        let output = (|| -> wasmtime::Result<Vec<u8>> {
            let Live { store, instance } = live;
            let memory = instance
                .get_memory(&mut *store, "memory")
                .ok_or_else(|| wasmtime::format_err!("нет памяти"))?;
            let alloc = instance.get_typed_func::<u32, u32>(&mut *store, "rf_alloc")?;
            let free = instance.get_typed_func::<(u32, u32), ()>(&mut *store, "rf_free")?;
            let entry = instance.get_typed_func::<(u32, u32), u64>(&mut *store, "rf_call")?;
            let ptr = alloc.call(&mut *store, input.len() as u32)?;
            memory.write(&mut *store, ptr as usize, &input)?;
            let packed = entry.call(&mut *store, (ptr, input.len() as u32))?;
            let out = read_packed_max(&memory, &*store, packed, MAX_REPLY)?;
            free.call(&mut *store, ((packed >> 32) as u32, packed as u32))?;
            Ok(out)
        })();
        let output = match output {
            Ok(out) => out,
            Err(e) => {
                // Модуль после ловушки непригоден: следующий вызов — с нуля.
                *slot = None;
                return Err(CallError::Crashed(describe(&e)));
            }
        };
        drop(slot);
        serde_json::from_slice(&output)
            .map_err(|e| CallError::Crashed(format!("непонятный ответ: {e}")))
    }
}

/// Полная игровая система из пакета.
pub struct RpcSystem {
    inner: Arc<Inner>,
}

struct Inner {
    package: Arc<SystemPackage>,
    rules: FullRules,
    cards: Mutex<HashMap<u64, HeroCard>>,
    conditions: Mutex<HashMap<String, bool>>,
    articles: OnceLock<Vec<FacetedArticle>>,
    filters: Mutex<HashMap<String, rustforge_wiki::Filters>>,
}

/// Сколько карточек героев держать в памяти.
const CARD_CACHE: usize = 4096;

impl RpcSystem {
    pub fn new(package: Arc<SystemPackage>, module: &Module, limits: Limits) -> Result<Self> {
        let rules = FullRules::from_module(module, limits)?;
        let system = Self {
            inner: Arc::new(Inner {
                package,
                rules,
                cards: Mutex::default(),
                conditions: Mutex::default(),
                articles: OnceLock::new(),
                filters: Mutex::default(),
            }),
        };
        let info: SystemInfo = system
            .inner
            .call_plain(RpcCall::Info)
            .map_err(|e| anyhow!("модуль не ответил: {e}"))?;
        let m = &system.inner.package.manifest;
        ensure!(
            info.id == m.id,
            "модуль правил — система «{}», а пакет — «{}»",
            info.id,
            m.id
        );
        ensure!(
            info.version == m.version,
            "модуль правил версии {}, а пакет — {}",
            info.version,
            m.version
        );
        Ok(system)
    }

    pub fn package(&self) -> &SystemPackage {
        &self.inner.package
    }
}

impl Inner {
    fn name(&self) -> &str {
        &self.package.manifest.title
    }

    fn failure(&self, e: CallError) -> String {
        match e {
            CallError::Refused(e) => e,
            CallError::Crashed(e) => {
                tracing::error!("система «{}» дала сбой: {e}", self.name());
                format!("Система «{}» дала сбой: {e}", self.name())
            }
        }
    }

    fn reply(&self, req: &RpcRequest) -> R<RpcReply> {
        self.rules.call(req).map_err(|e| self.failure(e))
    }

    /// Вызов без мира.
    fn call_plain<T: DeserializeOwned>(&self, call: RpcCall) -> R<T> {
        let reply = self.reply(&RpcRequest { call, world: None })?;
        decode(reply)
    }

    /// Вызов, которому нужен мир: снимок, вызов, перенос изменений в мир
    /// и хранилище. События возвращаются ядру для рассылки.
    fn call_world(&self, world: &mut World, call: RpcCall) -> (R<Value>, Effects) {
        let full = call.changes_world() || matches!(call, RpcCall::CleanArticle { .. });
        let data = match WorldData::capture(world, full) {
            Ok(d) => d,
            Err(e) => {
                tracing::error!("снимок мира для системы: {e:#}");
                return (Err("Не удалось прочитать мир.".into()), Effects::default());
            }
        };
        let reply = match self.reply(&RpcRequest {
            call,
            world: Some(Box::new(data)),
        }) {
            Ok(r) => r,
            Err(e) => return (Err(e), Effects::default()),
        };
        let RpcReply {
            ok,
            err,
            world: after,
            ops,
            outbound,
            send_combat,
            send_library,
            start_combat,
        } = reply;
        if let Some(after) = after {
            after.apply(world);
        }
        if !ops.is_empty()
            && let Err(e) = world.store.transaction(|store| {
                for op in &ops {
                    op.replay(store)?;
                }
                Ok(())
            })
        {
            tracing::error!("не удалось сохранить изменения системы: {e:#}");
        }
        let effects = Effects {
            outbound,
            send_combat,
            send_library,
            start_combat,
        };
        let result = match err {
            Some(e) => Err(e),
            None => Ok(ok.unwrap_or(Value::Null)),
        };
        (result, effects)
    }

    fn read<T: DeserializeOwned>(&self, world: &World, call: RpcCall) -> R<T> {
        // Чтение правил не меняет мир: работаем с копией-снимком.
        let data = snapshot(world)?;
        let reply = self.reply(&RpcRequest {
            call,
            world: Some(Box::new(data)),
        })?;
        decode(reply)
    }

    /// Чтение, которому нужны предметы мира и медиатека (статьи, картинки).
    fn read_full<T: DeserializeOwned>(&self, world: &World, call: RpcCall) -> R<T> {
        let data = WorldData::capture(world, true)
            .map_err(|e| format!("Не удалось прочитать мир: {e:#}"))?;
        let reply = self.reply(&RpcRequest {
            call,
            world: Some(Box::new(data)),
        })?;
        decode(reply)
    }
}

/// Снимок для чтения без хранилища и видимости.
fn snapshot(world: &World) -> R<WorldData> {
    let state = world
        .system_state
        .downcast_ref::<Value>()
        .cloned()
        .unwrap_or(Value::Null);
    Ok(WorldData {
        world_name: world.world_name.clone(),
        campaigns: world.campaigns.clone(),
        scenes: world
            .scenes
            .iter()
            .map(|s| rustforge_system_api::rpc::SceneSnap {
                scene: s.scene.clone(),
                tokens: s.tokens.clone(),
                objects: s.objects.clone(),
                walls: s.walls.clone(),
                lights: s.lights.clone(),
                notes: s.notes.clone(),
            })
            .collect(),
        active: world.active.clone(),
        split: world.split.clone(),
        templates: world.templates.clone(),
        characters: world.characters.clone(),
        items: world.items.clone(),
        system_state: state,
        combat: world.combat.clone(),
        players: world
            .players
            .iter()
            .map(|p| rustforge_system_api::rpc::PlayerSnap {
                id: p.stored.id.clone(),
                name: p.stored.name.clone(),
                color: p.stored.color.clone(),
            })
            .collect(),
        chat: Vec::new(),
        next_chat: world.next_chat,
        paused: world.paused,
        rng: world.rng.get_seed(),
        now: rustforge_system_api::now_ms(),
        ids: 0,
        ..WorldData::default()
    })
}

fn decode<T: DeserializeOwned>(reply: RpcReply) -> R<T> {
    if let Some(e) = reply.err {
        return Err(e);
    }
    serde_json::from_value(reply.ok.unwrap_or(Value::Null))
        .map_err(|e| format!("Непонятный ответ системы: {e}"))
}

/// Что разослать после вызова.
#[derive(Default)]
struct Effects {
    outbound: Vec<rustforge_system_api::Outbound>,
    send_combat: bool,
    send_library: bool,
    start_combat: Option<(String, Option<rustforge_system_api::CombatWait>)>,
}

impl Effects {
    /// Разослать события. Бой и библиотеку — только когда мир не под замком.
    fn send(self, host: &dyn Host, unlocked: bool) {
        for out in self.outbound {
            host.send(out);
        }
        if unlocked {
            if self.send_combat {
                host.send_combat();
            }
            if self.send_library {
                host.send_library();
            }
            if let Some((scene, first)) = self.start_combat
                && let Err(e) = host.ensure_combat(&scene, first)
            {
                tracing::warn!("не удалось начать бой: {e}");
            }
        }
    }
}

fn hash_of(value: &impl serde::Serialize) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    serde_json::to_string(value)
        .unwrap_or_default()
        .hash(&mut h);
    h.finish()
}

fn empty(data: &SystemData) -> bool {
    data.0.is_empty()
}

impl GameSystem for RpcSystem {
    fn id(&self) -> &str {
        &self.inner.package.manifest.id
    }

    fn title(&self) -> &str {
        &self.inner.package.manifest.title
    }

    fn version(&self) -> &str {
        &self.inner.package.manifest.version
    }

    fn prepare(&self, world: &mut World) -> anyhow::Result<()> {
        let (result, _) = self.inner.call_world(world, RpcCall::Prepare);
        result.map(|_| ()).map_err(|e| anyhow!(e))
    }

    fn act(&self, host: &dyn Host, actor: &str, msg: Value) -> R {
        let mut guard = host.lock();
        let (result, effects) = self.inner.call_world(
            &mut guard,
            RpcCall::Act {
                actor: actor.into(),
                msg,
            },
        );
        drop(guard);
        effects.send(host, true);
        result.map(|_| ())
    }

    fn end_combat(&self, host: &dyn Host, world: &mut World) -> R {
        let (result, effects) = self.inner.call_world(world, RpcCall::EndCombat);
        effects.send(host, false);
        result.map(|_| ())
    }

    fn new_round(&self, host: &dyn Host, world: &mut World, scene: &str, round: u32) -> R {
        let (result, effects) = self.inner.call_world(
            world,
            RpcCall::NewRound {
                scene: scene.into(),
                round,
            },
        );
        effects.send(host, false);
        result.map(|_| ())
    }

    fn turn_ending(&self, host: &dyn Host, world: &mut World, ended: &str) -> R {
        let call = RpcCall::TurnEnding {
            ended: ended.into(),
        };
        let (result, effects) = self.inner.call_world(world, call);
        effects.send(host, false);
        result.map(|_| ())
    }

    fn turn_changed(
        &self,
        host: &dyn Host,
        world: &mut World,
        ended: Option<&str>,
        started: Option<&str>,
    ) -> R {
        let (result, effects) = self.inner.call_world(
            world,
            RpcCall::TurnChanged {
                ended: ended.map(str::to_owned),
                started: started.map(str::to_owned),
            },
        );
        effects.send(host, false);
        result.map(|_| ())
    }

    fn trap_fires(&self, note: &rustforge_protocol::Note, token: &Token) -> bool {
        self.inner
            .call_plain(RpcCall::TrapFires {
                note: Box::new(note.clone()),
                token: Box::new(token.clone()),
            })
            .unwrap_or(true)
    }

    fn empty_container(&self) -> Option<serde_json::Map<String, serde_json::Value>> {
        self.inner
            .call_plain(RpcCall::EmptyContainer)
            .unwrap_or(None)
    }

    fn trap_sprung(
        &self,
        host: &dyn Host,
        world: &mut World,
        scene: &str,
        note: &str,
        token: &str,
    ) -> R {
        let (result, effects) = self.inner.call_world(
            world,
            RpcCall::TrapSprung {
                scene: scene.into(),
                note: note.into(),
                token: token.into(),
            },
        );
        effects.send(host, false);
        result.map(|_| ())
    }

    fn quest_reward(&self, reward: &Value) -> Result<(Value, String), String> {
        decode(self.inner.reply(&RpcRequest {
            call: RpcCall::QuestReward {
                reward: reward.clone(),
            },
            world: None,
        })?)
    }

    fn quest_done(
        &self,
        host: &dyn Host,
        world: &mut World,
        title: &str,
        reward: &Value,
        heroes: &[String],
    ) -> R {
        let (result, effects) = self.inner.call_world(
            world,
            RpcCall::QuestDone {
                title: title.into(),
                reward: reward.clone(),
                heroes: heroes.to_vec(),
            },
        );
        effects.send(host, false);
        result.map(|_| ())
    }

    fn zone_rule(&self, rule: &Value) -> Result<(Value, String), String> {
        decode(self.inner.reply(&RpcRequest {
            call: RpcCall::ZoneRule { rule: rule.clone() },
            world: None,
        })?)
    }

    fn zone_fires(
        &self,
        host: &dyn Host,
        world: &mut World,
        scene: &str,
        token: &str,
        title: &str,
        rule: &Value,
    ) -> R {
        let (result, effects) = self.inner.call_world(
            world,
            RpcCall::ZoneFires {
                scene: scene.into(),
                token: token.into(),
                title: title.into(),
                rule: rule.clone(),
            },
        );
        effects.send(host, false);
        result.map(|_| ())
    }

    fn leaving(&self, host: &dyn Host, world: &mut World, token: &str) -> Result<bool, String> {
        let (result, effects) = self.inner.call_world(
            world,
            RpcCall::Leaving {
                token: token.into(),
            },
        );
        effects.send(host, false);
        result.map(|v| v.as_bool().unwrap_or(false))
    }

    fn arrived(
        &self,
        host: &dyn Host,
        world: &mut World,
        token: &str,
        from: [i32; 2],
        far: bool,
    ) -> R {
        let (result, effects) = self.inner.call_world(
            world,
            RpcCall::Arrived {
                token: token.into(),
                from,
                far,
            },
        );
        effects.send(host, false);
        result.map(|_| ())
    }

    fn token_moved(
        &self,
        host: &dyn Host,
        world: &mut World,
        scene: &str,
        token: &str,
        path: &[[i32; 2]],
    ) -> R {
        let (result, effects) = self.inner.call_world(
            world,
            RpcCall::TokenMoved {
                scene: scene.into(),
                token: token.into(),
                path: path.to_vec(),
            },
        );
        effects.send(host, false);
        result.map(|_| ())
    }

    fn elevate(
        &self,
        host: &dyn Host,
        world: &mut World,
        actor: &str,
        token: &str,
        feet: u16,
        flying: bool,
    ) -> R {
        let (result, effects) = self.inner.call_world(
            world,
            RpcCall::Elevate {
                actor: actor.into(),
                token: token.into(),
                feet,
                flying,
            },
        );
        effects.send(host, false);
        result.map(|_| ())
    }

    fn token_edited(&self, host: &dyn Host, world: &mut World, before: &Token) -> R {
        let (result, effects) = self.inner.call_world(
            world,
            RpcCall::TokenEdited {
                before: Box::new(before.clone()),
            },
        );
        effects.send(host, false);
        result.map(|_| ())
    }

    fn resources(&self) -> Vec<rustforge_protocol::combat::ResourceDef> {
        self.inner
            .call_plain(RpcCall::Resources)
            .unwrap_or_default()
    }

    fn is_down(&self, token: &Token) -> bool {
        self.inner
            .call_plain(RpcCall::IsDown {
                token: Box::new(token.clone()),
            })
            .unwrap_or(false)
    }

    fn can_act(&self, token: &Token) -> bool {
        self.inner
            .call_plain(RpcCall::CanAct {
                token: Box::new(token.clone()),
            })
            .unwrap_or(true)
    }

    fn card_buttons(
        &self,
        body: &rustforge_protocol::ChatBody,
    ) -> Vec<rustforge_protocol::CardButton> {
        self.inner
            .call_plain(RpcCall::CardButtons {
                body: Box::new(body.clone()),
            })
            .unwrap_or_default()
    }

    fn chat_button(
        &self,
        host: &dyn Host,
        actor: &str,
        entry: &ChatEntry,
        button: &str,
        tokens: &[String],
    ) -> R {
        let mut guard = host.lock();
        let (result, effects) = self.inner.call_world(
            &mut guard,
            RpcCall::ChatButton {
                actor: actor.into(),
                entry: Box::new(entry.clone()),
                button: button.into(),
                tokens: tokens.to_vec(),
            },
        );
        drop(guard);
        effects.send(host, true);
        result.map(|_| ())
    }

    fn answer_prompt(&self, host: &dyn Host, actor: &str, option: &str) -> R {
        let mut guard = host.lock();
        let (result, effects) = self.inner.call_world(
            &mut guard,
            RpcCall::AnswerPrompt {
                actor: actor.into(),
                option: option.into(),
            },
        );
        drop(guard);
        effects.send(host, true);
        result.map(|_| ())
    }

    fn change_hp(&self, host: &dyn Host, world: &mut World, token: &str, change: HpChange) -> R {
        let (result, effects) = self.inner.call_world(
            world,
            RpcCall::ChangeHp {
                token: token.into(),
                change,
            },
        );
        effects.send(host, false);
        result.map(|_| ())
    }

    fn initiative_formula(&self, world: &World, token: &Token) -> String {
        self.inner
            .read(
                world,
                RpcCall::InitiativeFormula {
                    token: Box::new(token.clone()),
                },
            )
            .unwrap_or_else(|_| "1d20".into())
    }

    fn is_condition(&self, id: &str) -> bool {
        if let Some(&known) = self
            .inner
            .conditions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
        {
            return known;
        }
        let known = self
            .inner
            .call_plain(RpcCall::IsCondition { id: id.into() })
            .unwrap_or(false);
        self.inner
            .conditions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id.into(), known);
        known
    }

    fn speed(&self, world: &World, token: &Token) -> u16 {
        self.inner
            .read(
                world,
                RpcCall::Speed {
                    token: Box::new(token.clone()),
                },
            )
            .unwrap_or(30)
    }

    fn turn_resources(
        &self,
        world: &World,
        token: &Token,
    ) -> Vec<rustforge_protocol::combat::TurnResource> {
        self.inner
            .read(
                world,
                RpcCall::TurnResources {
                    token: Box::new(token.clone()),
                },
            )
            .unwrap_or_default()
    }

    fn packs(&self) -> Vec<rustforge_protocol::wiki::PackFile> {
        self.inner.package.pack_files()
    }

    fn sheets(&self) -> Option<rustforge_protocol::sheet::SystemSheets> {
        Some(self.inner.package.sheets())
    }

    fn hero_card(&self, hero: &ActorRecord) -> HeroCard {
        let key = hash_of(hero);
        if let Some(card) = self
            .inner
            .cards
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
        {
            return card.clone();
        }
        let card = self
            .inner
            .call_plain(RpcCall::HeroCard {
                hero: Box::new(hero.clone()),
            })
            .unwrap_or_else(|_| fallback_card(hero));
        let mut cards = self.inner.cards.lock().unwrap_or_else(|e| e.into_inner());
        if cards.len() >= CARD_CACHE {
            cards.clear();
        }
        cards.insert(key, card.clone());
        card
    }

    fn characters_for(&self, world: &World, viewer: &str) -> Vec<ActorRecord> {
        self.inner
            .read(
                world,
                RpcCall::CharactersFor {
                    viewer: viewer.into(),
                },
            )
            .unwrap_or_default()
    }

    fn view_for(&self, world: &World, viewer: &str) -> SystemData {
        self.inner
            .read(
                world,
                RpcCall::ViewFor {
                    viewer: viewer.into(),
                },
            )
            .unwrap_or_default()
    }

    fn mask_token(&self, token: &mut Token) {
        // Звать систему нужно, если есть её данные или чужие ресурсы
        // (их система показывает словом).
        let foreign = token.owner.is_none() && token.character.is_none();
        if empty(&token.system) && !(foreign && !token.resources.is_empty()) {
            return;
        }
        if let Ok(masked) = self.inner.call_plain::<Token>(RpcCall::MaskToken {
            token: Box::new(token.clone()),
        }) {
            *token = masked;
        }
    }

    /// Без ответа модуля токен остаётся как есть: поставить его важнее.
    fn new_token(&self, world: &World, token: &mut Token) {
        // Своими данными система дополняет токен из заготовки.
        if token.template.is_none() {
            return;
        }
        let call = RpcCall::NewToken {
            token: Box::new(token.clone()),
        };
        match self.inner.read_full::<Token>(world, call) {
            Ok(filled) => *token = filled,
            Err(e) => tracing::warn!("система не дополнила новый токен: {e}"),
        }
    }

    fn mask_object(&self, object: &mut SceneObject) -> bool {
        if empty(&object.system) {
            return true;
        }
        match self
            .inner
            .call_plain::<(bool, SceneObject)>(RpcCall::MaskObject {
                object: Box::new(object.clone()),
            }) {
            Ok((seen, masked)) => {
                *object = masked;
                seen
            }
            // Не знаем, что скрыто, — не показываем.
            Err(_) => false,
        }
    }

    fn object_up_close(
        &self,
        object: &SceneObject,
        tokens: &[Token],
        grid: &rustforge_protocol::Grid,
    ) -> Option<SceneObject> {
        if empty(&object.system) || tokens.is_empty() {
            return None;
        }
        // Модуль старой версии такого вызова не знает — игрок видит то же, что все.
        self.inner
            .call_plain(RpcCall::ObjectUpClose {
                object: Box::new(object.clone()),
                tokens: tokens.to_vec(),
                grid: grid.clone(),
            })
            .ok()
            .flatten()
    }

    fn check_token(&self, token: &Token) -> R {
        self.inner.call_plain::<Value>(RpcCall::CheckToken {
            token: Box::new(token.clone()),
        })?;
        Ok(())
    }

    fn article_in_economy(&self, world: &World, id: &str) -> bool {
        self.inner
            .read_full(world, RpcCall::ArticleInEconomy { id: id.into() })
            .unwrap_or(true)
    }

    fn articles(&self) -> Vec<Article> {
        let list = self.inner.articles.get_or_init(|| {
            self.inner
                .call_plain::<Vec<FacetedArticle>>(RpcCall::Articles)
                .unwrap_or_default()
        });
        let mut filters = self.inner.filters.lock().unwrap_or_else(|e| e.into_inner());
        for a in list {
            filters.insert(a.article.meta.id.clone(), a.filters.clone());
        }
        list.iter().map(|a| a.article.clone()).collect()
    }

    fn search_facets(&self) -> rustforge_wiki::Facets {
        let inner = self.inner.clone();
        Arc::new(move |article: &Article| {
            if let Some(f) = inner
                .filters
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(&article.meta.id)
                && !article.editable
            {
                return f.clone();
            }
            inner
                .call_plain(RpcCall::Facets {
                    article: Box::new(article.clone()),
                })
                .unwrap_or_default()
        })
    }

    fn world_article(&self, items: &[ItemRecord], id: &str, draft: &WikiDraft) -> Article {
        self.inner
            .call_plain(RpcCall::WorldArticle {
                items: items.iter().filter(|i| i.id == id).cloned().collect(),
                id: id.into(),
                draft: draft.clone(),
            })
            .unwrap_or_else(|_| rustforge_wiki::world_article(id, draft))
    }

    fn clean_article(
        &self,
        world: &World,
        id: &str,
        draft: &mut WikiDraft,
    ) -> R<Option<ItemRecord>> {
        let (item, cleaned): (Option<ItemRecord>, WikiDraft) = self.inner.read_full(
            world,
            RpcCall::CleanArticle {
                id: id.into(),
                draft: draft.clone(),
            },
        )?;
        *draft = cleaned;
        Ok(item)
    }

    fn defeated_foe(&self, combat: &CombatState, token: &Token) -> Option<DefeatedFoe> {
        self.inner
            .call_plain(RpcCall::DefeatedFoe {
                combat: Box::new(combat.clone()),
                token: Box::new(token.clone()),
            })
            .unwrap_or(None)
    }

    fn plan_rest(
        &self,
        world: &World,
        campaign: &Campaign,
        kind: RestKind,
        heroes: &[RestTarget],
    ) -> R<u32> {
        self.inner.read(
            world,
            RpcCall::PlanRest {
                campaign: Box::new(campaign.clone()),
                kind,
                heroes: heroes.to_vec(),
            },
        )
    }

    fn finish_rest(
        &self,
        world: &mut World,
        campaign: &mut Campaign,
        kind: RestKind,
        heroes: &[RestTarget],
        edits: &mut Changes,
        records: &mut Vec<ChatEntry>,
    ) -> R {
        let (result, _) = self.inner.call_world(
            world,
            RpcCall::FinishRest {
                campaign: Box::new(campaign.clone()),
                kind,
                heroes: heroes.to_vec(),
                edits: Box::new(edits.clone().into()),
                records: records.clone(),
            },
        );
        let done: RestDone = serde_json::from_value(result?)
            .map_err(|e| format!("Непонятный ответ системы: {e}"))?;
        *campaign = done.campaign;
        *edits = done.edits.into();
        *records = done.records;
        Ok(())
    }
}

/// Карточка героя, если система не ответила.
fn fallback_card(hero: &ActorRecord) -> HeroCard {
    HeroCard {
        summary: rustforge_protocol::HeroSummary {
            id: hero.id.clone(),
            name: hero.name.clone(),
            color: "#888888".into(),
            portrait: None,
            line: String::new(),
            level: 0,
            owner: hero.owner.clone(),
            draft: false,
            approved: true,
            folder: None,
            look: None,
            aura: 0,
        },
        darkvision: 0,
        pierces_darkness: 0,
        sure_footed: false,
        resources: Default::default(),
        health: None,
        death_save: false,
    }
}
