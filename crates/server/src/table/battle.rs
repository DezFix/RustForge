//! Автоматические атаки и области. Клиент выбирает действие и положение,
//! сервер проверяет цели, делает броски и сохраняет результат.

use std::collections::{HashMap, HashSet};

use rustforge_core::{dice::Formula, hero, rules, vision as geo};
use rustforge_protocol::{
    Audience, Character, ChatBody, ChatEntry, MASTER_ID, RollResult, RollTerm, ServerMsg,
    SheetRoll, Token,
    combat::{
        AttackChoice, BattleAction, BattleMark, BattleVisual, Concentration, HpChange, PlacedArea,
        StrikeOutcome, TimedEffect, TokenHp,
    },
    srd::Ability,
    wiki::AreaShape,
};

use super::{
    Inner, Outbound, Table, Visibility,
    heroes::character_vis,
    now_ms,
    vision::{cell_center, extent, segs},
};

type R<T = ()> = Result<T, String>;

struct AttackRule {
    name: String,
    bonus: i32,
    damage: String,
    kind: String,
    ranged: bool,
    range: Option<(u16, u16)>,
}

#[derive(Default)]
pub(super) struct Changes {
    tokens: HashMap<(usize, usize), Token>,
    heroes: HashMap<usize, Character>,
    pub scene: Option<(usize, rustforge_protocol::Scene)>,
    pub campaign: Option<(usize, rustforge_protocol::Campaign)>,
    pub active: Option<String>,
    combat: Option<super::combat::CombatState>,
}

