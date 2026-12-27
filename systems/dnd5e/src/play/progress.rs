//! Награды за бой и восстановление ресурсов. Лист, токены и летопись сохраняются вместе.

use std::collections::{BTreeSet, HashSet};

use crate::actions::{CombatReward, LootDrop, ProgressAction, SpentAmmo, XpAward};
use crate::economy::{Stash, Stock};
use crate::hero;
use crate::{sheet::Character, srd::Ability};
use rustforge_core::dice::Formula;
use rustforge_protocol::{
    Audience, ChatBody, ChatEntry, MASTER_ID, Token,
    campaign::SessionEvent,
    progress::{DefeatedFoe, RestKind, RestTarget},
};

use super::economy::{change_coins, coins_text};
use super::*;
use crate::msg::Dnd5eEvent;

type R<T = ()> = Result<T, String>;
const MAX_XP: u32 = 999_999;

/// Домашнее правило «уровень только после долгого отдыха» (по умолчанию выключено).
pub(crate) const META_LEVEL_AFTER_REST: &str = "level_after_long_rest";

/// Домашнее правило «заклинания вместо атаки по возможности» (выключено).
pub(crate) const META_SPELL_OPPORTUNITY: &str = "spell_opportunity";

impl Ctx<'_> {
    /// Мастер разрешает отвечать на уход врага заклинанием из мастерской.
    pub(crate) fn set_spell_opportunity(&self, actor: &str, enabled: bool) -> R {
        if actor != MASTER_ID {
            return Err("Это может только мастер.".into());
        }
        let mut inner = self.lock();
        inner
            .store
            .set_meta(META_SPELL_OPPORTUNITY, if enabled { "1" } else { "0" })
            .map_err(|e| format!("Не удалось сохранить правило: {e}"))?;
        inner.dnd_mut().spell_opportunity = enabled;
        self.send(Outbound::to(
            Visibility::All,
            Dnd5eEvent::OpportunityRule {
                spell_opportunity: enabled,
            }
            .into(),
        ));
        Ok(())
    }

    /// Мастер включает или выключает домашнее правило повышения уровня.
    pub(crate) fn set_level_after_rest(&self, actor: &str, enabled: bool) -> R {
        if actor != MASTER_ID {
            return Err("Это может только мастер.".into());
        }
        let mut inner = self.lock();
        inner
            .store
            .set_meta(META_LEVEL_AFTER_REST, if enabled { "1" } else { "0" })
            .map_err(|e| format!("Не удалось сохранить правило: {e}"))?;
        inner.dnd_mut().level_after_rest = enabled;
        self.send(Outbound::to(
            Visibility::All,
            Dnd5eEvent::LevelRule {
                level_after_rest: enabled,
            }
            .into(),
        ));
        Ok(())
    }

    pub(crate) fn progress_act(&self, actor: &str, action: ProgressAction) -> R {
        match action {
            ProgressAction::PreviewReward if actor == MASTER_ID => {
                let inner = self.lock();
                let combat = inner.combat.as_ref().ok_or("Боя нет.")?;
                let reward = inner.combat_reward(combat);
                self.send(Outbound::to(
                    Visibility::Master,
                    Dnd5eEvent::CombatReward { reward }.into(),
                ));
                Ok(())
            }
            ProgressAction::FinishCombat {
                combat,
                awards,
                loot,
                coins,
                gather,
            } if actor == MASTER_ID => self.finish_combat(Some(Spoils {
                combat,
                awards,
                loot,
                coins,
                gather,
            })),
            ProgressAction::Rest {
                kind_of_rest,
                heroes,
            } => self.rest(actor, kind_of_rest, heroes),
            ProgressAction::SpendResource { hero, resource } => {
                self.spend_resource(actor, &hero, &resource)
            }
            _ => Err("Это может только мастер.".into()),
        }
    }

    pub(crate) fn finish_combat(&self, spoils: Option<Spoils>) -> R {
        let mut inner = self.lock();
        self.finish_combat_locked(&mut inner, spoils)?;
        drop(inner);
        self.send_combat();
        Ok(())
    }

    pub(crate) fn finish_combat_locked(&self, inner: &mut World, spoils: Option<Spoils>) -> R {
        let Some(combat) = inner.combat.as_ref() else {
            return Ok(());
        };
        let reward = inner.combat_reward(combat);
        let spoils = spoils.unwrap_or(Spoils {
            combat: combat.id.clone(),
            awards: reward.awards.clone(),
            loot: Vec::new(),
            coins: 0,
            gather: false,
        });
        let awards = {
            let awards = spoils.awards;
            if spoils.combat != combat.id {
                return Err("Бой сменился. Откройте награды заново.".into());
            }
            let mut unique = HashSet::new();
            for award in &awards {
                if award.xp > MAX_XP
                    || !unique.insert(&award.hero)
                    || !reward
                        .awards
                        .iter()
                        .any(|eligible| eligible.hero == award.hero)
                {
                    return Err("Проверьте получателей и суммы опыта.".into());
                }
            }
            awards
        };
        let mut edits = Changes::default();
        // Бой мог разойтись по нескольким сценам.
        let places: Vec<usize> = (0..inner.scenes.len())
            .filter(|&si| {
                let sd = &inner.scenes[si];
                sd.scene.id == combat.scene_id || sd.tokens.iter().any(|t| combat.in_order(&t.id))
            })
            .collect();
        for si in places {
            edits.elapse_rounds(inner, si, combat.round.saturating_sub(1));
            for (ti, token) in inner.scenes[si].tokens.iter().enumerate() {
                if token.system.0.contains_key(super::battle::ready::READY) {
                    super::battle::ready::drop_plan(edits.token(inner, (si, ti)));
                }
                let tally = super::battle::legendary::LEGENDARY;
                if token.system.0.contains_key(tally) {
                    edits.token(inner, (si, ti)).system.set::<u8>(tally, None);
                }
                if !token.effects.is_empty() {
                    edits.token(inner, (si, ti)).effects.retain(|e| {
                        e.source.is_some()
                            || e.condition.starts_with("image:")
                            || matches!(
                                e.condition.as_str(),
                                "longstrider"
                                    | "barkskin"
                                    | "protection-from-poison"
                                    | "darkvision"
                                    | "see-invisibility"
                                    | "mage-hand"
                                    | "divine-favor"
                                    | "mirror-image-1"
                                    | "mirror-image-2"
                                    | "mirror-image-3"
                            )
                    });
                }
            }
        }
        let mut records = Vec::new();
        let mut events = Vec::new();
        for award in awards {
            if let Ok(index) = inner.editable(MASTER_ID, &award.hero) {
                gain_xp(
                    inner,
                    &mut edits,
                    index,
                    award.xp,
                    &mut records,
                    &mut events,
                );
            }
        }
        let mut stash = None;
        if spoils.gather {
            for spent in &reward.arrows {
                let Some(index) = inner.hero_index(&spent.hero) else {
                    continue;
                };
                let mut hero = staged(&edits, inner, index);
                let (text, _) = super::inventory::collect(&mut hero.system.sheet)?;
                records.push(note(inner, text, records.len()));
                hero.derived = hero::derive(&hero.sheet);
                edits.stage_hero(inner, index, hero, false);
            }
        }
        if !spoils.loot.is_empty() || spoils.coins > 0 {
            let (loot, coins) = (&spoils.loot, spoils.coins);
            let lines = self.share(inner, &mut edits, &mut stash, loot, coins, &mut events)?;
            records.push(note(inner, format!("Добыча: {lines}."), records.len()));
        }
        if let Some(stash) = &mut stash {
            self.keep_stash(&mut edits, stash);
        }
        self.commit_changes(inner, edits, &records, None, true)?;
        if let Some(stash) = stash {
            self.show_stash(inner, stash);
        }
        log_session(inner, events);
        Ok(())
    }

    /// Задание выполнено: опыт делится между героями, монеты — в общую сумку.
    pub(crate) fn quest_done(
        &self,
        inner: &mut World,
        title: &str,
        reward: &serde_json::Value,
        heroes: &[String],
    ) -> R {
        let pay = QuestPay::of(reward)?;
        let mut party = Vec::new();
        for id in heroes {
            let index = inner.editable(MASTER_ID, id)?;
            if party.contains(&index) || inner.hero(index).draft {
                return Err("Проверьте, кого награждаете.".into());
            }
            party.push(index);
        }
        let count = party.len() as u32;
        let share = pay
            .xp
            .checked_div(count)
            .ok_or("Выберите, кого наградить.")?;
        let mut edits = Changes::default();
        let (mut records, mut events) = (Vec::new(), Vec::new());
        for (n, index) in (0u32..).zip(party) {
            let xp = share + u32::from(n < pay.xp % count);
            gain_xp(inner, &mut edits, index, xp, &mut records, &mut events);
        }
        let mut stash = None;
        if pay.gold > 0 {
            let coins = pay.gold * 100;
            let lines = self.share(inner, &mut edits, &mut stash, &[], coins, &mut events)?;
            let text = format!("Награда за «{title}»: {lines}.");
            records.push(note(inner, text, records.len()));
        }
        if let Some(stash) = &mut stash {
            self.keep_stash(&mut edits, stash);
        }
        self.commit_changes(inner, edits, &records, None, false)?;
        if let Some(stash) = stash {
            self.show_stash(inner, stash);
        }
        log_session(inner, events);
        Ok(())
    }

    /// Раздать добычу; возвращает, что кому досталось, для летописи.
    fn share(
        &self,
        inner: &mut World,
        edits: &mut Changes,
        stash: &mut Option<Stash>,
        loot: &[LootDrop],
        coins: u32,
        events: &mut Vec<SessionEvent>,
    ) -> R<String> {
        if loot.len() > MAX_LOOT {
            return Err("Слишком много добычи за один бой.".into());
        }
        let mut lines = Vec::new();
        for drop in loot {
            let what = inner.stock(&drop.article, drop.quantity)?.name;
            events.push(SessionEvent::Loot {
                name: what.clone(),
                count: drop.quantity.into(),
                coin: false,
            });
            let what = match drop.quantity {
                1 => what,
                n => format!("{what} ×{n}"),
            };
            match &drop.to {
                Some(id) => {
                    let (index, _) = inner.economy_hero(MASTER_ID, id)?;
                    let mut hero = staged(edits, inner, index);
                    let bag = &mut hero.system.sheet.inventory;
                    inner.grant_article(MASTER_ID, &drop.article, drop.quantity, bag)?;
                    hero.derived = hero::derive(&hero.sheet);
                    lines.push(format!("{what} — {}", hero_name(&hero)));
                    edits.stage_hero(inner, index, hero, false);
                }
                None => {
                    let bag = stash.get_or_insert_with(|| inner.dnd().stash.clone());
                    inner.grant_article(MASTER_ID, &drop.article, drop.quantity, &mut bag.items)?;
                    lines.push(format!("{what} — в общую сумку"));
                }
            }
        }
        if coins > 0 {
            let bag = stash.get_or_insert_with(|| inner.dnd().stash.clone());
            change_coins(&mut bag.coins, i64::from(coins))?;
            lines.push(format!("{} — в общую сумку", coins_text(coins.into())));
            for (name, count) in [
                ("зм", coins / 100),
                ("см", coins / 10 % 10),
                ("мм", coins % 10),
            ] {
                if count > 0 {
                    events.push(SessionEvent::Loot {
                        name: name.into(),
                        count,
                        coin: true,
                    });
                }
            }
        }
        Ok(lines.join("; "))
    }

    fn rest(&self, actor: &str, kind: RestKind, targets: Vec<RestTarget>) -> R {
        let mut inner = self.lock();
        if inner.scene_for(actor).scene.map_kind == rustforge_protocol::travel::MapKind::World {
            return Err("На карте мира отдых группы запускается с карты.".into());
        }
        if inner.combat.is_some() {
            return Err("Во время боя отдохнуть нельзя: сначала завершите бой.".into());
        }
        let mut edits = Changes::default();
        let mut records = Vec::new();
        if actor != MASTER_ID {
            // Игрок отдых не начинает: он тратит кости хитов в коротком
            // отдыхе, который открыл мастер («Отдых группы»).
            let open = kind == RestKind::Short
                && targets.len() == 1
                && inner.dnd().rest_open.contains(&targets[0].hero);
            if !open {
                return Err(
                    "Отдых группы начинает мастер. В открытом им коротком отдыхе можно потратить кости хитов."
                        .into(),
                );
            }
            let targets: Vec<RestTarget> = targets
                .into_iter()
                .map(|t| RestTarget {
                    recovery: None,
                    ..t
                })
                .collect();
            stage_rest_with(
                &mut inner,
                actor,
                kind,
                &targets,
                &mut edits,
                &mut records,
                true,
            )?;
            inner.dnd_mut().rest_open.remove(&targets[0].hero);
            return self.commit_changes(&mut inner, edits, &records, None, false);
        }
        let mut clock = inner.campaign_clock(&inner.scene_for(actor).scene.campaign_id)?;
        check_rest_clock(&clock.1, kind, &targets)?;
        advance_rest_clock(&mut clock.1, kind, &targets)?;
        stage_rest(&mut inner, actor, kind, &targets, &mut edits, &mut records)?;
        super::battle::limited::rest(&inner, &mut edits, &clock.1.id, kind == RestKind::Long);
        let open = &mut inner.dnd_mut().rest_open;
        open.clear();
        if kind == RestKind::Short {
            open.extend(targets.iter().map(|t| t.hero.clone()));
        }
        edits.elapse_minutes(&inner, &clock.1.id, rest_minutes(kind));
        edits.campaign = Some(clock);
        self.commit_changes(&mut inner, edits, &records, None, false)
    }

    fn spend_resource(&self, actor: &str, id: &str, resource: &str) -> R {
        let mut inner = self.lock();
        let index = inner.editable(actor, id)?;
        let mut c = inner.hero(index);
        if c.draft {
            return Err("Сначала завершите создание героя.".into());
        }
        let pool = c
            .system
            .derived
            .resources
            .iter()
            .find(|pool| pool.id == resource)
            .ok_or("У героя нет такого ресурса.")?;
        if pool.remaining == 0 {
            return Err("Этот ресурс закончился.".into());
        }
        c.system
            .sheet
            .resources_spent
            .insert(pool.id.clone(), pool.max - pool.remaining + 1);
        c.derived = hero::derive(&c.sheet);
        let mut edits = Changes::default();
        edits.stage_hero(&inner, index, c, false);
        self.commit_changes(&mut inner, edits, &[], None, false)
    }
}

