//! Игровая система D&D 5e (SRD 5.2) для RustForge: лист героя, бой, инвентарь,
//! экономика, опыт и отдых. Ядро вызывает её через [`rustforge_system_api`].

pub use rustforge_core::dice;

mod abilities;
pub mod actions;
pub mod ammo;
mod arms;
mod articles;
pub mod casting;
mod content;
pub mod crafts;
pub mod creature;
pub mod deeds;
pub mod economy;
pub mod hero;
pub mod house;
pub mod inventory;
pub mod loot;
pub mod magic;
mod msg;
pub mod npc;
pub mod options;
pub mod own;
pub mod rules;
pub mod sheet;
pub mod srd;
pub mod summons;
pub mod traps;
pub mod triggers;
mod worn;

pub use articles::{SRD_SOURCE, item_data, item_of};
pub use sheet::{Character, HeroData, Sheet};

pub use msg::{Dnd5eEvent, Dnd5eMsg, StashAction};
mod play;
#[doc(hidden)]
pub use play::Dnd5eState;

// Модуль правил `rules.wasm`: ядро вызывает эту же систему через ABI v2.
#[cfg(target_arch = "wasm32")]
rustforge_system_api::export_game_system!(Dnd5e, Dnd5eState);

use play::TokenHpExt;
use rustforge_protocol::{
    ActorRecord, Campaign, ChatEntry, ClientMsg, ItemRecord, MASTER_ID, SceneObject, SystemData,
    Token,
    combat::HpChange,
    progress::{DefeatedFoe, RestKind, RestTarget},
    wiki::{Article, WikiDraft},
};
use rustforge_system_api::{Changes, CombatState, GameSystem, HeroCard, Host, R, World};

use play::{
    Ctx, DndWorld, EconomyWorld, HeroWorld, Heroes, InventoryWorld, META_ECONOMY, check_rest_clock,
    defeated_foe, remember_long_rest, rest_minutes, rest_targets, stage_rest,
};

/// Перенос записей мира в общие записи ядра (этап 16): у героя тип, имя и
/// картинка берутся из листа, шаблон предмета из статьи мира становится
/// записью предмета мира с тем же id. Повторный запуск ничего не меняет.
fn migrate_records(world: &mut World) -> anyhow::Result<()> {
    let heroes = play::normalize_heroes(world);
    let mut moved = Vec::new();
    let mut items = Vec::new();
    for mut article in world.store.articles()? {
        let Some(item) = articles::draft_item(&article.draft) else {
            continue;
        };
        articles::set_draft_item(&mut article.draft, None);
        if !world.items.iter().any(|i| i.id == article.id) {
            items.push(articles::item_record(
                &article.id,
                &article.draft.title,
                &item,
            ));
        }
        moved.push(article);
    }
    if heroes.is_empty() && moved.is_empty() {
        return Ok(());
    }
    world.store.transaction(|store| {
        for hero in &heroes {
            store.save_character(&hero.id, hero)?;
        }
        for article in &moved {
            store.save_article(article)?;
        }
        for item in &items {
            store.save_item(item)?;
        }
        Ok(())
    })?;
    world.items.extend(items);
    Ok(())
}

/// Встроенная система D&D 5e.
#[derive(Debug, Default, Clone, Copy)]
pub struct Dnd5e;

impl GameSystem for Dnd5e {
    fn id(&self) -> &str {
        "dnd5e"
    }

    fn title(&self) -> &str {
        "D&D 5e"
    }

    fn version(&self) -> &str {
        env!("CARGO_PKG_VERSION")
    }

