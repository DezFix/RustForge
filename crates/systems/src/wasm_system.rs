//! Игровая система из пакета: ядро зовёт `rules.wasm` через [`GameSystem`].
//!
//! Данные системы лежат в записи персонажа под ключами `data` (то, что
//! описывает схема), `derived` (производные значения), `public` (открытые
//! значения для тех, кто видит токен) и `card` (что нужно ядру).

use std::sync::{Arc, Mutex};

use rustforge_protocol::{
    ActorRecord, Audience, Campaign, ChatBody, ChatEntry, HeroSummary, ItemRecord, MASTER_ID,
    SceneObject, ServerMsg, SystemData, Token,
    combat::{HpChange, TokenHp},
    progress::{DefeatedFoe, RestKind, RestTarget},
    wiki::{Article, WikiDraft},
};
use rustforge_system_api::{
    Changes, CombatState, GameSystem, HeroCard, Host, Outbound, R, Visibility, World,
    character_vis, entry,
};
use rustforge_system_sdk::{
    self as sdk, ActionInfo, ActorView, Call, Card, CardLine, Context, Derived, Outcome, TokenView,
    User,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::package::SystemPackage;
use crate::sandbox::{Answer, CallError, Limits, Rules};

const DATA: &str = "data";
const DERIVED: &str = "derived";
const PUBLIC: &str = "public";
const CARD: &str = "card";
const MAX_TEXT: usize = 2000;
const MAX_NAME: usize = 64;
/// Хиты — единственный ресурс систем из SDK.
const HP: &str = "hp";

/// Намерения игроков и мастера к системе из пакета.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum Intent {
    /// Мастер создаёт персонажа.
    Create {
        name: String,
        #[serde(rename = "type", default)]
        kind: Option<String>,
        #[serde(default)]
        owner: Option<String>,
        #[serde(default)]
        data: Value,
    },
    /// Владелец или мастер правит лист.
    Edit {
        actor: String,
        #[serde(default)]
        name: Option<String>,
        data: Value,
    },
    /// Список действий персонажа (ответ приходит только спросившему).
    Actions { actor: String },
    /// Выполнить действие.
    Use {
        actor: String,
        action: String,
        #[serde(default)]
        targets: Vec<String>,
    },
    /// Отдых персонажа.
    Rest { actor: String, kind: String },
}

/// Игровая система из пакета с `rules.wasm`.
pub struct WasmSystem {
    package: Arc<SystemPackage>,
    rules: Rules,
    seeds: Mutex<fastrand::Rng>,
}

impl WasmSystem {
    pub fn new(package: Arc<SystemPackage>, limits: Limits) -> anyhow::Result<Self> {
        let rules = Rules::new(&package.rules, limits)?;
        Ok(Self {
            package,
            rules,
            seeds: Mutex::new(fastrand::Rng::new()),
        })
    }

    /// То же для уже скомпилированного `rules.wasm`.
    pub fn from_module(
        package: Arc<SystemPackage>,
        module: &wasmtime::Module,
        limits: Limits,
    ) -> anyhow::Result<Self> {
        Ok(Self {
            rules: Rules::from_module(module, limits)?,
            package,
            seeds: Mutex::new(fastrand::Rng::new()),
        })
    }

    pub fn package(&self) -> &SystemPackage {
        &self.package
    }

    fn call(&self, call: &Call) -> Result<Answer, CallError> {
        let seed = self.seeds.lock().unwrap_or_else(|e| e.into_inner()).u64(..);
        self.rules.call(call, seed)
    }

    /// Причина отказа для участника. О сбое модуля мастер узнаёт сразу.
    fn fail(&self, host: &dyn Host, user: &str, e: CallError) -> String {
        match e {
            CallError::Refused(reason) => reason,
            CallError::Crashed(reason) => {
                let text = format!(
                    "Система «{}» дала сбой: {reason}. Намерение отклонено.",
                    self.package.manifest.title
                );
                tracing::warn!("{text}");
                if user == MASTER_ID {
                    return text;
                }
                host.send(Outbound::to(
                    Visibility::Master,
                    ServerMsg::Denied { reason: text },
                ));
                "Система дала сбой, мастер получил причину.".into()
            }
        }
    }