pub(crate) fn check_rest_clock(
    c: &rustforge_protocol::Campaign,
    kind: RestKind,
    targets: &[RestTarget],
) -> R {
    if kind == RestKind::Long
        && targets.iter().any(|target| {
            c.long_rests
                .get(&target.hero)
                .is_some_and(|last| c.calendar.minute < last.saturating_add(960))
        })
    {
        return Err("После предыдущего долгого отдыха группы должно пройти 16 часов.".into());
    }
    Ok(())
}

fn advance_rest_clock(
    c: &mut rustforge_protocol::Campaign,
    kind: RestKind,
    targets: &[RestTarget],
) -> R {
    rustforge_system_api::forward(&mut c.calendar, rest_minutes(kind))?;
    remember_long_rest(c, kind, targets);
    Ok(())
}

pub(crate) fn rest_minutes(kind: RestKind) -> u32 {
    if kind == RestKind::Short { 60 } else { 480 }
}

pub(crate) fn remember_long_rest(
    c: &mut rustforge_protocol::Campaign,
    kind: RestKind,
    targets: &[RestTarget],
) {
    if kind == RestKind::Long {
        for target in targets {
            c.long_rests.insert(target.hero.clone(), c.calendar.minute);
        }
    }
}

pub(crate) fn rest_targets(
    inner: &World,
    actor: &str,
    kind: RestKind,
    targets: &[RestTarget],
) -> Result<Vec<usize>, String> {
    if targets.is_empty() || (actor != MASTER_ID && targets.len() != 1) {
        return Err("Выберите героев для отдыха.".into());
    }
    let mut unique = HashSet::new();
    let mut checked = Vec::new();
    for target in targets {
        let index = inner.editable(actor, &target.hero)?;
        let character = &inner.hero(index);
        if !unique.insert(index) {
            return Err("Герой выбран дважды.".into());
        }
        if character.draft || character.derived.hp == 0 {
            return Err(format!("{} не может начать отдых.", hero_name(character)));
        }
        if inner.hero_in_combat(&character.id) {
            return Err("Отдых доступен после боя.".into());
        }
        let own = hero::hit_dice(&character.sheet);
        let enough = |(die, count): (u8, u8)| {
            count == 0 || own.iter().any(|d| d.die == die && d.left >= count)
        };
        if kind == RestKind::Short && !spending(character, target)?.into_iter().all(enough) {
            return Err(format!(
                "{}: недостаточно костей хитов.",
                hero_name(character)
            ));
        }
        if let Some(picks) = &target.recovery {
            validate_recovery(character, kind, picks)?;
        }
        checked.push(index);
    }
    Ok(checked)
}