    fn prepare(&self, world: &mut World) -> anyhow::Result<()> {
        migrate_records(world)?;
        // Заклинания мастера из конструктора — до пересчёта листов.
        for article in world.store.articles()? {
            if let Some(h) = article.draft.system.get::<magic::Homebrew>(magic::HOMEBREW) {
                magic::register(&h);
            }
        }
        // Своё содержимое — тоже: без него лист потерял бы подкласс.
        let own: Vec<own::OwnContent> = play::saved(world, play::META_OWN)?;
        own.iter().for_each(own::register);
        // Расчёты листа пересчитываем: правила могли обновиться.
        for i in 0..world.all_heroes().len() {
            world.edit_hero(i, |c| {
                hero::assign_item_ids(&mut c.sheet.inventory);
                c.derived = hero::derive(&c.sheet);
            });
        }
        // Токены героев показывают хиты из листа (миры до этапа 5 их не хранили).
        // Хиты из миров до полос переходят в ресурс `hp`.
        let characters = world.all_heroes();
        for sd in &mut world.scenes {
            for t in &mut sd.tokens {
                if let Some(hp) = t.legacy_hp.take() {
                    t.set_hp(Some(hp));
                }
                if let Some(c) = t
                    .character
                    .as_ref()
                    .and_then(|h| characters.iter().find(|c| &c.id == h))
                {
                    t.health = c.sheet.hp.life_status().map(str::to_owned);
                    t.set_hp(Some(play::token_hp(c)));
                }
            }
        }
        world.system_state = Box::new(play::Dnd5eState {
            recipes: world.store.recipes()?,
            economy_active: world.store.meta(META_ECONOMY)?.as_deref() == Some("1"),
            level_after_rest: world.store.meta(play::META_LEVEL_AFTER_REST)?.as_deref()
                == Some("1"),
            spell_opportunity: world.store.meta(play::META_SPELL_OPPORTUNITY)?.as_deref()
                == Some("1"),
            rest_open: Default::default(),
            stash: play::saved(world, play::META_STASH)?,
            house: play::saved(world, play::META_HOUSE)?,
            own,
        });
        play::open_placed_merchants(world)
    }

    fn act(&self, host: &dyn Host, actor: &str, msg: serde_json::Value) -> R {
        let msg: Dnd5eMsg =
            serde_json::from_value(msg).map_err(|_| "Неизвестное намерение.".to_owned())?;
        let ctx = Ctx::new(host);
        // На паузе игрок может смотреть и править лист, но не действовать.
        let acts = matches!(
            msg,
            Dnd5eMsg::UseAction { .. }
                | Dnd5eMsg::CastTargets { .. }
                | Dnd5eMsg::Dismiss { .. }
                | Dnd5eMsg::Battle { .. }
                | Dnd5eMsg::ChangeForm { .. }
                | Dnd5eMsg::Economy { .. }
                | Dnd5eMsg::Stash { .. }
                | Dnd5eMsg::TryLock { .. }
                | Dnd5eMsg::Progress { .. }
        );
        if acts && actor != MASTER_ID && ctx.lock().paused {
            return Err("Игра на паузе.".into());
        }
        ctx.dispatch(actor, msg)
    }

    fn answer_prompt(&self, host: &dyn Host, actor: &str, option: &str) -> R {
        let resume = Ctx::new(host).answer(actor, option)?;
        finish_spell(host, resume);
        Ok(())
    }

    fn end_combat(&self, host: &dyn Host, world: &mut World) -> R {
        Ctx::new(host).finish_combat_locked(world, None)
    }

    fn new_round(&self, host: &dyn Host, world: &mut World, scene: &str, round: u32) -> R {
        Ctx::new(host).expire_battle_effects(world, scene, Some(round))
    }

    fn turn_ending(&self, host: &dyn Host, world: &mut World, ended: &str) -> R {
        Ctx::new(host).turn_ending(world, ended)
    }

    fn turn_changed(
        &self,
        host: &dyn Host,
        world: &mut World,
        ended: Option<&str>,
        started: Option<&str>,
    ) -> R {
        Ctx::new(host).spell_turn(world, ended, started)
    }

    fn card_buttons(
        &self,
        body: &rustforge_protocol::ChatBody,
    ) -> Vec<rustforge_protocol::CardButton> {
        play::battle::card_buttons(body)
    }