    /// Посчитать производные значения и положить их в запись.
    fn derive_into(&self, record: &mut ActorRecord) -> Result<(), CallError> {
        let answer = self.call(&Call::Derive {
            actor: actor_view(record),
        })?;
        let derived: Derived = parse(answer.value)?;
        record.system.set(DERIVED, Some(&derived.values));
        record.system.set(PUBLIC, Some(&derived.public));
        record.system.set(CARD, Some(&derived.card));
        Ok(())
    }

    /// Проверить данные персонажа системой.
    fn sanitize(&self, record: &ActorRecord) -> Result<Value, CallError> {
        let answer = self.call(&Call::Sanitize {
            actor: actor_view(record),
        })?;
        Ok(answer.value)
    }

    /// Что видит `user` при вызове от имени `actor`.
    fn context(&self, world: &World, changes: &Changes, user: &str, actor: ActorView) -> Context {
        let master = user == MASTER_ID;
        let scene = world.active_scene();
        let current = |id: &str| -> Option<ActorRecord> {
            let i = world.characters.iter().position(|c| c.id == id)?;
            Some(
                changes
                    .heroes
                    .get(&i)
                    .cloned()
                    .unwrap_or_else(|| world.characters[i].clone()),
            )
        };
        let token = scene
            .tokens
            .iter()
            .find(|t| !actor.id.is_empty() && t.character.as_deref() == Some(actor.id.as_str()))
            .map(|t| t.id.clone());
        let tokens = scene
            .tokens
            .iter()
            .filter(|t| master || world.player_sees(&t.id))
            .map(|t| {
                let public = t
                    .character
                    .as_deref()
                    .and_then(current)
                    .and_then(|c| c.system.0.get(PUBLIC).cloned())
                    .unwrap_or(Value::Null);
                TokenView {
                    id: t.id.clone(),
                    name: t.name.clone(),
                    actor: t.character.clone(),
                    col: t.col,
                    row: t.row,
                    hp: t.resource(HP).map(to_sdk_hp),
                    conditions: t.conditions.clone(),
                    data: token_data(t),
                    public,
                }
            })
            .collect();
        let actors = world
            .characters
            .iter()
            .filter(|c| c.id != actor.id && (master || c.owner.as_deref() == Some(user)))
            .filter_map(|c| current(&c.id))
            .map(|c| actor_view(&c))
            .collect();
        let combat = world
            .combat
            .as_ref()
            .filter(|c| c.scene_id == world.active)
            .map(|c| sdk::CombatView {
                round: c.round,
                current: c.order.get(c.turn).map(|x| x.token.clone()),
            });
        Context {
            user: User {
                id: user.to_owned(),
                master,
            },
            actor,
            token,
            tokens,
            actors,
            combat,
        }
    }

    /// Персонаж токена или, у существа без персонажа, сам токен.
    fn token_actor(&self, world: &World, token: &Token) -> ActorView {
        if let Some(c) = world.hero_at(token) {
            return actor_view(c);
        }
        ActorView {
            id: String::new(),
            kind: "npc".into(),
            name: token.name.clone(),
            owner: token.owner.clone(),
            data: token_data(token),
        }
    }

