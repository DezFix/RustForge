//! Автоматические атаки и области. Клиент выбирает действие и положение,
//! сервер проверяет цели, делает броски и сохраняет результат.

use std::collections::HashSet;
mod ability;
mod blade;
pub(crate) mod class;
mod command;
mod cover;
pub(crate) mod exhaustion;
mod fields;
pub(crate) mod flight;
mod gear;
mod grapple;
mod hand;
mod help;
mod hide;
mod illusions;
mod kinds;
pub(crate) mod legendary;
pub(crate) mod limited;
mod locks;
mod mastery;
mod reaction;
pub(crate) mod ready;
mod resist;
mod standard;
mod terms;
pub(crate) mod turn;
pub(crate) use hand::hand_beside;
pub(crate) use help::{aided, spend_aid};
pub(crate) use hide::{HIDDEN, cunning};
pub(crate) use reaction::{Counter, Resume, provoked};
pub(crate) use resist::Deed;
pub(crate) use standard::STANDARD;
mod recipe;
pub(crate) use recipe::douse_ended;
mod spell_targets;
mod walls;
mod ward;
mod zones;
pub(crate) use class::save::halved;
pub(crate) use kinds::immune_now;
pub(crate) use zones::{carries_area, revives};

/// Состояния, при которых существо недееспособно: концентрация обрывается.
pub(crate) const HELPLESS_STATES: [&str; 5] = [
    "incapacitated",
    "stunned",
    "paralyzed",
    "petrified",
    "unconscious",
];

use crate::casting::area_rule;
use crate::hero;
use crate::rules;
use crate::{
    sheet::Character,
    srd::{Ability, Skill},
};
use rustforge_core::{dice::Formula, vision as geo};
use rustforge_protocol::wiki::AreaShape;
use rustforge_protocol::{
    Audience, ChatBody, ChatEntry, MASTER_ID, RollResult, RollTerm, Token,
    combat::{
        Concentration, HpChange, PlacedArea, RollEffect, StrikeOutcome, TimedEffect, TokenHp,
    },
};

use super::*;
use crate::actions::{AttackChoice, BattleAction, BattleMark, BattleVisual, SheetRoll};
use crate::msg::Dnd5eEvent;

type R<T = ()> = Result<T, String>;

/// Цена заклинания в одно действие: обычное действие хода, но не то, что
/// даёт «Всплеск действий».
const MAGIC: &str = "magic";

pub(crate) struct AttackRule {
    name: String,
    bonus: i32,
    damage: String,
    kind: String,
    /// Добавочный урон другого вида: «плюс 7 (2d6) урона Ядом».
    extra: Vec<(String, String)>,
    ranged: bool,
    range: Option<(u16, u16)>,
    /// «Рукопашная или дальнобойная атака»: дистанция броска. `range` тогда —
    /// досягаемость вблизи, `ranged` — `false`.
    thrown: Option<(u16, u16)>,
    /// Магическое оружие, которое учитывает тип цели.
    arm: Option<&'static crate::arms::Arm>,
    /// Освоенное свойство «Оружейного мастерства».
    mastery: Option<mastery::Mastery>,
    /// Атака из листа героя: по ней срабатывают умения класса.
    own: Option<crate::sheet::Attack>,
}