    fn chat_button(
        &self,
        host: &dyn Host,
        actor: &str,
        entry: &rustforge_protocol::ChatEntry,
        button: &str,
        tokens: &[String],
    ) -> R {
        let resume = Ctx::new(host).chat_button(actor, entry, button, tokens)?;
        finish_spell(host, resume);
        Ok(())
    }

    fn change_hp(&self, host: &dyn Host, world: &mut World, token: &str, change: HpChange) -> R {
        // Хиты напрямую меняет только мастер: лечение поднимает и погибшего героя.
        Ctx::new(host).resolve_hp_locked(world, token, change, true)
    }

    /// к20 плюс бонус: у героя — из листа, у монстра — из бестиария.
    fn initiative_formula(&self, world: &World, token: &Token) -> String {
        let bonus = if let Some(c) = token.character.as_ref().and_then(|h| world.hero_by_id(h)) {
            i32::from(c.derived.initiative)
        } else {
            token
                .stat
                .as_ref()
                .and_then(|s| world.wiki.get(&format!("monster/{s}")))
                .and_then(|a| a.usage.token.as_ref())
                .map_or(0, |m| i32::from(m.initiative))
        };
        play::battle::class::checks::initiative(world, token, &format!("1d20{bonus:+}"))
    }

    fn is_condition(&self, id: &str) -> bool {
        play::battle::is_state(id)
    }

    fn speed(&self, world: &World, token: &Token) -> u16 {
        play::move_speed(world, token)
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
        Ctx::new(host).elevate(world, actor, token, feet, flying)
    }

    fn token_edited(&self, host: &dyn Host, world: &mut World, before: &Token) -> R {
        Ctx::new(host).token_edited(world, before)
    }

    /// Действие, бонусное действие, реакция и движение на скорость.
    fn turn_resources(
        &self,
        world: &World,
        token: &Token,
    ) -> Vec<rustforge_protocol::combat::TurnResource> {
        use crate::casting::{ACTION, BONUS, MOVEMENT, REACTION};
        use rustforge_protocol::combat::TurnResource;
        let mut reaction = TurnResource::new(REACTION, "реакция", 1);
        reaction.anytime = true;
        let mut movement = TurnResource::new(MOVEMENT, "движение", play::move_speed(world, token));
        movement.unit = "фт".into();
        movement.movement = true;
        let mut resources = vec![
            TurnResource::new(ACTION, "действие", 1),
            TurnResource::new(BONUS, "бонусное действие", 1),
            reaction,
            movement,
        ];
        if play::battle::has(token, "haste") {
            resources.push(TurnResource::new("haste", "ускорение", 1));
        }
        resources
    }

    fn hero_card(&self, hero: &ActorRecord) -> HeroCard {
        play::hero_card(&play::parse_hero(hero))
    }

    fn characters_for(&self, world: &World, viewer: &str) -> Vec<ActorRecord> {
        world
            .characters_for(viewer)
            .iter()
            .map(play::hero_record)
            .collect()
    }

    fn view_for(&self, world: &World, viewer: &str) -> SystemData {
        let mut data = SystemData::default();
        data.set("recipes", Some(&world.recipes_for_play()));
        data.set("economyActive", Some(&world.dnd().economy_active));
        data.set("levelAfterRest", Some(&world.dnd().level_after_rest));
        data.set("spellOpportunity", Some(&world.dnd().spell_opportunity));
        data.set("stash", Some(&world.dnd().stash));
        data.set("houseRules", Some(&world.dnd().house));
        data.set("homebrewSpells", Some(&magic::homebrew_list()));
        data.set("ownContent", Some(&play::own_for(world, viewer)));
        data
    }

    /// Хиты — единственный ресурс D&D 5e для полос.
    fn resources(&self) -> Vec<rustforge_protocol::combat::ResourceDef> {
        vec![rustforge_protocol::combat::ResourceDef {
            id: play::HP.into(),
            label: "Хиты".into(),
            color: "#c0392b".into(),
        }]
    }