    /// Применить итог действия: изменения в `changes`, записи чата в `records`.
    #[allow(clippy::too_many_arguments)]
    fn apply(
        &self,
        world: &World,
        user: &str,
        ctx: &Context,
        answer: Answer,
        changes: &mut Changes,
        records: &mut Vec<ChatEntry>,
        nested: bool,
    ) -> Result<(), CallError> {
        let outcome: Outcome = parse(answer.value)?;
        for line in outcome.chat {
            let body = match line {
                CardLine::Text { text } => ChatBody::Text {
                    text: text.chars().take(MAX_TEXT).collect(),
                },
                CardLine::Roll { label, roll } => ChatBody::Roll {
                    label: label.map(|l| l.chars().take(80).collect()),
                    roll: answer.rolls.get(roll as usize).cloned().ok_or_else(|| {
                        CallError::Crashed(format!("карточка ссылается на бросок {roll}"))
                    })?,
                    effect: None,
                },
            };
            let offset = records.len() as u32;
            records.push(entry(world, user, Audience::Public, body, offset));
        }
        for patch in outcome.actors {
            if ctx.actor(&patch.id).is_none() {
                return Err(CallError::Crashed(
                    "система меняет персонажа, к которому у действующего нет доступа".into(),
                ));
            }
            self.set_actor_data(world, changes, &patch.id, patch.data)?;
        }
        for patch in outcome.tokens {
            if ctx.token(&patch.id).is_none() {
                return Err(CallError::Crashed(
                    "система меняет токен, которого действующий не видит".into(),
                ));
            }
            let Some(pos) = world.find_token(&patch.id) else {
                continue;
            };
            if let Some(conditions) = patch.conditions {
                let known = conditions
                    .into_iter()
                    .filter(|c| self.is_condition(c))
                    .collect();
                changes.token(world, pos).conditions = known;
            }
            let Some(hp) = patch.hp else {
                continue;
            };
            let token = changes.token(world, pos).clone();
            let hero = token
                .character
                .as_deref()
                .filter(|id| world.characters.iter().any(|c| &c.id == id));
            if nested || hero.is_none() {
                changes
                    .token(world, pos)
                    .set_resource(HP, Some(from_sdk_hp(hp)));
                continue;
            }
            // Хиты персонажа живут в его листе: переносим их туда правилами системы.
            for change in hp_changes(token.resource(HP).unwrap_or_default(), from_sdk_hp(hp)) {
                let actor = self.token_actor(world, &token);
                let actor = match world.characters.iter().position(|c| c.id == actor.id) {
                    Some(i) => changes.heroes.get(&i).map(actor_view).unwrap_or(actor),
                    None => actor,
                };
                let ctx = self.context(world, changes, MASTER_ID, actor);
                let answer = self.call(&Call::ChangeHp {
                    ctx: ctx.clone(),
                    token: token.id.clone(),
                    change: to_sdk_change(change),
                })?;
                self.apply(world, user, &ctx, answer, changes, records, true)?;
            }
        }
        Ok(())
    }

    /// Новые данные персонажа: пересчёт и хиты его токенов.
    fn set_actor_data(
        &self,
        world: &World,
        changes: &mut Changes,
        id: &str,
        data: Value,
    ) -> Result<(), CallError> {
        let Some(i) = world.characters.iter().position(|c| c.id == id) else {
            return Ok(());
        };
        let mut record = changes
            .heroes
            .get(&i)
            .cloned()
            .unwrap_or_else(|| world.characters[i].clone());
        record.system.set(DATA, Some(&data));
        self.derive_into(&mut record)?;
        sync_tokens(world, changes, &record);
        changes.heroes.insert(i, record);
        Ok(())
    }

    /// Вызов от имени персонажа с применением итога.
    fn run(
        &self,
        host: &dyn Host,
        user: &str,
        actor: &str,
        make: impl FnOnce(Context) -> Call,
    ) -> R {
        let mut guard = host.lock();
        let world = &mut *guard;
        let record = control(world, user, actor)?;
        let mut changes = Changes::default();
        let ctx = self.context(world, &changes, user, actor_view(&record));
        let mut records = Vec::new();
        self.call(&make(ctx.clone()))
            .and_then(|answer| {
                self.apply(world, user, &ctx, answer, &mut changes, &mut records, false)
            })
            .map_err(|e| self.fail(host, user, e))?;
        world.commit(&|o| host.send(o), changes, &records, None, false)
    }