/// Какие кости хитов тратит герой: размер и число.
fn spending(c: &Character, target: &RestTarget) -> Result<Vec<(u8, u8)>, String> {
    let mut out = vec![(c.derived.hit_die, target.dice)];
    for (die, count) in &target.other_dice {
        out.push((die.parse().map_err(|_| "Нет такой кости хитов.")?, *count));
    }
    Ok(out)
}

fn validate_recovery(c: &Character, kind: RestKind, picks: &[u8]) -> R {
    let s = &c.sheet;
    if kind != RestKind::Short || s.resources_spent.contains_key("rest-recovery") {
        return Err("Восстановление уже использовано или недоступно.".into());
    }
    let (slots, points) = picks.split_at(picks.len() / 5 * 5);
    if picks.iter().all(|n| *n == 0) || slots.len() > 5 || points.len() > 1 {
        return Err("Выберите, что восстановить.".into());
    }
    let mut total = 0u16;
    for (index, &count) in slots.iter().enumerate() {
        if count > s.slots_used[index] {
            return Err("Выберите только потраченные ячейки.".into());
        }
        total += u16::from(count) * (index as u16 + 1);
    }
    if total > u16::from(recovers(s).0) {
        return Err("Проверьте сумму кругов восстановления.".into());
    }
    let spent = s.resources_spent.get("sorcery").copied().unwrap_or(0);
    if points.iter().any(|n| *n > spent.min(recovers(s).1)) {
        return Err("Проверьте число очков чародейства.".into());
    }
    Ok(())
}