impl Ctx<'_> {
    /// Потратить ресурс хода участника и выполнить действие. Если действие
    /// не удалось, ресурс возвращается. Вне боя ничего не тратится.
    pub(crate) fn with_cost(
        &self,
        actor: &str,
        token: Option<&str>,
        cost: &str,
        run: impl FnOnce() -> R,
    ) -> R {
        // «Всплеск действий» не даёт действия «Магия».
        let magic = cost == MAGIC;
        let cost = if magic { crate::casting::ACTION } else { cost };
        let cost = if self.reacting.get() && cost == crate::casting::ACTION {
            "reaction"
        } else if !magic
            && cost == crate::casting::ACTION
            && token.is_some_and(|t| class::surging(&self.lock(), t))
        {
            class::deeds::SURGE
        } else {
            cost
        };
        let before = {
            let mut inner = self.lock();
            let (Some(token), Some(combat)) =
                (token, inner.combat.clone().filter(|_| !self.free.get()))
            else {
                drop(inner);
                return run();
            };
            if let Some(wait) = inner.awaiting() {
                return Err(wait.reason.clone());
            }
            // Герой тратит ресурсы хода, даже когда за него действует мастер;
            // мастеру без счёта — только монстры и НПЦ.
            let hero_token = inner
                .token(token)
                .is_some_and(|t| inner.hero_at(t).is_some());
            if actor == MASTER_ID
                && hero_token
                && let Some(res) = combat
                    .budgets
                    .get(token)
                    .and_then(|list| list.iter().find(|r| r.id == cost))
                && res.left == 0
            {
                return Err(format!(
                    "Нет ресурса «{}»: он уже потрачен в этом ходу.",
                    res.label
                ));
            }
            let mut paid = combat.clone();
            if inner.token(token).is_some_and(|t| has(t, "slow")) {
                let other = match cost {
                    "action" => "bonus",
                    "bonus" => "action",
                    "reaction" => return Err("Под замедлением нельзя использовать реакцию.".into()),
                    _ => "",
                };
                if paid
                    .resources(token)
                    .iter()
                    .any(|r| r.id == other && r.left == 0)
                {
                    return Err("Под замедлением доступно действие или бонусное действие.".into());
                }
            }
            // «Коварный удар»: движение, действие или бонусное действие — одно.
            if inner
                .token(token)
                .is_some_and(|t| has(t, class::strike::DAZED))
                && matches!(cost, "action" | "bonus")
            {
                let list = paid.budgets.entry(token.to_owned()).or_default();
                let one = ["action", "bonus", "movement"];
                if list
                    .iter()
                    .any(|r| one.contains(&r.id.as_str()) && r.left < r.max)
                {
                    return Err("После «Коварного удара» — только движение, действие или бонусное действие: одно на выбор.".into());
                }
                for r in list.iter_mut().filter(|r| r.id == "movement") {
                    r.left = 0;
                }
            }
            paid.spend(actor == MASTER_ID, token, cost, 1)?;
            if paid.budgets == combat.budgets {
                drop(inner);
                return run();
            }
            let edits = Changes {
                combat: Some(paid),
                ..Default::default()
            };
            resist::refundable(|| self.commit_battle(&mut inner, edits, &[], None))?;
            combat
        };
        let result = run();
        if result.is_err() {
            let mut inner = self.lock();
            if let Some(mut now) = inner.combat.clone()
                && now.id == before.id
            {
                if let Some(old) = before.budgets.get(token.unwrap_or_default()) {
                    now.budgets
                        .insert(token.unwrap_or_default().to_owned(), old.clone());
                }
                let edits = Changes {
                    combat: Some(now),
                    ..Default::default()
                };
                let _ = self.commit_battle(&mut inner, edits, &[], None);
            }
        }
        result
    }

    /// «Рывок»: тратит действие и добавляет движение на скорость героя.
    pub(crate) fn dash(&self, actor: &str, token: &str) -> R {
        let mut inner = self.lock();
        let (_, t) = inner.battle_source(actor, token)?;
        let mut combat = inner.combat.clone().ok_or("Рывок нужен только в бою.")?;
        if !combat.in_order(token) {
            return Err("Этот токен не участвует в бою.".into());
        }
        if has(&t, "slow")
            && combat
                .resources(token)
                .iter()
                .any(|r| r.id == "bonus" && r.left == 0)
        {
            return Err("Под замедлением уже потрачено бонусное действие.".into());
        }
        let resource = if has(&t, "haste")
            && combat
                .resources(token)
                .iter()
                .any(|r| r.id == "haste" && r.left > 0)
        {
            "haste"
        } else if turn::nimble(&inner, &t)
            || (monster_bonus(&t, "Рывок") || buffs(&t).any(|m| m.quick_dash))
                && combat
                    .resources(token)
                    .iter()
                    .any(|r| r.id == crate::casting::BONUS && r.left > 0)
        {
            crate::casting::BONUS
        } else {
            crate::casting::ACTION
        };
        combat.spend(actor == MASTER_ID, token, resource, 1)?;
        combat.grant(
            token,
            crate::casting::MOVEMENT,
            flight::move_speed(&inner, &t),
        );
        let edits = Changes {
            combat: Some(combat),
            ..Default::default()
        };
        let record = entry(
            &inner,
            actor,
            if inner.player_sees(token) {
                Audience::Public
            } else {
                Audience::Master
            },
            ChatBody::Text {
                text: format!("{} совершает рывок.", t.name),
            },
            0,
        );
        self.commit_battle(&mut inner, edits, &[record], None)
    }

    /// «Сон» (SRD 5.2.1): действие существа в 5 футах от спящего будит его.
    pub(crate) fn shake_awake(&self, actor: &str, source: &str, target: &str) -> R {
        let mut inner = self.lock();
        let (si, t) = inner.battle_source(actor, source)?;
        let ti = inner.scenes[si]
            .tokens
            .iter()
            .position(|x| x.id == target)
            .ok_or("Цель не на этой сцене.")?;
        let goal = inner.scenes[si].tokens[ti].clone();
        if goal.id == t.id {
            return Err("Себя не растолкать.".into());
        }
        let asleep: Vec<_> = goal
            .effects
            .iter()
            .filter(|e| spell_targets::from_sleep(&inner, e))
            .cloned()
            .collect();
        if asleep.is_empty() {
            return Err("Цель не спит от «Сна».".into());
        }
        let grid = inner.scenes[si].scene.grid.clone();
        if !within(&grid, &t, &goal, 5) {
            return Err("Чтобы растолкать, нужно стоять рядом (5 фт).".into());
        }
        let mut edits = Changes::default();
        edits
            .token(&inner, (si, ti))
            .effects
            .retain(|e| !asleep.contains(e));
        let record = entry(
            &inner,
            actor,
            if inner.player_sees(target) {
                Audience::Public
            } else {
                Audience::Master
            },
            ChatBody::Text {
                text: format!("{} расталкивает {}: «Сон» прерван.", t.name, goal.name),
            },
            0,
        );
        self.commit_battle(&mut inner, edits, &[record], None)
    }

    pub(crate) fn battle_act(&self, actor: &str, action: BattleAction) -> R {
        self.battle_at_slot(actor, action, None)
    }

    fn battle_at_slot(&self, actor: &str, action: BattleAction, requested: Option<u8>) -> R {
        let pair = match &action {
            BattleAction::Attack { source, target, .. } => {
                Some((source.clone(), Some(target.clone())))
            }
            BattleAction::Area { source, .. } => Some((source.clone(), None)),
            _ => None,
        };
        let result = self.battle_action(actor, action, requested);
        if result.is_ok()
            && let Some((source, target)) = pair
        {
            self.start_combat_for_attack(&source, target.as_deref());
        }
        result
    }

    /// Герой ударил НПЦ — бой начинается даже при промахе; иначе жителей
    /// деревни можно бить без конца вне инициативы.
    fn start_combat_for_attack(&self, source: &str, target: Option<&str>) {
        let inner = self.lock();
        let Some((si, _)) = inner.find_token(source) else {
            return;
        };
        let scene = inner.scenes[si].scene.id.clone();
        let hero = inner.scenes[si]
            .tokens
            .iter()
            .find(|t| t.id == source)
            .is_some_and(|t| {
                t.character.is_some()
                    || t.system
                        .get::<crate::summons::Summon>(crate::summons::SUMMON)
                        .is_some()
            });
        let npc = target.is_some_and(|id| inner.token(id).is_some_and(|t| t.character.is_none()));
        let active = inner.combat.is_none();
        drop(inner);
        if hero && npc && active {
            let _ = self.host.ensure_combat(&scene, None);
        }
    }

    fn battle_action(&self, actor: &str, action: BattleAction, requested: Option<u8>) -> R {
        match action {
            BattleAction::Attack {
                source,
                target,
                attack: AttackChoice::Monster(name),
            } => {
                let cost = self.creature_cost(&source);
                self.with_cost(actor, Some(&source), cost, || {
                    let save = {
                        let w = self.lock();
                        w.token(&source)
                            .is_some_and(|t| ability::save_rule(&w, t, &name).is_some())
                    };
                    if save {
                        let aim = ability::Aim::Target(&target);
                        self.creature_ability(actor, &source, &name, aim)
                    } else {
                        let attack = AttackChoice::Monster(name);
                        self.strike(actor, &source, &target, attack, None, None)
                    }
                })?;
                if cost == crate::casting::ACTION {
                    self.open_multiattack(&source);
                }
                Ok(())
            }
            BattleAction::Ability {
                source,
                name,
                placement,
                preview,
            } => {
                let aim = ability::Aim::Area { placement, preview };
                if preview.is_some() {
                    return self.creature_ability(actor, &source, &name, aim);
                }
                let cost = self.creature_cost(&source);
                self.with_cost(actor, Some(&source), cost, || {
                    self.creature_ability(actor, &source, &name, aim)
                })?;
                if cost == crate::casting::ACTION {
                    self.open_multiattack(&source);
                }
                Ok(())
            }
            BattleAction::Attack {
                source,
                target,
                attack,
            } => {
                let cost = match &attack {
                    AttackChoice::Spell(id) if recall(&self.lock(), &source, id).is_some() => {
                        crate::casting::BONUS
                    }
                    AttackChoice::Spell(id) => self.spell_price(&source, id)?,
                    _ => self.weapon_cost(&source, &target, &attack)?,
                };
                let opens = cost == crate::casting::ACTION
                    && matches!(attack, AttackChoice::Weapon(_) | AttackChoice::Unarmed(_));
                class::strike::flurry(cost == class::strike::FLURRY, || {
                    self.with_cost(actor, Some(&source), cost, || match &attack {
                        AttackChoice::Unarmed(what) => self.unarmed(actor, &source, &target, what),
                        _ => self.strike(actor, &source, &target, attack, requested, None),
                    })
                })?;
                if opens {
                    self.open_extra_attacks(&source);
                    self.open_multiattack(&source);
                }
                Ok(())
            }
            BattleAction::Declare { source, spell } if actor == MASTER_ID => {
                self.declare(actor, &source, &spell)
            }
            BattleAction::ApplyHit { entry } => self.apply_strike(actor, entry),
            BattleAction::Escape { token } => self.escape(actor, &token),
            BattleAction::Release { token, target } => self.release(actor, &token, &target),
            BattleAction::Help {
                token,
                target,
                skill,
            } => self.help(actor, &token, &target, skill),
            BattleAction::Ready { token, what, when } => self.prepare(actor, &token, what, when),
            BattleAction::Fire { token, target } => self.fire(actor, &token, target.as_deref()),
            BattleAction::EndMove { token } => {
                if self.end_legendary(actor, &token)? {
                    return Ok(());
                }
                self.end_move(actor, &token)
            }
            BattleAction::Legendary {
                token,
                name,
                placement,
                preview: Some(request),
                ..
            } => {
                let act = legendary::Act {
                    name,
                    placement,
                    ..Default::default()
                };
                self.preview_legendary(actor, &token, &act, request)
            }
            BattleAction::LegendaryStrike {
                token,
                target,
                attack,
            } => self.legendary_strike(actor, &token, &target, &attack),
            BattleAction::Lair { token, on } if actor == MASTER_ID => self.set_lair(&token, on),
            BattleAction::Dash { token } => self.dash(actor, &token),
            BattleAction::Disengage { token } => self.disengage(actor, &token),
            BattleAction::Standard { token, what } => self.standard_action(actor, &token, &what),
            BattleAction::Area {
                source,
                spell,
                placement,
            } => {
                let cost = self.spell_price(&source, &spell)?;
                self.with_cost(actor, Some(&source), cost, || {
                    self.cast_area(actor, &source, &spell, placement, None, requested, false)
                })
            }
            BattleAction::MoveImage { source, key, x, y } => {
                self.with_cost(actor, Some(&source), crate::casting::ACTION, || {
                    self.move_image(actor, &source, &key, (x, y))
                })
            }
            BattleAction::PreviewArea {
                source,
                spell,
                placement,
                request,
            } => match spell.strip_prefix("feat:") {
                Some(id) => self.preview_feat(actor, &source, id, placement, request),
                None => self.cast_area(
                    actor,
                    &source,
                    &spell,
                    placement,
                    Some(request),
                    None,
                    false,
                ),
            },
            BattleAction::Effect {
                token,
                condition,
                rounds,
            } if actor == MASTER_ID => {
                // Снять можно любой эффект, кроме образов и превращений:
                // их держит заклинание.
                let known = if rounds == 0 {
                    !condition.starts_with("image:") && !condition.starts_with("polymorph:")
                } else {
                    is_state(&condition)
                        || condition == "shield"
                        || spell_targets::grantable(&condition)
                };
                if !known {
                    return Err("Неизвестный эффект.".into());
                }
                let mut inner = self.lock();
                let pos = inner.find_token(&token).ok_or("Такого токена нет.")?;
                let s = &inner.scenes[pos.0];
                let mut next = Changes::default();
                let changed = next.token(&inner, pos);
                changed
                    .effects
                    .retain(|e| e.condition != condition || (rounds > 0 && e.source.is_some()));
                if rounds > 0 {
                    let combat = inner
                        .combat
                        .as_ref()
                        .filter(|c| c.in_order(&changed.id) || c.scene_id == s.scene.id)
                        .ok_or("Сначала начните бой.")?;
                    changed.effects.push(TimedEffect {
                        condition,
                        until_round: combat.round.saturating_add(u32::from(rounds.min(600))),
                        source: None,
                        drops_temp_hp: false,
                        spell: None,
                        circle: 0,
                    });
                }
                self.commit_battle(&mut inner, next, &[], None)
            }
            BattleAction::Exhaustion { token, level } if actor == MASTER_ID => {
                self.exhaust(&token, level)
            }
            BattleAction::SetUses {
                token,
                ability,
                left,
            } if actor == MASTER_ID => self.set_uses(&token, &ability, left),
            BattleAction::EndConcentration { token } => {
                let mut inner = self.lock();
                let pos = inner.find_token(&token).ok_or("Такого токена нет.")?;
                let t = &inner.scenes[pos.0].tokens[pos.1];
                if !inner.controls_token(actor, t) {
                    return Err("Это не ваш токен.".into());
                }
                let mut edits = Changes::default();
                edits.break_concentration(&inner, pos);
                self.commit_battle(&mut inner, edits, &[], None)
            }
            _ => Err("Это может только мастер.".into()),
        }
    }

    fn strike(
        &self,
        actor: &str,
        source: &str,
        target: &str,
        attack: AttackChoice,
        requested: Option<u8>,
        split: Option<&[String]>,
    ) -> R {
        let mut inner = self.lock();
        let (si, caster) = inner.battle_source(actor, source)?;
        let sd = &inner.scenes[si];
        let t = sd
            .tokens
            .iter()
            .find(|t| t.id == target)
            .filter(|t| actor == MASTER_ID || inner.player_sees(&t.id))
            .cloned()
            .ok_or("Цель недоступна.")?;
        if has(&t, class::strike::HURLED) {
            return Err("Этого существа сейчас нет на поле боя.".into());
        }
        if ward::sealed(&caster, &t) {
            return Err(SEALED_OFF.into());
        }
        if ward::harmless(&caster) {
            return Err(MIST.into());
        }
        let recalled = match &attack {
            AttackChoice::Spell(id) => recall(&inner, &caster.id, id),
            _ => None,
        };
        let slot = match &attack {
            AttackChoice::Spell(_) if recalled.is_some() => None,
            AttackChoice::Spell(id) => cast_slot(&inner, &caster, id, requested)?,
            _ => None,
        };
        let spell = match &attack {
            AttackChoice::Spell(id) => rules::spell(id),
            _ => None,
        };
        if let AttackChoice::Monster(name) = &attack {
            limited::check(&caster, name)?;
        }
        let weapon = matches!(
            &attack,
            AttackChoice::Weapon(_) | AttackChoice::Offhand(_) | AttackChoice::Cleave(_)
        );
        let choice = attack.clone();
        let favor = weapon && has(&caster, "divine-favor");
        let mut rule = inner.attack_rule(&caster, attack)?;
        let hero = inner
            .hero_on(&caster)
            .filter(|_| beast_form(&caster).is_none());
        let _arts = spell
            .zip(hero.as_ref())
            .map(|(sp, h)| class::spells::begin(&caster, h, sp, slot.map(|s| s.1).or(recalled)));
        if let Some(h) = &hero {
            class::strike::prepare(&caster, h, &mut rule);
            if let Some((sp, (near, far))) = spell.zip(rule.range) {
                let reach = |feet| class::spells::reach(&caster, h, sp, feet);
                rule.range = Some((reach(near), reach(far)));
            }
        }
        let spell_kind = class::spells::kind(&rule.kind);
        if spell.is_some() {
            rule.kind = spell_kind;
        }
        let mut rays = 1;
        if let Some(sp) = spell
            && let Some(hero) = inner.hero_on(&caster)
        {
            rays = match sp.id.as_str() {
                "scorching-ray" => slot.map_or(sp.level, |s| s.1) + 1,
                "eldritch-blast" => {
                    1 + [5, 11, 17]
                        .into_iter()
                        .filter(|&l| hero.sheet.level >= l)
                        .count() as u8
                }
                _ => 1,
            };
            rule.damage =
                crate::casting::spell_formula(sp, hero.sheet.level, slot.map(|s| s.1).or(recalled))
                    .ok_or("Нет формулы заклинания.")?;
            if matches!(
                sp.id.as_str(),
                "spiritual-weapon" | "flame-blade" | "arcane-sword" | "conjure-fey"
            ) && let Some(stats) = &hero.system.stats(&sp.id)
            {
                let modifier = hero.derived.mods[stats.ability.index()];
                if modifier != 0 {
                    rule.damage.push_str(&format!("{modifier:+}"));
                }
            }
        }
        let grid = sd.scene.grid.clone();
        let from = center(&grid, &caster);
        let to = center(&grid, &t);
        let out_of = |range: Option<(u16, u16)>| {
            range.is_some_and(|(_, max)| !within(&grid, &caster, &t, max))
        };
        // «Рукопашная или дальнобойная»: не достаёт рукой — бьёт издалека
        // по правилам дальнобойной атаки.
        if rule.thrown.is_some() && out_of(rule.range) {
            (rule.range, rule.ranged) = (rule.thrown, true);
        }
        if out_of(rule.range) {
            return Err("Цель вне досягаемости этой атаки.".into());
        }
        let obstruction =
            geo::first_obstruction(from, to, &segs(&sd.walls, |b| b.sight || b.movement));
        let mut targets = Vec::new();
        if let Some(fraction) = obstruction {
            let point = [
                from.0 + fraction * (to.0 - from.0),
                from.1 + fraction * (to.1 - from.1),
            ];
            let scene_id = sd.scene.id.clone();
            let public = !sd.scene.lighting.fog
                && !sd.scene.lighting.vision
                && inner.player_sees(source)
                && inner.player_sees(target);
            self.send(Outbound::to(
                if public {
                    Visibility::All
                } else {
                    Visibility::Master
                },
                Dnd5eEvent::BattleVisual {
                    scene_id: scene_id.clone(),
                    visual: BattleVisual {
                        from: [from.0, from.1],
                        to: point,
                        area: None,
                        marks: Vec::new(),
                        blocked: true,
                    },
                }
                .into(),
            ));
            return Err("Путь атаки перекрыт преградой.".into());
        }
        if let Some(ids) = split {
            if ids.len() != usize::from(rays) {
                return Err("Распределите все лучи.".into());
            }
            for id in ids {
                let goal = sd
                    .tokens
                    .iter()
                    .find(|t| &t.id == id && (actor == MASTER_ID || inner.player_sees(id)))
                    .ok_or("Цель недоступна.")?;
                let point = center(&grid, goal);
                if rule
                    .range
                    .is_some_and(|(_, max)| !within(&grid, &caster, goal, max))
                    || geo::blocked(from, point, &segs(&sd.walls, |b| b.sight || b.movement))
                {
                    return Err("Одна из целей недоступна.".into());
                }
                targets.push(goal.clone());
            }
        } else {
            targets.extend(std::iter::repeat_n(t, usize::from(rays)));
        }
        if let Some(sp) = spell
            && self.slow_failure(&mut inner, actor, &caster, sp, slot)?
        {
            return Ok(());
        }
        let off_turn = !self.reacting.get() && off_turn(&inner, source);
        let mut edits = Changes::default();
        let mut records = Vec::new();
        let mut shot = None;
        if let Some(own) = &rule.own
            && let Some(ammo) = own.ammo.as_deref()
        {
            let one = gear::shoot(&inner, &mut edits, &caster, ammo, own.load.as_deref())?;
            if own.signal {
                let text = format!(
                    "{} пускает: {}. Свист слышно за 600 футов.",
                    caster.name,
                    one.name.to_lowercase()
                );
                let record = entry(&inner, actor, Audience::Public, ChatBody::Text { text }, 0);
                hide::unhide(&inner, &mut edits, &caster);
                return self.commit_battle(&mut inner, edits, &[record], None);
            }
            shot = Some(one);
        }
        spell_targets::reveal(&inner, &mut edits, &caster);
        hide::unhide(&inner, &mut edits, &caster);
        if let Some(sp) = spell {
            start_concentration(&inner, &mut edits, source, sp, slot.map(|s| s.1));
        }
        let mut visuals = Vec::new();
        let circle = slot.map(|s| s.1).or(recalled);
        // «Луч слабости»: атаки Силой с помехой.
        let weak = strong_blow(&caster, &rule) && buffs(&caster).any(|m| m.weak_attacks);
        let pressed = rule.ranged && crowded(&inner, si, &caster);
        let own_kind = kinds::creature_type(&inner, &caster);
        for t in targets {
            let to = center(&grid, &t);
            if let Some(sp) = spell
                && ward::globed(&inner, &caster, &t, circle.unwrap_or(sp.level))
            {
                let text = format!("{} · «{}» гаснет о «Сферу неуязвимости»", t.name, sp.name);
                let audience = if inner.player_sees(&t.id) {
                    Audience::Public
                } else {
                    Audience::Master
                };
                records.push(kinds::note(&inner, audience, text, records.len()));
                continue;
            }
            let t = cover::sheltered(&inner, si, cover::From::Creature(&caster), &t);
            if let Some((text, lost)) = sanctuary(&mut inner, &caster, &t)? {
                let audience = if inner.player_sees(&t.id) {
                    Audience::Public
                } else {
                    Audience::Master
                };
                let e = entry(
                    &inner,
                    MASTER_ID,
                    audience,
                    ChatBody::Text { text },
                    records.len() as u32,
                );
                records.push(e);
                if lost {
                    continue;
                }
            }
            let worn = gear::of(&inner, &t).unwrap_or_default();
            let _arrow = gear::arrow(rule.ranged && spell.is_none());
            let ac = inner.armor(&t)
                + if rule.ranged {
                    i32::from(worn.ranged_ac)
                } else {
                    0
                };
            let foe = kinds::creature_type(&inner, &t);
            // «Булава крушения»: против конструкта бонус +3 вместо +1.
            let smiting = if rule.arm.is_some_and(|a| a.id == "mace-of-smiting")
                && foe == Some(crate::creature::CreatureType::Construct)
            {
                2
            } else {
                0
            };
            let near = within(&grid, &caster, &t, 5);
            // Истинное и слепое зрение: невидимость не прячет ни цель, ни бьющего.
            let special_sight = gear::sees_through(&inner, si, &caster, &t);
            let plain = |t: &Token, seen: bool| {
                let mut t = t.clone();
                if seen {
                    t.conditions.retain(|c| c != "invisible");
                    t.effects.retain(|e| e.condition != "invisible");
                }
                t
            };
            let noticed = gear::sees_through(&inner, si, &t, &caster);
            let (adv, dis) = attack_edges(
                &plain(&caster, noticed),
                own_kind,
                &plain(&t, special_sight),
                near,
                pressed,
            );
            let (up, down) = gear::edges(&inner, &caster, &t, spell.is_some());
            let (adv, dis) = (adv || up, dis || down);
            let dis = dis
                || weak
                || (has(&t, "blur") && !special_sight)
                || rule
                    .range
                    .is_some_and(|(normal, _)| !within(&grid, &caster, &t, normal));
            let (adv, dis) = class::strike::edges(
                &inner,
                &caster,
                hero.as_ref(),
                &rule,
                spell,
                &t,
                near,
                (adv, dis),
            );
            let mut roll = roll_d20(
                &mut inner,
                rule.bonus + smiting + class::strike::sundered(&caster, &t)
                    - exhaustion::penalty(&caster),
                adv,
                dis,
                &caster,
            )?;
            class::lucky(&mut inner, &caster, &mut roll)?;
            let blow = class::strike::Blow {
                caster: &caster,
                hero: hero.as_ref(),
                rule: &rule,
                spell,
                up: adv && !dis,
                down: dis && !adv,
            };
            let prowess =
                hero.is_some() && class::strike::rescue(&mut inner, &blow, &t, ac, &mut roll)?;
            let natural = kept(&roll);
            let critical = natural >= class::strike::threshold(&blow)
                || (near
                    && has_any(&t, &["paralyzed", "unconscious"])
                    && natural != 1
                    && roll.total >= ac);
            let mut hit = prowess || critical || (natural != 1 && roll.total >= ac);
            let mut duplicate = false;
            if hit
                && !special_sight
                && !has(&caster, "blinded")
                && let Some(pos) = inner.find_token(&t.id)
                && let Some(copies) = edits
                    .tokens
                    .get(&pos)
                    .unwrap_or(&t)
                    .effects
                    .iter()
                    .find_map(|e| {
                        e.condition
                            .strip_prefix("mirror-image-")
                            .and_then(|n| n.parse::<u8>().ok())
                            .filter(|n| (1..=3).contains(n))
                    })
            {
                let die = Formula::parse("1d6")?;
                for _ in 0..copies {
                    duplicate |= die.roll(&mut inner.rng).total >= 3;
                }
                if duplicate {
                    hit = false;
                    edits.token(&inner, pos).effects.retain_mut(|e| {
                        if !e.condition.starts_with("mirror-image-") {
                            return true;
                        }
                        e.condition = format!("mirror-image-{}", copies - 1);
                        copies > 1
                    });
                }
            }
            // «Адамантиновый доспех»: критическое попадание — обычное.
            let critical = critical && hit && !worn.no_crits;
            let deflected = !hit && natural != 1 && has(&t, "shield") && roll.total >= ac - 5;
            let acid_miss = !hit
                && !duplicate
                && spell.is_some_and(|s| {
                    s.id == "acid-arrow" || (s.level == 0 && class::spells::potent())
                });
            let mut reports = Vec::new();
            let mut damage = if hit || acid_miss {
                let base = if spell.is_some() {
                    let (dice, kind) = (rule.damage.as_str(), rule.kind.as_str());
                    class::spells::damage(&mut inner, dice, kind, critical)?.total
                } else {
                    let formula = Formula::parse(&rule.damage)?;
                    class::strike::weapon_dice(&mut inner, &mut edits, &blow, &formula, critical)
                } + smiting;
                let twice = spell.is_none() && blessed_blow(&caster, &t, &rule.kind);
                let dealt = adjust_damage(
                    &inner,
                    &t,
                    (base / if acid_miss { 2 } else { 1 }).clamp(0, i32::from(u16::MAX)) as u16,
                    &rule.kind,
                );
                Some(dealt.saturating_mul(if twice { 2 } else { 1 }))
            } else {
                None
            };
            // «Задевание»: промах всё равно ранит на модификатор характеристики.
            let grazed =
                !hit && damage.is_none() && mastery::graze(rule.mastery.as_ref()).is_some();
            if grazed && let Some(n) = mastery::graze(rule.mastery.as_ref()) {
                damage = Some(adjust_damage(&inner, &t, n, &rule.kind));
            }
            mastery::spend_marks(&inner, &mut edits, &caster, &t);
            class::strike::spend(&inner, &mut edits, &blow, &t, prowess);
            let riders = if hit {
                class::strike::riders(&mut inner, &mut edits, si, &blow, &t)?
            } else {
                if !duplicate {
                    class::strike::missed(&inner, &mut edits, &blow, &t);
                }
                Default::default()
            };
            let public = inner.watched(&inner.scenes[si].scene.id)
                && inner.player_sees(source)
                && inner.player_sees(&t.id);
            let audience = if public {
                Audience::Public
            } else {
                Audience::Master
            };
            let mut drained = 0;
            if hit && let Some(amount) = &mut damage {
                let bane = rule.arm.map_or_else(Vec::new, |arm| {
                    kinds::arm_damage(arm, foe, natural, rule.ranged, &rule.kind)
                });
                for (formula, kind) in rule.extra.iter().chain(&bane).chain(&riders.dice) {
                    let formula = Formula::parse(formula)?;
                    let mut extra = formula.roll(&mut inner.rng).total;
                    if critical {
                        extra += dice_total(&formula.roll(&mut inner.rng));
                    }
                    let dealt = adjust_damage(&inner, &t, extra.max(0) as u16, kind);
                    if rule.arm.is_some_and(|a| a.id == "sword-of-life-stealing") {
                        drained += dealt;
                    }
                    *amount = amount.saturating_add(dealt);
                }
                if favor && rule.name != UNARMED {
                    let extra = Formula::parse(if critical { "2d4" } else { "1d4" })?
                        .roll(&mut inner.rng)
                        .total as u16;
                    *amount = amount.saturating_add(adjust_damage(&inner, &t, extra, "излучен"));
                }
                // Баффы конструктора магии: лишние кости урона оружием.
                if spell.is_none() {
                    for m in buffs(&caster).filter(|m| !m.weapon_dice.is_empty()) {
                        let mut extra = Formula::parse(&m.weapon_dice)?.roll(&mut inner.rng).total;
                        if critical {
                            extra += Formula::parse(&m.weapon_dice)?.roll(&mut inner.rng).total;
                        }
                        let kind = if m.weapon_kind.is_empty() {
                            rule.kind.as_str()
                        } else {
                            m.weapon_kind.as_str()
                        };
                        *amount = amount.saturating_add(adjust_damage(
                            &inner,
                            &t,
                            extra.max(0) as u16,
                            kind,
                        ));
                    }
                }
                for (mark, kind) in [("hunters-mark", "силов"), ("hex", "некрот")] {
                    if t.effects
                        .iter()
                        .any(|e| e.condition == mark && e.source.as_deref() == Some(source))
                    {
                        let die = if mark == "hex" {
                            "1d6"
                        } else {
                            class::strike::mark_die(&blow)
                        };
                        let die = Formula::parse(die)?;
                        let mut bonus = die.roll(&mut inner.rng).total;
                        if critical {
                            bonus += die.roll(&mut inner.rng).total;
                        }
                        *amount =
                            amount.saturating_add(adjust_damage(&inner, &t, bonus as u16, kind));
                    }
                }
            }
            // «Луч слабости» и «Уменьшение»: удар слабее.
            if hit && let Some(amount) = &mut damage {
                for m in buffs(&caster) {
                    if !m.damage_minus.is_empty() {
                        let n = Formula::parse(&m.damage_minus)?.roll(&mut inner.rng).total;
                        *amount = amount.saturating_sub(n.max(0) as u16);
                    }
                    if spell.is_none() && !m.weapon_minus.is_empty() && *amount > 1 {
                        let n = Formula::parse(&m.weapon_minus)?.roll(&mut inner.rng).total;
                        *amount = amount.saturating_sub(n.max(0) as u16).max(1);
                    }
                }
            }
            // Чем смягчит удар сама цель и барды рядом с ней.
            if hit && let Some(amount) = &mut damage {
                let stands = class::strike::parry(
                    &mut inner,
                    &mut edits,
                    &mut reports,
                    si,
                    &blow,
                    &t,
                    &mut roll,
                    critical,
                    amount,
                    ac,
                )?;
                if !stands {
                    (hit, damage) = (false, None);
                }
            }
            if hit {
                class::strike::wary(&inner, &mut edits, &caster, &t);
                if let Some(one) = &shot {
                    gear::struck(&inner, &mut edits, &caster, one);
                }
            }
            let asked = public
                && hit
                && rays == 1
                && t.id != source
                && !matches!(spell.map(|s| s.id.as_str()), Some("vampiric-touch"));
            let shield = asked && reaction::can_shield(&inner, &t);
            let dodge = asked
                && damage.is_some_and(|n| n > 0)
                && reaction::can_dodge(&inner, si, &t, &caster);
            let pending = shield || dodge;
            let applied = !pending && damage.is_some() && t.hp().is_some_and(|hp| hp.max > 0);
            if let Some(amount) = damage.filter(|amount| applied && *amount > 0) {
                let pos = inner
                    .find_token(&t.id)
                    .expect("цель найдена под блокировкой");
                edits.apply_hp(
                    &mut inner,
                    pos,
                    HpChange::Damage(amount),
                    critical,
                    &mut reports,
                )?;
            }
            if applied
                && hit
                && let Some(arm) = rule.arm
            {
                kinds::arm_after(
                    &mut inner,
                    &mut edits,
                    &mut reports,
                    arm,
                    &caster,
                    &t,
                    natural,
                    &audience,
                )?;
            }
            // «Меч похищения жизни»: временные хиты, равные этому урону.
            if drained > 0
                && let Some(pos) = inner.find_token(source)
                && edits
                    .token(&inner, pos)
                    .hp()
                    .is_some_and(|hp| hp.temp < drained)
            {
                edits.apply_hp(
                    &mut inner,
                    pos,
                    HpChange::SetTemp(drained),
                    false,
                    &mut reports,
                )?;
            }
            if applied
                && hit
                && let Some(m) = &rule.mastery
            {
                let damaged = damage.is_some_and(|n| n > 0);
                mastery::after_hit(
                    &mut inner,
                    &mut edits,
                    &mut reports,
                    m,
                    &caster,
                    &t,
                    damaged,
                    &audience,
                )?;
            }
            if hit && !pending {
                class::strike::after(
                    &mut inner,
                    &mut edits,
                    &mut reports,
                    &blow,
                    &t,
                    &riders,
                    critical,
                )?;
            }
            if hit && !rule.ranged {
                kinds::aura_blinds(&mut inner, &mut edits, &mut reports, &caster, &t, &audience)?;
            }
            if spell.is_some_and(|s| s.id == "vampiric-touch")
                && let Some(n) = damage.filter(|n| *n >= 2)
                && let Some(pos) = inner.find_token(source)
            {
                edits.apply_hp(&mut inner, pos, HpChange::Heal(n / 2), false, &mut reports)?;
            }
            let reason = if grazed {
                Some("Задевание · урон при промахе".into())
            } else if duplicate {
                Some("Удар уничтожил иллюзорную копию".into())
            } else if acid_miss && spell.is_some_and(|s| s.level == 0) {
                Some("Мощный заговор: при промахе половина урона".into())
            } else if acid_miss {
                Some("Кислотные брызги при промахе · половина начального урона".into())
            } else if hit && let Some(names) = riders.note() {
                Some(names)
            } else if deflected {
                Some("Отражено магическим щитом".into())
            } else if !hit && natural != 1 && cover(&t) > 0 && roll.total >= ac - cover(&t) {
                Some("Цель защищена укрытием".into())
            } else {
                sheet_modifier(&caster, &SheetRoll::SpellAttack, "1d20").map(|(_, reason)| reason)
            };
            // Мастер может провести атаку не в ход существа — в окне и в
            // хронике это видно; реакции идут без пометки.
            let reason = match self.remark.borrow().clone() {
                Some(remark) => {
                    Some(reason.map_or_else(|| remark.clone(), |r| format!("{remark} · {r}")))
                }
                None => reason,
            };
            let reason = if off_turn {
                Some(reason.map_or_else(|| "Вне хода".into(), |r| format!("Вне хода · {r}")))
            } else {
                reason
            };
            let roll_total = roll.total;
            let outcome = StrikeOutcome {
                scene_id: inner.scenes[si].scene.id.clone(),
                source: source.into(),
                target: t.id.clone(),
                label: format!("{} → {} · {}", caster.name, t.name, rule.name),
                roll,
                hit,
                critical,
                damage,
                applied,
                reason,
            };
            let scene_id = outcome.scene_id.clone();
            let mut entry = entry(
                &inner,
                if public { actor } else { MASTER_ID },
                audience,
                ChatBody::Strike {
                    outcome: Box::new(outcome),
                },
                records.len() as u32,
            );
            if pending && let Some(c) = &inner.combat {
                let wait = reaction::ask(&mut entry, &t, &caster.name, shield, dodge);
                edits.combat.get_or_insert_with(|| c.clone()).waiting = Some(wait);
            }
            records.push(entry);
            // Цель скрыта от игроков, а атакующий виден: игрок видит свой
            // бросок и итог, но не имя и параметры цели.
            if !public && inner.watched(&inner.scenes[si].scene.id) && inner.player_sees(source) {
                let text = format!(
                    "{} · {}: бросок {} — {}",
                    caster.name,
                    rule.name,
                    roll_total,
                    if critical {
                        "критическое попадание"
                    } else if hit {
                        "попадание"
                    } else {
                        "промах"
                    }
                );
                let shown = super::entry(
                    &inner,
                    actor,
                    Audience::Public,
                    ChatBody::Text { text },
                    records.len() as u32,
                );
                records.push(shown);
            }
            for mut report in reports {
                report.id = inner.next_chat.saturating_add(records.len() as u32);
                records.push(report);
            }
            visuals.push(Outbound::to(
                if public {
                    Visibility::All
                } else {
                    Visibility::Master
                },
                Dnd5eEvent::BattleVisual {
                    scene_id,
                    visual: BattleVisual {
                        from: [from.0, from.1],
                        to: [to.0, to.1],
                        area: None,
                        blocked: deflected,
                        marks: vec![BattleMark {
                            point: [to.0, to.1],
                            hit,
                        }],
                    },
                }
                .into(),
            ));
        }
        if let Some(sp) = spell {
            pay_spell(&inner, &mut edits, &caster, sp, slot);
        }
        if let AttackChoice::Monster(name) = &choice {
            limited::spend(&inner, &mut edits, source, name);
        }
        turn::after_strike(&inner, &mut edits, &caster, &choice, target);
        self.commit_battle(&mut inner, edits, &records, None)?;
        for visual in visuals {
            self.send(visual);
        }
        Ok(())
    }

    fn apply_strike(&self, actor: &str, id: u32) -> R {
        let mut inner = self.lock();
        let mut entry = inner
            .chat
            .iter()
            .find(|e| e.id == id)
            .cloned()
            .ok_or("Бросок уже далеко в летописи.")?;
        let ChatBody::Strike { outcome } = &mut entry.body else {
            return Err("Это не автоматическая атака.".into());
        };
        // Применяет автор броска или тот, кто сейчас управляет источником:
        // мастер мог провести атаку за героя и вернуть управление владельцу.
        if actor != MASTER_ID
            && inner
                .token(&outcome.source)
                .is_some_and(|token| !inner.controls_token(actor, token))
        {
            return Err("Вы больше не управляете источником атаки.".into());
        }
        if entry.buttons.iter().any(|b| b.id.starts_with("react-")) {
            return Err("Дождитесь реакции цели.".into());
        }
        if outcome.applied {
            return Err("Урон уже применён.".into());
        }
        let amount = outcome.damage.ok_or("При промахе урона нет.")?;
        let pos = inner
            .find_token(&outcome.target)
            .filter(|(si, _)| inner.scenes[*si].scene.id == outcome.scene_id)
            .ok_or("Цели больше нет на сцене.")?;
        if actor != MASTER_ID && !inner.player_sees(&outcome.target) {
            return Err("Цель недоступна.".into());
        }
        let mut edits = Changes::default();
        let mut reports = Vec::new();
        edits.apply_hp(
            &mut inner,
            pos,
            HpChange::Damage(amount),
            outcome.critical,
            &mut reports,
        )?;
        outcome.applied = true;
        entry.buttons = card_buttons(&entry.body);
        self.commit_battle(&mut inner, edits, &reports, Some(entry))
    }

    /// Кнопка под броском урона или лечения: сумму берёт сервер из броска.
    pub(crate) fn chat_button(
        &self,
        actor: &str,
        entry: &ChatEntry,
        button: &str,
        tokens: &[String],
    ) -> R<Option<Resume>> {
        if button.starts_with(super::economy::CRAFT) {
            self.craft_button(actor, entry, button)?;
            return Ok(None);
        }
        if button.starts_with("react-") {
            return self.react_button(actor, entry.id, button);
        }
        self.judge(Deed::Button {
            actor: actor.into(),
            entry: entry.id,
            button: button.into(),
            tokens: tokens.to_vec(),
        })
    }

    fn card_button(&self, actor: &str, entry: &ChatEntry, button: &str, tokens: &[String]) -> R {
        if button.starts_with("study:") || button.starts_with("dispel:") {
            return self.image_button(actor, entry, button, tokens);
        }
        if button.starts_with("spell-") {
            if actor != MASTER_ID {
                return Err("Карточкой управляет мастер.".into());
            }
            let mut w = self.lock();
            let mut card = w
                .chat
                .iter()
                .find(|c| c.id == entry.id && c.buttons.iter().any(|b| b.id == button))
                .cloned()
                .ok_or("Карточка уже изменилась.")?;
            let mut reports = Vec::new();
            if let Some(left) = button
                .strip_prefix("spell-question:")
                .and_then(|s| s.parse::<u8>().ok())
            {
                if left > 1 {
                    let b = card.buttons.iter_mut().find(|b| b.id == button).unwrap();
                    b.id = format!("spell-question:{}", left - 1);
                    b.label = format!("Учесть вопрос · осталось {}", left - 1);
                } else {
                    card.buttons
                        .retain(|b| !b.id.starts_with("spell-question:"));
                    if let ChatBody::Text { text } = &mut card.body {
                        text.push_str(" · Вопросы исчерпаны");
                    }
                }
            } else if button == "spell-close" {
                card.buttons.retain(|b| b.id.starts_with("spell-rules:"));
                if let ChatBody::Text { text } = &mut card.body {
                    text.push_str(" · Решено мастером");
                }
            } else if let Some(spec) = button.strip_prefix("spell-save:") {
                let (id, dc) = spec.split_once(':').ok_or("Нет СЛ.")?;
                let dc = dc.parse::<u8>().map_err(|_| "Нет СЛ.")?;
                let sp = rules::spell(id).ok_or("Нет заклинания.")?;
                let t = tokens
                    .first()
                    .and_then(|id| w.token(id))
                    .cloned()
                    .ok_or("Выберите цель.")?;
                let ability = sp.save.ok_or("Нет спасброска.")?;
                let (passed, n) = gear::spell_save(&mut w, &t, ability, dc)?;
                let value = n.map_or("автоматически".into(), |v| v.to_string());
                let result = if passed { "успех" } else { "провал" };
                reports.push(rustforge_system_api::entry(
                    &w,
                    actor,
                    Audience::Master,
                    ChatBody::Text {
                        text: format!(
                            "{} · {} · спасбросок {value} против СЛ {dc} · {result}",
                            sp.name, t.name
                        ),
                    },
                    0,
                ));
            } else {
                return Err("Откройте описание в летописи.".into());
            }
            return self.commit_battle(&mut w, Changes::default(), &reports, Some(card));
        }
        if button == "applyHit" {
            return self.apply_strike(actor, entry.id);
        }
        let ChatBody::Roll {
            roll,
            effect: Some(effect),
            label,
        } = &entry.body
        else {
            return Err("Эта кнопка больше не работает.".into());
        };
        let base = roll.total.max(0) as u32;
        let (amount, heal) = match (button, effect) {
            ("apply", RollEffect::Damage) => (base, false),
            ("half", RollEffect::Damage) => (base / 2, false),
            ("double", RollEffect::Damage) => (base * 2, false),
            ("heal", RollEffect::Healing) => (base, true),
            _ => return Err("Эта кнопка больше не работает.".into()),
        };
        let amount = amount.min(u32::from(u16::MAX)) as u16;
        // Подпись тайного броска (скрытый монстр) в открытую запись не попадает.
        let what = if entry.audience == Audience::Public {
            label.clone().unwrap_or_default()
        } else {
            String::new()
        };
        for id in tokens {
            let mut inner = self.lock();
            let Some(t) = inner.token(id).cloned() else {
                continue;
            };
            let change = if heal {
                HpChange::Heal(amount)
            } else {
                HpChange::Damage(amount)
            };
            self.resolve_hp_locked(&mut inner, id, change, false)?;
            drop(inner);
            let verb = if heal {
                format!("+{amount} хитов")
            } else {
                format!("−{amount} хитов")
            };
            let text = if what.is_empty() {
                format!("{}: {verb}", t.name)
            } else {
                format!("{}: {verb} ({what})", t.name)
            };
            // Точные хиты врагов знает только мастер; игроки видят слово на токене.
            let audience = if t.owner.is_none() && t.character.is_none() || t.hidden {
                Audience::Master
            } else {
                Audience::Public
            };
            self.host.post(actor, audience, ChatBody::Text { text })?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn cast_area(
        &self,
        actor: &str,
        source: &str,
        spell_id: &str,
        mut area: PlacedArea,
        preview: Option<u32>,
        requested: Option<u8>,
        ritual: bool,
    ) -> R {
        let mut inner = self.lock();
        let (si, caster) = inner.battle_source(actor, source)?;
        let rule = area_rule(spell_id).ok_or("Для этого заклинания используйте ручной шаблон.")?;
        // «Молния с небес» и «Солнечный луч»: пока длится концентрация, новый
        // удар — действие «Магия» без новой ячейки.
        let recall = matches!(spell_id, "call-lightning" | "sunbeam")
            .then(|| caster.concentration.as_ref())
            .flatten()
            .filter(|c| rules::spell(spell_id).is_some_and(|s| s.name == c.spell))
            .map(|c| c.level);
        let slot = if ritual || preview.is_some() || recall.is_some() {
            None
        } else {
            cast_slot(&inner, &caster, spell_id, requested)?
        };
        let spell = rules::spell(spell_id).ok_or("Нет такого заклинания.")?;
        let hero = inner
            .hero_on(&caster)
            .ok_or("Выберите героя с этим заклинанием.")?;
        if !known_spell(&hero, spell_id) {
            return Err("Герой не подготовил это заклинание.".into());
        }
        if hero.system.stats(spell_id).is_none() {
            return Err("У героя нет СЛ заклинаний.".into());
        }
        let dc = class::spells::dc(&caster, &hero, spell_id);
        let far = class::spells::reach(&caster, &hero, spell, rule.range);
        let far = if rule.range == 0 { 0 } else { far };
        let grid = inner.scenes[si].scene.grid.clone();
        let from = center(&grid, &caster);
        let (width, height) = extent(&grid);
        if ![area.x, area.y, area.tx, area.ty]
            .into_iter()
            .all(f32::is_finite)
        {
            return Err("Неверное положение шаблона.".into());
        }
        let own = rule.range == 0;
        if own {
            ability::aim_from(&grid, &caster, &mut area, rule.shape, rule.feet)?;
        }
        // Центр куба «от себя» может оказаться за краем карты или за стеной:
        // заклинание исходит от самого заклинателя.
        if !own && (area.x < 0.0 || area.y < 0.0 || area.x > width || area.y > height) {
            return Err("Шаблон должен быть на карте.".into());
        }
        let px = grid.size as f32 / grid.feet.max(1) as f32;
        if far != 0 && geo::dist(from, (area.x, area.y)) > f32::from(far) * px {
            return Err("Центр области слишком далеко.".into());
        }
        let preview_feet = area.feet;
        let ring = area.shape == AreaShape::Ring;
        area.shape = rule.shape;
        area.feet = if spell_id == "fog-cloud" {
            20 * u16::from(slot.map_or(1, |s| s.1))
        } else {
            rule.feet
        };
        if preview.is_some()
            && spell_id == "fog-cloud"
            && (20..=180).contains(&preview_feet)
            && preview_feet.is_multiple_of(20)
        {
            area.feet = preview_feet;
        }
        // Рецепт конструктора: кольцо вместо прямой стены, несколько областей.
        let recipe_cast = crate::magic::recipe(spell_id).filter(|r| r.area.is_some());
        let shape = recipe_cast.and_then(|r| r.area.as_ref());
        if let Some(ra) = shape {
            if ring && ra.ring > 0 {
                area.shape = AreaShape::Ring;
                area.feet = ra.ring;
            }
            let limit = usize::from(ra.count.max(1)) - 1;
            let directional = matches!(area.shape, AreaShape::Cone | AreaShape::Line);
            let more: Vec<[f32; 2]> = area
                .more
                .take()
                .unwrap_or_default()
                .into_iter()
                .filter(|p| !directional && p.iter().all(|v| v.is_finite()))
                .take(limit)
                .collect();
            for &[x, y] in &more {
                if x < 0.0 || y < 0.0 || x > width || y > height {
                    return Err("Все области должны быть на карте.".into());
                }
                if far != 0 && geo::dist(from, (x, y)) > f32::from(far) * px {
                    return Err("Одна из областей слишком далеко.".into());
                }
            }
            area.more = (!more.is_empty()).then_some(more);
        } else {
            area.more = None;
        }
        let illusion = matches!(spell_id, "minor-illusion" | "silent-image" | "major-image");
        area.label = if illusion {
            let description: String = area
                .label
                .trim()
                .chars()
                .filter(|c| !c.is_control())
                .take(60)
                .collect();
            if description.is_empty() || description == spell.name {
                "Образ".into()
            } else {
                description
            }
        } else {
            spell.name.clone()
        };
        let walls = segs(&inner.scenes[si].walls, |b| b.sight);
        let origin = if own { from } else { (area.x, area.y) };
        if geo::blocked(from, origin, &walls) {
            return Err("Место закрыто стеной.".into());
        }
        let scene_id = inner.scenes[si].scene.id.clone();
        let round = inner
            .combat
            .as_ref()
            .filter(|_| inner.fight_here(&scene_id))
            .map_or(1, |c| c.round);
        let mut hero_ids = HashSet::new();
        let targets: Vec<_> = inner.scenes[si]
            .tokens
            .iter()
            .enumerate()
            .filter_map(|(ti, t)| {
                if t.id == caster.id && (rule.range == 0 || spell_id == "entangle")
                    || has(t, class::strike::HURLED)
                    || ward::sealed(&caster, t)
                {
                    return None;
                }
                let q = center(&grid, t);
                // Волна от заклинателя не достаёт до тех, кто высоко над ним.
                if own && flight::height_gap(&grid, &caster, t) > f32::from(area.feet) {
                    return None;
                }
                if !includes(&area, px, q)
                    || geo::blocked(origin, q, &walls)
                    || t.character
                        .as_ref()
                        .is_some_and(|id| !hero_ids.insert(id.clone()))
                {
                    return None;
                }
                let public = inner.watched(&scene_id) && inner.player_sees(&t.id);
                Some((ti, t.clone(), q, public))
            })
            .collect();
        if let Some(request) = preview {
            self.send(Outbound::to(
                Visibility::Only(vec![actor.into()]),
                Dnd5eEvent::BattleAreaPreview {
                    scene_id,
                    request,
                    area,
                    targets: targets
                        .into_iter()
                        .filter(|(_, _, _, public)| actor == MASTER_ID || *public)
                        .map(|(_, target, _, _)| target.id)
                        .collect(),
                }
                .into(),
            ));
            return Ok(());
        }
        // Броски общие для области, сопротивления каждой цели зависят от типа урона.
        let circle = recall.unwrap_or_else(|| slot.map_or(spell.level, |s| s.1));
        let extra = circle.saturating_sub(spell.level);
        let field_only = illusion
            || matches!(
                spell_id,
                "web" | "darkness" | "fog-cloud" | "silence" | "spike-growth"
            )
            || crate::casting::zone(spell_id).is_some_and(|z| !z.on_cast);
        // Удар без поля на карте: линия «Солнечного луча», молния, волна.
        let strike_only = matches!(spell_id, "sunbeam" | "call-lightning" | "thunderwave");
        let components = match spell_id {
            _ if field_only => vec![],
            "ice-storm" => vec![
                (format!("{}d10", 2 + extra), "дробящ"),
                ("4d6".into(), "холод"),
            ],
            "flame-strike" => vec![
                (format!("{}d6", 5 + extra), "огн"),
                (format!("{}d6", 5 + extra), "излучен"),
            ],
            _ if recipe_cast.is_some() => vec![],
            _ => crate::casting::spell_formula(spell, hero.sheet.level, Some(circle))
                .map(|f| (f, rule.damage))
                .into_iter()
                .collect(),
        };
        let modifier = hero
            .system
            .stats(spell_id)
            .map_or(0, |s| i32::from(hero.derived.mods[s.ability.index()]));
        if self.slow_failure(&mut inner, actor, &caster, spell, slot)? {
            return Ok(());
        }
        let _arts = class::spells::begin(&caster, &hero, spell, slot.map(|s| s.1).or(recall));
        let mut rolled = Vec::new();
        for (formula, kind) in components {
            let kind = class::spells::kind(kind);
            let roll = class::spells::damage(&mut inner, &formula, &kind, false)?;
            rolled.push((roll.total.max(0) as u16, kind));
        }
        let targets = if field_only { Vec::new() } else { targets };
        let mut edits = Changes::default();
        let permanent = spell_id == "major-image" && circle >= 4;
        let focus = spell.concentration && !permanent;
        if focus && recall.is_none() {
            let pos = inner.find_token(source).expect("source under lock");
            edits.break_concentration(&inner, pos);
            edits.token(&inner, pos).concentration = Some(Concentration {
                area: (!illusion && !strike_only).then(|| area.clone()),
                traits: area_traits(spell_id),
                spell: spell.name.clone(),
                until_round: round.saturating_add(rule.rounds),
                level: circle,
            });
        }
        let mut visible = Vec::new();
        let mut secret = Vec::new();
        let mut public_marks = Vec::new();
        let mut marks = Vec::new();
        let mut reports = Vec::new();
        let rolls = Default::default();
        for (ti, target, point, public) in targets {
            if spell.save.is_some() && class::spells::spares(&inner, &target) {
                let line = format!("{} — область обходит", target.name);
                if public { &mut visible } else { &mut secret }.push(line);
                continue;
            }
            if ward::globed(&inner, &caster, &target, circle) {
                let line = format!("{} — под «Сферой неуязвимости»", target.name);
                if public { &mut visible } else { &mut secret }.push(line);
                continue;
            }
            let target = cover::sheltered(&inner, si, cover::From::Point(origin), &target);
            // Рецепт: все его эффекты на каждой цели в области.
            if let Some(r) = recipe_cast {
                let cast = recipe::Cast {
                    caster: &caster,
                    spell,
                    recipe: r,
                    dc,
                    modifier,
                    level: hero.sheet.level,
                    circle,
                    round,
                    variant: None,
                    aura: false,
                    critical: false,
                    rolls: &rolls,
                };
                let line = recipe::apply(
                    &mut inner,
                    &mut edits,
                    &mut reports,
                    (si, ti),
                    &target,
                    &cast,
                )?;
                let mark = BattleMark {
                    point: [point.0, point.1],
                    hit: true,
                };
                marks.push(mark.clone());
                let line = format!("{} — {line}", target.name);
                if public {
                    public_marks.push(mark);
                    visible.push(line);
                } else {
                    secret.push(line);
                }
                continue;
            }
            let ability = spell.save.ok_or("У заклинания нет спасброска.")?;
            let (pass, roll) =
                kinds::spell_save(&mut inner, &caster, &target, ability, dc, spell_id)?;
            let damage: u16 = rolled
                .iter()
                .map(|(base, kind)| {
                    let half = rule.half || (spell.level == 0 && class::spells::potent());
                    let n = class::save::halved(&inner, &target, ability, pass, half, *base);
                    adjust_damage(&inner, &target, n, kind)
                })
                .sum();
            let line = format!(
                "{} {} против СЛ {dc}, {}{}",
                target.name,
                kinds::rolled(pass, roll),
                if pass { "успех" } else { "провал" },
                if !rolled.is_empty() {
                    format!(" · {damage} урона")
                } else {
                    String::new()
                }
            );
            let mark = BattleMark {
                point: [point.0, point.1],
                hit: !pass,
            };
            marks.push(mark.clone());
            if public {
                public_marks.push(mark);
                visible.push(line);
            } else {
                secret.push(line);
            }
            if damage > 0 && target.hp().is_some() {
                edits.apply_hp(
                    &mut inner,
                    (si, ti),
                    HpChange::Damage(damage),
                    false,
                    &mut reports,
                )?;
            }
            let condition = rule.condition.filter(|_| !pass);
            let pattern = spell_id == "hypnotic-pattern";
            let immune = condition
                .map(|c| if pattern { "charmed" } else { c })
                .is_some_and(|c| kinds::immune_now(&inner, &target, c));
            if let Some(condition) = condition.filter(|_| !immune) {
                if condition == "prone" {
                    let t = edits.token(&inner, (si, ti));
                    if !t.conditions.iter().any(|c| c == "prone") {
                        t.conditions.push("prone".into());
                    }
                } else {
                    let t = edits.token(&inner, (si, ti));
                    // «Гипнотический узор»: очарован и потому недееспособен.
                    let extra = pattern.then_some("charmed");
                    for condition in std::iter::once(condition).chain(extra) {
                        t.effects.push(TimedEffect {
                            condition: condition.into(),
                            source: Some(caster.id.clone()),
                            until_round: round.saturating_add(rule.rounds),
                            drops_temp_hp: false,
                            spell: Some(spell_id.into()),
                            circle: 0,
                        });
                    }
                }
            }
            // «Волна грома»: провал отталкивает на 10 фт от заклинателя.
            if !pass && spell_id == "thunderwave" {
                push_away(&inner, &mut edits, (si, ti), from, 10);
            }
        }
        if let Some(stop) = shape.and_then(|a| a.wall) {
            walls::raise(&inner, &mut edits, si, &caster, &spell.name, &area, stop);
        }
        let public = inner.watched(&scene_id) && inner.player_sees(source);
        let mut records = vec![entry(
            &inner,
            actor,
            if public {
                Audience::Public
            } else {
                Audience::Master
            },
            ChatBody::Text {
                text: format!(
                    "{} · {}{}.",
                    caster.name,
                    spell.name,
                    if visible.is_empty() {
                        String::new()
                    } else {
                        format!(" · {}", visible.join("; "))
                    }
                ),
            },
            0,
        )];
        if illusion {
            let pos = inner.find_token(source).ok_or(NO_TOKEN)?;
            let until = if permanent {
                u32::MAX
            } else {
                round.saturating_add(rule.rounds)
            };
            illusions::place(
                edits.token(&inner, pos),
                spell_id,
                &area,
                focus,
                until,
                &mut records[0],
                dc,
            );
        }
        if !secret.is_empty() {
            records.push(entry(
                &inner,
                MASTER_ID,
                Audience::Master,
                ChatBody::Text {
                    text: format!("{} · {}", spell.name, secret.join("; ")),
                },
                1,
            ));
        }
        for mut report in reports {
            report.id = inner.next_chat.saturating_add(records.len() as u32);
            records.push(report);
        }
        if ritual {
            spell_targets::reveal(&inner, &mut edits, &caster);
            if fields::spoken(spell) {
                hide::unhide(&inner, &mut edits, &caster);
            }
        } else if recall.is_none() {
            pay_spell(&inner, &mut edits, &caster, spell, slot);
        }
        self.commit_battle(&mut inner, edits, &records, None)?;
        let visual = BattleVisual {
            from: [from.0, from.1],
            to: [area.x, area.y],
            area: Some(area),
            marks,
            blocked: false,
        };
        self.send(Outbound::to(
            Visibility::Master,
            Dnd5eEvent::BattleVisual {
                scene_id: scene_id.clone(),
                visual: visual.clone(),
            }
            .into(),
        ));
        if public {
            self.send(Outbound::to(
                Visibility::Players,
                Dnd5eEvent::BattleVisual {
                    scene_id,
                    visual: BattleVisual {
                        marks: public_marks,
                        ..visual
                    },
                }
                .into(),
            ));
        }
        Ok(())
    }

    pub(crate) fn death_save(
        &self,
        inner: &mut World,
        actor: &str,
        i: usize,
        requested: Audience,
    ) -> R {
        let mut hero = inner.hero(i);
        let mut combat = inner.combat.clone().ok_or("Спасбросок доступен в бою.")?;
        let token = combat
            .order
            .get(combat.turn)
            .and_then(|turn| inner.token(&turn.token))
            .filter(|t| t.character.as_deref() == Some(&hero.id) && inner.controls_token(actor, t))
            .ok_or("Спасбросок доступен в ход вашего героя.")?;
        if hero.sheet.hp.life_status() != Some("Без сознания")
            || !combat.death_saves.insert(hero.id.clone())
        {
            return Err("Сейчас спасбросок от смерти недоступен.".into());
        }
        let audience = if inner.player_sees(&token.id) {
            requested
        } else {
            Audience::Master
        };
        // «Маяк надежды»: спасбросок от смерти с преимуществом.
        let survivor = hero.system.sub("champion", 18);
        let edge = survivor || buffs(token).any(|m| m.death_saves);
        let roll = Formula::parse("1d20")?.roll(&mut inner.rng);
        let result = if edge {
            roll.total
                .max(Formula::parse("1d20")?.roll(&mut inner.rng).total)
        } else {
            roll.total
        };
        let hp = &mut hero.system.sheet.hp;
        // «Выживший»: 18–20 считается двадцаткой.
        let counted = if survivor && result >= 18 { 20 } else { result };
        hp.resolve_death_save(counted as u8);
        let text = format!(
            "{} · спасбросок от смерти{} d20 = {} · {} · успехи {}, провалы {}",
            hero.system.sheet.name,
            if edge {
                " с преимуществом"
            } else {
                ""
            },
            result,
            hp.life_status().unwrap_or("Приходит в себя, 1 хит"),
            hp.death_successes,
            hp.death_failures
        );
        hero.derived = hero::derive(&hero.sheet);
        let mut edits = Changes {
            combat: Some(combat),
            ..Default::default()
        };
        edits.stage_hero(inner, i, hero, false);
        let record = entry(
            inner,
            actor,
            audience,
            ChatBody::Roll {
                label: Some(text),
                roll,
                effect: None,
            },
            0,
        );
        self.commit_battle(inner, edits, &[record], None)?;
        Ok(())
    }

    pub(crate) fn resolve_hp_locked(
        &self,
        inner: &mut World,
        id: &str,
        change: HpChange,
        revive: bool,
    ) -> R {
        let pos = inner.find_token(id).ok_or("Такого токена нет.")?;
        let mut edits = Changes::default();
        let mut records = Vec::new();
        // Мастер возвращает погибшего героя к жизни, просто вернув ему хиты:
        // счётчики спасбросков от смерти обнуляются до лечения.
        if revive
            && matches!(change, HpChange::Heal(n) if n > 0)
            && let Some(i) = inner
                .token(id)
                .and_then(|t| t.character.as_deref())
                .and_then(|c| inner.hero_index(c))
        {
            let mut hero = inner.hero(i);
            if hero.sheet.hp.life_status() == Some("Мёртв") {
                hero.sheet.hp.death_failures = 0;
                hero.sheet.hp.death_successes = 0;
                edits.heroes.insert(i, hero_record(&hero));
            }
        }
        edits.apply_hp(inner, pos, change, false, &mut records)?;
        self.commit_battle(inner, edits, &records, None)
    }

    pub(crate) fn expire_battle_effects(
        &self,
        inner: &mut World,
        scene: &str,
        round: Option<u32>,
    ) -> R {
        let mut edits = Changes::default();
        // Участники боя могли разойтись по сценам: раунд у них общий.
        let places: Vec<String> = inner
            .scenes
            .iter()
            .map(|sd| sd.scene.id.clone())
            .filter(|id| id == scene || round.is_some() && inner.fight_here(id))
            .collect();
        for id in places {
            edits.expire_effects(inner, &id, round);
        }
        if edits.tokens.is_empty() {
            return Ok(());
        }
        self.commit_battle(inner, edits, &[], None)
    }

    pub(crate) fn commit_battle(
        &self,
        inner: &mut World,
        mut edits: Changes,
        records: &[ChatEntry],
        updated: Option<ChatEntry>,
    ) -> R {
        for (&(si, ti), t) in &mut edits.tokens {
            let old = &inner.scenes[si].tokens[ti];
            if (old.col, old.row) != (t.col, t.row) {
                hand::check_reach(t, &inner.scenes[si].scene.grid, &[]);
            }
            if beast_form(old).is_some()
                && beast_form(t).is_none()
                && let Some(mut hp) = t.hp()
            {
                hp.temp = t
                    .character
                    .as_deref()
                    .and_then(|id| inner.hero_index(id))
                    .and_then(|i| edits.heroes.get(&i))
                    .map_or(0, |h| parse_hero(h).sheet.hp.temp);
                t.set_hp(Some(hp));
            }
        }
        // Ауры идут за заклинателем: кто вошёл, вышел или потерял концентрацию.
        for si in 0..inner.scenes.len() {
            zones::auras(inner, &mut edits, si);
        }
        let mut falls = Vec::new();
        class::settle(inner, &mut edits, &mut falls)?;
        flight::settle(inner, &mut edits, &mut falls)?;
        let joined;
        let records = if falls.is_empty() {
            records
        } else {
            flight::number(inner, records.len(), &mut falls);
            joined = [records, &falls[..]].concat();
            &joined[..]
        };
        grapple::settle(inner, &mut edits);
        spell_targets::sync_budgets(inner, &mut edits);
        walls::sweep(inner, &mut edits);
        kinds::sweep_turned(inner, &mut edits);
        super::summons::sweep(inner, &mut edits);
        hide::sweep(&mut edits);
        ready::sweep(inner, &mut edits);
        resist::settled();
        self.commit_changes(inner, edits, records, updated, false)
    }
}

pub(crate) trait BattleChanges {
    fn expire_effects(&mut self, inner: &World, scene: &str, round: Option<u32>);
    fn stage_hero(&mut self, inner: &World, index: usize, hero: Character, long_rest: bool);
    fn break_concentration(&mut self, inner: &World, pos: (usize, usize));
    fn apply_hp(
        &mut self,
        inner: &mut World,
        pos: (usize, usize),
        change: HpChange,
        critical: bool,
        reports: &mut Vec<ChatEntry>,
    ) -> R;
}

impl BattleChanges for Changes {
    fn expire_effects(&mut self, inner: &World, scene: &str, round: Option<u32>) {
        if let Some(si) = inner.scenes.iter().position(|sd| sd.scene.id == scene) {
            let waits = |e: &TimedEffect, r: u32| terms::waits(inner, e, r);
            for (ti, token) in inner.scenes[si].tokens.iter().enumerate() {
                if token
                    .concentration
                    .as_ref()
                    .is_some_and(|c| round.is_none_or(|r| c.until_round <= r))
                {
                    self.break_concentration(inner, (si, ti));
                }
                if token
                    .effects
                    .iter()
                    .any(|e| round.is_none_or(|r| e.until_round <= r && !waits(e, r)))
                {
                    self.token(inner, (si, ti))
                        .effects
                        .retain(|e| round.is_some_and(|r| e.until_round > r || waits(e, r)));
                }
            }
        }
    }

    fn stage_hero(&mut self, inner: &World, index: usize, hero: Character, long_rest: bool) {
        let hp = TokenHp {
            current: hero.derived.hp,
            max: hero.derived.hp_max,
            temp: hero.sheet.hp.temp,
        };
        for (si, scene) in inner.scenes.iter().enumerate() {
            for (ti, token) in scene.tokens.iter().enumerate() {
                if token.character.as_deref() != Some(&hero.id) {
                    continue;
                }
                let mut hp = hp;
                if beast_form(token).is_some() && !long_rest {
                    hp.temp = token.hp().map_or(0, |h| h.temp);
                }
                let status = hero.sheet.hp.life_status().map(str::to_owned);
                if token.hp() != Some(hp) || token.health != status {
                    let linked = self.token(inner, (si, ti));
                    linked.set_hp(Some(hp));
                    linked.health = status;
                }
                if long_rest {
                    let weary = exhaustion::level(token);
                    if weary > 0 {
                        exhaustion::set(self.token(inner, (si, ti)), weary - 1);
                    }
                    if token.concentration.is_some() {
                        self.break_concentration(inner, (si, ti));
                    }
                }
            }
        }
        self.heroes.insert(index, hero_record(&hero));
    }

    fn break_concentration(&mut self, inner: &World, pos: (usize, usize)) {
        // Концентрация у героя одна, сколько бы токенов у него ни стояло.
        let hero = self.token(inner, pos).character.clone();
        let mut ends = Vec::new();
        for (si, sd) in inner.scenes.iter().enumerate() {
            for (ti, other) in sd.tokens.iter().enumerate() {
                let own = (si, ti) == pos || (hero.is_some() && other.character == hero);
                let now = self.tokens.get(&(si, ti)).unwrap_or(other);
                if own && now.concentration.is_some() {
                    let token = self.token(inner, (si, ti));
                    ends.extend(token.concentration.take().map(|f| (token.id.clone(), f)));
                }
            }
        }
        if ends.is_empty() {
            return;
        }
        let casters: Vec<String> = ends.iter().map(|(id, _)| id.clone()).collect();
        // Эффект с пометкой заклинания снимается, только если это заклинание
        // и держалось концентрацией.
        let tied = |e: &TimedEffect| {
            ends.iter().any(|(id, focus)| {
                e.source.as_ref() == Some(id)
                    && e.spell
                        .as_deref()
                        .is_none_or(|s| rules::spell(s).is_some_and(|sp| sp.name == focus.spell))
            })
        };
        for (si, sd) in inner.scenes.iter().enumerate() {
            for (ti, other) in sd.tokens.iter().enumerate() {
                let existing = self.tokens.get(&(si, ti)).unwrap_or(other);
                if existing.effects.iter().any(tied) {
                    self.token(inner, (si, ti)).effects.retain(|e| {
                        !tied(e) || matches!(e.condition.as_str(), "stunned" | "power-word-stop")
                    });
                }
                let existing = self.tokens.get(&(si, ti)).unwrap_or(other);
                if recipe::lit_by(existing, &casters) {
                    recipe::douse(self.token(inner, (si, ti)));
                }
            }
        }
    }

    fn apply_hp(
        &mut self,
        inner: &mut World,
        pos: (usize, usize),
        change: HpChange,
        critical: bool,
        reports: &mut Vec<ChatEntry>,
    ) -> R {
        if matches!(change, HpChange::Damage(n) if n > 0) {
            gear::hurt(inner, self, pos);
        }
        let token = self.token(inner, pos).clone();
        let warded;
        let mut hp = token.hp().unwrap_or(TokenHp {
            current: 0,
            max: 0,
            temp: 0,
        });
        if let Some(i) = token.character.as_ref().and_then(|id| inner.hero_index(id)) {
            if matches!(change, HpChange::SetMax(_)) {
                return Err("Максимум хитов героя считается по его листу.".into());
            }
            let mut hero = self
                .heroes
                .get(&i)
                .map_or_else(|| inner.hero(i), parse_hero);
            hp = TokenHp {
                current: hero.derived.hp,
                max: hero.derived.hp_max,
                temp: hero.sheet.hp.temp,
            };
            if hero.sheet.hp.life_status() == Some("Мёртв") && matches!(change, HpChange::Heal(_))
            {
                return Err("Погибшему герою требуется воскрешение.".into());
            }
            if beast_form(&token).is_some() {
                hp.temp = token.hp().map_or(0, |hp| hp.temp);
            }
            let old_hp = hp;
            rustforge_system_api::change_hp(&mut hp, change);
            warded = death_ward(&token, old_hp, &mut hp);
            // Мгновенная смерть от огромного урона умениями не отменяется.
            let slain = matches!(change, HpChange::Damage(n) if u32::from(n)
                >= u32::from(old_hp.temp) + u32::from(old_hp.current) + u32::from(hp.max));
            if hp.current == 0
                && old_hp.current > 0
                && !slain
                && let Some((left, text)) = class::stands(inner, &token, &mut hero)?
            {
                hp.current = left;
                class::say(inner, reports, &token, text);
            }
            if let HpChange::Damage(amount) = change
                && amount > 0
                && old_hp.current == 0
            {
                if hero.sheet.hp.death_successes >= 3 && hero.sheet.hp.death_failures < 3 {
                    hero.sheet.hp.death_successes = 0;
                    hero.sheet.hp.death_failures = 0;
                }
                hero.sheet.hp.death_failures =
                    (hero.sheet.hp.death_failures + if critical { 2 } else { 1 }).min(3);
            }
            // Урон, оставшийся после падения до 0, не меньше максимума хитов — смерть на месте.
            if let HpChange::Damage(amount) = change
                && hp.current == 0
                && hp.max > 0
                && u32::from(amount)
                    >= u32::from(old_hp.temp) + u32::from(old_hp.current) + u32::from(hp.max)
            {
                hero.sheet.hp.death_failures = 3;
            }
            hero.sheet.hp.current = Some(hp.current);
            hero.sheet.hp.temp =
                if beast_form(&token).is_some() && !matches!(change, HpChange::SetTemp(_)) {
                    0
                } else {
                    hp.temp
                };
            if hp.current > 0 {
                hero.sheet.hp.death_successes = 0;
                hero.sheet.hp.death_failures = 0;
            }
            hero.derived = hero::derive(&hero.sheet);
            let status = hero.sheet.hp.life_status().map(str::to_owned);
            let hero_temp = hero.sheet.hp.temp;
            self.heroes.insert(i, hero_record(&hero));
            for (si, sd) in inner.scenes.iter().enumerate() {
                for (ti, linked) in sd.tokens.iter().enumerate() {
                    if linked.character == token.character {
                        let t = self.token(inner, (si, ti));
                        let mut linked_hp = hp;
                        if (si, ti) != pos {
                            linked_hp.temp = hero_temp;
                        }
                        t.set_hp(Some(linked_hp));
                        t.health.clone_from(&status);
                    }
                }
            }
        } else {
            if hp.max == 0 && !matches!(change, HpChange::SetMax(_)) {
                return Err("Сначала задайте токену максимум хитов.".into());
            }
            if hp.max > 0 && hp.current == 0 && matches!(change, HpChange::Heal(_)) {
                return Err("Погибшее существо нельзя вылечить.".into());
            }
            let old_hp = hp;
            rustforge_system_api::change_hp(&mut hp, change);
            warded = death_ward(&token, old_hp, &mut hp);
            let t = self.token(inner, pos);
            t.set_hp(Some(hp));
            if matches!(change, HpChange::Damage(n) if n > 0) && hp.current == 0 {
                t.health = Some("Мёртв".into());
            }
        }
        if beast_form(&token).is_some() && (hp.temp == 0 || matches!(change, HpChange::SetTemp(_)))
        {
            let owner = token
                .effects
                .iter()
                .find(|e| e.condition.starts_with("polymorph:"))
                .and_then(|e| e.source.as_deref());
            if let Some(source) = owner.and_then(|id| inner.find_token(id)) {
                self.break_concentration(inner, source);
            }
            self.token(inner, pos)
                .effects
                .retain(|e| !e.condition.starts_with("polymorph:"));
        }
        if let Some(id) = warded {
            self.token(inner, pos).effects.retain(|e| e.condition != id);
            let text = format!("{} · «Защита от смерти»: остаётся 1 хит", token.name);
            reports.push(entry(
                inner,
                MASTER_ID,
                Audience::Public,
                ChatBody::Text { text },
                reports.len() as u32,
            ));
        }
        if matches!(change,HpChange::Damage(n) if n>0) {
            self.token(inner, pos)
                .effects
                .retain(|e| !spell_targets::from_sleep(inner, e));
            kinds::shaken_by_damage(inner, self, pos, reports)?;
            if hp.current == 0 {
                self.token(inner, pos)
                    .effects
                    .retain(|e| e.condition != turn::RAGE);
            }
        }
        let status = self.token(inner, pos).health.clone();
        // «Охраняющая связь»: заклинатель получает столько же урона.
        if let HpChange::Damage(amount) = change
            && amount > 0
            && let Some(at) = token
                .effects
                .iter()
                .find(|e| e.condition == "warding-bond")
                .and_then(|e| inner.find_token(e.source.as_deref()?))
            && self.token(inner, at).hp().is_some_and(|hp| hp.current > 0)
            && let Some(_link) = ward::Link::pass(pos, at)
        {
            self.apply_hp(inner, at, change, false, reports)?;
        }
        if status != token.health
            && let Some(status) = status
        {
            let audience =
                if inner.watched(&inner.scenes[pos.0].scene.id) && inner.player_sees(&token.id) {
                    Audience::Public
                } else {
                    Audience::Master
                };
            reports.push(entry(
                inner,
                MASTER_ID,
                audience,
                ChatBody::Text {
                    text: format!("{} · {}", token.name, status),
                },
                reports.len() as u32,
            ));
        }
        if let HpChange::Damage(amount) = change
            && amount > 0
            && let Some(focus) = &token.concentration
            && (hp.current == 0 || !class::unbroken(inner, &token, focus))
        {
            let dc = (amount / 2).clamp(10, 30) as u8;
            let (passed, roll) = if hp.current == 0 {
                (false, None)
            } else {
                let steady = class::focused(inner, &token, focus);
                save_with(inner, &token, Ability::Con, dc, steady, false)?
            };
            if !passed {
                self.break_concentration(inner, pos);
            }
            let audience = if !token.hidden && inner.player_sees(&token.id) {
                Audience::Public
            } else {
                Audience::Master
            };
            reports.push(entry(
                inner,
                MASTER_ID,
                audience,
                ChatBody::Text {
                    text: format!(
                        "{} · концентрация {}{}",
                        token.name,
                        if passed {
                            "удержана"
                        } else {
                            "потеряна"
                        },
                        roll.map_or_else(String::new, |r| format!(" · {r} против СЛ {dc}")),
                    ),
                },
                reports.len() as u32,
            ));
        }
        Ok(())
    }
}

pub(crate) trait BattleWorld {
    fn battle_source(&self, actor: &str, id: &str) -> R<(usize, Token)>;
    /// Лист НПЦ токена (из заготовки мастера).
    fn npc(&self, t: &Token) -> Option<crate::npc::NpcSheet>;
    fn armor(&self, t: &Token) -> i32;
    fn attack_rule(&self, caster: &Token, attack: AttackChoice) -> R<AttackRule>;
}

impl BattleWorld for World {
    fn npc(&self, t: &Token) -> Option<crate::npc::NpcSheet> {
        crate::npc::NpcSheet::of_token(&self.templates, t)
    }

    fn battle_source(&self, actor: &str, id: &str) -> R<(usize, Token)> {
        let (si, ti) = self.find_token(id).ok_or("Выберите источник действия.")?;
        let scene = &self.scenes[si];
        let t = &scene.tokens[ti];
        if scene.scene.map_kind == rustforge_protocol::travel::MapKind::World {
            return Err("Для боевого действия откройте тактическую карту.".into());
        }
        if actor != MASTER_ID
            && (scene.scene.id != self.scene_id_for(actor)
                || t.hidden
                || !self.controls_token(actor, t))
        {
            return Err("Это не ваш токен.".into());
        }
        if has_any(
            t,
            &[
                "incapacitated",
                "haste-fatigue",
                "stunned",
                "unconscious",
                "paralyzed",
                "petrified",
            ],
        ) || t.hp().is_some_and(|hp| hp.current == 0)
        {
            return Err("Токен не может действовать в этом состоянии.".into());
        }
        if has(t, class::strike::HURLED) {
            return Err(format!("{} сейчас нет на поле боя.", t.name));
        }
        if has(t, command::OBEYS) {
            return Err(format!("{} исполняет «Приказ» до конца хода.", t.name));
        }
        Ok((si, t.clone()))
    }

    fn armor(&self, t: &Token) -> i32 {
        let base = self
            .hero_on(t)
            .map(|c| i32::from(c.derived.ac))
            .or_else(|| self.npc(t).map(|n| i32::from(n.ac)))
            .or_else(|| monster(t).map(|m| i32::from(m.ac)))
            .unwrap_or(10);
        // Дух дракона: КЗ 14 + круг ячейки.
        let base = t
            .system
            .get::<crate::summons::Summon>(crate::summons::SUMMON)
            .filter(|s| s.spell == "summon-dragon")
            .map_or(base, |s| 14 + i32::from(s.circle));
        let base = beast_form(t).map_or(base, |m| i32::from(m.ac));
        let base = if has(t, "barkskin") {
            base.max(17)
        } else {
            base
        };
        // «Доспехи мага»: базовая КЗ 13 + Ловкость, если она выше.
        let dex = self
            .hero_on(t)
            .map(|h| i32::from(h.derived.mods[Ability::Dex.index()]))
            .or_else(|| monster(t).map(|m| i32::from(hero::modifier(m.abilities[1]))))
            .unwrap_or(0);
        let hero = self.hero_on(t).filter(|_| beast_form(t).is_none());
        let clad = hero
            .as_ref()
            .is_some_and(|h| hero::body_armor(&h.sheet).is_some());
        // Щит и «+» предметов действуют и поверх «Доспехов мага».
        let more = hero.as_ref().map_or(0, |h| {
            2 * i32::from(hero::shield_on(&h.sheet)) + i32::from(crate::worn::total(&h.sheet).ac)
        });
        let base = buffs(t)
            .filter(|m| m.ac_base > 0 && !(m.bare && clad))
            .map(|m| i32::from(m.ac_base) + dex + more)
            .fold(base, i32::max);
        base + buffs(t).map(|m| i32::from(m.ac)).sum::<i32>()
            + cover(t).max(class::auras::shelter(self, t))
            + 5 * i32::from(has(t, "shield"))
            + 2 * i32::from(has(t, "shield-of-faith"))
            + 2 * i32::from(has(t, "haste"))
            - 2 * i32::from(has(t, "slow"))
            - 2 * i32::from(has(t, "armor-minus"))
            + 2 * i32::from(has(t, legendary::WARD))
    }

    fn attack_rule(&self, caster: &Token, attack: AttackChoice) -> R<AttackRule> {
        if caster
            .system
            .get::<crate::summons::Summon>(crate::summons::SUMMON)
            .is_some_and(|s| s.spell == "find-familiar")
        {
            return Err("Фамильяр не может атаковать.".into());
        }
        if beast_form(caster).is_some() && !matches!(attack, AttackChoice::Monster(_)) {
            return Err("В форме зверя доступны атаки из его блока характеристик.".into());
        }
        match attack {
            AttackChoice::Unarmed(_) => Err("Захват и толчок — без броска атаки.".into()),
            AttackChoice::Weapon(i) | AttackChoice::Offhand(i) | AttackChoice::Cleave(i) => self
                .hero_on(caster)
                .and_then(|h| h.system.derived.attacks.into_iter().nth(usize::from(i)))
                .and_then(|mut a| {
                    // Вторая рука и «Рассечение» бьют своим уроном.
                    match attack {
                        AttackChoice::Offhand(_) => a.damage = a.offhand.clone()?,
                        AttackChoice::Cleave(_) => a.damage = a.cleave.clone()?,
                        _ => {}
                    }
                    Some(a)
                })
                .map(|a| {
                    // «Магическое оружие» и подобные баффы: + к атаке и урону.
                    let plus = weapon_plus(caster);
                    let mut a = a;
                    blade::shape(self, caster, &mut a);
                    (a, plus)
                })
                .map(|(a, plus)| AttackRule {
                    name: a.name.clone(),
                    bonus: i32::from(a.to_hit) + plus,
                    damage: if plus != 0 {
                        format!("{}{plus:+}", a.damage)
                    } else {
                        a.damage.clone()
                    },
                    kind: a.damage_type.clone(),
                    extra: a
                        .extra
                        .iter()
                        .map(|p| (p.damage.clone(), p.damage_type.clone()))
                        .collect(),
                    ranged: a.ranged,
                    arm: a.arm.as_deref().and_then(crate::arms::arm),
                    mastery: a.mastery.clone().map(|name| mastery::Mastery {
                        name,
                        ability: i32::from(a.ability_mod),
                        dc: a.mastery_dc,
                        weapon: a.name.clone(),
                        reach: melee_reach(&a.note).0,
                    }),
                    range: if a.ranged {
                        a.note
                            .split_once("дист. ")
                            .and_then(|(_, text)| range_in(text))
                    } else {
                        Some(melee_reach(&a.note))
                    },
                    thrown: None,
                    own: Some(a),
                })
                .ok_or("Нет такой атаки.".into()),
            AttackChoice::Spell(id) => {
                let hero = self.hero_on(caster).ok_or("Выберите героя.")?;
                let sp = rules::spell(&id)
                    .filter(|s| s.attack && known_spell(&hero, &id))
                    .ok_or("Герой не знает такой атаки заклинанием.")?;
                let damage = sp.damage.clone().ok_or("У заклинания нет формулы урона.")?;
                let bonus = hero
                    .system
                    .stats(&id)
                    .ok_or("У героя нет бонуса атаки заклинанием.")?
                    .attack;
                let melee = sp.range == "Касание"
                    || matches!(id.as_str(), "flame-blade" | "vampiric-touch");
                Ok(AttackRule {
                    name: sp.name.clone(),
                    bonus: i32::from(bonus),
                    damage,
                    kind: crate::casting::damage_type(&sp.id).into(),
                    extra: Vec::new(),
                    arm: None,
                    mastery: None,
                    ranged: !melee,
                    range: if melee {
                        Some((5, 5))
                    } else if id == "produce-flame" {
                        Some((60, 60))
                    } else {
                        range_in(&sp.range)
                    },
                    thrown: None,
                    own: None,
                })
            }
            AttackChoice::Monster(name) => {
                if beast_form(caster).is_none()
                    && let Some(a) = self
                        .npc(caster)
                        .and_then(|n| n.attacks.into_iter().find(|a| a.name == name))
                {
                    return Ok(AttackRule {
                        name,
                        bonus: i32::from(a.bonus),
                        damage: a.damage,
                        kind: damage_kind(&a.kind.to_lowercase()).into(),
                        extra: Vec::new(),
                        arm: None,
                        mastery: None,
                        ranged: a.range > 5,
                        range: Some(if a.range > 5 {
                            (a.range, a.range)
                        } else {
                            (5, 5)
                        }),
                        thrown: None,
                        own: None,
                    });
                }
                let id = beast_form(caster)
                    .map(|m| m.id.as_str())
                    .or(caster.stat.as_deref())
                    .ok_or("Нет такого монстра.")?;
                let article = self
                    .wiki
                    .get(&format!("monster/{id}"))
                    .ok_or("Нет такого монстра.")?;
                let a = article
                    .usage
                    .token
                    .as_ref()
                    .and_then(|m| m.attacks.iter().find(|a| a.name == name))
                    .ok_or("Нет такой атаки.")?;
                let source = ability::action(caster, &name).map_or("", |a| a.text.as_str());
                let text = source.to_lowercase();
                // «Бонус атаки заклинателя», «плюс круг ячейки»: числа призывателя.
                let lord = source
                    .contains(crate::abilities::CASTER_ATTACK)
                    .then(|| ability::summoner(self, caster))
                    .flatten();
                let mut parts = crate::abilities::damage(source).into_iter();
                let feet = |word: &str| text.split_once(word).and_then(|(_, rest)| range_in(rest));
                let (reach, distance) = (feet("досягаемость "), feet("дистанция "));
                let head = text.split(':').next().unwrap_or_default();
                let melee = head.contains("рукопашная");
                let far = head.contains("дальнобойная") || head.contains("дальнего боя");
                let kind = match parts.next() {
                    Some((_, kind)) if !damage_kind(&kind).is_empty() => damage_kind(&kind),
                    _ => damage_kind(&text),
                };
                Ok(AttackRule {
                    name,
                    bonus: match &lord {
                        Some((_, attack, _)) => *attack,
                        None => i32::from(a.bonus.ok_or("Эта способность требует спасбросок.")?),
                    },
                    damage: {
                        let damage = a.damage.clone().ok_or("У атаки нет формулы урона.")?;
                        match &lord {
                            Some((s, ..)) => format!("{damage}+{}", s.circle),
                            None => damage,
                        }
                    },
                    kind: kind.into(),
                    extra: parts.collect(),
                    arm: None,
                    mastery: None,
                    ranged: far && !melee,
                    range: if far && !melee {
                        distance.or(reach)
                    } else {
                        reach.or(distance)
                    },
                    thrown: distance.filter(|_| melee && far),
                    own: None,
                })
            }
        }
    }
}

/// Бонусное действие монстра позволяет то, что названо словом («Отход», «Рывок»).
pub(crate) fn monster_bonus(t: &Token, word: &str) -> bool {
    monster(t).is_some_and(|m| m.bonus.iter().any(|b| b.text.contains(word)))
}

/// Существо в бою действует не в свой ход (не реакцией).
pub(crate) fn off_turn(world: &World, token: &str) -> bool {
    world
        .combat
        .as_ref()
        .is_some_and(|c| c.order.iter().any(|x| x.token == token) && c.current() != Some(token))
}

fn center(grid: &rustforge_protocol::Grid, t: &Token) -> geo::Pt {
    cell_center(grid, t.col, t.row, t.size)
}

/// Достаёт ли `a` до `b` на `feet` футов. Считается между ближайшими клетками
/// существ, поэтому крупная цель рядом — это 5 футов, а не расстояние до её
/// середины; диагональ равна стороне клетки. Соседняя клетка достижима всегда,
/// даже если клетка больше 5 футов.
fn within(grid: &rustforge_protocol::Grid, a: &Token, b: &Token, feet: u16) -> bool {
    use rustforge_protocol::GridKind;
    let cells = match grid.kind {
        GridKind::Square | GridKind::None => {
            let gap = |a: i32, a_size: u8, b: i32, b_size: u8| {
                let (a_end, b_end) = (
                    a + i32::from(a_size.max(1)) - 1,
                    b + i32::from(b_size.max(1)) - 1,
                );
                (b - a_end).max(a - b_end).max(0)
            };
            gap(a.col, a.size, b.col, b.size).max(gap(a.row, a.size, b.row, b.size)) as f32
        }
        GridKind::HexRows | GridKind::HexCols => {
            geo::dist(center(grid, a), center(grid, b)) / grid.size.max(1) as f32
        }
    };
    // По высоте и по карте считается большее, как диагональ на сетке.
    let feet_apart = (cells * grid.feet as f32).max(flight::height_gap(grid, a, b));
    feet_apart <= f32::from(feet).max(grid.feet as f32) + 0.01
}

/// Оттолкнуть токен на `feet` от точки `from` по клеткам: до стены,
/// другого существа или края карты.
fn push_away(world: &World, edits: &mut Changes, pos: (usize, usize), from: geo::Pt, feet: u16) {
    let sd = &world.scenes[pos.0];
    let grid = &sd.scene.grid;
    if !matches!(grid.kind, rustforge_protocol::GridKind::Square) {
        return;
    }
    let t = edits.token(world, pos).clone();
    let here = center(grid, &t);
    let (dx, dy) = (here.0 - from.0, here.1 - from.1);
    let len = dx.hypot(dy);
    if len < f32::EPSILON {
        return;
    }
    let step = |v: f32| (v / len).round() as i32;
    let (sx, sy) = (step(dx), step(dy));
    let walls = segs(&sd.walls, |b| b.movement);
    let size = i32::from(t.size.max(1));
    let (mut col, mut row) = (t.col, t.row);
    for _ in 0..(u32::from(feet) / grid.feet.max(1)).max(1) {
        let (nc, nr) = (col + sx, row + sy);
        let out = nc < 0 || nr < 0 || nc > grid.cols as i32 - size || nr > grid.rows as i32 - size;
        let taken = sd.tokens.iter().any(|o| {
            o.id != t.id
                && o.col < nc + size
                && nc < o.col + i32::from(o.size.max(1))
                && o.row < nr + size
                && nr < o.row + i32::from(o.size.max(1))
        });
        let a = cell_center(grid, col, row, t.size);
        let b = cell_center(grid, nc, nr, t.size);
        if out || taken || geo::blocked(a, b, &walls) {
            break;
        }
        (col, row) = (nc, nr);
    }
    let moved = edits.token(world, pos);
    moved.col = col;
    moved.row = row;
}

fn range_in(text: &str) -> Option<(u16, u16)> {
    let range = text
        .trim_start()
        .split(|ch: char| !ch.is_ascii_digit() && ch != '/')
        .next()?;
    if let Some((normal, long)) = range.split_once('/') {
        Some((normal.parse().ok()?, long.parse().ok()?))
    } else {
        let mut normal: u16 = range.parse().ok()?;
        if text
            .split_whitespace()
            .nth(1)
            .is_some_and(|unit| unit.starts_with("мил"))
        {
            normal = normal.saturating_mul(5280);
        }
        Some((normal, normal))
    }
}

fn ray_token(a: geo::Pt, b: geo::Pt, center: geo::Pt, radius: f32) -> Option<f32> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx.hypot(dy);
    if len <= f32::EPSILON {
        return None;
    }
    let (x, y) = (center.0 - a.0, center.1 - a.1);
    let along = (x * dx + y * dy) / len;
    let across = (y * dx - x * dy) / len;
    let offset = radius * radius - across * across;
    if offset < 0.0 || along <= 0.0 || along >= len {
        return None;
    }
    Some((along - offset.sqrt()).max(0.0) / len)
}
/// Отравить на час, если существо не невосприимчиво.
pub(crate) fn poison(w: &World, edits: &mut Changes, pos: (usize, usize)) -> bool {
    let t = &w.scenes[pos.0].tokens[pos.1];
    if kinds::immune_now(w, t, "poisoned") {
        return false;
    }
    let round = w
        .combat
        .as_ref()
        .filter(|c| c.in_order(&t.id))
        .map_or(1, |c| c.round);
    edits.token(w, pos).effects.push(TimedEffect {
        condition: "poisoned".into(),
        until_round: round + 600,
        source: None,
        drops_temp_hp: false,
        spell: None,
        circle: 0,
    });
    true
}
pub(crate) fn beast_form(t: &Token) -> Option<&'static crate::content::Monster> {
    let id = t
        .effects
        .iter()
        .find_map(|e| e.condition.strip_prefix("polymorph:"))?;
    hero::forms::beast(id)
}