    fn create(
        &self,
        host: &dyn Host,
        name: String,
        kind: Option<String>,
        owner: Option<String>,
        data: Value,
    ) -> R {
        let name: String = name.trim().chars().take(MAX_NAME).collect();
        if name.is_empty() {
            return Err("Укажите имя.".into());
        }
        let kind = kind.unwrap_or_else(|| "npc".into());
        if kind != "hero" && kind != "npc" {
            return Err("Тип персонажа: hero или npc.".into());
        }
        let mut guard = host.lock();
        let world = &mut *guard;
        if let Some(owner) = &owner
            && !world.players.iter().any(|p| &p.stored.id == owner)
        {
            return Err("Нет такого игрока.".into());
        }
        let mut defaults = self.package.actor_schema.defaults();
        if let (Some(base), Some(extra)) = (defaults.as_object_mut(), data.as_object()) {
            base.extend(extra.clone());
        }
        let mut record = ActorRecord {
            id: world.fresh_id(None)?,
            kind,
            name,
            img: None,
            owner,
            master_controlled: false,
            folder: None,
            system: SystemData::default(),
        };
        record.system.set(DATA, Some(&defaults));
        let clean = self
            .sanitize(&record)
            .map_err(|e| self.fail(host, MASTER_ID, e))?;
        record.system.set(DATA, Some(&clean));
        self.derive_into(&mut record)
            .map_err(|e| self.fail(host, MASTER_ID, e))?;
        world.persist(|s| s.save_character(&record.id, &record));
        world.characters.push(record.clone());
        let heroes = world.heroes();
        drop(guard);
        host.send(Outbound::to(
            character_vis(&record),
            ServerMsg::CharacterUpsert {
                character: Box::new(record),
            },
        ));
        host.send(Outbound::to(Visibility::All, ServerMsg::Heroes { heroes }));
        Ok(())
    }

    fn edit(
        &self,
        host: &dyn Host,
        user: &str,
        actor: &str,
        name: Option<String>,
        data: Value,
    ) -> R {
        let mut guard = host.lock();
        let world = &mut *guard;
        let mut record = control(world, user, actor)?;
        if let Some(name) = name {
            let name: String = name.trim().chars().take(MAX_NAME).collect();
            if name.is_empty() {
                return Err("Укажите имя.".into());
            }
            record.name = name;
        }
        record.system.set(DATA, Some(&data));
        let clean = self
            .sanitize(&record)
            .map_err(|e| self.fail(host, user, e))?;
        let i = world
            .characters
            .iter()
            .position(|c| c.id == actor)
            .ok_or("Персонаж не найден.")?;
        let mut changes = Changes::default();
        changes.heroes.insert(i, record);
        self.set_actor_data(world, &mut changes, actor, clean)
            .map_err(|e| self.fail(host, user, e))?;
        world.commit(&|o| host.send(o), changes, &[], None, false)
    }

    fn actions(&self, host: &dyn Host, user: &str, actor: &str) -> R {
        let guard = host.lock();
        let record = control(&guard, user, actor)?;
        let ctx = self.context(&guard, &Changes::default(), user, actor_view(&record));
        drop(guard);
        let list: Vec<ActionInfo> = self
            .call(&Call::Actions { ctx })
            .and_then(|a| parse(a.value))
            .map_err(|e| self.fail(host, user, e))?;
        host.send(Outbound::to(
            Visibility::Only(vec![user.to_owned()]),
            ServerMsg::System(json!({ "event": "actions", "actor": actor, "actions": list })),
        ));
        Ok(())
    }

    /// Вызов от имени токена в начале или конце хода.
    fn turn_call(
        &self,
        world: &World,
        token: &str,
        start: bool,
        changes: &mut Changes,
        records: &mut Vec<ChatEntry>,
    ) -> Result<(), CallError> {
        let Some(t) = world.token(token) else {
            return Ok(());
        };
        let mut ctx = self.context(world, changes, MASTER_ID, self.token_actor(world, t));
        ctx.token = Some(t.id.clone());
        let call = if start {
            Call::TurnStart { ctx: ctx.clone() }
        } else {
            Call::TurnEnd { ctx: ctx.clone() }
        };
        let answer = self.call(&call)?;
        self.apply(world, MASTER_ID, &ctx, answer, changes, records, false)
    }
}

/// Запись персонажа, которым `user` может действовать.
fn control(world: &World, user: &str, actor: &str) -> Result<ActorRecord, String> {
    let record = world
        .characters
        .iter()
        .find(|c| c.id == actor)
        .ok_or("Персонаж не найден.")?;
    let own = record.owner.as_deref() == Some(user) && !record.master_controlled;
    if user != MASTER_ID && !own {
        return Err("Это не ваш персонаж.".into());
    }
    Ok(record.clone())
}

fn parse<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, CallError> {
    serde_json::from_value(value).map_err(|e| CallError::Crashed(format!("непонятный ответ: {e}")))
}