/// Сколько кругов ячеек и очков чародейства вернёт короткий отдых: волшебник,
/// друид круга земли и чародей, каждый по своему уровню.
fn recovers(s: &crate::sheet::Sheet) -> (u8, u8) {
    let land = match s.sub("land", 6) {
        true => s.class_level("druid").div_ceil(2),
        false => 0,
    };
    let points = match s.is("sorcerer", 5) {
        true => s.class_level("sorcerer") / 2,
        false => 0,
    };
    (s.class_level("wizard").div_ceil(2) + land, points)
}

pub(crate) fn stage_rest(
    inner: &mut World,
    actor: &str,
    kind: RestKind,
    targets: &[RestTarget],
    edits: &mut Changes,
    records: &mut Vec<ChatEntry>,
) -> R {
    stage_rest_with(inner, actor, kind, targets, edits, records, false)
}

/// `dice_only` — игрок в открытом мастером коротком отдыхе только тратит
/// кости хитов: умения и ячейки уже восстановил сам отдых.
fn stage_rest_with(
    inner: &mut World,
    actor: &str,
    kind: RestKind,
    targets: &[RestTarget],
    edits: &mut Changes,
    records: &mut Vec<ChatEntry>,
    dice_only: bool,
) -> R {
    let checked = rest_targets(inner, actor, kind, targets)?;
    for (index, target) in checked.into_iter().zip(targets) {
        let mut c = inner.hero(index);
        let dice = spending(&c, target)?;
        let mut changes = recover(
            &mut c,
            kind,
            &dice,
            target.recovery.as_deref(),
            &mut inner.rng,
            dice_only,
        )?;
        if kind == RestKind::Long {
            c.sheet.level_ready =
                hero::next_level_xp(c.sheet.level).is_some_and(|xp| c.sheet.xp >= xp);
            // Еда на день: рацион из сумки тратится на долгом отдыхе.
            let ration = c
                .sheet
                .inventory
                .iter()
                .find(|i| i.item == "rations" && i.qty > 0)
                .map(|i| i.id.clone());
            match ration {
                Some(id) => {
                    let _ = super::inventory::take(&mut c.system.sheet.inventory, &id, 1);
                    let left: u16 = c
                        .sheet
                        .inventory
                        .iter()
                        .filter(|i| i.item == "rations")
                        .map(|i| i.qty)
                        .sum();
                    changes.push_str(&format!(" Съеден рацион, осталось {left}."));
                }
                None if c.sheet.inventory.iter().any(|i| {
                    crate::rules::item(&i.item)
                        .is_some_and(|it| it.contents.iter().any(|k| k.item == "rations"))
                }) =>
                {
                    changes.push_str(" Рационы ещё в наборе снаряжения: распакуйте его.");
                }
                None => changes.push_str(" Рационов в сумке нет."),
            }
        }
        let weary = inner
            .scenes
            .iter()
            .flat_map(|scene| &scene.tokens)
            .filter(|token| token.character.as_deref() == Some(&c.id))
            .map(super::battle::exhaustion::level)
            .max()
            .unwrap_or(0);
        if kind == RestKind::Long && weary > 0 {
            changes.push_str(&if weary == 1 {
                " Истощение снято.".to_owned()
            } else {
                format!(" Истощение: {weary} → {}.", weary - 1)
            });
        }
        let label = if kind == RestKind::Short {
            "короткий отдых"
        } else {
            "долгий отдых"
        };
        records.push(private_note(
            inner,
            &c,
            format!("{} · {label}. {changes}", hero_name(&c)),
            records.len(),
        ));
        edits.stage_hero(inner, index, c, kind == RestKind::Long);
    }
    Ok(())
}