impl Table {
    pub(super) fn battle_act(&self, actor: &str, action: BattleAction) -> R {
        match action {
            BattleAction::Attack {
                source,
                target,
                attack,
            } => self.strike(actor, &source, &target, attack),
            BattleAction::ApplyHit { entry } => self.apply_strike(actor, entry),
            BattleAction::Area {
                source,
                spell,
                placement,
            } => self.cast_area(actor, &source, &spell, placement, None),
            BattleAction::PreviewArea {
                source,
                spell,
                placement,
                request,
            } => self.cast_area(actor, &source, &spell, placement, Some(request)),
            BattleAction::Effect {
                token,
                condition,
                rounds,
            } if actor == MASTER_ID => {
                if !rustforge_wiki::condition_ids().any(|c| c == condition)
                    && !matches!(
                        condition.as_str(),
                        "shield" | "half-cover" | "three-quarters-cover"
                    )
                {
                    return Err("Неизвестный эффект.".into());
                }
                let mut inner = self.lock();
                let pos = inner.find_token(&token).ok_or("Такого токена нет.")?;
                let s = &inner.scenes[pos.0];
                let mut next = Changes::default();
                let changed = next.token(&inner, pos);
                changed
                    .effects
                    .retain(|e| e.condition != condition || e.source.is_some());
                if rounds > 0 {
                    let combat = inner
                        .combat
                        .as_ref()
                        .filter(|c| c.scene_id == s.scene.id)
                        .ok_or("Сначала начните бой.")?;
                    changed.effects.push(TimedEffect {
                        condition,
                        until_round: combat.round.saturating_add(u32::from(rounds.min(600))),
                        source: None,
                    });
                }
                self.commit_battle(&mut inner, next, &[], None)
            }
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

    fn strike(&self, actor: &str, source: &str, target: &str, attack: AttackChoice) -> R {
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
        let rule = inner.attack_rule(&caster, attack)?;
        let grid = sd.scene.grid.clone();
        let from = center(&grid, &caster);
        let to = center(&grid, &t);
        let distance = |point: geo::Pt| {
            let (x, y) = ((point.0 - from.0).abs(), (point.1 - from.1).abs());
            let units = if matches!(
                grid.kind,
                rustforge_protocol::GridKind::Square | rustforge_protocol::GridKind::None
            ) {
                x.max(y)
            } else {
                x.hypot(y)
            };
            units * grid.feet as f32 / grid.size as f32
        };
        if rule
            .range
            .is_some_and(|(_, max)| distance(to) > f32::from(max) + 0.01)
        {
            return Err("Цель вне досягаемости этой атаки.".into());
        }
        let obstruction =
            geo::first_obstruction(from, to, &segs(&sd.walls, |b| b.sight || b.movement));
        let mut targets = Vec::new();
        if rule.ranged {
            for other in &sd.tokens {
                if other.id == source
                    || other.id == target
                    || (other.hp.is_some_and(|hp| hp.max > 0 && hp.current == 0)
                        && (other.character.is_none() || other.health.as_deref() == Some("Мёртв")))
                {
                    continue;
                }
                let radius = grid.size as f32 * f32::from(other.size.max(1)) * 0.45;
                if let Some(fraction) = ray_token(from, to, center(&grid, other), radius)
                    && fraction < obstruction.unwrap_or(1.0)
                {
                    targets.push((fraction, other.clone()));
                }
            }
            targets.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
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
                ServerMsg::BattleVisual {
                    scene_id: scene_id.clone(),
                    visual: BattleVisual {
                        from: [from.0, from.1],
                        to: point,
                        area: None,
                        marks: Vec::new(),
                        blocked: true,
                    },
                },
            ));
            if targets.is_empty() {
                return Err("Путь атаки перекрыт преградой.".into());
            }
        } else {
            targets.push((1.0, t));
        }
        let mut edits = Changes::default();
        let mut records = Vec::new();
        let mut visuals = Vec::new();
        let mut heroes_hit = HashSet::new();
        for (_, t) in targets {
            if t.character
                .as_ref()
                .is_some_and(|id| !heroes_hit.insert(id.clone()))
            {
                continue;
            }
            let to = center(&grid, &t);
            let ac = inner.armor(&t);
            let near = geo::dist(from, to) <= grid.size as f32 * 1.45;
            let (adv, dis) = attack_edges(&caster, &t, near, rule.ranged);
            let dis = dis
                || rule
                    .range
                    .is_some_and(|(normal, _)| distance(to) > f32::from(normal) + 0.01);
            let roll = roll_d20(&mut inner, rule.bonus - exhaustion(&caster), adv, dis)?;
            let natural = kept(&roll);
            let critical = natural == 20
                || (near
                    && has_any(&t, &["paralyzed", "unconscious"])
                    && natural != 1
                    && roll.total >= ac);
            let hit = critical || (natural != 1 && roll.total >= ac);
            let deflected = !hit && natural != 1 && has(&t, "shield") && roll.total >= ac - 5;
            let damage = if hit {
                let formula = Formula::parse(&rule.damage)?;
                let base = formula.roll(&mut inner.rng).total;
                let extra = if critical {
                    dice_total(&formula.roll(&mut inner.rng))
                } else {
                    0
                };
                Some(adjust_damage(
                    &inner,
                    &t,
                    (base + extra).clamp(0, i32::from(u16::MAX)) as u16,
                    &rule.kind,
                ))
            } else {
                None
            };
            let public = inner.scenes[si].scene.id == inner.active
                && inner.player_sees(source)
                && inner.player_sees(&t.id);
            let audience = if public {
                Audience::Public
            } else {
                Audience::Master
            };
            let mut reports = Vec::new();
            let applied = damage.is_some() && t.hp.as_ref().is_some_and(|hp| hp.max > 0);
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
            let reason = if deflected {
                Some("Отражено магическим щитом".into())
            } else if !hit && natural != 1 && cover(&t) > 0 && roll.total >= ac - cover(&t) {
                Some("Цель защищена укрытием".into())
            } else {
                sheet_modifier(&caster, &SheetRoll::SpellAttack, "1d20").map(|(_, reason)| reason)
            };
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
            let entry = entry(
                &inner,
                if public { actor } else { MASTER_ID },
                audience,
                ChatBody::Strike {
                    outcome: Box::new(outcome),
                },
                records.len() as u32,
            );
            records.push(entry);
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
                ServerMsg::BattleVisual {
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
                },
            ));
        }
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
        if actor != MASTER_ID && entry.author.id != actor {
            return Err("Применить может автор броска или мастер.".into());
        }
        let ChatBody::Strike { outcome } = &mut entry.body else {
            return Err("Это не автоматическая атака.".into());
        };
        if actor != MASTER_ID
            && inner
                .token(&outcome.source)
                .is_some_and(|token| !inner.controls_token(actor, token))
        {
            return Err("Вы больше не управляете источником атаки.".into());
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
        self.commit_battle(&mut inner, edits, &reports, Some(entry))
    }

    fn cast_area(
        &self,
        actor: &str,
        source: &str,
        spell_id: &str,
        mut area: PlacedArea,
        preview: Option<u32>,
    ) -> R {
        let mut inner = self.lock();
        let (si, caster) = inner.battle_source(actor, source)?;
        let rule = area_rule(spell_id).ok_or("Для этого заклинания используйте ручной шаблон.")?;
        let spell = rules::spell(spell_id).ok_or("Нет такого заклинания.")?;
        let hero = inner
            .hero_at(&caster)
            .ok_or("Выберите героя с этим заклинанием.")?;
        if !known_spell(hero, spell_id) {
            return Err("Герой не подготовил это заклинание.".into());
        }
        let dc = hero
            .derived
            .spellcasting
            .as_ref()
            .ok_or("У героя нет СЛ заклинаний.")?
            .dc;
        let grid = inner.scenes[si].scene.grid.clone();
        let from = center(&grid, &caster);
        let (width, height) = extent(&grid);
        if ![area.x, area.y, area.tx, area.ty]
            .into_iter()
            .all(f32::is_finite)
        {
            return Err("Неверное положение шаблона.".into());
        }
        if rule.range == 0 {
            let direction = (area.tx - area.x, area.ty - area.y);
            let length = direction.0.hypot(direction.1);
            if !length.is_finite() || length < f32::EPSILON {
                return Err("Укажите направление заклинания.".into());
            }
            area.x = from.0;
            area.y = from.1;
            let scale = grid.size as f32 / length;
            area.tx = from.0 + direction.0 * scale;
            area.ty = from.1 + direction.1 * scale;
        }
        if area.x < 0.0 || area.y < 0.0 || area.x > width || area.y > height {
            return Err("Шаблон должен быть на карте.".into());
        }
        let px = grid.size as f32 / grid.feet.max(1) as f32;
        if rule.range != 0 && geo::dist(from, (area.x, area.y)) > f32::from(rule.range) * px {
            return Err("Центр области слишком далеко.".into());
        }
        area.shape = rule.shape;
        area.feet = rule.feet;
        area.label = spell.name.clone();
        let walls = segs(&inner.scenes[si].walls, |b| b.sight);
        if geo::blocked(from, (area.x, area.y), &walls) {
            return Err("Место закрыто стеной.".into());
        }
        let scene_id = inner.scenes[si].scene.id.clone();
        let round = inner
            .combat
            .as_ref()
            .filter(|c| c.scene_id == scene_id)
            .map(|c| c.round);
        if spell.concentration && round.is_none() {
            return Err("Для длительного эффекта начните бой.".into());
        }
        let mut hero_ids = HashSet::new();
        let targets: Vec<_> = inner.scenes[si]
            .tokens
            .iter()
            .enumerate()
            .filter_map(|(ti, t)| {
                if t.id == caster.id && rule.range == 0 {
                    return None;
                }
                let q = center(&grid, t);
                if !includes(&area, px, q)
                    || geo::blocked((area.x, area.y), q, &walls)
                    || t.character
                        .as_ref()
                        .is_some_and(|id| !hero_ids.insert(id.clone()))
                {
                    return None;
                }
                let public = scene_id == inner.active && inner.player_sees(&t.id);
                Some((ti, t.clone(), q, public))
            })
            .collect();
        if let Some(request) = preview {
            self.send(Outbound::to(
                Visibility::Only(vec![actor.into()]),
                ServerMsg::BattleAreaPreview {
                    scene_id,
                    request,
                    area,
                    targets: targets
                        .into_iter()
                        .filter(|(_, _, _, public)| actor == MASTER_ID || *public)
                        .map(|(_, target, _, _)| target.id)
                        .collect(),
                },
            ));
            return Ok(());
        }
        let base = spell
            .damage
            .as_ref()
            .map(|d| Formula::parse(d))
            .transpose()?
            .map_or(0, |f| {
                f.roll(&mut inner.rng).total.clamp(0, i32::from(u16::MAX)) as u16
            });
        let ability = spell.save.ok_or("У заклинания нет спасброска.")?;
        let mut edits = Changes::default();
        if let Some(round) = round.filter(|_| spell.concentration) {
            let pos = inner.find_token(source).expect("source under lock");
            edits.break_concentration(&inner, pos);
            edits.token(&inner, pos).concentration = Some(Concentration {
                spell: spell.name.clone(),
                until_round: round.saturating_add(rule.rounds),
            });
        }
        let mut visible = Vec::new();
        let mut secret = Vec::new();
        let mut public_marks = Vec::new();
        let mut marks = Vec::new();
        let mut reports = Vec::new();
        for (ti, target, point, public) in targets {
            let (pass, roll) = save(&mut inner, &target, ability, dc)?;
            let damage = adjust_damage(
                &inner,
                &target,
                if pass {
                    if rule.half { base / 2 } else { 0 }
                } else {
                    base
                },
                rule.damage,
            );
            let line = format!(
                "{} {} против СЛ {dc}, {}{}",
                target.name,
                roll.map_or_else(|| "автопровал".into(), |r| r.to_string()),
                if pass { "успех" } else { "провал" },
                if base > 0 {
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
            if damage > 0 && target.hp.is_some() {
                edits.apply_hp(
                    &mut inner,
                    (si, ti),
                    HpChange::Damage(damage),
                    false,
                    &mut reports,
                )?;
            }
            if !pass && let (Some(condition), Some(round)) = (rule.condition, round) {
                edits.token(&inner, (si, ti)).effects.push(TimedEffect {
                    condition: condition.into(),
                    source: Some(caster.id.clone()),
                    until_round: round.saturating_add(rule.rounds),
                });
            }
        }
        let public = scene_id == inner.active && inner.player_sees(source);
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
            ServerMsg::BattleVisual {
                scene_id: scene_id.clone(),
                visual: visual.clone(),
            },
        ));
        if public {
            self.send(Outbound::to(
                Visibility::Players,
                ServerMsg::BattleVisual {
                    scene_id,
                    visual: BattleVisual {
                        marks: public_marks,
                        ..visual
                    },
                },
            ));
        }
        Ok(())
    }

    pub(super) fn death_save(
        &self,
        inner: &mut Inner,
        actor: &str,
        i: usize,
        requested: Audience,
    ) -> R {
        let hero = &inner.characters[i];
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
        let audience = if combat.scene_id == inner.active && inner.player_sees(&token.id) {
            requested
        } else {
            Audience::Master
        };
        let mut hero = hero.clone();
        let roll = Formula::parse("1d20")?.roll(&mut inner.rng);
        let result = roll.total;
        let hp = &mut hero.sheet.hp;
        hp.resolve_death_save(result as u8);
        let text = format!(
            "{} · спасбросок от смерти d20 = {} · {} · успехи {}, провалы {}",
            hero.sheet.name,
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

    pub(super) fn resolve_hp(&self, id: &str, change: HpChange) -> R {
        self.resolve_hp_locked(&mut self.lock(), id, change)
    }

    pub(super) fn resolve_hp_locked(&self, inner: &mut Inner, id: &str, change: HpChange) -> R {
        let pos = inner.find_token(id).ok_or("Такого токена нет.")?;
        let mut edits = Changes::default();
        let mut records = Vec::new();
        edits.apply_hp(inner, pos, change, false, &mut records)?;
        self.commit_battle(inner, edits, &records, None)
    }

    pub(super) fn expire_battle_effects(
        &self,
        inner: &mut Inner,
        scene: &str,
        round: Option<u32>,
    ) -> R {
        let mut edits = Changes::default();
        edits.expire_effects(inner, scene, round);
        if edits.tokens.is_empty() {
            return Ok(());
        }
        self.commit_battle(inner, edits, &[], None)
    }

    fn commit_battle(
        &self,
        inner: &mut Inner,
        edits: Changes,
        records: &[ChatEntry],
        updated: Option<ChatEntry>,
    ) -> R {
        self.commit_changes(inner, edits, records, updated, false)
    }

    pub(super) fn commit_changes(
        &self,
        inner: &mut Inner,
        edits: Changes,
        records: &[ChatEntry],
        updated: Option<ChatEntry>,
        end_combat: bool,
    ) -> R {
        inner
            .store
            .transaction(|store| {
                for (&(si, _), token) in &edits.tokens {
                    store.save_token(&inner.scenes[si].scene.id, token)?;
                }
                for hero in edits.heroes.values() {
                    store.save_character(hero)?;
                }
                if let Some((_, scene)) = &edits.scene {
                    store.save_scene(scene)?;
                }
                if let Some((_, campaign)) = &edits.campaign {
                    store.save_campaign(campaign)?;
                }
                if let Some(active) = &edits.active {
                    store.set_meta(super::META_ACTIVE, active)?;
                }
                for record in records {
                    store.append_chat(record)?;
                }
                if let Some(entry) = &updated {
                    store.update_chat(entry)?;
                }
                if let Some(combat) = &edits.combat {
                    store.set_meta(super::combat::META_COMBAT, &serde_json::to_string(combat)?)?;
                }
                if end_combat {
                    store.set_meta(super::combat::META_COMBAT, "")?;
                }
                Ok(())
            })
            .map_err(|e| {
                tracing::error!("не удалось сохранить изменения стола: {e:#}");
                "Не удалось сохранить изменения стола.".to_owned()
            })?;
        if let Some(combat) = edits.combat {
            inner.combat = Some(combat);
        }
        if end_combat {
            inner.combat = None;
        }
        if let Some((index, scene)) = edits.scene {
            inner.scenes[index].scene = scene.clone();
            self.send(Outbound::to(Visibility::Master, ServerMsg::Scene { scene }));
        }
        if let Some((index, campaign)) = edits.campaign {
            self.send(Outbound::to(
                Visibility::Master,
                ServerMsg::Calendar {
                    campaign_id: campaign.id.clone(),
                    calendar: campaign.calendar.clone(),
                },
            ));
            inner.campaigns[index] = campaign;
        }
        if let Some(active) = edits.active {
            inner.active = active.clone();
            self.send(Outbound::to(
                Visibility::Master,
                ServerMsg::TravelSwitch { scene_id: active },
            ));
        }
        for ((si, ti), token) in edits.tokens {
            inner.scenes[si].tokens[ti] = token.clone();
            self.send(Outbound::to(
                Visibility::Master,
                ServerMsg::TokenUpsert {
                    scene_id: inner.scenes[si].scene.id.clone(),
                    token,
                },
            ));
        }
        let has_heroes = !edits.heroes.is_empty();
        for (i, hero) in edits.heroes {
            inner.characters[i] = hero.clone();
            self.send(Outbound::to(
                character_vis(&hero),
                ServerMsg::CharacterUpsert {
                    character: Box::new(hero),
                },
            ));
        }
        if has_heroes {
            if inner.combat.is_some() {
                self.send(Outbound::to(
                    Visibility::Master,
                    ServerMsg::Combat {
                        combat: inner.combat_view(true),
                    },
                ));
            }
            self.send(Outbound::to(
                Visibility::All,
                ServerMsg::Heroes {
                    heroes: inner.heroes(),
                },
            ));
        }
        for record in records {
            inner.remember_chat(record);
            self.send(Outbound::Chat(record.clone()));
        }
        if let Some(entry) = updated {
            if let Some(old) = inner.chat.iter_mut().find(|e| e.id == entry.id) {
                *old = entry.clone();
            }
            self.send(Outbound::Chat(entry));
        }
        Ok(())
    }
}

impl Changes {
    pub(super) fn expire_effects(&mut self, inner: &Inner, scene: &str, round: Option<u32>) {
        if let Some(si) = inner.scenes.iter().position(|sd| sd.scene.id == scene) {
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
                    .any(|e| round.is_none_or(|r| e.until_round <= r))
                {
                    self.token(inner, (si, ti))
                        .effects
                        .retain(|e| round.is_some_and(|r| e.until_round > r));
                }
            }
        }
    }

    pub(super) fn stage_hero(
        &mut self,
        inner: &Inner,
        index: usize,
        hero: Character,
        long_rest: bool,
    ) {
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
                let status = hero.sheet.hp.life_status().map(str::to_owned);
                if token.hp != Some(hp) || token.health != status {
                    let linked = self.token(inner, (si, ti));
                    linked.hp = Some(hp);
                    linked.health = status;
                }
                if long_rest {
                    if has(token, "exhaustion") {
                        let t = self.token(inner, (si, ti));
                        t.conditions.retain(|c| c != "exhaustion");
                        t.effects.retain(|e| e.condition != "exhaustion");
                    }
                    if token.concentration.is_some() {
                        self.break_concentration(inner, (si, ti));
                    }
                }
            }
        }
        self.heroes.insert(index, hero);
    }
    fn token<'a>(&'a mut self, inner: &Inner, pos: (usize, usize)) -> &'a mut Token {
        self.tokens
            .entry(pos)
            .or_insert_with(|| inner.scenes[pos.0].tokens[pos.1].clone())
    }

    fn break_concentration(&mut self, inner: &Inner, pos: (usize, usize)) {
        let token = self.token(inner, pos);
        let id = token.id.clone();
        if token.concentration.take().is_none() {
            return;
        }
        for (si, sd) in inner.scenes.iter().enumerate() {
            for (ti, other) in sd.tokens.iter().enumerate() {
                let existing = self.tokens.get(&(si, ti)).unwrap_or(other);
                if existing
                    .effects
                    .iter()
                    .any(|e| e.source.as_deref() == Some(&id))
                {
                    self.token(inner, (si, ti))
                        .effects
                        .retain(|e| e.source.as_deref() != Some(&id));
                }
            }
        }
    }

    fn apply_hp(
        &mut self,
        inner: &mut Inner,
        pos: (usize, usize),
        change: HpChange,
        critical: bool,
        reports: &mut Vec<ChatEntry>,
    ) -> R {
        let token = self.token(inner, pos).clone();
        let mut hp = token.hp.unwrap_or(TokenHp {
            current: 0,
            max: 0,
            temp: 0,
        });
        if let Some(i) = token
            .character
            .as_ref()
            .and_then(|id| inner.characters.iter().position(|c| &c.id == id))
        {
            if matches!(change, HpChange::SetMax(_)) {
                return Err("Максимум хитов героя считается по его листу.".into());
            }
            let hero = self
                .heroes
                .entry(i)
                .or_insert_with(|| inner.characters[i].clone());
            hp = TokenHp {
                current: hero.derived.hp,
                max: hero.derived.hp_max,
                temp: hero.sheet.hp.temp,
            };
            if hero.sheet.hp.life_status() == Some("Мёртв") && matches!(change, HpChange::Heal(_))
            {
                return Err("Погибшему герою требуется воскрешение.".into());
            }
            let old_hp = hp;
            super::combat::change(&mut hp, change);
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
            hero.sheet.hp.current = Some(hp.current);
            hero.sheet.hp.temp = hp.temp;
            if hp.current > 0 {
                hero.sheet.hp.death_successes = 0;
                hero.sheet.hp.death_failures = 0;
            }
            hero.derived = hero::derive(&hero.sheet);
            let status = hero.sheet.hp.life_status().map(str::to_owned);
            for (si, sd) in inner.scenes.iter().enumerate() {
                for (ti, linked) in sd.tokens.iter().enumerate() {
                    if linked.character == token.character {
                        let t = self.token(inner, (si, ti));
                        t.hp = Some(hp);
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
            super::combat::change(&mut hp, change);
            let t = self.token(inner, pos);
            t.hp = Some(hp);
            if matches!(change, HpChange::Damage(n) if n > 0) && hp.current == 0 {
                t.health = Some("Мёртв".into());
            }
        }
        let status = self.token(inner, pos).health.clone();
        if status != token.health
            && let Some(status) = status
        {
            let audience =
                if inner.scenes[pos.0].scene.id == inner.active && inner.player_sees(&token.id) {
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
            && token.concentration.is_some()
        {
            let dc = (amount / 2).clamp(10, 30) as u8;
            let (passed, roll) = if hp.current == 0 {
                (false, None)
            } else {
                save(inner, &token, Ability::Con, dc)?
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

impl Inner {
    fn battle_source(&self, actor: &str, id: &str) -> R<(usize, Token)> {
        let (si, ti) = self.find_token(id).ok_or("Выберите источник действия.")?;
        let scene = &self.scenes[si];
        let t = &scene.tokens[ti];
        if scene.scene.map_kind == rustforge_protocol::travel::MapKind::World {
            return Err("Для боевого действия откройте тактическую карту.".into());
        }
        if actor != MASTER_ID
            && (scene.scene.id != self.active || t.hidden || !self.controls_token(actor, t))
        {
            return Err("Это не ваш токен.".into());
        }
        if has_any(
            t,
            &[
                "incapacitated",
                "stunned",
                "unconscious",
                "paralyzed",
                "petrified",
            ],
        ) || t.hp.is_some_and(|hp| hp.current == 0)
        {
            return Err("Токен не может действовать в этом состоянии.".into());
        }
        Ok((si, t.clone()))
    }

    pub(super) fn hero_at(&self, t: &Token) -> Option<&Character> {
        self.characters
            .iter()
            .find(|c| t.character.as_deref() == Some(&c.id))
    }

    fn armor(&self, t: &Token) -> i32 {
        let base = self
            .hero_at(t)
            .map(|c| i32::from(c.derived.ac))
            .or_else(|| monster(t).map(|m| i32::from(m.ac)))
            .unwrap_or(10);
        base + cover(t) + if has(t, "shield") { 5 } else { 0 }
    }

    fn attack_rule(&self, caster: &Token, attack: AttackChoice) -> R<AttackRule> {
        match attack {
            AttackChoice::Weapon(i) => self
                .hero_at(caster)
                .and_then(|h| h.derived.attacks.get(usize::from(i)))
                .map(|a| AttackRule {
                    name: a.name.clone(),
                    bonus: i32::from(a.to_hit),
                    damage: a.damage.clone(),
                    kind: a.damage_type.clone(),
                    ranged: a.ranged,
                    range: if a.ranged {
                        a.note
                            .split_once("дист. ")
                            .and_then(|(_, text)| range_in(text))
                    } else {
                        a.note
                            .split_once("досягаемость ")
                            .and_then(|(_, text)| range_in(text))
                            .or(Some((5, 5)))
                    },
                })
                .ok_or("Нет такой атаки.".into()),
            AttackChoice::Spell(id) => {
                let hero = self.hero_at(caster).ok_or("Выберите героя.")?;
                let sp = rules::spell(&id)
                    .filter(|s| s.attack && known_spell(hero, &id))
                    .ok_or("Герой не знает такой атаки заклинанием.")?;
                let damage = sp.damage.clone().ok_or("У заклинания нет формулы урона.")?;
                let bonus = hero
                    .derived
                    .spellcasting
                    .as_ref()
                    .ok_or("У героя нет бонуса атаки заклинанием.")?
                    .attack;
                let melee = sp.range == "Касание"
                    || matches!(id.as_str(), "flame-blade" | "vampiric-touch");
                Ok(AttackRule {
                    name: sp.name.clone(),
                    bonus: i32::from(bonus),
                    damage,
                    kind: damage_kind(&sp.summary.to_lowercase()).into(),
                    ranged: !melee,
                    range: if melee {
                        Some((5, 5))
                    } else if id == "produce-flame" {
                        Some((60, 60))
                    } else {
                        range_in(&sp.range)
                    },
                })
            }
            AttackChoice::Monster(name) => {
                let id = caster.stat.as_deref().ok_or("Нет такого монстра.")?;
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
                let text = monster(caster)
                    .and_then(|m| m.actions.iter().find(|a| a.name == name))
                    .map(|a| a.text.to_lowercase())
                    .unwrap_or_default();
                Ok(AttackRule {
                    name,
                    bonus: i32::from(a.bonus.ok_or("Эта способность требует спасбросок.")?),
                    damage: a.damage.clone().ok_or("У атаки нет формулы урона.")?,
                    kind: damage_kind(&text).into(),
                    ranged: text.contains("дальнобойная") && !text.contains("рукопашная"),
                    range: text
                        .split_once("дистанция ")
                        .or_else(|| text.split_once("досягаемость "))
                        .and_then(|(_, text)| range_in(text)),
                })
            }
        }
    }
}

pub(super) fn entry(
    inner: &Inner,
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

fn center(grid: &rustforge_protocol::Grid, t: &Token) -> geo::Pt {
    cell_center(grid, t.col, t.row, t.size)
}

fn range_in(text: &str) -> Option<(u16, u16)> {
    let range = text
        .trim_start()
        .split(|ch: char| !ch.is_ascii_digit() && ch != '/')
        .next()?;
    if let Some((normal, long)) = range.split_once('/') {
        Some((normal.parse().ok()?, long.parse().ok()?))
    } else {
        let normal = range.parse().ok()?;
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
fn monster(t: &Token) -> Option<&'static rustforge_wiki::Monster> {
    rustforge_wiki::monsters()
        .iter()
        .find(|m| t.stat.as_deref() == Some(&m.id))
}
fn known_spell(hero: &Character, id: &str) -> bool {
    let s = &hero.sheet;
    s.cantrips
        .iter()
        .chain(&s.spells)
        .chain(&s.background_feat.spells)
        .any(|spell| spell == id)
        || s.feats
            .iter()
            .any(|feat| feat.spells.iter().any(|spell| spell == id))
        || rules::species(&s.species)
            .and_then(|sp| sp.lineages.iter().find(|l| l.id == s.lineage))
            .is_some_and(|l| l.cantrips.iter().any(|spell| spell == id))
}

pub(super) fn has(t: &Token, id: &str) -> bool {
    (id == "unconscious" && t.hp.is_some_and(|hp| hp.max > 0 && hp.current == 0))
        || t.conditions.iter().any(|c| c == id)
        || t.effects.iter().any(|e| e.condition == id)
}
pub(super) fn has_any(t: &Token, ids: &[&str]) -> bool {
    ids.iter().any(|id| has(t, id))
}
pub(super) fn sheet_modifier(
    t: &Token,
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
    let disadvantage = !labels.is_empty();
    let advantage = has(t, "invisible") && (attack || matches!(action, SheetRoll::Initiative));
    if advantage {
        labels.push("невидимость");
    }
    let extra_cover = if dex_save { cover(t) } else { 0 };
    if extra_cover > 0 {
        labels.push("укрытие");
    }
    let fatigue = exhaustion(t);
    if fatigue > 0 {
        labels.push("истощение");
    }
    if labels.is_empty() {
        return None;
    }
    let dice = match (advantage, disadvantage) {
        (true, false) => "2d20kh1",
        (false, true) => "2d20kl1",
        _ => "1d20",
    };
    Some((
        format!("{dice}{rest}{:+}", extra_cover - fatigue),
        labels.join(", "),
    ))
}
fn exhaustion(t: &Token) -> i32 {
    i32::from(has(t, "exhaustion")) * 2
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
fn attack_edges(from: &Token, to: &Token, near: bool, ranged: bool) -> (bool, bool) {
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
    ) || has(from, "invisible")
        || (has(to, "prone") && near);
    let disadvantage = has_any(
        from,
        &["blinded", "frightened", "poisoned", "prone", "restrained"],
    ) || has(to, "invisible")
        || (has(to, "prone") && !near)
        || (ranged && near);
    (advantage, disadvantage)
}
fn roll_d20(inner: &mut Inner, bonus: i32, adv: bool, dis: bool) -> R<RollResult> {
    let dice = match (adv, dis) {
        (true, false) => "2d20kh1",
        (false, true) => "2d20kl1",
        _ => "1d20",
    };
    Ok(Formula::parse(&format!("{dice}{bonus:+}"))?.roll(&mut inner.rng))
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
fn save(inner: &mut Inner, t: &Token, ability: Ability, dc: u8) -> R<(bool, Option<i32>)> {
    let physical = matches!(ability, Ability::Str | Ability::Dex);
    if physical && has_any(t, &["stunned", "paralyzed", "petrified", "unconscious"]) {
        return Ok((false, None));
    }
    let bonus = inner
        .hero_at(t)
        .and_then(|c| c.derived.saves.iter().find(|s| s.ability == ability))
        .map(|s| i32::from(s.bonus))
        .or_else(|| {
            monster(t).map(|m| {
                let short = rules::ability_short(ability.index());
                m.saves
                    .split(',')
                    .find_map(|part| {
                        part.trim()
                            .strip_prefix(short)?
                            .trim()
                            .replace('−', "-")
                            .parse::<i32>()
                            .ok()
                    })
                    .unwrap_or_else(|| i32::from(hero::modifier(m.abilities[ability.index()])))
            })
        })
        .unwrap_or(0);
    let dex = ability == Ability::Dex;
    let result = roll_d20(
        inner,
        bonus - exhaustion(t) + if dex { cover(t) } else { 0 },
        false,
        dex && has(t, "restrained"),
    )?
    .total;
    Ok((result >= i32::from(dc), Some(result)))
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

fn adjust_damage(inner: &Inner, t: &Token, base: u16, kind: &str) -> u16 {
    let parsed = damage_kind(&kind.to_lowercase());
    let kind = if parsed.is_empty() { kind } else { parsed };
    let text_matches = |text: &str| {
        !kind.is_empty()
            && text
                .to_lowercase()
                .split([',', ';'])
                .any(|word| damage_kind(word.trim()) == kind)
    };
    if monster(t).is_some_and(|m| text_matches(&m.immune)) || (kind == "яд" && has(t, "petrified"))
    {
        return 0;
    }
    let hero_resists = inner.hero_at(t).is_some_and(|h| {
        h.derived.features.iter().any(|feat| {
            if kind.is_empty() {
                return false;
            }
            let text = feat.text.to_lowercase();
            text.split(['.', ';'])
                .any(|sentence| sentence.contains("сопротивлен") && sentence.contains(kind))
        })
    });
    if has(t, "petrified") || hero_resists || monster(t).is_some_and(|m| text_matches(&m.resist)) {
        base / 2
    } else {
        base
    }
}

struct AreaRule {
    shape: AreaShape,
    feet: u16,
    range: u16,
    half: bool,
    damage: &'static str,
    condition: Option<&'static str>,
    rounds: u32,
}
fn area_rule(id: &str) -> Option<AreaRule> {
    use AreaShape::*;
    let (shape, feet, range, damage) = match id {
        "fireball" => (Sphere, 20, 150, "огн"),
        "burning-hands" => (Cone, 15, 0, "огн"),
        "cone-of-cold" => (Cone, 60, 0, "холод"),
        "lightning-bolt" => (Line, 100, 0, "электр"),
        "shatter" => (Sphere, 10, 60, "зву"),
        "web" => {
            return Some(AreaRule {
                shape: Cube,
                feet: 20,
                range: 60,
                half: false,
                damage: "",
                condition: Some("restrained"),
                rounds: 600,
            });
        }
        _ => return None,
    };
    Some(AreaRule {
        shape,
        feet,
        range,
        half: true,
        damage,
        condition: None,
        rounds: 0,
    })
}
fn includes(a: &PlacedArea, px: f32, point: geo::Pt) -> bool {
    let (x, y) = (point.0 - a.x, point.1 - a.y);
    let len = px * f32::from(a.feet);
    match a.shape {
        AreaShape::Sphere | AreaShape::Cylinder => x.hypot(y) <= len,
        AreaShape::Cube => x.abs().max(y.abs()) <= len / 2.0,
        AreaShape::Cone | AreaShape::Line => {
            let (dx, dy) = (a.tx - a.x, a.ty - a.y);
            let n = dx.hypot(dy);
            let (dx, dy) = if n > 0.001 {
                (dx / n, dy / n)
            } else {
                (1.0, 0.0)
            };
            let along = x * dx + y * dy;
            let across = (y * dx - x * dy).abs();
            (0.0..=len).contains(&along)
                && across
                    <= if a.shape == AreaShape::Cone {
                        along / 2.0
                    } else {
                        2.5 * px
                    }
        }
    }
}