fn actor_view(record: &ActorRecord) -> ActorView {
    ActorView {
        id: record.id.clone(),
        kind: record.kind.clone(),
        name: record.name.clone(),
        owner: record.owner.clone(),
        data: record
            .system
            .0
            .get(DATA)
            .cloned()
            .unwrap_or_else(|| json!({})),
    }
}

fn token_data(token: &Token) -> Value {
    token.system.0.get(DATA).cloned().unwrap_or(Value::Null)
}

fn card(record: &ActorRecord) -> Card {
    record.system.get(CARD).unwrap_or_default()
}

/// Хиты и подпись токенов персонажа по его карточке.
fn sync_tokens(world: &World, changes: &mut Changes, record: &ActorRecord) {
    let card = card(record);
    let hp = card.hp.map(from_sdk_hp);
    for (si, scene) in world.scenes.iter().enumerate() {
        for (ti, t) in scene.tokens.iter().enumerate() {
            if t.character.as_deref() != Some(record.id.as_str()) {
                continue;
            }
            let current = changes.tokens.get(&(si, ti)).unwrap_or(t);
            if current.resource(HP) != hp || current.health != card.health {
                let t = changes.token(world, (si, ti));
                t.set_resource(HP, hp);
                t.health = card.health.clone();
            }
        }
    }
}

fn to_sdk_hp(hp: TokenHp) -> sdk::Hp {
    sdk::Hp {
        current: hp.current,
        max: hp.max,
        temp: hp.temp,
    }
}

fn from_sdk_hp(hp: sdk::Hp) -> TokenHp {
    TokenHp {
        current: hp.current,
        max: hp.max,
        temp: hp.temp,
    }
}

fn to_sdk_change(c: HpChange) -> sdk::HpChange {
    match c {
        HpChange::Damage(n) => sdk::HpChange::Damage(n),
        HpChange::Heal(n) => sdk::HpChange::Heal(n),
        HpChange::SetTemp(n) => sdk::HpChange::SetTemp(n),
        HpChange::SetMax(n) => sdk::HpChange::SetMax(n),
    }
}

/// Какими изменениями хиты `before` становятся `after`.
fn hp_changes(before: TokenHp, after: TokenHp) -> Vec<HpChange> {
    let mut out = Vec::new();
    if after.max != before.max {
        out.push(HpChange::SetMax(after.max));
    }
    if after.temp != before.temp {
        out.push(HpChange::SetTemp(after.temp));
    }
    match after.current.cmp(&before.current.min(after.max)) {
        std::cmp::Ordering::Less => out.push(HpChange::Damage(
            before.current.min(after.max) - after.current,
        )),
        std::cmp::Ordering::Greater => out.push(HpChange::Heal(
            after.current - before.current.min(after.max),
        )),
        std::cmp::Ordering::Equal => {}
    }
    out
}

fn search_facets(_: &Article) -> rustforge_wiki::Filters {
    rustforge_wiki::Filters::default()
}

impl GameSystem for WasmSystem {
    fn id(&self) -> &str {
        &self.package.manifest.id
    }

    fn title(&self) -> &str {
        &self.package.manifest.title
    }

    fn version(&self) -> &str {
        &self.package.manifest.version
    }

    fn prepare(&self, world: &mut World) -> anyhow::Result<()> {
        // Хиты из миров до полос переходят в ресурс `hp`.
        for t in world.scenes.iter_mut().flat_map(|s| s.tokens.iter_mut()) {
            if let Some(hp) = t.legacy_hp.take() {
                t.set_resource(HP, Some(hp));
                if t.bars.is_empty() {
                    t.bars.push(HP.into());
                }
            }
        }
        for i in 0..world.characters.len() {
            let mut record = world.characters[i].clone();
            if record.system.0.get(DATA).is_none() {
                record
                    .system
                    .set(DATA, Some(&self.package.actor_schema.defaults()));
            }
            match self.derive_into(&mut record) {
                Ok(()) => world.characters[i] = record,
                Err(e) => tracing::warn!("лист {} не пересчитан: {e}", record.id),
            }
        }
        let mut changes = Changes::default();
        for record in &world.characters {
            sync_tokens(world, &mut changes, record);
        }
        for ((si, ti), token) in changes.tokens {
            world.scenes[si].tokens[ti] = token;
        }
        Ok(())
    }