/// Начислить герою опыт: запись владельцу и событие для итогов сессии.
fn gain_xp(
    inner: &World,
    edits: &mut Changes,
    index: usize,
    xp: u32,
    records: &mut Vec<ChatEntry>,
    events: &mut Vec<SessionEvent>,
) {
    let mut character = inner.hero(index);
    let before = character.sheet.xp;
    character.sheet.xp = before.saturating_add(xp).min(MAX_XP);
    let gained = character.sheet.xp - before;
    if gained == 0 {
        return;
    }
    let ready = hero::next_level_xp(character.sheet.level)
        .is_some_and(|xp| before < xp && character.sheet.xp >= xp);
    let text = format!(
        "{} получает {gained} опыта.{}",
        hero_name(&character),
        if ready {
            match inner.dnd().level_after_rest {
                true => " Опыта хватает на новый уровень. Повышайте его после долгого отдыха.",
                false => " Опыта хватает на новый уровень.",
            }
        } else {
            ""
        }
    );
    records.push(private_note(inner, &character, text, records.len()));
    events.push(SessionEvent::Xp {
        hero: hero_name(&character),
        amount: gained,
    });
    edits.stage_hero(inner, index, character, false);
}

/// Записать события для итогов сессии (их видит только мастер).
pub(super) fn log_session(inner: &World, events: Vec<SessionEvent>) {
    for event in events {
        inner.persist(|s| s.log_session(rustforge_system_api::now_ms(), &event));
    }
}