fn challenge(cr: &str) -> Option<f32> {
    if let Some((n, d)) = cr.split_once('/') {
        let denominator = d.parse::<f32>().ok()?;
        return (denominator > 0.).then_some(n.parse::<f32>().ok()? / denominator);
    }
    cr.parse().ok()
}

fn monster(t: &Token) -> Option<&'static crate::content::Monster> {
    if let Some(m) = beast_form(t) {
        return Some(m);
    }
    crate::content::monsters()
        .iter()
        .find(|m| t.stat.as_deref() == Some(&m.id))
}
/// Как лист называет удар без оружия.
const UNARMED: &str = hero::UNARMED;
/// Метка «в этот ход потрачена ячейка» (SRD 5.2.1: одна ячейка за ход,
/// включая реакции). Хранится в листе героя и сравнивается с текущим ходом.
fn slot_turn_key(combat: &rustforge_system_api::CombatState) -> String {
    format!("{SLOT_TURN}{}:{}:{}", combat.id, combat.round, combat.turn)
}
const SLOT_TURN: &str = "slot-turn:";

pub(crate) fn check_slot_turn(world: &World, hero: &str, slot: Option<u8>) -> R {
    if slot.is_some()
        && let Some(combat) = &world.combat
        && world
            .hero_by_id(hero)
            .is_some_and(|h| h.sheet.resources_spent.contains_key(&slot_turn_key(combat)))
    {
        return Err("В этот ход герой уже потратил ячейку заклинания.".into());
    }
    Ok(())
}