    fn act(&self, host: &dyn Host, actor: &str, msg: Value) -> R {
        let intent: Intent =
            serde_json::from_value(msg).map_err(|_| "Неизвестное намерение.".to_owned())?;
        match intent {
            Intent::Create { .. } if actor != MASTER_ID => Err("Это может только мастер.".into()),
            Intent::Create {
                name,
                kind,
                owner,
                data,
            } => self.create(host, name, kind, owner, data),
            Intent::Edit {
                actor: id,
                name,
                data,
            } => self.edit(host, actor, &id, name, data),
            Intent::Actions { actor: id } => self.actions(host, actor, &id),
            Intent::Use {
                actor: id,
                action,
                targets,
            } => self.run(host, actor, &id, |ctx| Call::Resolve {
                ctx,
                action,
                targets,
            }),
            Intent::Rest { actor: id, kind } => {
                self.run(host, actor, &id, |ctx| Call::Rest { ctx, kind })
            }
        }
    }

    fn end_combat(&self, _host: &dyn Host, _world: &mut World) -> R {
        Ok(())
    }

    fn new_round(&self, _host: &dyn Host, _world: &mut World, _scene: &str, _round: u32) -> R {
        Ok(())
    }

    fn turn_changed(
        &self,
        host: &dyn Host,
        world: &mut World,
        ended: Option<&str>,
        started: Option<&str>,
    ) -> R {
        let mut changes = Changes::default();
        let mut records = Vec::new();
        let calls = ended
            .map(|t| (t, false))
            .into_iter()
            .chain(started.map(|t| (t, true)));
        for (token, start) in calls {
            // Сбой системы не должен останавливать бой: мастер узнаёт причину.
            if let Err(e) = self.turn_call(world, token, start, &mut changes, &mut records) {
                let reason = self.fail(host, MASTER_ID, e);
                host.send(Outbound::to(
                    Visibility::Master,
                    ServerMsg::Denied { reason },
                ));
            }
        }
        world.commit(&|o| host.send(o), changes, &records, None, false)
    }

    fn change_hp(&self, host: &dyn Host, world: &mut World, token: &str, change: HpChange) -> R {
        let t = world.token(token).ok_or("Токен не найден.")?.clone();
        let mut changes = Changes::default();
        let mut records = Vec::new();
        let mut ctx = self.context(world, &changes, MASTER_ID, self.token_actor(world, &t));
        ctx.token = Some(t.id.clone());
        self.call(&Call::ChangeHp {
            ctx: ctx.clone(),
            token: t.id.clone(),
            change: to_sdk_change(change),
        })
        .and_then(|answer| {
            self.apply(
                world,
                MASTER_ID,
                &ctx,
                answer,
                &mut changes,
                &mut records,
                true,
            )
        })
        .map_err(|e| self.fail(host, MASTER_ID, e))?;
        world.commit(&|o| host.send(o), changes, &records, None, false)
    }

    /// У систем из SDK инициатива — к20 плюс значение из карточки.
    fn initiative_formula(&self, world: &World, token: &Token) -> String {
        let bonus = if let Some(c) = world.hero_at(token) {
            card(c).initiative
        } else {
            self.call(&Call::Derive {
                actor: self.token_actor(world, token),
            })
            .and_then(|a| parse::<Derived>(a.value))
            .map_or(0, |d| d.card.initiative)
        };
        format!("1d20{bonus:+}")
    }

    fn is_condition(&self, id: &str) -> bool {
        self.package.manifest.conditions.iter().any(|c| c.id == id)
    }

    fn speed(&self, world: &World, token: &Token) -> u16 {
        let speed = world.hero_at(token).map_or(0, |c| card(c).speed);
        if speed == 0 { 30 } else { speed }
    }

    fn packs(&self) -> Vec<rustforge_protocol::wiki::PackFile> {
        self.package.pack_files()
    }

    fn sheets(&self) -> Option<rustforge_protocol::sheet::SystemSheets> {
        Some(self.package.sheets())
    }