/// Самая большая награда монетами, зм.
const MAX_GOLD: u32 = 999_999;

/// Награда за задание: золотые в общую сумку и опыт на всех.
#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
struct QuestPay {
    #[serde(default)]
    gold: u32,
    #[serde(default)]
    xp: u32,
}

impl QuestPay {
    fn of(value: &serde_json::Value) -> R<Self> {
        if value.is_null() {
            return Ok(Self::default());
        }
        let pay: Self = serde_json::from_value(value.clone())
            .map_err(|_| "Проверьте награду задания.".to_owned())?;
        if pay.gold > MAX_GOLD || pay.xp > MAX_XP {
            return Err("Слишком большая награда.".into());
        }
        Ok(pay)
    }
}

/// Проверить награду задания: чистые данные и награда словами.
pub(crate) fn quest_reward(value: &serde_json::Value) -> R<(serde_json::Value, String)> {
    let pay = QuestPay::of(value)?;
    let mut words = Vec::new();
    if pay.gold > 0 {
        words.push(format!("{} зм", pay.gold));
    }
    if pay.xp > 0 {
        words.push(format!("{} опыта", pay.xp));
    }
    if words.is_empty() {
        return Ok((serde_json::Value::Null, String::new()));
    }
    let clean = serde_json::to_value(&pay).map_err(|e| e.to_string())?;
    Ok((clean, words.join(", ")))
}

/// Итоги боя: опыт, добыча и собранные боеприпасы.
pub(crate) struct Spoils {
    pub combat: String,
    pub awards: Vec<XpAward>,
    pub loot: Vec<LootDrop>,
    pub coins: u32,
    pub gather: bool,
}

/// Строк добычи за один бой.
const MAX_LOOT: usize = 80;

/// Герой с уже подготовленными изменениями.
fn staged(edits: &Changes, w: &World, index: usize) -> Character {
    match edits.heroes.get(&index) {
        Some(record) => parse_hero(record),
        None => w.hero(index),
    }
}

/// Запись летописи для всех.
fn note(w: &World, text: String, offset: usize) -> ChatEntry {
    let body = ChatBody::Text { text };
    entry(w, MASTER_ID, Audience::Public, body, offset as u32)
}

pub(crate) trait ProgressWorld {
    fn hero_in_combat(&self, hero: &str) -> bool;
    fn combat_reward(&self, combat: &CombatState) -> CombatReward;
}

impl ProgressWorld for World {
    fn hero_in_combat(&self, hero: &str) -> bool {
        self.combat.as_ref().is_some_and(|combat| {
            combat.order.iter().any(|x| {
                self.token(&x.token)
                    .is_some_and(|token| token.character.as_deref() == Some(hero))
            })
        })
    }