/// Ячейка для заклинания героя на токене: (индекс героя, круг ячейки).
/// Проверяется до бросков: без свободной ячейки заклинание недоступно.
fn cast_slot(
    world: &World,
    caster: &Token,
    spell: &str,
    requested: Option<u8>,
) -> R<Option<(usize, u8)>> {
    if crate::own::is(spell) {
        return own_uses(world, caster, spell).map(|()| None);
    }
    if beast_form(caster).is_some() {
        return Err("Зверь не может творить заклинания.".into());
    }
    if ward::harmless(caster) {
        return Err(MIST.into());
    }
    if !class::spells::subtle(caster) {
        fields::check_voice(world, caster, spell)?;
    }
    let Some(hero) = world.hero_on(caster) else {
        return Ok(None);
    };
    // «Звериные заклинания» друида: кроме тех, где нужен ценный компонент.
    if super::forms::wild(&hero.sheet.form) {
        let costly =
            || rules::spell(spell).is_some_and(|sp| sp.components.to_lowercase().contains(" зм"));
        if !hero.system.is("druid", 18) {
            return Err("В «Диком облике» заклинания творят с 18 уровня друида.".into());
        } else if costly() {
            return Err(
                "В «Диком облике» это заклинание не сотворить: нужен ценный компонент.".into(),
            );
        }
    }
    let sp = rules::spell(spell).ok_or("Нет такого заклинания.")?;
    let index = world.hero_index(&hero.id).ok_or("Героя нет.")?;
    let slot = crate::casting::spell_slot(&hero.sheet, &hero.derived, sp, requested)?;
    check_slot_turn(world, &hero.id, slot)?;
    Ok(slot.map(|l| (index, l)))
}