    fn trap_fires(&self, note: &rustforge_protocol::Note, token: &Token) -> bool {
        play::trap_fires(note, token)
    }

    /// Сундук D&D 5e: добычу задаёт мастер в окне сундука.
    fn empty_container(&self) -> Option<serde_json::Map<String, serde_json::Value>> {
        let mut data = rustforge_protocol::SystemData::default();
        data.set(
            play::CHEST,
            Some(&economy::Chest {
                name: "Сундук".into(),
                hidden: false,
                locked: false,
                opened: false,
                loot: Vec::new(),
                unseen: false,
                lock: None,
            }),
        );
        Some(data.0)
    }

    fn trap_sprung(
        &self,
        host: &dyn Host,
        world: &mut World,
        scene: &str,
        note: &str,
        token: &str,
    ) -> R {
        Ctx::new(host).trap_sprung(world, scene, note, token)
    }

    fn quest_reward(
        &self,
        reward: &serde_json::Value,
    ) -> Result<(serde_json::Value, String), String> {
        play::quest_reward(reward)
    }

    fn quest_done(
        &self,
        host: &dyn Host,
        world: &mut World,
        title: &str,
        reward: &serde_json::Value,
        heroes: &[String],
    ) -> R {
        Ctx::new(host).quest_done(world, title, reward, heroes)
    }

    fn zone_rule(&self, rule: &serde_json::Value) -> Result<(serde_json::Value, String), String> {
        play::zone_rule(rule)
    }

    fn zone_fires(
        &self,
        host: &dyn Host,
        world: &mut World,
        scene: &str,
        token: &str,
        title: &str,
        rule: &serde_json::Value,
    ) -> R {
        Ctx::new(host).zone_fires(world, scene, token, title, rule)
    }

    fn leaving(&self, host: &dyn Host, world: &mut World, token: &str) -> Result<bool, String> {
        Ctx::new(host).leaving(world, token)
    }

    fn arrived(
        &self,
        host: &dyn Host,
        world: &mut World,
        token: &str,
        from: [i32; 2],
        far: bool,
    ) -> R {
        Ctx::new(host).arrived(world, token, from, far)
    }

    fn token_moved(
        &self,
        host: &dyn Host,
        world: &mut World,
        scene: &str,
        token: &str,
        path: &[[i32; 2]],
    ) -> R {
        let ctx = Ctx::new(host);
        // Уход из досягаемости врага: токен ждёт на последней клетке рядом с ним.
        let leave = play::battle::provoked(world, token, path);
        let path = leave.as_ref().map_or(path, |p| &path[..=p.step]);
        if leave.is_some()
            && let Some(&at) = path.last()
        {
            ctx.halt(world, token, at)?;
        }
        ctx.token_moved(world, scene, token, path)?;
        ctx.walk_fields(world, token, path)?;
        ctx.tread(world, token, path)?;
        ctx.settle_grapples(world)?;
        match (leave, path.last()) {
            (Some(p), Some(&at)) => ctx.ask_leave(world, token, at, p),
            _ => Ok(()),
        }
    }

    fn is_down(&self, token: &Token) -> bool {
        token.hp().is_some_and(|hp| hp.max > 0 && hp.current == 0)
    }

    /// Умирающий герой ходит ради спасброска; мёртвый и стабильный — нет.
    /// «Аура жизни» поднимает союзника в начале его хода — ход ему нужен.
    fn can_act(&self, token: &Token) -> bool {
        !self.is_down(token)
            || (token.character.is_some()
                && !matches!(token.health.as_deref(), Some("Мёртв" | "Стабилен")))
            || play::battle::revives(token)
    }

    fn new_token(&self, world: &World, token: &mut Token) {
        play::merchant_shop(world, token);
    }