    fn combat_reward(&self, combat: &CombatState) -> CombatReward {
        let mut ids = BTreeSet::new();
        let mut foes = Vec::new();
        for x in &combat.order {
            if let Some(token) = self.token(&x.token) {
                if let Some(id) = &token.character {
                    ids.insert(id.clone());
                } else if let Some(foe) = defeated_foe(combat, token) {
                    foes.push(foe);
                }
            }
        }
        for (id, foe) in &combat.archived_foes {
            if self.token(id).is_none() {
                foes.push(foe.clone());
            }
        }
        let mut awards: Vec<_> = ids
            .into_iter()
            .filter(|id| self.hero_by_id(id).is_some_and(|c| !c.draft))
            .map(|hero| XpAward { hero, xp: 0 })
            .collect();
        let count = awards.len() as u32;
        let total = foes.iter().map(|foe| foe.xp).sum::<u32>();
        if let Some(share) = total.checked_div(count) {
            for (index, award) in awards.iter_mut().enumerate() {
                award.xp = share + u32::from((index as u32) < total % count);
            }
        }
        let mut loot: Vec<Stock> = Vec::new();
        for stat in foes.iter().filter_map(|f| f.stat.as_deref()) {
            let mut all = crate::content::monsters().iter();
            let Some(m) = all.find(|m| m.id == stat) else {
                continue;
            };
            for (id, n) in crate::loot::gear(&m.gear) {
                let article = format!("item/{id}");
                match loot.iter_mut().find(|s| s.article == article) {
                    Some(s) => s.quantity += n,
                    None => loot.extend(self.stock(&article, n).ok()),
                }
            }
        }
        let arrows = awards
            .iter()
            .filter_map(|a| {
                let (shot, back) = crate::ammo::spent(&self.hero_by_id(&a.hero)?.sheet);
                (back > 0).then(|| SpentAmmo {
                    hero: a.hero.clone(),
                    shot,
                    back,
                })
            })
            .collect();
        CombatReward {
            loot,
            arrows,
            combat: combat.id.clone(),
            scene_id: combat.scene_id.clone(),
            foes,
            awards,
        }
    }
}

pub(crate) fn defeated_foe(combat: &CombatState, token: &Token) -> Option<DefeatedFoe> {
    let hp = token.hp()?;
    if token.owner.is_some()
        || token.character.is_some()
        || hp.max == 0
        || hp.current != 0
        || combat.starting_defeated.contains(&token.id)
    {
        return None;
    }
    let stat = token.stat.as_deref()?;
    let monster = crate::content::monsters().iter().find(|m| m.id == stat)?;
    Some(DefeatedFoe {
        name: token.name.clone(),
        xp: monster.xp,
        stat: Some(stat.into()),
    })
}

fn private_note(inner: &World, character: &Character, text: String, offset: usize) -> ChatEntry {
    let audience = character
        .owner
        .as_ref()
        .map_or(Audience::Master, |owner| Audience::Whisper {
            to: vec![owner.clone()],
        });
    entry(
        inner,
        MASTER_ID,
        audience,
        ChatBody::Text { text },
        offset as u32,
    )
}