/// «Духовное оружие», «Арканный меч» и рецепты с повтором: пока держится
/// концентрация, новая атака — бонусное действие без ячейки, круг прежний.
pub(crate) fn recall(w: &World, source: &str, id: &str) -> Option<u8> {
    let repeat = matches!(id, "spiritual-weapon" | "arcane-sword")
        || crate::magic::recipe(id).is_some_and(|r| r.repeat);
    if !repeat {
        return None;
    }
    let sp = rules::spell(id)?;
    let c = w.token(source)?.concentration.as_ref()?;
    (c.spell == sp.name).then_some(c.level)
}

pub(crate) fn start_concentration(
    world: &World,
    edits: &mut Changes,
    source: &str,
    spell: &crate::srd::Spell,
    slot: Option<u8>,
) {
    if recall(world, source, &spell.id).is_some() {
        return;
    }
    if matches!(
        (spell.id.as_str(), slot),
        ("bestow-curse", Some(5..)) | ("major-image", Some(4..))
    ) {
        return;
    }
    if !spell.concentration {
        return;
    }
    let Some(pos) = world.find_token(source) else {
        return;
    };
    let round = world
        .combat
        .as_ref()
        .filter(|_| world.fight_here(&world.scenes[pos.0].scene.id))
        .map_or(1, |c| c.round);
    let extended = match (spell.id.as_str(), slot.unwrap_or(spell.level)) {
        ("bestow-curse", 4) | ("dominate-beast", 5) | ("dominate-person", 6) => Some(100),
        ("dominate-beast", 6) | ("dominate-person", 7) => Some(600),
        ("dominate-beast", 7..) | ("dominate-person", 8..) | ("dominate-monster", 9) => Some(4800),
        _ => None,
    };
    let rounds: u32 = if let Some(n) = extended {
        n
    } else if matches!(spell.id.as_str(), "hunters-mark" | "hex") && slot >= Some(5) {
        14400
    } else if matches!(spell.id.as_str(), "hunters-mark" | "hex") && slot >= Some(3) {
        4800
    } else if spell.id == "hex" && slot == Some(2) {
        2400
    } else if spell.duration.contains("раунд") {
        6
    } else if spell.duration.contains("10 минут") {
        100
    } else if spell.duration.contains("минут") {
        10
    } else if spell.duration.contains("8 часов") {
        4800
    } else if spell.duration.contains("2 часов") {
        1200
    } else if spell.duration.contains("дня") {
        14400
    } else {
        600
    };
    edits.break_concentration(world, pos);
    edits.token(world, pos).concentration = Some(Concentration {
        area: None,
        traits: Default::default(),
        spell: spell.name.clone(),
        until_round: round.saturating_add(
            rounds
                .saturating_mul(world.token(source).map_or(1, class::spells::longer))
                .min(14400),
        ),
        level: slot.unwrap_or(spell.level),
    });
}

fn pay_spell(
    world: &World,
    edits: &mut Changes,
    caster: &Token,
    sp: &crate::srd::Spell,
    slot: Option<(usize, u8)>,
) {
    if crate::own::is(&sp.id) {
        return pay_own(world, edits, caster, &sp.id);
    }
    spell_targets::reveal(world, edits, caster);
    if fields::spoken(sp) && !class::spells::subtle(caster) {
        hide::unhide(world, edits, caster);
    }
    class::spells::settle(world, edits, caster, sp, slot.map(|s| s.1));
    if slot.is_none() && sp.level > 0 {
        if let Some(index) = caster
            .character
            .as_deref()
            .and_then(|id| world.hero_index(id))
        {
            spend_initiate(world, edits, index, sp);
        }
    } else {
        spend_cast_slot(world, edits, slot);
    }
}

/// Своё умение — не заклинание: ни голоса, ни ячейки, только запас.
fn own_uses(world: &World, caster: &Token, id: &str) -> R {
    if ward::harmless(caster) {
        return Err(MIST.into());
    }
    let hero = world.hero_on(caster).ok_or("Нет героя.")?;
    let own = crate::own::feature(&hero.sheet, id).ok_or("У героя нет такого умения.")?;
    if own.max_uses(&hero.sheet).is_some() && hero.pool(id) == 0 {
        return Err(own.exhausted().into());
    }
    Ok(())
}

fn pay_own(world: &World, edits: &mut Changes, caster: &Token, id: &str) {
    // Урон выдаёт невидимку так же, как атака.
    let harms = |e: &crate::magic::Effect| matches!(e, crate::magic::Effect::Damage { .. });
    if crate::magic::recipe(id).is_some_and(|r| r.effects.iter().any(harms)) {
        spell_targets::reveal(world, edits, caster);
        hide::unhide(world, edits, caster);
    }
    let index = caster.character.as_deref();
    let Some(index) = index.and_then(|id| world.hero_index(id)) else {
        return;
    };
    let mut hero = edits
        .heroes
        .get(&index)
        .map_or_else(|| world.hero(index), parse_hero);
    let limited = crate::own::feature(&hero.sheet, id).and_then(|o| o.max_uses(&hero.sheet));
    if limited.is_some() {
        *hero.sheet.resources_spent.entry(id.to_owned()).or_default() += 1;
        hero.derived = hero::derive(&hero.sheet);
        edits.stage_hero(world, index, hero, false);
    }
}

pub(crate) fn spend_initiate(
    world: &World,
    edits: &mut Changes,
    index: usize,
    sp: &crate::srd::Spell,
) {
    let mut hero = edits
        .heroes
        .get(&index)
        .map(parse_hero)
        .unwrap_or_else(|| world.hero(index));
    if hero.sheet.granted.contains(&sp.id) {
        // Дар мастера одноразовый.
        hero.sheet.granted.retain(|id| id != &sp.id);
    } else if let Some(free) = crate::options::free(&hero.sheet, sp)
        && !matches!(&free, crate::options::Free::Pool(id) if hero.pool(id) == 0)
    {
        if let crate::options::Free::Pool(id) = free {
            *hero.sheet.resources_spent.entry(id).or_default() += 1;
            hero.derived = hero::derive(&hero.sheet);
        }
    } else {
        hero.sheet
            .resources_spent
            .insert(format!("initiate:{}", sp.id), 1);
    }
    hero.derived.actions = crate::casting::hero_actions(&hero.sheet, &hero.derived);
    edits.heroes.insert(index, hero_record(&hero));
}

/// Потратить ячейку в общих изменениях (поверх уже изменённого героя).
pub(crate) fn spend_cast_slot(world: &World, edits: &mut Changes, slot: Option<(usize, u8)>) {
    let Some((index, level)) = slot else { return };
    let mut hero = edits
        .heroes
        .get(&index)
        .map(parse_hero)
        .unwrap_or_else(|| world.hero(index));
    if let Some(combat) = &world.combat
        && combat.order.iter().any(|entry| {
            world
                .token(&entry.token)
                .is_some_and(|t| t.character.as_deref() == Some(hero.id.as_str()))
        })
    {
        hero.sheet
            .resources_spent
            .retain(|id, _| !id.starts_with(SLOT_TURN));
        hero.sheet.resources_spent.insert(slot_turn_key(combat), 1);
    }
    crate::casting::spend_slot(&mut hero.sheet, level);
    hero.derived.actions = crate::casting::hero_actions(&hero.sheet, &hero.derived);
    edits.heroes.insert(index, hero_record(&hero));
}

pub(crate) fn known_spell(hero: &Character, id: &str) -> bool {
    if crate::own::is(id) {
        return crate::own::feature(&hero.sheet, id).is_some();
    }
    crate::casting::known_spells(&hero.sheet)
        .iter()
        .any(|spell| spell == id)
}

/// Баффы и дебаффы конструктора магии на токене.
fn buffs(t: &Token) -> impl Iterator<Item = &'static crate::magic::Mods> + '_ {
    crate::magic::active(t.effects.iter().map(|e| e.condition.as_str()))
}

/// Прибавка баффов к атаке и урону оружием с учётом круга ячейки.
fn weapon_plus(t: &Token) -> i32 {
    t.effects
        .iter()
        .filter_map(|e| Some((crate::magic::mods(&e.condition)?, e.circle)))
        .map(|(m, circle)| {
            m.weapon_steps
                .iter()
                .filter(|[from, _]| circle >= *from)
                .map(|[_, bonus]| i32::from(*bonus))
                .next_back()
                .unwrap_or(i32::from(m.weapon))
        })
        .sum()
}

/// Любое лечение даёт цели максимум («Маяк надежды»).
pub(super) fn max_heal(t: &Token) -> bool {
    buffs(t).any(|m| m.max_heal)
}

/// Состояния для токена: пятнадцать из SRD, укрытие, «Уклонение» и горение.
pub(crate) fn is_state(id: &str) -> bool {
    matches!(
        id,
        "half-cover" | "three-quarters-cover" | "dodging" | "burning"
    ) || crate::articles::condition_ids().any(|c| c == id)
}

/// «Уклонение» действует, пока существо дееспособно и может двигаться.
fn dodges(t: &Token) -> bool {
    has(t, "dodging")
        && !has_any(
            t,
            &[
                "incapacitated",
                "grappled",
                "restrained",
                "paralyzed",
                "petrified",
                "stunned",
                "unconscious",
            ],
        )
}

