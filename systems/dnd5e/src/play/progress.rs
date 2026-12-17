//! Награды за бой и восстановление ресурсов. Лист, токены и летопись сохраняются вместе.

use std::collections::{BTreeSet, HashSet};

use crate::actions::{CombatReward, ProgressAction, XpAward};
use crate::hero;
use crate::{sheet::Character, srd::Ability};
use rustforge_core::dice::Formula;
use rustforge_protocol::{
    Audience, ChatBody, ChatEntry, MASTER_ID, Token,
    progress::{DefeatedFoe, RestKind, RestTarget},
};

use super::*;
use crate::msg::Dnd5eEvent;

type R = Result<(), String>;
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
            ProgressAction::FinishCombat { combat, awards } if actor == MASTER_ID => {
                self.finish_combat(Some((&combat, awards)))
            }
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

    pub(crate) fn finish_combat(&self, override_awards: Option<(&str, Vec<XpAward>)>) -> R {
        let mut inner = self.lock();
        self.finish_combat_locked(&mut inner, override_awards)?;
        drop(inner);
        self.send_combat();
        Ok(())
    }

    pub(crate) fn finish_combat_locked(
        &self,
        inner: &mut World,
        override_awards: Option<(&str, Vec<XpAward>)>,
    ) -> R {
        let Some(combat) = inner.combat.as_ref() else {
            return Ok(());
        };
        let reward = inner.combat_reward(combat);
        let awards = if let Some((id, awards)) = override_awards {
            if id != combat.id {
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
        } else {
            reward.awards
        };
        let mut edits = Changes::default();
        if let Some(si) = inner
            .scenes
            .iter()
            .position(|s| s.scene.id == combat.scene_id)
        {
            edits.elapse_rounds(inner, si, combat.round.saturating_sub(1));
            for (ti, token) in inner.scenes[si].tokens.iter().enumerate() {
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
        for award in awards {
            let Ok(index) = inner.editable(MASTER_ID, &award.hero) else {
                continue;
            };
            let mut character = inner.hero(index);
            let before = character.sheet.xp;
            character.sheet.xp = before.saturating_add(award.xp).min(MAX_XP);
            let gained = character.sheet.xp - before;
            if gained == 0 {
                continue;
            }
            let ready = hero::next_level_xp(character.sheet.level)
                .is_some_and(|xp| before < xp && character.sheet.xp >= xp);
            let text = format!(
                "{} получает {gained} опыта.{}",
                hero_name(&character),
                if ready {
                    " Опыта хватает на новый уровень. Повышайте его после долгого отдыха."
                } else {
                    ""
                }
            );
            records.push(private_note(inner, &character, text, records.len()));
            edits.stage_hero(inner, index, character, false);
        }
        self.commit_changes(inner, edits, &records, None, true)
    }

    fn rest(&self, actor: &str, kind: RestKind, targets: Vec<RestTarget>) -> R {
        let mut inner = self.lock();
        if inner.active_scene().scene.map_kind == rustforge_protocol::travel::MapKind::World {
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
        let mut clock = inner.campaign_clock(&inner.active_scene().scene.campaign_id)?;
        check_rest_clock(&clock.1, kind, &targets)?;
        advance_rest_clock(&mut clock.1, kind, &targets)?;
        stage_rest(&mut inner, actor, kind, &targets, &mut edits, &mut records)?;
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
) -> Result<Vec<(usize, u8)>, String> {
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
        if kind == RestKind::Short
            && target.dice
                > character
                    .sheet
                    .level
                    .saturating_sub(character.sheet.hp.dice_used)
        {
            return Err(format!(
                "{}: недостаточно костей хитов.",
                hero_name(character)
            ));
        }
        if let Some(picks) = &target.recovery {
            validate_recovery(character, kind, picks)?;
        }
        checked.push((index, target.dice));
    }
    Ok(checked)
}

fn validate_recovery(c: &Character, kind: RestKind, picks: &[u8]) -> R {
    let s = &c.sheet;
    if kind != RestKind::Short || s.resources_spent.contains_key("rest-recovery") {
        return Err("Восстановление уже использовано или недоступно.".into());
    }
    match s.class.as_str() {
        "wizard" if picks.len() == 5 => {
            let mut total = 0u16;
            for (index, &count) in picks.iter().enumerate() {
                if count > s.slots_used[index] {
                    return Err("Выберите только потраченные ячейки.".into());
                }
                total += u16::from(count) * (index as u16 + 1);
            }
            if total == 0 || total > u16::from(s.level.div_ceil(2)) {
                return Err("Проверьте сумму кругов для Магического восстановления.".into());
            }
        }
        "sorcerer" if s.level >= 5 && picks.len() == 1 => {
            let spent = s.resources_spent.get("sorcery").copied().unwrap_or(0);
            if picks[0] == 0 || picks[0] > spent.min(s.level / 2) {
                return Err("Проверьте число единиц чародейства.".into());
            }
        }
        _ => return Err("Герою недоступно это восстановление.".into()),
    }
    Ok(())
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
    for ((index, dice), target) in checked.into_iter().zip(targets) {
        let mut c = inner.hero(index);
        let mut changes = recover(
            &mut c,
            kind,
            dice,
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
        if kind == RestKind::Long
            && inner
                .scenes
                .iter()
                .flat_map(|scene| &scene.tokens)
                .any(|token| {
                    token.character.as_deref() == Some(&c.id)
                        && super::battle::has(token, "exhaustion")
                })
        {
            changes.push_str(" Истощение снято.");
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
        CombatReward {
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
    dice: u8,
    recovery: Option<&[u8]>,
    rng: &mut fastrand::Rng,
    dice_only: bool,
) -> Result<String, String> {
    let d = &character.system.derived;
    let s = &mut character.system.sheet;
    let old_hp = d.hp;
    let old_slots = s.slots_used;
    let old_dice = s.hp.dice_used;
    let mut notes = Vec::new();
    if kind == RestKind::Long {
        s.hp = Default::default();
        s.slots_used.fill(0);
        s.resources_spent
            .retain(|id, _| id != "rest-recovery" && !id.starts_with("initiate:"));
    } else {
        if let Some(counts) = recovery {
            s.resources_spent.insert("rest-recovery".into(), 1);
            if s.class == "wizard" {
                for (spent, count) in s.slots_used.iter_mut().zip(counts) {
                    *spent -= count;
                }
            }
        }
        if dice > 0 {
            let modifier = d.mods[Ability::Con.index()];
            let formula = Formula::parse(&format!("1d{}{modifier:+}", d.hit_die))?;
            let rolls: Vec<_> = (0..dice).map(|_| formula.roll(rng).total.max(1)).collect();
            let healing = rolls.iter().sum::<i32>() as u16;
            s.hp.current = Some(old_hp.saturating_add(healing).min(d.hp_max));
            s.hp.dice_used += dice;
            notes.push(format!(
                "Кости хитов · {} ({}).",
                dice,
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
            .map(|stats| stats.pact_level)
            .filter(|level| *level > 0 && !dice_only)
        {
            s.slots_used[usize::from(pact - 1)] = 0;
        }
    }
    for pool in d.resources.iter().filter(|_| !dice_only) {
        let spent = pool.max - pool.remaining;
        let next = if kind == RestKind::Long {
            0
        } else {
            let regained = if pool.id == "sorcery" {
                recovery.map_or(0, |picks| picks[0])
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
    if old_dice > s.hp.dice_used {
        notes.push(format!("Кости хитов · +{}.", old_dice - s.hp.dice_used));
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
        recover(&mut c, RestKind::Short, 0, Some(&picks), &mut rng, false).unwrap();
        assert_eq!(c.sheet.slots_used[..3], [0, 0, 1]);
        assert!(validate_recovery(&c, RestKind::Short, &[0, 0, 1, 0, 0]).is_err());
        recover(&mut c, RestKind::Long, 0, None, &mut rng, false).unwrap();
        assert_eq!(c.sheet.slots_used, [0; 9]);
        assert!(!c.sheet.resources_spent.contains_key("rest-recovery"));
        c.sheet.class = "sorcerer".into();
        c.sheet.resources_spent.insert("sorcery".into(), 4);
        c.derived = hero::derive(&c.sheet);
        assert!(validate_recovery(&c, RestKind::Short, &[3]).is_err());
        validate_recovery(&c, RestKind::Short, &[2]).unwrap();
        recover(&mut c, RestKind::Short, 0, Some(&[2]), &mut rng, false).unwrap();
        assert_eq!(c.sheet.resources_spent["sorcery"], 2);
    }
}