fn recover(
    character: &mut Character,
    kind: RestKind,
    dice: &[(u8, u8)],
    recovery: Option<&[u8]>,
    rng: &mut fastrand::Rng,
    dice_only: bool,
) -> Result<String, String> {
    let d = &character.system.derived;
    let s = &mut character.system.sheet;
    let old_hp = d.hp;
    let old_slots = s.slots_used;
    let left = |s: &crate::sheet::Sheet| -> u8 {
        let dice = hero::hit_dice(s);
        dice.iter().map(|d| d.left).sum()
    };
    let old_dice = left(s);
    let mut notes = Vec::new();
    if !dice_only {
        crate::options::rested(s, kind == RestKind::Long);
    }
    if kind == RestKind::Long {
        s.hp = Default::default();
        s.inventory
            .retain(|i| i.kind.as_deref() != Some(crate::inventory::BERRIES));
        s.slots_used.fill(0);
        s.resources_spent.retain(|id, _| {
            id != "rest-recovery"
                && !id.starts_with("initiate:")
                && !id.starts_with(hero::MADE_SLOT)
        });
    } else {
        if let Some(counts) = recovery {
            s.resources_spent.insert("rest-recovery".into(), 1);
            if counts.len() >= 5 {
                for (spent, count) in s.slots_used.iter_mut().zip(&counts[..5]) {
                    *spent -= count;
                }
            }
        }
        let mut rolls: Vec<i32> = Vec::new();
        for (die, count) in dice.iter().filter(|(_, count)| *count > 0) {
            let modifier = d.mods[Ability::Con.index()];
            let formula = Formula::parse(&format!("1d{die}{modifier:+}"))?;
            hero::spend_dice(s, *die, *count)?;
            rolls.extend((0..*count).map(|_| formula.roll(rng).total.max(1)));
        }
        if !rolls.is_empty() {
            let healing = rolls.iter().sum::<i32>() as u16;
            s.hp.current = Some(old_hp.saturating_add(healing).min(d.hp_max));
            notes.push(format!(
                "Кости хитов · {} ({}).",
                rolls.len(),
                rolls
                    .iter()
                    .map(i32::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if let Some(pact) = d
            .spellcasting
            .as_ref()
            .filter(|stats| stats.pact_level > 0 && !dice_only)
        {
            // Ячейки договора тратятся первыми, их и возвращает короткий отдых.
            let used = &mut s.slots_used[usize::from(pact.pact_level - 1)];
            *used = used.saturating_sub(pact.pact);
        }
    }
    for pool in d.resources.iter().filter(|_| !dice_only) {
        // «Перегрузку» применяют и сверх запаса: короткий отдых её не прощает.
        let used = s.resources_spent.get(&pool.id).copied().unwrap_or(0);
        let spent = used.max(pool.max - pool.remaining);
        let next = if kind == RestKind::Long {
            0
        } else {
            let regained = if pool.id == "sorcery" {
                let points = recovery.filter(|picks| picks.len() % 5 == 1);
                points.map_or(0, |picks| picks[picks.len() - 1])
            } else {
                pool.recover_short
            };
            spent.saturating_sub(regained)
        };
        if spent > next {
            notes.push(format!("{} · +{}.", pool.name, spent - next));
        }
        if next == 0 {
            s.resources_spent.remove(&pool.id);
        } else {
            s.resources_spent.insert(pool.id.clone(), next);
        }
    }
    let regained: u16 = old_slots
        .iter()
        .zip(s.slots_used)
        .map(|(before, after)| u16::from(before.saturating_sub(after)))
        .sum();
    if regained > 0 {
        notes.push(format!("Ячейки · +{regained}."));
    }
    if left(s) > old_dice {
        notes.push(format!("Кости хитов · +{}.", left(s) - old_dice));
    }
    character.derived = hero::derive(&character.sheet);
    if character.derived.hp > old_hp {
        notes.insert(0, format!("Хиты · +{}.", character.derived.hp - old_hp));
    }
    if notes.is_empty() {
        notes.push("Ресурсы не изменились.".into());
    }
    Ok(notes.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_rest_recovery_respects_class_budget_and_long_rest_reset() {
        let mut rng = fastrand::Rng::with_seed(5);
        let mut c = Character::default();
        c.sheet.class = "wizard".into();
        c.sheet.level = 5;
        c.sheet.slots_used = [1, 1, 1, 0, 0, 0, 0, 0, 0];
        c.derived = hero::derive(&c.sheet);
        assert!(validate_recovery(&c, RestKind::Short, &[1, 0, 1, 0, 0]).is_err());
        let picks = [1, 1, 0, 0, 0];
        validate_recovery(&c, RestKind::Short, &picks).unwrap();
        recover(&mut c, RestKind::Short, &[], Some(&picks), &mut rng, false).unwrap();
        assert_eq!(c.sheet.slots_used[..3], [0, 0, 1]);
        assert!(validate_recovery(&c, RestKind::Short, &[0, 0, 1, 0, 0]).is_err());
        recover(&mut c, RestKind::Long, &[], None, &mut rng, false).unwrap();
        assert_eq!(c.sheet.slots_used, [0; 9]);
        assert!(!c.sheet.resources_spent.contains_key("rest-recovery"));
        c.sheet.class = "sorcerer".into();
        c.sheet.resources_spent.insert("sorcery".into(), 4);
        c.derived = hero::derive(&c.sheet);
        assert!(validate_recovery(&c, RestKind::Short, &[3]).is_err());
        validate_recovery(&c, RestKind::Short, &[2]).unwrap();
        recover(&mut c, RestKind::Short, &[], Some(&[2]), &mut rng, false).unwrap();
        assert_eq!(c.sheet.resources_spent["sorcery"], 2);
    }
}