    fn mask_token(&self, token: &mut Token) {
        // Хиты чужих токенов игрокам — словом; точные значения ядро уберёт.
        if token.owner.is_none()
            && token.character.is_none()
            && let Some(hp) = token.hp()
        {
            token.health = Some(rustforge_protocol::combat::health_word(&hp).to_owned());
        }
        // Итог Скрытности знают мастер и владелец (в листе), планы врагов — мастер.
        token.system.set::<u8>(play::battle::HIDDEN, None);
        if token.owner.is_none() && token.character.is_none() {
            token.system.set::<u8>(play::battle::ready::READY, None);
            token.system.set::<u8>(play::battle::limited::SPENT, None);
            token
                .system
                .set::<u8>(play::battle::legendary::LEGENDARY, None);
            token.system.set::<u8>(play::battle::legendary::LAIR, None);
        }
        // Купленные у героев экземпляры игроки видят просто запасом товара.
        if let Some(mut shop) = play::shop_of(token) {
            for offer in &mut shop.offers {
                offer.stock.quantity = offer
                    .used
                    .drain(..)
                    .fold(offer.stock.quantity, |stock, item| {
                        stock.saturating_add(item.qty)
                    });
            }
            play::set_shop(token, Some(&shop));
        }
    }

    fn mask_object(&self, object: &mut SceneObject) -> bool {
        let Some(mut chest) = play::chest_of(object) else {
            return true;
        };
        if chest.hidden {
            return false;
        }
        // Добычу видит только тот, кто стоит у открытого сундука.
        chest.unseen = chest.opened && !chest.locked;
        chest.loot.clear();
        chest.lock = chest.lock.map(|l| l.for_players());
        play::set_chest(object, Some(&chest));
        true
    }

    fn object_up_close(
        &self,
        object: &SceneObject,
        tokens: &[Token],
        grid: &rustforge_protocol::Grid,
    ) -> Option<SceneObject> {
        play::chest_up_close(object, tokens, grid)
    }

    fn check_token(&self, token: &Token) -> R {
        if play::shop_of(token).is_some() && (token.owner.is_some() || token.character.is_some()) {
            return Err(
                "Токен с магазином должен принадлежать мастеру и оставаться без героя.".into(),
            );
        }
        Ok(())
    }

    fn article_in_economy(&self, world: &World, id: &str) -> bool {
        world.article_in_economy(id)
    }

    fn articles(&self) -> Vec<Article> {
        articles::articles()
    }

    fn search_facets(&self) -> rustforge_wiki::Facets {
        std::sync::Arc::new(articles::filters)
    }

    fn world_article(&self, items: &[ItemRecord], id: &str, draft: &WikiDraft) -> Article {
        articles::world_article(items, id, draft)
    }

    fn clean_article(
        &self,
        world: &World,
        id: &str,
        draft: &mut WikiDraft,
    ) -> R<Option<ItemRecord>> {
        // Заклинание мастера из конструктора остаётся в статье «Своё».
        if let Some(mut h) = draft.system.get::<magic::Homebrew>(magic::HOMEBREW) {
            magic::clean(id, &draft.title, &mut h)?;
            draft.section = rustforge_protocol::wiki::WikiSection::Homebrew;
            draft.system = SystemData::default();
            draft.system.set(magic::HOMEBREW, Some(&h));
            magic::register(&h);
            return Ok(None);
        }
        // Статья с предметом — «Своё» в вики, а шаблон — запись предмета мира.
        let Some(mut item) = articles::draft_item(draft) else {
            draft.system = SystemData::default();
            return Ok(None);
        };
        articles::set_draft_item(draft, None);
        draft.section = rustforge_protocol::wiki::WikiSection::Homebrew;
        if item.kind.trim().is_empty() {
            return Err("Укажите вид предмета.".into());
        }
        world.clean_template(&mut item)?;
        Ok(Some(articles::item_record(id, &draft.title, &item)))
    }

    fn defeated_foe(&self, combat: &CombatState, token: &Token) -> Option<DefeatedFoe> {
        defeated_foe(combat, token)
    }