pub(crate) fn has(t: &Token, id: &str) -> bool {
    if id == "frightened" && has(t, "heroism") {
        return false;
    }
    if buffs(t).any(|m| m.against.is_empty() && m.immune.iter().any(|x| x == id)) {
        return false;
    }
    (id == "unconscious" && t.hp().is_some_and(|hp| hp.max > 0 && hp.current == 0))
        || t.conditions.iter().any(|c| c == id)
        || t.effects.iter().any(|e| e.condition == id)
}
pub(crate) fn has_any(t: &Token, ids: &[&str]) -> bool {
    ids.iter().any(|id| has(t, id))
}
pub(crate) fn sheet_modifier(
    t: &Token,
    action: &SheetRoll,
    formula: &str,
) -> Option<(String, String)> {
    sheet_edges(t, &class::checks::Boons::default(), action, formula)
}
/// То же вместе с тем, что дают умения героя.
pub(super) fn sheet_edges(
    t: &Token,
    boons: &class::checks::Boons,
    action: &SheetRoll,
    formula: &str,
) -> Option<(String, String)> {
    let rest = formula.strip_prefix("1d20")?;
    let check = matches!(
        action,
        SheetRoll::Ability { .. } | SheetRoll::Skill { .. } | SheetRoll::Initiative
    );
    let attack = matches!(action, SheetRoll::Attack { .. } | SheetRoll::SpellAttack);
    let dex_save = *action
        == SheetRoll::Save {
            ability: Ability::Dex,
        };
    let mut labels = Vec::new();
    let hindered = if attack {
        &[
            ("blinded", "ослепление"),
            ("frightened", "испуг"),
            ("poisoned", "отравление"),
            ("prone", "сбит с ног"),
            ("restrained", "опутывание"),
        ][..]
    } else if *action == SheetRoll::Initiative {
        &[
            ("frightened", "испуг"),
            ("poisoned", "отравление"),
            ("incapacitated", "недееспособность"),
            ("stunned", "ошеломление"),
            ("paralyzed", "паралич"),
            ("petrified", "окаменение"),
            ("unconscious", "без сознания"),
        ][..]
    } else if check {
        &[("frightened", "испуг"), ("poisoned", "отравление")][..]
    } else if dex_save {
        &[("restrained", "опутывание")][..]
    } else {
        &[]
    };
    for (id, label) in hindered {
        if has(t, id) {
            labels.push(*label);
        }
    }
    if *action == SheetRoll::Initiative
        && t.system.get(rustforge_system_api::SURPRISED) == Some(true)
    {
        labels.push("врасплох");
    }
    labels.extend(boons.down);
    let disadvantage = !labels.is_empty();
    labels.extend(&boons.up);
    if boons.flat != 0 && matches!(action, SheetRoll::Save { .. }) {
        labels.push("аура");
    }
    labels.extend(boons.note);
    let helped = matches!(action, SheetRoll::Skill { skill } if aided(t, *skill));
    if helped {
        labels.push("помощь");
    }
    let invisible = has(t, "invisible") && (attack || matches!(action, SheetRoll::Initiative));
    let (save_bonus, save_advantage) = match action {
        SheetRoll::Save { ability } => save_buffs(t, *ability),
        _ => (0, false),
    };
    if save_bonus != 0 || save_advantage {
        labels.push("заклинание");
    }
    let dodging = dex_save && dodges(t);
    if dodging {
        labels.push("уклонение");
    }
    let advantage = !boons.up.is_empty()
        || helped
        || invisible
        || dodging
        || dex_save && has(t, "haste")
        || save_advantage;
    if invisible {
        labels.push("невидимость");
    }
    if dex_save && has(t, "haste") {
        labels.push("ускорение");
    }
    let spells = if attack || matches!(action, SheetRoll::Save { .. }) {
        spell_dice(t)
    } else {
        ""
    };
    if spells.contains("+1d4") {
        labels.push("благословение");
    }
    if spells.contains("-1d4") {
        labels.push("порча");
    }
    let extra_cover = if dex_save { cover(t) } else { 0 };
    if dex_save && has(t, "slow") {
        labels.push("замедление");
    }
    if extra_cover > 0 {
        labels.push("укрытие");
    }
    let fatigue = exhaustion::penalty(t);
    if fatigue > 0 {
        labels.push("истощение");
    }
    if labels.is_empty() {
        return None;
    }
    let dice = d20(advantage, disadvantage);
    Some((
        format!(
            "{dice}{rest}{:+}{spells}",
            boons.flat + extra_cover + save_bonus
                - fatigue
                - 2 * i32::from(dex_save && has(t, "slow"))
        ),
        labels.join(", "),
    ))
}
/// Досягаемость рукопашной атаки из её примечания; обычная — 5 футов.
fn melee_reach(note: &str) -> (u16, u16) {
    note.split_once("досягаемость ")
        .and_then(|(_, text)| range_in(text))
        .unwrap_or((5, 5))
}

/// Вернуть к жизни: героя — со сбросом спасбросков от смерти, существо —
/// снять отметку «Мёртв». `hp` 0 — полный максимум.
pub(super) fn revive(
    inner: &mut World,
    edits: &mut Changes,
    pos: (usize, usize),
    hp: u16,
) -> R<String> {
    let token = edits.token(inner, pos).clone();
    let old = token.hp().ok_or("Не заданы хиты.")?;
    let amount = if hp == 0 { old.max } else { hp.min(old.max) };
    if let Some(i) = token.character.as_ref().and_then(|id| inner.hero_index(id)) {
        let mut hero = edits
            .heroes
            .get(&i)
            .map_or_else(|| inner.hero(i), parse_hero);
        if hero.derived.hp > 0 {
            return Ok("цель жива".into());
        }
        hero.sheet.hp.current = Some(amount);
        hero.sheet.hp.death_successes = 0;
        hero.sheet.hp.death_failures = 0;
        hero.derived = hero::derive(&hero.sheet);
        edits.heroes.insert(i, hero_record(&hero));
    } else if old.current > 0 {
        return Ok("цель жива".into());
    }
    for (si, sd) in inner.scenes.iter().enumerate() {
        for (ti, t) in sd.tokens.iter().enumerate() {
            let same =
                (si, ti) == pos || (token.character.is_some() && t.character == token.character);
            if same {
                let t = edits.token(inner, (si, ti));
                t.set_hp(Some(TokenHp {
                    current: amount,
                    ..old
                }));
                t.health = None;
            }
        }
    }
    Ok(format!("возвращён к жизни · {amount} хитов"))
}

/// «Святилище» (SRD 5.2.1): кто атакует защищённого, делает спасбросок
/// Мудрости против СЛ заклинателя; провал — атака потеряна. Возвращает
/// запись для чата, если атака не состоялась.
fn sanctuary(inner: &mut World, attacker: &Token, target: &Token) -> R<Option<(String, bool)>> {
    let Some(ward) = target
        .effects
        .iter()
        .find(|e| e.condition == "sanctuary" && e.source.as_deref() != Some(attacker.id.as_str()))
    else {
        return Ok(None);
    };
    let dc = ward
        .source
        .as_deref()
        .and_then(|id| inner.token(id))
        .and_then(|t| inner.hero_on(t))
        .and_then(|h| h.system.stats("sanctuary").map(|s| s.dc))
        .unwrap_or(13);
    let (passed, roll) = save(inner, attacker, Ability::Wis, dc)?;
    let value = roll.map_or("автоматически".into(), |v| v.to_string());
    let result = if passed {
        "успех, атака идёт"
    } else {
        "провал, атака потеряна"
    };
    Ok(Some((
        format!(
            "«Святилище» · {} атакует {} · спасбросок Мдр {value} против СЛ {dc} · {result}",
            attacker.name, target.name
        ),
        !passed,
    )))
}

/// «Защита от смерти»: хиты упали до 0 — остаётся 1; возвращает эффект,
/// который надо снять.
fn death_ward(t: &Token, old: TokenHp, hp: &mut TokenHp) -> Option<String> {
    if old.current == 0 || hp.current > 0 {
        return None;
    }
    let e = t
        .effects
        .iter()
        .find(|e| crate::magic::mods(&e.condition).is_some_and(|m| m.death_ward))?;
    hp.current = 1;
    Some(e.condition.clone())
}
/// Прибавка и преимущество к спасброску от баффов конструктора магии.
fn save_buffs(t: &Token, ability: Ability) -> (i32, bool) {
    let bonus = buffs(t).map(|m| i32::from(m.saves)).sum();
    let advantage = buffs(t).any(|m| m.all_saves || m.advantage_saves.contains(&ability));
    (bonus, advantage)
}
fn cover(t: &Token) -> i32 {
    if has(t, "three-quarters-cover") {
        5
    } else if has(t, "half-cover") {
        2
    } else {
        0
    }
}
/// Схваченный бьёт с помехой всех, кроме схватившего (SRD 5.2.1). Если мастер
/// отметил «Схвачен» вручную, схвативший неизвестен: помеха только по тем,
/// кто дальше 5 футов, — держать он точно не может.
fn held_by_another(from: &Token, to: &Token, near: bool) -> bool {
    if !has(from, "grappled") {
        return false;
    }
    let recorded: Option<String> = from.system.get(terms::GRAPPLER);
    let mut holders = from
        .effects
        .iter()
        .filter(|e| e.condition == "grappled")
        .filter_map(|e| e.source.as_deref())
        .chain(recorded.as_deref())
        .peekable();
    if holders.peek().is_none() {
        return !near;
    }
    holders.all(|id| id != to.id)
}
/// Мешает ли дальнобойной атаке враг в 5 футах от стрелка: он видит стрелка
/// и дееспособен (SRD 5.2.1). Во время боя считаются только его участники;
/// кого мастер отметил союзником или нейтральным, тот героям не враг.
fn crowded(w: &World, scene: usize, from: &Token) -> bool {
    use rustforge_protocol::Disposition::{Friendly, Neutral};
    let sd = &w.scenes[scene];
    let fight = w.combat.as_ref().filter(|_| w.fight_here(&sd.scene.id));
    let peaceful = |t: &Token| matches!(t.disposition, Some(Friendly | Neutral));
    let side = ability::players_side(from);
    sd.tokens.iter().any(|t| {
        t.id != from.id
            && fight.is_none_or(|c| c.in_order(&t.id))
            && ability::players_side(t) != side
            && !peaceful(from)
            && !peaceful(t)
            && within(&sd.scene.grid, from, t, 5)
            && t.hp().is_none_or(|hp| hp.max == 0 || hp.current > 0)
            && !has_any(
                t,
                &[
                    "blinded",
                    "incapacitated",
                    "stunned",
                    "paralyzed",
                    "petrified",
                    "unconscious",
                ],
            )
            && (!has(from, "invisible") || has(t, "see-invisibility"))
    })
}
/// «Огонь фей» и «Сияющая кара»: невидимость не прячет.
fn outlined(t: &Token) -> bool {
    has_any(t, &["faerie-fire", "shining-smite"])
}

const SEALED_OFF: &str = "«Упругая сфера» ничего не пропускает ни внутрь, ни наружу.";
const MIST: &str = "В газообразной форме нельзя ни атаковать, ни творить заклинания.";

/// Атака Силой: у героя — по листу, у существа — рукопашная, если Сила не
/// хуже Ловкости.
fn strong_blow(from: &Token, rule: &AttackRule) -> bool {
    match &rule.own {
        Some(a) => a.strength,
        None => !rule.ranged && monster(from).is_some_and(|m| m.abilities[0] >= m.abilities[1]),
    }
}

/// `crowded` — дальнобойной атаке мешает враг рядом.
fn attack_edges(
    from: &Token,
    kind: Option<crate::creature::CreatureType>,
    to: &Token,
    near: bool,
    crowded: bool,
) -> (bool, bool) {
    let advantage = has_any(
        to,
        &[
            "blinded",
            "restrained",
            "stunned",
            "paralyzed",
            "petrified",
            "unconscious",
        ],
    ) || (has(from, "invisible") && !has(to, "see-invisibility"))
        || (has(to, "prone") && near)
        || buffs(from).any(|m| m.advantage_attacks)
        || buffs(to).any(|m| m.attackers_advantage)
        || to
            .effects
            .iter()
            .any(|e| e.condition == mastery::VEXED && e.source.as_deref() == Some(&from.id))
        || help::distracted(from, to);
    let disadvantage = buffs(to).any(|m| {
        m.attackers_disadvantage
            && (m.against.is_empty() || kind.is_some_and(|k| m.against.contains(&k)))
    }) || (dodges(to) && !has(to, "blinded"))
        || buffs(from).any(|m| m.disadvantage_attacks)
        || has(from, mastery::SAPPED)
        || has_any(
            from,
            &["blinded", "frightened", "poisoned", "prone", "restrained"],
        )
        || (has(to, "invisible") && !has(from, "see-invisibility") && !outlined(to))
        || (has(to, "prone") && !near)
        || held_by_another(from, to, near)
        || crowded;
    (advantage, disadvantage)
}
fn spell_dice(t: &Token) -> &'static str {
    match (has(t, "bless"), has(t, "bane")) {
        (true, true) => "+1d4-1d4",
        (true, false) => "+1d4",
        (false, true) => "-1d4",
        _ => "",
    }
}
/// Атака или спасбросок: «Благословение» и «Порча» добавляют свою кость.
fn roll_d20(inner: &mut World, bonus: i32, adv: bool, dis: bool, t: &Token) -> R<RollResult> {
    let dice = d20(adv, dis);
    Ok(Formula::parse(&format!("{dice}{bonus:+}{}", spell_dice(t)))?.roll(&mut inner.rng))
}
fn d20(adv: bool, dis: bool) -> &'static str {
    match (adv, dis) {
        (true, false) => "2d20kh1",
        (false, true) => "2d20kl1",
        _ => "1d20",
    }
}
/// Бонус навыка: у героя — из листа, у существа — из блока характеристик.
fn skill_bonus(inner: &World, t: &Token, skill: Skill) -> i32 {
    if beast_form(t).is_none()
        && let Some(hero) = inner.hero_on(t)
    {
        let line = hero.derived.skills.iter().find(|s| s.skill == skill);
        return line.map_or(0, |s| i32::from(s.bonus));
    }
    monster(t).map_or(0, |m| m.skill(skill))
}
/// Проверка навыка с состояниями токена: испуг и отравление — помеха,
/// истощение — штраф. «Благословение» проверкам не помогает. Возвращает
/// итог и пометку для хроники.
pub(crate) fn check(inner: &mut World, t: &Token, skill: Skill) -> R<(i32, &'static str)> {
    check_roll(inner, t, skill).map(|(roll, note)| (roll.total, note))
}
/// То же броском целиком: умения ещё могут его исправить.
fn check_roll(inner: &mut World, t: &Token, skill: Skill) -> R<(RollResult, &'static str)> {
    check_with(inner, t, skill, None, false)
}
/// Чистая проверка характеристики.
pub(crate) fn ability_check(inner: &mut World, t: &Token, ability: Ability) -> R<i32> {
    if let Some(h) = inner.hero_on(t).filter(|_| beast_form(t).is_none()) {
        let what = SheetRoll::Ability { ability };
        return Ok(class::checks::from_sheet(inner, &h, &what)?.0.total);
    }
    let base = monster(t).map_or(0, |m| {
        i32::from(crate::hero::modifier(m.abilities[ability.index()]))
    });
    let bonus = base - exhaustion::penalty(t);
    let hindered = has_any(t, &["frightened", "poisoned"]);
    let formula = format!("{}{bonus:+}", d20(false, hindered));
    Ok(Formula::parse(&formula)?.roll(&mut inner.rng).total)
}
/// Проверка с инструментом: `own` — бонус с владением инструментом, если он
/// лучше навыка; `edge` — преимущество от самого инструмента.
pub(crate) fn tool_check(
    inner: &mut World,
    t: &Token,
    skill: Skill,
    own: Option<i32>,
    edge: bool,
) -> R<(i32, &'static str)> {
    check_with(inner, t, skill, own, edge).map(|(roll, note)| (roll.total, note))
}
fn check_with(
    inner: &mut World,
    t: &Token,
    skill: Skill,
    own: Option<i32>,
    edge: bool,
) -> R<(RollResult, &'static str)> {
    let what = SheetRoll::Skill { skill };
    let hero = inner.hero_on(t).filter(|_| beast_form(t).is_none());
    let boons = match &hero {
        Some(h) => class::checks::boons(inner, Some(t), h, &what),
        None => {
            let mut own = class::checks::Boons::default();
            class::checks::spelled(t, &what, &mut own);
            own
        }
    };
    let hindered = has_any(t, &["frightened", "poisoned"]) || boons.down.is_some();
    let helped = edge || aided(t, skill) || !boons.up.is_empty();
    let base = skill_bonus(inner, t, skill);
    let bonus = own.map_or(base, |n| n.max(base)) + boons.flat - exhaustion::penalty(t);
    let formula = format!("{}{bonus:+}", d20(helped, hindered));
    let mut roll = Formula::parse(&formula)?.roll(&mut inner.rng);
    if let Some(h) = &hero {
        class::checks::polish(inner, h, &what, &mut roll)?;
        // «Надёжный талант» считает и владение инструментом.
        if own.is_some() && h.system.is("rogue", 7) && kept(&roll) < 10 {
            class::set_die(&mut roll, 10);
        }
    }
    Ok((roll, edge_note(helped, hindered)))
}
/// Пометка к броску для хроники.
fn edge_note(adv: bool, dis: bool) -> &'static str {
    match (adv, dis) {
        (true, false) => " с преимуществом",
        (false, true) => " с помехой",
        _ => "",
    }
}
fn kept(roll: &RollResult) -> u32 {
    match &roll.terms[0] {
        RollTerm::Dice { dice, .. } => dice.iter().find(|d| d.kept).map_or(0, |d| d.value),
        _ => 0,
    }
}
fn dice_total(roll: &RollResult) -> i32 {
    roll.terms
        .iter()
        .map(|t| {
            if let RollTerm::Dice { subtotal, .. } = t {
                *subtotal
            } else {
                0
            }
        })
        .sum()
}
pub(crate) fn save(
    inner: &mut World,
    t: &Token,
    ability: Ability,
    dc: u8,
) -> R<(bool, Option<i32>)> {
    save_with(inner, t, ability, dc, false, false)
}

/// Бонус спасброска из листа героя или блока существа.
fn save_bonus(w: &World, t: &Token, ability: Ability) -> i32 {
    w.hero_on(t)
        .filter(|_| beast_form(t).is_none())
        .and_then(|c| {
            let line = c.derived.saves.iter().find(|s| s.ability == ability)?;
            Some(i32::from(line.bonus))
        })
        .or_else(|| monster(t).map(|m| m.save(ability)))
        .unwrap_or(0)
}

/// Насколько хорош для цели этот спасбросок, когда она выбирает сама:
/// преимущество и помеха — примерно пять очков.
fn save_edge(w: &World, t: &Token, ability: Ability) -> i32 {
    let (bonus, advantage) = save_buffs(t, ability);
    let dex = ability == Ability::Dex;
    let (able, shaky) = class::save::edges(w, t, ability);
    let up = advantage || able || dex && (has(t, "haste") || dodges(t));
    let down = shaky || dex && has(t, "restrained");
    save_bonus(w, t, ability) + class::auras::bonus(w, t) + bonus
        - 2 * i32::from(dex && has(t, "slow"))
        + 5 * (i32::from(up) - i32::from(down))
}

/// Спасбросок с преимуществом или помехой от самого эффекта.
fn save_with(
    inner: &mut World,
    t: &Token,
    ability: Ability,
    dc: u8,
    advantage: bool,
    disadvantage: bool,
) -> R<(bool, Option<i32>)> {
    let physical = matches!(ability, Ability::Str | Ability::Dex);
    if physical && has_any(t, &["stunned", "paralyzed", "petrified", "unconscious"]) {
        return resist::verdict(inner, t, ability, dc, (false, None));
    }
    let bonus = save_bonus(inner, t, ability);
    let dex = ability == Ability::Dex;
    let (mut spell_bonus, spell_advantage) = save_buffs(t, ability);
    let dice: Vec<String> = buffs(t)
        .filter(|m| !m.save_dice.is_empty())
        .map(|m| m.save_dice.clone())
        .collect();
    for d in dice {
        spell_bonus += Formula::parse(&d)?.roll(&mut inner.rng).total;
    }
    let (up, down) = class::save::edges(inner, t, ability);
    let down = down | class::spells::heightened(t);
    let mut roll = roll_d20(
        inner,
        bonus + spell_bonus + class::auras::bonus(inner, t) - exhaustion::penalty(t)
            + if dex {
                cover(t).max(class::auras::shelter(inner, t)) - 2 * i32::from(has(t, "slow"))
            } else {
                0
            },
        dex && (has(t, "haste") || dodges(t)) || spell_advantage || advantage || up,
        dex && has(t, "restrained") || disadvantage || down,
        t,
    )?;
    class::lucky(inner, t, &mut roll)?;
    class::save::steadied(t);
    class::save::rescue(inner, t, ability, dc, &mut roll)?;
    let result = roll.total;
    let outcome = (result >= i32::from(dc), Some(result));
    resist::verdict(inner, t, ability, dc, outcome)
}

fn damage_kind(text: &str) -> &'static str {
    [
        ("электр", "электр"),
        ("молни", "электр"),
        ("огн", "огн"),
        ("огон", "огн"),
        ("холод", "холод"),
        ("гром", "зву"),
        ("зву", "зву"),
        ("кислот", "кислот"),
        ("силов", "силов"),
        ("излучен", "излучен"),
        ("некрот", "некрот"),
        ("псих", "псих"),
        ("колющ", "колющ"),
        ("дробящ", "дробящ"),
        ("рубящ", "рубящ"),
    ]
    .into_iter()
    .find_map(|(word, kind)| text.contains(word).then_some(kind))
    .unwrap_or_else(|| {
        if text
            .split(|c: char| !c.is_alphabetic())
            .any(|word| word.starts_with("яд"))
        {
            "яд"
        } else {
            ""
        }
    })
}

/// Ракшаса уязвим к колющему урону только от оружия того, кто под
/// «Благословением».
const BLESSED_ONLY: &str = "Благословение";
fn blessed_blow(from: &Token, to: &Token, kind: &str) -> bool {
    has(from, "bless")
        && damage_kind(&kind.to_lowercase()) == "колющ"
        && monster(to).is_some_and(|m| m.vulnerable.contains(BLESSED_ONLY))
}

pub(crate) fn adjust_damage(inner: &World, t: &Token, base: u16, kind: &str) -> u16 {
    let parsed = damage_kind(&kind.to_lowercase());
    let kind = if parsed.is_empty() { kind } else { parsed };
    let text_matches = |text: &str| {
        !kind.is_empty()
            && text
                .to_lowercase()
                .split([',', ';'])
                .any(|word| damage_kind(word.trim()) == kind)
    };
    let worn = gear::of(inner, t).unwrap_or_default();
    let (proof, shot, weak) = gear::shares(&worn, kind);
    if proof || monster(t).is_some_and(|m| text_matches(&m.immune)) {
        return 0;
    }
    if kind == "зву" && fields::silent(inner, t) {
        return 0;
    }
    if !kind.is_empty()
        && buffs(t).any(|m| {
            m.immune_damage
                .iter()
                .any(|r| damage_kind(&r.to_lowercase()) == kind)
        })
    {
        return 0;
    }
    // Сопротивление и уязвимость — по разу; сначала половина, потом вдвое
    // (SRD 5.2.1).
    let vulnerable = weak
        || monster(t)
            .is_some_and(|m| !m.vulnerable.contains(BLESSED_ONLY) && text_matches(&m.vulnerable));
    let base = ward::softened(inner, t, kind, base);
    let double = |n: u16| if vulnerable { n.saturating_mul(2) } else { n };
    // Врождённое сопротивление — из данных вида; умения действуют, только пока
    // включены (ярость).
    let hero_resists = !kind.is_empty()
        && inner.hero_on(t).is_some_and(|h| {
            hero::resists(&h.sheet)
                .iter()
                .any(|r| damage_kind(&r.to_lowercase()) == kind)
        });
    let warded = ((has(t, "stoneskin") || turn::raging(t))
        && matches!(kind, "дробящ" | "колющ" | "рубящ"))
        || (has(t, "protection-from-poison") && kind == "яд")
        || class::softens(inner, t, kind);
    let spell_resist = !kind.is_empty()
        && (buffs(t).any(|m| {
            m.resist
                .iter()
                .any(|r| r == "all" || damage_kind(&r.to_lowercase()) == kind)
        }) || t.effects.iter().any(|e| {
            e.condition.split_once(':').is_some_and(|(id, chosen)| {
                chosen == kind
                    && (id == "summon-dragon"
                        || crate::magic::mods(id)
                            .is_some_and(|m| !m.resist_choice.is_empty() && !m.soften))
            })
        }));
    if warded
        || shot
        || spell_resist
        || has(t, "petrified")
        || hero_resists
        || monster(t).is_some_and(|m| text_matches(&m.resist))
    {
        double(base / 2)
    } else {
        double(base)
    }
}