    fn hero_card(&self, hero: &ActorRecord) -> HeroCard {
        let card = card(hero);
        HeroCard {
            summary: HeroSummary {
                id: hero.id.clone(),
                name: hero.name.clone(),
                color: hero
                    .system
                    .get("color")
                    .unwrap_or_else(|| "#6b8fb3".to_owned()),
                portrait: None,
                line: card.line,
                level: card.level,
                owner: hero.owner.clone(),
                draft: false,
                approved: true,
                folder: None,
                look: None,
                aura: 0,
            },
            darkvision: card.darkvision,
            pierces_darkness: 0,
            sure_footed: false,
            resources: card
                .hp
                .map(|hp| [(HP.to_owned(), from_sdk_hp(hp))].into())
                .unwrap_or_default(),
            health: card.health,
            death_save: false,
        }
    }

    fn characters_for(&self, world: &World, viewer: &str) -> Vec<ActorRecord> {
        world
            .characters
            .iter()
            .filter(|c| viewer == MASTER_ID || c.owner.as_deref() == Some(viewer))
            .cloned()
            .collect()
    }

    fn view_for(&self, _world: &World, _viewer: &str) -> SystemData {
        SystemData::default()
    }

    /// Хиты чужих токенов игрокам — словом.
    fn mask_token(&self, token: &mut Token) {
        if token.owner.is_none()
            && token.character.is_none()
            && let Some(hp) = token.resource(HP)
        {
            token.health = Some(rustforge_protocol::combat::health_word(&hp).to_owned());
        }
    }

    /// У систем из SDK есть только хиты.
    fn resources(&self) -> Vec<rustforge_protocol::combat::ResourceDef> {
        vec![rustforge_protocol::combat::ResourceDef {
            id: HP.into(),
            label: "Хиты".into(),
            color: "#c0392b".into(),
        }]
    }

    fn is_down(&self, token: &Token) -> bool {
        token
            .resource(HP)
            .is_some_and(|hp| hp.max > 0 && hp.current == 0)
    }

    fn can_act(&self, token: &Token) -> bool {
        !self.is_down(token) || token.character.is_some()
    }

    fn mask_object(&self, _object: &mut SceneObject) -> bool {
        true
    }

    fn check_token(&self, _token: &Token) -> R {
        Ok(())
    }

    fn article_in_economy(&self, _world: &World, _id: &str) -> bool {
        false
    }

    fn articles(&self) -> Vec<Article> {
        Vec::new()
    }

    fn search_facets(&self) -> rustforge_wiki::Facets {
        std::sync::Arc::new(search_facets)
    }

    fn world_article(&self, _items: &[ItemRecord], id: &str, draft: &WikiDraft) -> Article {
        rustforge_wiki::world_article(id, draft)
    }

    fn clean_article(
        &self,
        _world: &World,
        _id: &str,
        draft: &mut WikiDraft,
    ) -> R<Option<ItemRecord>> {
        draft.system = SystemData::default();
        Ok(None)
    }

    fn defeated_foe(&self, _combat: &CombatState, _token: &Token) -> Option<DefeatedFoe> {
        None
    }

    fn plan_rest(
        &self,
        world: &World,
        _campaign: &Campaign,
        kind: RestKind,
        heroes: &[RestTarget],
    ) -> R<u32> {
        for h in heroes {
            control(world, MASTER_ID, &h.hero)?;
        }
        Ok(match kind {
            RestKind::Short => 60,
            RestKind::Long => 8 * 60,
        })
    }

    fn finish_rest(
        &self,
        world: &mut World,
        _campaign: &mut Campaign,
        kind: RestKind,
        heroes: &[RestTarget],
        edits: &mut Changes,
        records: &mut Vec<ChatEntry>,
    ) -> R {
        let kind = match kind {
            RestKind::Short => "short",
            RestKind::Long => "long",
        };
        for h in heroes {
            let record = control(world, MASTER_ID, &h.hero)?;
            let ctx = self.context(world, edits, MASTER_ID, actor_view(&record));
            self.call(&Call::Rest {
                ctx: ctx.clone(),
                kind: kind.into(),
            })
            .and_then(|answer| self.apply(world, MASTER_ID, &ctx, answer, edits, records, false))
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