    fn plan_rest(
        &self,
        world: &World,
        campaign: &Campaign,
        kind: RestKind,
        heroes: &[RestTarget],
    ) -> R<u32> {
        rest_targets(world, MASTER_ID, kind, heroes)?;
        check_rest_clock(campaign, kind, heroes)?;
        Ok(rest_minutes(kind))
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
        stage_rest(world, MASTER_ID, kind, heroes, edits, records)?;
        play::battle::limited::rest(world, edits, &campaign.id, kind == RestKind::Long);
        remember_long_rest(campaign, kind, heroes);
        Ok(())
    }
}

impl From<Dnd5eMsg> for ClientMsg {
    fn from(msg: Dnd5eMsg) -> Self {
        ClientMsg::System(serde_json::to_value(msg).expect("намерение D&D сериализуется"))
    }
}

/// Заклинание дождалось решений о «Контрзаклинании»: выполнить его намерение.
fn finish_spell(host: &dyn Host, resume: Option<play::battle::Resume>) {
    let Some(resume) = resume else { return };
    let result = Ctx::new(host).judge(play::battle::Deed::Msg {
        actor: resume.actor.clone(),
        msg: resume.msg,
        counter: resume.counter,
    });
    if let Err(reason) = result {
        host.send(rustforge_system_api::Outbound::to(
            rustforge_system_api::Visibility::Only(vec![resume.actor]),
            rustforge_protocol::ServerMsg::Denied { reason },
        ));
    }
}