/// Как область заклинания влияет на стол (SRD 5.2.1): ядро знает только свойства.
fn area_traits(id: &str) -> rustforge_protocol::combat::AreaTraits {
    use rustforge_protocol::combat::AreaTraits;
    match id {
        // «Паутина» и «Рост шипов»: труднопроходимая местность.
        "web" | "spike-growth" => AreaTraits {
            difficult: true,
            ..Default::default()
        },
        // Магическая тьма: сильно заслоняет, истинное зрение видит сквозь неё.
        "darkness" => AreaTraits {
            obscures: true,
            truesight_pierces: true,
            ..Default::default()
        },
        "fog-cloud" => AreaTraits {
            obscures: true,
            ..Default::default()
        },
        "silence" => AreaTraits {
            silences: true,
            ..Default::default()
        },
        _ => crate::magic::recipe(id)
            .and_then(|r| r.area.as_ref())
            .map(|a| AreaTraits {
                difficult: a.difficult,
                obscures: a.obscures,
                ..Default::default()
            })
            .unwrap_or_default(),
    }
}

/// Область создана заклинанием `id`: подпись области — его название из SRD.
fn area_is(a: &PlacedArea, id: &str) -> bool {
    rules::spell(id).is_some_and(|s| s.name == a.label)
}

fn includes(a: &PlacedArea, px: f32, point: geo::Pt) -> bool {
    rustforge_system_api::grid::area_contains(a, px, point)
}

/// Кнопки карточки: под уроном — «Применить», «Половину», «Вдвое», под
/// лечением — «Лечение», под попаданием атаки — «Применить урон».
pub(crate) fn card_buttons(body: &ChatBody) -> Vec<rustforge_protocol::CardButton> {
    use rustforge_protocol::{ButtonWho, CardButton};
    // Свободный бросок с пометкой «урон» применяет мастер: иначе игрок менял
    // бы хиты любой формулой. Урон атаки, которую разрешил сервер, — результат
    // действия, его применяет и сам атакующий.
    let button = |id: &str, label: &str, targets: bool, who: ButtonWho| CardButton {
        id: id.into(),
        label: label.into(),
        who,
        targets,
    };
    let master = ButtonWho::Master;
    match body {
        ChatBody::Roll {
            effect: Some(RollEffect::Damage),
            ..
        } => vec![
            button("apply", "Применить", true, master),
            button("half", "Половину", true, master),
            button("double", "Вдвое", true, master),
        ],
        ChatBody::Roll {
            effect: Some(RollEffect::Healing),
            ..
        } => vec![button("heal", "Лечение", true, master)],
        ChatBody::Strike { outcome } if outcome.damage.is_some() && !outcome.applied => {
            vec![button(
                "applyHit",
                "Применить урон",
                false,
                ButtonWho::Everyone,
            )]
        }
        _ => Vec::new(),
    }
}

pub(crate) fn walking_speed(world: &World, token: &Token) -> u16 {
    let base = if let Some(form) = beast_form(token) {
        form.speed
            .split_whitespace()
            .next()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0)
    } else if token
        .system
        .get::<crate::summons::Summon>(crate::summons::SUMMON)
        .is_some_and(|s| s.spell == "phantom-steed")
    {
        100
    } else if let Some(hero) = token.character.as_ref().and_then(|id| world.hero_by_id(id)) {
        u16::from(hero.derived.speed)
    } else {
        // В бестиарии первой указана обычная скорость, затем плавание, полёт и т. п.
        token
            .stat
            .as_ref()
            .and_then(|id| world.wiki.get(&format!("monster/{id}")))
            .and_then(|article| article.facts.iter().find(|fact| fact.label == "Скорость"))
            .and_then(|fact| fact.value.split_whitespace().next())
            .and_then(|speed| speed.parse::<u8>().ok())
            .map_or(30, u16::from)
    };
    slowed(token, base)
}

/// Скорость `base` с учётом состояний и заклинаний на токене.
fn slowed(token: &Token, base: u16) -> u16 {
    if has_any(
        token,
        &[
            "grappled",
            "power-word-stop",
            "haste-fatigue",
            "restrained",
            "paralyzed",
            "unconscious",
            "petrified",
            "speed-zero",
        ],
    ) {
        return 0;
    }
    let adjusted = base
        .saturating_add(10 * u16::from(has(token, "longstrider")))
        .saturating_add_signed(buffs(token).map(|m| i16::from(m.speed)).sum())
        .saturating_add(10 * u16::from(has(token, class::deeds::LARGE)))
        .saturating_sub(15 * u16::from(has(token, class::strike::HAMSTRUNG)))
        .saturating_sub(10 * u16::from(has(token, class::strike::CHILLED)))
        .saturating_sub(exhaustion::slower(token))
        .saturating_sub(if has(token, mastery::SLOWED) { 10 } else { 0 })
        .saturating_mul(if has(token, "haste") { 2 } else { 1 });
    let adjusted = if has(token, "slow") {
        adjusted / 2
    } else {
        adjusted
    };
    let adjusted = if has(token, "speed-half") {
        adjusted / 2
    } else {
        adjusted
    };
    if has(token, "prone") {
        adjusted / 2
    } else {
        adjusted
    }
}

/// Нет токена героя на активной сцене.
pub(crate) const NO_TOKEN: &str = "Поставьте героя на активную сцену: действие идёт от его токена.";

impl Ctx<'_> {
    /// Чем заклинание платит в ход этого токена.
    fn spell_price(&self, source: &str, id: &str) -> R<&'static str> {
        let sp = rules::spell(id).ok_or("Нет такого заклинания.")?;
        if crate::own::is(id) {
            return Ok(crate::casting::spell_cost(sp));
        }
        let cost = class::spells::cost(&self.lock(), source, sp)?;
        Ok(if cost == crate::casting::ACTION {
            MAGIC
        } else {
            cost
        })
    }

    /// Бросок при замедлении выполняется только после проверки целей и ячейки.
    fn slow_failure(
        &self,
        w: &mut World,
        actor: &str,
        caster: &Token,
        sp: &crate::srd::Spell,
        slot: Option<(usize, u8)>,
    ) -> R<bool> {
        if class::spells::subtle(caster) || crate::own::is(&sp.id) {
            return Ok(false);
        }
        if self.countered(w, actor, caster, sp)? {
            return Ok(true);
        }
        if !has(caster, "slow")
            || !sp
                .components
                .split('(')
                .next()
                .unwrap_or("")
                .split(',')
                .any(|c| c.trim() == "С")
            || Formula::parse("1d4")?.roll(&mut w.rng).total != 1
        {
            return Ok(false);
        }
        let mut edits = Changes::default();
        pay_spell(w, &mut edits, caster, sp, slot);
        let audience = if w.player_sees(&caster.id) {
            Audience::Public
        } else {
            Audience::Master
        };
        let note = entry(
            w,
            actor,
            audience,
            ChatBody::Text {
                text: format!(
                    "{} · «{}» не удалось из-за замедления.",
                    caster.name, sp.name
                ),
            },
            0,
        );
        self.commit_battle(w, edits, &[note], None)?;
        Ok(true)
    }

    /// Действие героя из общего списка: атака, заклинание или предмет.
    /// Цель и шаблон области присылает клиент, всё остальное решает сервер.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn use_action(
        &self,
        actor: &str,
        hero: &str,
        action: &str,
        target: Option<String>,
        placement: Option<PlacedArea>,
        cell: Option<[i32; 2]>,
        choice: Option<String>,
        targets: Option<Vec<String>>,
    ) -> R {
        let (found, token) = {
            let inner = self.lock();
            let i = inner.editable(actor, hero)?;
            let c = inner.hero(i);
            if c.system.draft {
                return Err("Сначала закончите создание героя.".into());
            }
            let found = crate::casting::hero_actions(&c.sheet, &c.derived)
                .into_iter()
                .find(|a| a.id == action)
                .ok_or("У героя нет такого действия.")?;
            let of_hero = |sd: &rustforge_system_api::SceneData| {
                sd.tokens
                    .iter()
                    .filter(|t| t.character.as_deref() == Some(hero))
                    .filter(|t| inner.controls_token(actor, t))
                    // Токенов героя может быть два: скрытый не действует,
                    // пока на сцене есть открытый.
                    .min_by_key(|t| t.hidden)
                    .map(|t| t.id.clone())
            };
            // Мастер может смотреть не ту сцену, где играют: его герой
            // действует с любой сцены, где стоит токен.
            let token = of_hero(inner.scene_for(actor)).or_else(|| {
                (actor == MASTER_ID)
                    .then(|| inner.scenes.iter().find_map(of_hero))
                    .flatten()
            });
            (found, token)
        };
        if let Some(why) = found.unavailable {
            return Err(why);
        }
        let (kind, id) = action.split_once(':').ok_or("Неизвестное действие.")?;
        // Умения мастера идут той же дорогой, но заклинаниями не считаются.
        let feature = crate::own::is(id);
        let ritual = kind == "spell" && choice.as_deref() == Some("ritual");
        if kind == "spell" {
            let sp = rules::spell(id).ok_or("Нет такого заклинания.")?;
            if ritual
                && (!sp.ritual || (found.aim != crate::casting::ActionAim::None && id != "silence"))
            {
                return Err("Это заклинание нельзя сотворить таким ритуалом.".into());
            }
            let inner = self.lock();
            if let Some(caster) = token.as_deref().and_then(|t| inner.token(t))
                && !class::spells::subtle(caster)
            {
                fields::check_voice(&inner, caster, id)?;
            }
            if (ritual || sp.time.starts_with(|c: char| c.is_ascii_digit()))
                && token
                    .as_deref()
                    .is_some_and(|t| inner.combat.as_ref().is_some_and(|c| c.in_order(t)))
            {
                return Err(
                    "Длительное сотворение требует нескольких ходов. Согласуйте его с мастером."
                        .into(),
                );
            }
        }
        if let Some(source) = token.as_deref()
            && self
                .lock()
                .token(source)
                .is_some_and(|t| beast_form(t).is_some())
            && !matches!(kind, "dash" | "disengage" | "std" | "feat" | "rage")
            && !feature
        {
            return Err("В форме зверя откройте действия формы на токене.".into());
        }
        let (choice, form) = if id == "polymorph" {
            let (slot, form) = choice
                .as_deref()
                .and_then(|c| c.split_once('|'))
                .ok_or("Выберите форму зверя.")?;
            (Some(slot.to_string()), Some(form.to_string()))
        } else if kind == "spell" && !found.variants.is_empty() {
            // «Круг|вариант»: например, «2|deafened» у «Слепоты/глухоты».
            let options: Vec<String> = found.variants.iter().map(|v| v.id.clone()).collect();
            let (slot, variant) = match choice.as_deref() {
                Some(c) if c.contains('|') => c.split_once('|').expect("есть «|»"),
                c => (c.unwrap_or(""), options[0].as_str()),
            };
            if !options.iter().any(|o| o == variant) {
                return Err("Нет такого варианта.".into());
            }
            (
                Some(slot.to_string()).filter(|s| !s.is_empty()),
                Some(variant.to_string()),
            )
        } else {
            (choice, None)
        };
        let requested = if kind == "spell"
            && (found.aim != crate::casting::ActionAim::Cell
                || id == "knock"
                || crate::magic::teleport(id).is_some())
        {
            choice
                .as_deref()
                .filter(|_| !ritual)
                .map(str::parse::<u8>)
                .transpose()
                .map_err(|_| "Неверный круг.")?
        } else {
            None
        };
        if kind == "spell"
            && !feature
            && token
                .as_deref()
                .is_some_and(|t| self.lock().token(t).is_some_and(|t| has(t, turn::RAGE)))
        {
            return Err("В ярости нельзя творить заклинания.".into());
        }
        if kind == "spell" && id == blade::GUIDED {
            let source = token.ok_or(NO_TOKEN)?;
            let target = target.ok_or("Выберите цель.")?;
            let form = form.ok_or("Выберите оружие.")?;
            return self.true_strike(actor, &source, &target, &form);
        }
        if ritual && id == "silence" {
            return self.cast_area(
                actor,
                &token.ok_or(NO_TOKEN)?,
                id,
                placement.ok_or("Укажите область.")?,
                None,
                None,
                true,
            );
        }
        if kind == "spell" && id == "knock" {
            let source = token.ok_or(NO_TOKEN)?;
            return self.with_cost(actor, Some(&source), crate::casting::ACTION, || {
                self.knock(
                    actor,
                    &source,
                    target.as_deref().ok_or("Выберите замок.")?,
                    requested,
                )
            });
        }
        if kind == "spell" && id == "mage-hand" {
            let source = token.ok_or(NO_TOKEN)?;
            return self.with_cost(actor, Some(&source), crate::casting::ACTION, || {
                self.mage_hand(
                    actor,
                    &source,
                    cell.ok_or("Выберите клетку для руки.")?,
                    choice.as_deref(),
                )
            });
        }
        if kind == "spell"
            && let Some(feet) = crate::magic::teleport(id)
        {
            let source = token.ok_or(NO_TOKEN)?;
            let destination = cell.ok_or("Выберите клетку для телепортации.")?;
            let cost = self.spell_price(&source, id)?;
            return self.with_cost(actor, Some(&source), cost, || {
                self.misty_step(actor, &source, id, feet, destination, requested)
            });
        }
        // Конструктор магии: «на себя» — без выбора цели.
        let on_self = kind == "spell"
            && crate::casting::area_rule(id).is_none()
            && crate::summons::rule(id).is_none()
            && crate::magic::recipe(id).is_some_and(|r| r.target == crate::magic::Target::Caster);
        let targets = if on_self {
            Some(vec![token.clone().ok_or(NO_TOKEN)?])
        } else {
            targets
        };
        if kind == "feat" {
            let pick = class::deeds::Pick {
                choice,
                target,
                targets: targets.unwrap_or_default(),
                placement,
                cell,
            };
            return self.deed(actor, hero, &token.ok_or(NO_TOKEN)?, id, pick);
        }
        if targets.is_some()
            || (kind == "spell"
                && crate::casting::group_limit(id, 1, 1).is_some()
                && !matches!(
                    id,
                    "scorching-ray"
                        | "eldritch-blast"
                        | "magic-missile"
                        | "mass-healing-word"
                        | "chain-lightning"
                ))
        {
            let source = token.ok_or(NO_TOKEN)?;
            let ids = targets.unwrap_or_else(|| target.into_iter().collect());
            if ids.is_empty() || ids.len() > 11 || crate::casting::group_limit(id, 1, 1).is_none() {
                return Err("Некорректный набор целей.".into());
            }
            let cost = if recall(&self.lock(), &source, id).is_some() {
                crate::casting::BONUS
            } else {
                self.spell_price(&source, id)?
            };
            return self.with_cost(actor, Some(&source), cost, || {
                if matches!(id, "scorching-ray" | "eldritch-blast") {
                    self.strike(
                        actor,
                        &source,
                        &ids[0],
                        AttackChoice::Spell(id.into()),
                        requested,
                        Some(&ids),
                    )?;
                    if let Some(target) = ids
                        .iter()
                        .find(|id| self.lock().token(id).is_some_and(|t| t.character.is_none()))
                    {
                        self.start_combat_for_attack(&source, Some(target));
                    }
                    Ok(())
                } else {
                    self.spell_targets(actor, &source, id, &ids, requested, cell, form.as_deref())
                }
            });
        }
        let target = || target.clone().ok_or_else(|| "Выберите цель.".to_owned());
        match (kind, found.aim) {
            ("item", _) => self.inventory_act(
                actor,
                hero,
                crate::actions::InventoryAction::Use {
                    item: id.into(),
                    spell: None,
                    charges: 1,
                },
            ),
            ("weapon" | "offhand" | "cleave", _) => {
                let i = id.parse().map_err(|_| "Нет такой атаки.")?;
                let option = choice.filter(|c| found.choices.iter().any(|x| x.id == *c));
                self.battle_act(
                    actor,
                    BattleAction::Attack {
                        source: token.ok_or(NO_TOKEN)?,
                        target: target()?,
                        attack: match kind {
                            "offhand" => AttackChoice::Offhand(i),
                            "cleave" => AttackChoice::Cleave(i),
                            _ if option.as_deref().is_some_and(|c| c != "hit") => {
                                AttackChoice::Unarmed(option.expect("вариант выбран"))
                            }
                            _ => AttackChoice::Weapon(i),
                        },
                    },
                )
            }
            ("spell", crate::casting::ActionAim::Cell) => {
                let cell = cell.ok_or("Выберите клетку на карте.")?;
                let choice = choice.ok_or("Выберите, кого призвать.")?;
                let token = token.ok_or(NO_TOKEN)?;
                let rule = crate::summons::rule(id).ok_or("Это заклинание никого не призывает.")?;
                // Ритуал вне боя не стоит ни ячейки, ни ресурса хода.
                let means = if rule.ritual && self.lock().combat.is_none() {
                    crate::summons::Means::Ritual
                } else {
                    crate::summons::Means::Slot
                };
                let cost = self.spell_price(&token, id)?;
                self.with_cost(actor, Some(&token), cost, || {
                    self.summon(actor, hero, rule, &choice, cell, &token, means)
                })
            }
            ("spell", crate::casting::ActionAim::Area) => self.battle_at_slot(
                actor,
                BattleAction::Area {
                    source: token.ok_or(NO_TOKEN)?,
                    spell: id.into(),
                    placement: placement.ok_or("Поставьте шаблон области на карту.")?,
                },
                requested,
            ),
            ("spell", crate::casting::ActionAim::Token)
                if rules::spell(id).is_some_and(crate::casting::targeted) =>
            {
                let source = token.ok_or(NO_TOKEN)?;
                let target = target()?;
                let cost = self.spell_price(&source, id)?;
                self.with_cost(actor, Some(&source), cost, || {
                    self.cast_target(actor, &source, &target, id, requested)
                })
            }
            ("spell", crate::casting::ActionAim::Token) => self.battle_at_slot(
                actor,
                BattleAction::Attack {
                    source: token.ok_or(NO_TOKEN)?,
                    target: target()?,
                    attack: AttackChoice::Spell(id.into()),
                },
                requested,
            ),
            ("spell", _) => {
                let cost = self.spell_price(token.as_deref().unwrap_or_default(), id)?;
                self.with_cost(actor, token.as_deref(), cost, || {
                    self.cast_plain(actor, hero, id, token.as_deref(), requested, ritual)
                })
            }
            ("turn", _) => {
                let source = token.ok_or(NO_TOKEN)?;
                self.with_cost(actor, Some(&source), crate::casting::ACTION, || {
                    self.turn_undead(actor, &source)
                })
            }
            ("escape", _) => self.escape(actor, &token.ok_or(NO_TOKEN)?),
            ("release", _) => self.release(actor, &token.ok_or(NO_TOKEN)?, &target()?),
            ("dash", _) => self.dash(actor, &token.ok_or(NO_TOKEN)?),
            ("disengage", _) => self.disengage(actor, &token.ok_or(NO_TOKEN)?),
            ("help", _) => {
                // Без навыка — отвлечь врага, иначе помочь с проверкой.
                let skill = match id {
                    "check" => {
                        let id = choice.ok_or("Выберите навык.")?;
                        let skill = serde_json::from_value(serde_json::Value::String(id));
                        Some(skill.map_err(|_| "Нет такого навыка.")?)
                    }
                    _ => None,
                };
                self.help(actor, &token.ok_or(NO_TOKEN)?, &target()?, skill)
            }
            ("std", _) if id == "ready" => Err("Откройте окно «Подготовка».".into()),
            ("std", _) => self.standard_action(actor, &token.ok_or(NO_TOKEN)?, id),
            ("second-wind", _) => self.second_wind(actor, &token.ok_or(NO_TOKEN)?),
            ("rage", _) => self.rage(actor, &token.ok_or(NO_TOKEN)?),
            ("wings", _) => {
                let source = token.ok_or(NO_TOKEN)?;
                self.with_cost(actor, Some(&source), crate::casting::BONUS, || {
                    self.grow_wings(actor, &source)
                })
            }
            ("wake", _) => {
                let source = token.ok_or(NO_TOKEN)?;
                let target = target()?;
                self.with_cost(actor, Some(&source), crate::casting::ACTION, || {
                    self.shake_awake(actor, &source, &target)
                })
            }
            _ => Err("Неизвестное действие.".into()),
        }
    }

    /// Заклинание по одной цели без броска атаки: спасбросок цели против СЛ
    /// героя (урон целиком или половина при успехе, если так в описании),
    /// лечение цели или «Волшебная стрела» без промаха.
    fn cast_target(
        &self,
        actor: &str,
        source: &str,
        target: &str,
        spell_id: &str,
        requested: Option<u8>,
    ) -> R {
        let mut inner = self.lock();
        let (si, caster) = inner.battle_source(actor, source)?;
        let ti = inner.scenes[si]
            .tokens
            .iter()
            .position(|t| t.id == target)
            .ok_or("Цели больше нет на сцене.")?;
        let goal = inner.scenes[si].tokens[ti].clone();
        if actor != MASTER_ID && source != target && !inner.player_sees(target) {
            return Err("Цель недоступна.".into());
        }
        let spell = rules::spell(spell_id).ok_or("Нет такого заклинания.")?;
        if ward::sealed(&caster, &goal) {
            return Err(SEALED_OFF.into());
        }
        let hero = inner
            .hero_on(&caster)
            .ok_or("Выберите героя с этим заклинанием.")?;
        if !known_spell(&hero, spell_id) {
            return Err("Герой не подготовил это заклинание.".into());
        }
        if hero.derived.hp == 0 {
            return Err("Герой не может действовать при нуле хитов.".into());
        }
        let stats = hero
            .system
            .stats(spell_id)
            .ok_or("У героя нет СЛ заклинаний.")?;
        let dc = class::spells::dc(&caster, &hero, spell_id);
        let slot = cast_slot(&inner, &caster, spell_id, requested)?;
        let grid = inner.scenes[si].scene.grid.clone();
        let (from, to) = (center(&grid, &caster), center(&grid, &goal));
        let reach = crate::casting::target_range(spell, hero.sheet.level)
            .or_else(|| range_in(&spell.range).map(|(normal, _)| normal))
            .map(|feet| class::spells::reach(&caster, &hero, spell, feet));
        if let Some(feet) = reach
            && goal.id != caster.id
            && !within(&grid, &caster, &goal, feet)
        {
            return Err(format!("Цель дальше {feet} фт."));
        }
        let walls = segs(&inner.scenes[si].walls, |b| b.sight);
        if goal.id != caster.id && geo::blocked(from, to, &walls) {
            return Err("Цель закрыта стеной.".into());
        }
        let smite = if spell_id == "divine-smite" {
            let hit = kinds::last_hit(&inner, source, target)
                .ok_or("Кара творится сразу после попадания: сначала попадите по этой цели.")?;
            Some(hit)
        } else {
            None
        };
        if self.slow_failure(&mut inner, actor, &caster, spell, slot)? {
            return Ok(());
        }
        let health = goal.hp().filter(|hp| hp.max > 0);
        if matches!(
            spell_id,
            "spare-the-dying" | "power-word-heal" | "power-word-kill"
        ) {
            let hp = health.ok_or("У цели не заданы хиты.")?;
            let mut edits = Changes::default();
            let mut reports = Vec::new();
            let index = goal
                .character
                .as_deref()
                .and_then(|id| inner.hero_index(id));
            let result = match spell_id {
                "spare-the-dying" => {
                    let i =
                        index.ok_or("Для стабилизации нужен герой со спасбросками от смерти.")?;
                    let mut patient = inner.hero(i);
                    if hp.current != 0 || patient.sheet.hp.death_failures >= 3 {
                        return Err("Нужна живая цель с нулём хитов.".into());
                    }
                    patient.sheet.hp.death_failures = 0;
                    patient.sheet.hp.death_successes = 3;
                    edits.stage_hero(&inner, i, patient, false);
                    "стабилизация".to_owned()
                }
                _ => {
                    // «Слова творения» барда 20 уровня: ещё одна цель рядом.
                    let near = class::spells::second_word(&inner, &caster, &goal, spell_id)?;
                    let first = class::spells::power_word(
                        &mut inner,
                        &mut edits,
                        &mut reports,
                        (si, ti),
                        spell_id,
                    )?;
                    let mut text = first;
                    if let Some(pos) = near.and_then(|id| inner.find_token(&id)) {
                        let name = inner.scenes[pos.0].tokens[pos.1].name.clone();
                        let more = class::spells::power_word(
                            &mut inner,
                            &mut edits,
                            &mut reports,
                            pos,
                            spell_id,
                        )?;
                        text.push_str(&format!("; {name} · {more}"));
                    }
                    text
                }
            };
            pay_spell(&inner, &mut edits, &caster, spell, slot);
            let audience = if inner.player_sees(source) && inner.player_sees(target) {
                Audience::Public
            } else {
                Audience::Master
            };
            let record = entry(
                &inner,
                actor,
                audience,
                ChatBody::Text {
                    text: format!(
                        "{} · {} → {} · {result}",
                        caster.name, spell.name, goal.name
                    ),
                },
                0,
            );
            reports.push(record);
            return self.commit_battle(&mut inner, edits, &reports, None);
        }
        let formula = crate::casting::spell_formula(spell, hero.sheet.level, slot.map(|s| s.1))
            .ok_or("У заклинания нет броска.")?;
        let heal = crate::casting::heals(spell);
        // Лечение прибавляет модификатор базовой характеристики заклинателя.
        let formula = if matches!(
            spell.id.as_str(),
            "cure-wounds" | "healing-word" | "mass-cure-wounds" | "mass-healing-word"
        ) {
            let m = i32::from(hero.derived.mods[stats.ability.index()]);
            match m {
                0 => formula,
                m if m > 0 => format!("{formula}+{m}"),
                m => format!("{formula}-{}", -m),
            }
        } else {
            formula
        };
        let _arts = class::spells::begin(&caster, &hero, spell, slot.map(|s| s.1));
        let hurts = class::spells::kind(crate::casting::damage_type(spell_id));
        let kind = kinds::creature_type(&inner, &goal);
        // «Божественная кара»: исчадиям и нежити — ещё 1d8, критическое
        // попадание удваивает и эти кости.
        let formula = match smite {
            Some(critical) => {
                use crate::creature::CreatureType::{Fiend, Undead};
                let dice: u32 = formula
                    .split_once('d')
                    .and_then(|(n, _)| n.parse().ok())
                    .unwrap_or(2);
                let dice = dice + u32::from(matches!(kind, Some(Fiend | Undead)));
                format!("{}d8", if critical { dice * 2 } else { dice })
            }
            None => formula,
        };
        let parsed = Formula::parse(&formula)?;
        let roll = if heal {
            parsed.roll(&mut inner.rng)
        } else {
            class::spells::damage(&mut inner, &formula, &hurts, false)?
        };
        let total = if heal && max_heal(&goal) {
            parsed.max()
        } else {
            roll.total
        };
        let mut edits = Changes::default();
        let amount = if heal {
            class::spells::mend(&inner, &mut edits, &goal, total, parsed.max())
        } else {
            total.clamp(0, i32::from(u16::MAX)) as u16
        };
        let mut reports = Vec::new();
        let scene_id = inner.scenes[si].scene.id.clone();
        start_concentration(&inner, &mut edits, source, spell, slot.map(|s| s.1));
        let circle = slot.map_or(spell.level, |s| s.1);
        let line = if ward::globed(&inner, &caster, &goal, circle) {
            format!("{} под «Сферой неуязвимости»", goal.name)
        } else if gear::proof(&inner, &goal, &spell.id) {
            format!("{} защищён от «Магической стрелы»", goal.name)
        } else if heal {
            if goal.hp().is_some() {
                edits.apply_hp(
                    &mut inner,
                    (si, ti),
                    HpChange::Heal(amount),
                    false,
                    &mut reports,
                )?;
            }
            if spell_id == "heal" {
                let t = edits.token(&inner, (si, ti));
                let cures = ["blinded", "deafened", "poisoned"];
                t.conditions.retain(|id| !cures.contains(&id.as_str()));
                t.effects.retain(|e| !cures.contains(&e.condition.as_str()));
            }
            let restored = health.map_or(amount, |h| amount.min(h.max.saturating_sub(h.current)));
            format!("{} восстанавливает {restored} хитов", goal.name)
        } else if let Some(ability) = spell.save {
            let mut saving_target = goal.clone();
            if spell_id == "sacred-flame" {
                let cover = ["half-cover", "three-quarters-cover"];
                saving_target
                    .conditions
                    .retain(|id| !cover.contains(&id.as_str()));
                saving_target
                    .effects
                    .retain(|e| !cover.contains(&e.condition.as_str()));
            } else {
                let from = cover::From::Creature(&caster);
                saving_target = cover::sheltered(&inner, si, from, &goal);
            }
            let (pass, save_roll) =
                kinds::spell_save(&mut inner, &caster, &saving_target, ability, dc, spell_id)?;
            let half = crate::casting::half_on_save(spell_id)
                || (spell.level == 0 && class::spells::potent());
            let base = if spell_id == "heat-metal" {
                amount
            } else {
                class::save::halved(&inner, &goal, ability, pass, half, amount)
            };
            let damage = adjust_damage(&inner, &goal, base, &hurts);
            if damage > 0 && goal.hp().is_some() {
                edits.apply_hp(
                    &mut inner,
                    (si, ti),
                    HpChange::Damage(damage),
                    false,
                    &mut reports,
                )?;
            }
            format!(
                "{} {} против СЛ {}, {} · {damage} урона",
                goal.name,
                kinds::rolled(pass, save_roll),
                dc,
                if pass { "успех" } else { "провал" },
            )
        } else {
            let damage = adjust_damage(&inner, &goal, amount, &hurts);
            if damage > 0 && goal.hp().is_some() {
                edits.apply_hp(
                    &mut inner,
                    (si, ti),
                    HpChange::Damage(damage),
                    false,
                    &mut reports,
                )?;
            }
            format!("{} получает {damage} урона", goal.name)
        };
        if spell_id == "finger-of-death"
            && goal.character.is_none()
            && kind == Some(crate::creature::CreatureType::Humanoid)
            && edits
                .token(&inner, (si, ti))
                .hp()
                .is_some_and(|hp| hp.max > 0 && hp.current == 0)
        {
            let text = format!(
                "{}: в начале следующего хода заклинателя восстаёт как зомби под его командой.",
                goal.name
            );
            let offset = reports.len();
            reports.push(kinds::note(&inner, Audience::Master, text, offset));
        }
        let public =
            inner.watched(&scene_id) && inner.player_sees(source) && inner.player_sees(target);
        let slot_note = slot.map_or(String::new(), |(_, l)| format!(" · ячейка {l} круга"));
        let mut records = vec![entry(
            &inner,
            actor,
            if public {
                Audience::Public
            } else {
                Audience::Master
            },
            ChatBody::Roll {
                label: Some(format!(
                    "{} · {}{slot_note}: {line}",
                    caster.name, spell.name
                )),
                roll,
                effect: None,
            },
            0,
        )];
        for mut report in reports {
            report.id = inner.next_chat.saturating_add(records.len() as u32);
            records.push(report);
        }
        pay_spell(&inner, &mut edits, &caster, spell, slot);
        self.commit_battle(&mut inner, edits, &records, None)
    }

    /// Заклинание без цели и области: тратит ячейку, бросает эффект в летопись.
    /// «Щит» до следующего раунда даёт токену +5 к КЗ.
    fn cast_plain(
        &self,
        actor: &str,
        hero: &str,
        spell: &str,
        token: Option<&str>,
        requested: Option<u8>,
        ritual: bool,
    ) -> R {
        let mut inner = self.lock();
        let i = inner.editable(actor, hero)?;
        let c = inner.hero(i);
        let sp = rules::spell(spell).ok_or("Нет такого заклинания.")?;
        if !known_spell(&c, spell) {
            return Err("Герой не знает этого заклинания.".into());
        }
        if c.derived.hp == 0 {
            return Err("Герой не может действовать при нуле хитов.".into());
        }
        if let Some(source) = token
            && inner
                .combat
                .as_ref()
                .is_some_and(|combat| combat.in_order(source))
        {
            inner.battle_source(actor, source)?;
            if sp.time.starts_with(|ch: char| ch.is_ascii_digit()) {
                return Err(
                    "Длительное сотворение требует нескольких ходов. Согласуйте его с мастером."
                        .into(),
                );
            }
        }
        let slot = if ritual {
            None
        } else {
            crate::casting::spell_slot(&c.sheet, &c.derived, sp, requested)?
        };
        check_slot_turn(&inner, hero, slot)?;
        if let Some(caster) = token.and_then(|id| inner.token(id)).cloned()
            && self.slow_failure(&mut inner, actor, &caster, sp, slot.map(|l| (i, l)))?
        {
            return Ok(());
        }
        let caster = token.and_then(|id| inner.token(id)).cloned();
        let _arts = caster
            .as_ref()
            .map(|t| class::spells::begin(t, &c, sp, slot));
        let mut edits = Changes::default();
        if let Some(t) = &caster {
            class::spells::settle(&inner, &mut edits, t, sp, slot);
        }
        if !ritual && slot.is_none() && sp.level > 0 {
            spend_initiate(&inner, &mut edits, i, sp);
        } else {
            spend_cast_slot(&inner, &mut edits, slot.map(|l| (i, l)));
        }
        if let Some(source) = token {
            if let Some(t) = inner.token(source) {
                spell_targets::reveal(&inner, &mut edits, t);
                if fields::spoken(sp) {
                    hide::unhide(&inner, &mut edits, t);
                }
            }
            start_concentration(&inner, &mut edits, source, sp, slot);
        }
        let pos = token.and_then(|t| inner.find_token(t));
        if matches!(
            spell,
            "divine-favor" | "blur" | "see-invisibility" | "mirror-image"
        ) && let Some(pos) = pos
        {
            let round = inner
                .combat
                .as_ref()
                .filter(|_| inner.fight_here(&inner.scenes[pos.0].scene.id))
                .map_or(1, |c| c.round);
            let t = edits.token(&inner, pos);
            t.effects.retain(|e| !e.condition.starts_with(spell));
            t.effects.push(TimedEffect {
                condition: if spell == "mirror-image" {
                    "mirror-image-3".into()
                } else {
                    spell.into()
                },
                source: sp.concentration.then(|| t.id.clone()),
                until_round: round.saturating_add(if spell == "see-invisibility" {
                    600
                } else {
                    10
                }),
                drops_temp_hp: false,
                spell: None,
                circle: 0,
            });
        }
        if spell == "shield"
            && let Some(pos) = pos
        {
            let scene = inner.scenes[pos.0].scene.id.clone();
            if let Some(round) = inner
                .combat
                .as_ref()
                .filter(|_| inner.fight_here(&scene))
                .map(|c| c.round)
            {
                let t = edits.token(&inner, pos);
                t.effects.retain(|e| e.condition != "shield");
                t.effects.push(TimedEffect {
                    condition: "shield".into(),
                    until_round: round.saturating_add(2),
                    source: None,
                    drops_temp_hp: false,
                    spell: None,
                    circle: 0,
                });
            }
        }
        let slot_note = if ritual {
            " · ритуал, дополнительно 10 минут".to_owned()
        } else {
            slot.map_or(String::new(), |l| format!(" · ячейка {l} круга"))
        };
        let body = if spell == "false-life" {
            let formula =
                crate::casting::spell_formula(sp, c.sheet.level, slot).ok_or("Нет формулы.")?;
            let roll = Formula::parse(&formula)?.roll(&mut inner.rng);
            let mut hero = edits.heroes.get(&i).map_or_else(|| c.clone(), parse_hero);
            let temp = hero.sheet.hp.temp.max(roll.total as u16);
            hero.sheet.hp.temp = temp;
            edits.stage_hero(&inner, i, hero, false);
            ChatBody::Roll {
                label: Some(format!(
                    "{} · {}{slot_note} · временные хиты {temp}",
                    c.sheet.name, sp.name
                )),
                roll,
                effect: None,
            }
        } else if sp.damage.is_some() && !crate::casting::deferred(spell) {
            let (_, label) = hero::sheet_formula(
                &c.sheet,
                &c.derived,
                &SheetRoll::SpellEffect {
                    spell: spell.into(),
                },
            )?;
            let formula = crate::casting::spell_formula(sp, c.sheet.level, slot)
                .ok_or("Нет формулы заклинания.")?;
            let effect = if crate::casting::heals(sp) {
                RollEffect::Healing
            } else {
                RollEffect::Damage
            };
            ChatBody::Roll {
                label: Some(format!("{label}{slot_note}")),
                roll: if effect == RollEffect::Damage {
                    let kind = class::spells::kind(crate::casting::damage_type(spell));
                    class::spells::damage(&mut inner, &formula, &kind, false)?
                } else {
                    Formula::parse(&formula)?.roll(&mut inner.rng)
                },
                effect: Some(effect),
            }
        } else {
            ChatBody::Text {
                text: format!("{} творит «{}»{slot_note}.", c.sheet.name, sp.name),
            }
        };
        if spell == "goodberry" {
            let mut hero = edits.heroes.get(&i).map_or_else(|| c.clone(), parse_hero);
            hero.sheet.inventory.push(crate::inventory::goodberries(sp));
            hero::assign_item_ids(&mut hero.sheet.inventory);
            hero.derived = hero::derive(&hero.sheet);
            edits.stage_hero(&inner, i, hero, false);
        }
        let guided = matches!(body, ChatBody::Text { .. })
            && !matches!(
                spell,
                "shield" | "divine-favor" | "see-invisibility" | "mirror-image" | "blur"
            );
        let mut record = entry(&inner, actor, Audience::Public, body, 0);
        if guided {
            use rustforge_protocol::{ButtonWho, CardButton};
            let mut add = |id: String, label: String, targets, who| {
                record.buttons.push(CardButton {
                    id,
                    label,
                    targets,
                    who,
                })
            };
            add(
                format!("spell-rules:{spell}"),
                "Правила".into(),
                false,
                ButtonWho::Everyone,
            );
            if let (Some(save), Some(stats)) = (sp.save, c.system.stats(spell)) {
                let ability = ["Сил", "Лов", "Тел", "Инт", "Мдр", "Хар"][save.index()];
                add(
                    format!("spell-save:{spell}:{}", stats.dc),
                    format!("Спасбросок · {ability} СЛ {}", stats.dc),
                    true,
                    ButtonWho::Master,
                );
            }
            let questions = match spell {
                "commune" => 3,
                "speak-with-dead" | "contact-other-plane" => 5,
                _ => 0,
            };
            if questions > 0 {
                add(
                    format!("spell-question:{questions}"),
                    format!("Учесть вопрос · осталось {questions}"),
                    false,
                    ButtonWho::Master,
                );
            }
            add(
                "spell-close".into(),
                "Решено".into(),
                false,
                ButtonWho::Master,
            );
        }
        let mut records = vec![record];
        if spell == "detect-evil-and-good"
            && let Some((si, ti)) = pos
        {
            let text = kinds::sense(&inner, si, &inner.scenes[si].tokens[ti], &sp.name, 30);
            let whisper = Audience::Whisper {
                to: c.owner.iter().cloned().collect(),
            };
            records.push(kinds::note(&inner, whisper, text, 1));
        }
        self.commit_battle(&mut inner, edits, &records, None)
    }
}

impl Ctx<'_> {
    /// КЗ и скорость токена с причинами — только тому, кто спросил.
    pub(crate) fn token_defense(&self, actor: &str, id: &str) -> R {
        let inner = self.lock();
        let t = inner.token(id).cloned().ok_or("Такого токена нет.")?;
        let allowed = actor == MASTER_ID
            || inner.controls_token(actor, &t)
            || (t.character.is_some() && !t.hidden && inner.player_sees(&t.id));
        if !allowed {
            return Err("Токен недоступен.".into());
        }
        let base = inner.armor(&t)
            - cover(&t)
            - 5 * i32::from(has(&t, "shield"))
            - 2 * i32::from(has(&t, "shield-of-faith"))
            - 2 * i32::from(has(&t, "haste"))
            + 2 * i32::from(has(&t, "slow"))
            + 2 * i32::from(has(&t, "armor-minus"))
            - 2 * i32::from(has(&t, legendary::WARD));
        let mut parts = vec![if inner.hero_on(&t).is_some() {
            format!("{base} лист героя")
        } else if inner.npc(&t).is_some() {
            format!("{base} лист НПЦ")
        } else if monster(&t).is_some() {
            format!("{base} бестиарий")
        } else {
            format!("{base} без доспеха")
        }];
        if has(&t, "shield") {
            parts.push("+5 «Щит»".into());
        }
        if has(&t, "haste") {
            parts.push("+2 «Ускорение»".into());
        }
        if has(&t, "shield-of-faith") {
            parts.push("+2 «Щит веры»".into());
        }
        if has(&t, "barkskin") {
            parts.push("«Дубовая кора» (минимум 17)".into());
        }
        if has(&t, "slow") {
            parts.push("−2 «Замедление»".into());
        }
        if has(&t, "armor-minus") {
            parts.push("−2 «Ядовитый туман»".into());
        }
        if has(&t, legendary::WARD) {
            parts.push("+2 «Мерцающий щит»".into());
        }
        match cover(&t) {
            5 => parts.push("+5 укрытие на три четверти".into()),
            2 => parts.push("+2 укрытие наполовину".into()),
            _ => {}
        }
        let stopped: Vec<_> = [
            ("grappled", "схвачен"),
            ("power-word-stop", "слово силы"),
            ("haste-fatigue", "усталость после ускорения"),
            ("restrained", "опутан"),
            ("paralyzed", "парализован"),
            ("unconscious", "без сознания"),
            ("petrified", "окаменел"),
            ("speed-zero", "«Ледяной взрыв»"),
        ]
        .into_iter()
        .filter(|(c, _)| has(&t, c))
        .map(|(_, name)| name)
        .collect();
        let speed_note = if !stopped.is_empty() {
            format!("скорость 0: {}", stopped.join(", "))
        } else {
            let mut notes = Vec::new();
            let weary = format!("истощение −{} фт", exhaustion::slower(&t));
            if has(&t, "slow") {
                notes.push("замедление — вдвое медленнее");
            }
            if has(&t, "speed-half") {
                notes.push("«Обжигающие пески» — вдвое медленнее");
            }
            if has(&t, "haste") {
                notes.push("ускорение ×2");
            }
            if has(&t, "longstrider") {
                notes.push("скороход +10 фт");
            }
            if exhaustion::level(&t) > 0 {
                notes.push(&weary);
            }
            if has(&t, "prone") {
                notes.push("ползком — вдвое медленнее");
            }
            notes.join(", ")
        };
        let defense = crate::actions::TokenDefense {
            ac: inner.armor(&t),
            ac_note: parts.join(", "),
            speed: flight::move_speed(&inner, &t),
            speed_note,
            // Тип знает только мастер: замаскированная нежить не выдаёт себя.
            creature: (actor == MASTER_ID)
                .then(|| kinds::creature_type(&inner, &t))
                .flatten(),
            spells: if actor == MASTER_ID {
                reaction::creature_spells(&t)
                    .iter()
                    .map(|s| s.id.clone())
                    .collect()
            } else {
                Vec::new()
            },
            uses: if inner.controls_token(actor, &t) {
                limited::list(&inner, &t)
            } else {
                Vec::new()
            },
            legendary: legendary::info(&inner, &t).filter(|_| inner.controls_token(actor, &t)),
        };
        drop(inner);
        self.send(Outbound::to(
            Visibility::Only(vec![actor.to_owned()]),
            Dnd5eEvent::TokenDefense {
                token: id.to_owned(),
                defense,
            }
            .into(),
        ));
        Ok(())
    }
}