impl Ctx<'_> {
    /// Выполнить намерение. Действие в бою может остановиться на вопросе
    /// мастеру о «Легендарном сопротивлении».
    fn dispatch(&self, actor: &str, msg: Dnd5eMsg) -> R {
        if let Dnd5eMsg::Battle { action } = &msg
            && let crate::actions::BattleAction::Legendary {
                token,
                name,
                target,
                attack,
                placement,
                preview: None,
                cell,
            } = &**action
        {
            let act = play::battle::legendary::Act {
                name: name.clone(),
                target: target.clone(),
                attack: attack.clone(),
                placement: placement.clone(),
                cell: *cell,
            };
            return self.legendary(actor, token, &act);
        }
        if !matches!(
            msg,
            Dnd5eMsg::UseAction { .. } | Dnd5eMsg::CastTargets { .. } | Dnd5eMsg::Battle { .. }
        ) {
            return self.dispatch_now(actor, msg);
        }
        let deed = play::battle::Deed::Msg {
            actor: actor.into(),
            msg: serde_json::to_value(&msg).map_err(|e| e.to_string())?,
            counter: self.counter.get(),
        };
        self.judge(deed).map(|_| ())
    }

    /// Заклинания и урон могут вызвать чужую реакцию.
    pub(crate) fn dispatch_now(&self, actor: &str, msg: Dnd5eMsg) -> R {
        let source = self.acting(&msg);
        if source.is_none() {
            return self.run(actor, msg);
        }
        let raw = serde_json::to_value(&msg).map_err(|e| e.to_string())?;
        self.watched(source.as_deref(), &raw, || self.run(actor, msg))
    }

    /// Чей токен действует в бою этим намерением.
    fn acting(&self, msg: &Dnd5eMsg) -> Option<String> {
        use crate::actions::BattleAction as B;
        let w = self.lock();
        w.combat.as_ref()?;
        match msg {
            Dnd5eMsg::UseAction { hero, .. } | Dnd5eMsg::CastTargets { hero, .. } => w
                .scenes
                .iter()
                .filter(|sd| w.fight_here(&sd.scene.id))
                .flat_map(|sd| &sd.tokens)
                .find(|t| t.character.as_ref() == Some(hero))
                .map(|t| t.id.clone()),
            Dnd5eMsg::Battle { action } => match &**action {
                B::Attack { source, .. }
                | B::Area { source, .. }
                | B::Ability {
                    source,
                    preview: None,
                    ..
                }
                | B::Declare { source, .. } => Some(source.clone()),
                B::Ready { token, .. } | B::LegendaryStrike { token, .. } => Some(token.clone()),
                _ => None,
            },
            _ => None,
        }
    }

    fn run(&self, actor: &str, msg: Dnd5eMsg) -> R {
        let ctx = self;
        match msg {
            Dnd5eMsg::Inventory { hero, action } => ctx.inventory_act(actor, &hero, action),
            Dnd5eMsg::Limits { token, target } => ctx.limits(actor, token, target.as_deref()),
            Dnd5eMsg::TokenDefense { token } => ctx.token_defense(actor, &token),
            Dnd5eMsg::UseAction {
                hero,
                action,
                target,
                placement,
                cell,
                choice,
            } => ctx.use_action(actor, &hero, &action, target, placement, cell, choice, None),
            Dnd5eMsg::CastTargets {
                center,
                hero,
                spell,
                targets,
                circle,
                variant,
            } => {
                let choice = match (circle, variant) {
                    (c, Some(v)) => Some(format!(
                        "{}|{v}",
                        c.map(|c| c.to_string()).unwrap_or_default()
                    )),
                    (c, None) => c.map(|v| v.to_string()),
                };
                // Умение на несколько целей приходит под своим полным именем.
                let action = match spell.starts_with("feat:") {
                    true => spell,
                    false => format!("spell:{spell}"),
                };
                ctx.use_action(
                    actor,
                    &hero,
                    &action,
                    None,
                    None,
                    center,
                    choice,
                    Some(targets),
                )
            }
            Dnd5eMsg::Dismiss { token } => ctx.dismiss(actor, &token),
            Dnd5eMsg::Economy { action } => ctx.economy_act(actor, *action),
            Dnd5eMsg::Stash { action } => ctx.stash_act(actor, action),
            Dnd5eMsg::SetHouseRules { rules } => ctx.set_house_rules(actor, rules),
            Dnd5eMsg::SaveOwn { content } => ctx.save_own(actor, *content),
            Dnd5eMsg::DeleteOwn { id } => ctx.delete_own(actor, &id),
            Dnd5eMsg::SetLock { target, lock } => ctx.set_lock(actor, target, lock),
            Dnd5eMsg::TryLock {
                target,
                hero,
                attempt,
            } => ctx.try_lock(actor, target, &hero, attempt),
            Dnd5eMsg::SetLevelAfterRest { enabled } => ctx.set_level_after_rest(actor, enabled),
            Dnd5eMsg::SetSpellOpportunity { enabled } => ctx.set_spell_opportunity(actor, enabled),
            Dnd5eMsg::Battle { action } => ctx.battle_act(actor, *action),
            Dnd5eMsg::SetTrap { note, rule } => ctx.set_trap(actor, &note, rule),
            Dnd5eMsg::ChangeForm { hero, form } => ctx.change_form(actor, &hero, form),
            Dnd5eMsg::SetForms { hero, forms } => ctx.set_forms(actor, &hero, forms),
            Dnd5eMsg::AddBeastForm { hero, beast } => ctx.add_beast_form(actor, &hero, &beast),
            Dnd5eMsg::Progress { action } => ctx.progress_act(actor, action),
            Dnd5eMsg::RequestRoll {
                roll,
                dc,
                hide_dc,
                heroes,
            } => ctx.request_roll(actor, roll, dc, hide_dc, heroes),
            Dnd5eMsg::AnswerRequest { entry, hero, fix } => {
                ctx.answer_request(actor, entry, &hero, fix.as_deref())
            }
            Dnd5eMsg::PlaceLibraryHero { .. } if actor != MASTER_ID => {
                Err("Это может только мастер.".to_owned())
            }
            Dnd5eMsg::PlaceLibraryHero {
                scene_id,
                id,
                sheet,
                token,
            } => ctx.place_library_hero(&scene_id, id, *sheet, token),
            msg => ctx.hero_act(actor, msg),
        }
    }
}
