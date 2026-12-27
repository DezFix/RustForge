//! «Подготовка» (SRD 5.2.1): действие тратится сейчас, а выполняется реакцией,
//! когда случится повод, — до начала своего следующего хода. Заклинание творят
//! сразу (ячейка потрачена) и держат концентрацией.
use super::*;
use crate::actions::{ReadyWhat, ReadyWhen};
use rustforge_protocol::combat::TurnResource;
use serde::{Deserialize, Serialize};

/// План на токене (данные системы). Планы врагов игрокам не уходят.
pub(crate) const READY: &str = "ready";

/// Чем заплачено за подготовленное заклинание.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Paid {
    Free,
    Slot(u8),
    /// Бесплатное применение «Посвящённого в магию».
    Initiate,
    /// Дар мастера.
    Gift,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Plan {
    combat: String,
    pub what: ReadyWhat,
    pub when: ReadyWhen,
    /// «Длинный лук», «Огненный шар», «Движение».
    pub label: String,
    /// На сколько футов достаёт подготовленное.
    feet: u16,
    paid: Paid,
}

fn when_text(when: &ReadyWhen) -> String {
    match when {
        ReadyWhen::Reach => "когда враг войдёт в досягаемость".into(),
        ReadyWhen::Appear => "когда враг покажется".into(),
        ReadyWhen::Ally => "когда враг атакует союзника".into(),
        ReadyWhen::Cast => "когда враг начнёт колдовать".into(),
        ReadyWhen::Other { text } => format!("«{text}»"),
    }
}

/// Подготовленное заклинание этого плана, если это заклинание.
fn held(plan: &Plan) -> Option<&'static crate::srd::Spell> {
    match &plan.what {
        ReadyWhat::Spell { spell, .. } => rules::spell(spell),
        _ => None,
    }
}

/// Действующий план: этого боя и, для заклинания, с живой концентрацией.
pub(super) fn plan(w: &World, t: &Token) -> Option<Plan> {
    let plan: Plan = t.system.get(READY)?;
    let fits = w.combat.as_ref().is_some_and(|c| c.id == plan.combat)
        && held(&plan)
            .is_none_or(|sp| t.concentration.as_ref().is_some_and(|c| c.spell == sp.name));
    fits.then_some(plan)
}

/// Забыть план; удержанное заклинание рассеивается.
pub(crate) fn drop_plan(t: &mut Token) {
    let Some(plan) = t.system.get::<Plan>(READY) else {
        return;
    };
    t.system.set::<Plan>(READY, None);
    if let Some(sp) = held(&plan)
        && t.concentration.as_ref().is_some_and(|c| c.spell == sp.name)
    {
        t.concentration = None;
    }
}

/// Прервана концентрация — план с заклинанием пропал; выбыл тот, кто ходит
/// реакцией, — его движение окончено.
pub(super) fn sweep(w: &World, edits: &mut Changes) {
    for t in edits.tokens.values_mut() {
        let gone = t
            .system
            .get::<Plan>(READY)
            .is_some_and(|p| held(&p).is_some() && t.concentration.is_none());
        if gone {
            drop_plan(t);
        }
    }
    let Some(combat) = edits.combat.as_ref().or(w.combat.as_ref()) else {
        return;
    };
    let down = |id: Option<&String>| {
        id.is_some_and(|id| {
            !w.find_token(id).is_some_and(|pos| {
                let t = edits
                    .tokens
                    .get(&pos)
                    .unwrap_or(&w.scenes[pos.0].tokens[pos.1]);
                t.hp().is_none_or(|hp| hp.max == 0 || hp.current > 0)
            })
        })
    };
    let between = combat.passing.as_ref().and_then(|p| p.mover.as_ref());
    let (loose, mover) = (down(combat.loose.as_ref()), down(between));
    if (loose || mover)
        && let Some(c) = &w.combat
    {
        let c = edits.combat.get_or_insert_with(|| c.clone());
        if loose {
            c.loose = None;
        }
        if mover {
            c.passing = Some(Default::default());
        }
    }
}

/// Дотягивается ли подготовленное до врага; двигаться можно от любого.
pub(super) fn reaches(w: &World, si: usize, t: &Token, foe: &Token, plan: &Plan) -> bool {
    plan.what == ReadyWhat::Move || within(&w.scenes[si].scene.grid, t, foe, plan.feet)
}

/// Повод из движения врага: был здесь, стал там.
pub(super) fn stirred(
    w: &World,
    si: usize,
    t: &Token,
    plan: &Plan,
    here: &Token,
    there: &Token,
) -> Option<&'static str> {
    let grid = &w.scenes[si].scene.grid;
    let sees = |foe: &Token| reaction::sees(w, si, t, foe);
    match plan.when {
        ReadyWhen::Reach => {
            (!within(grid, t, here, plan.feet) && within(grid, t, there, plan.feet) && sees(there))
                .then_some("входит в досягаемость.")
        }
        ReadyWhen::Appear => (!sees(here) && sees(there) && reaches(w, si, t, there, plan))
            .then_some("показывается."),
        _ => None,
    }
}

/// Что сделано этим намерением: кого атаковали и было ли это заклинание.
pub(super) fn deed(msg: &serde_json::Value) -> (Option<String>, bool) {
    use crate::Dnd5eMsg as M;
    // Заклинание с броском атаки — ещё и атака.
    let aimed = |id: &str| {
        rules::spell(id).is_some_and(|sp| !crate::casting::targeted(sp) && area_rule(id).is_none())
    };
    match serde_json::from_value::<M>(msg.clone()) {
        Ok(M::UseAction { action, target, .. }) => match action.split_once(':') {
            Some(("weapon" | "offhand" | "cleave", _)) => (target, false),
            Some(("spell", id)) => (target.filter(|_| aimed(id)), !crate::own::is(id)),
            _ => (None, false),
        },
        Ok(M::CastTargets { spell, targets, .. }) => {
            let ray = matches!(spell.as_str(), "scorching-ray" | "eldritch-blast");
            let magic = !crate::own::is(&spell);
            (targets.into_iter().next().filter(|_| ray), magic)
        }
        Ok(M::Battle { action }) => match *action {
            BattleAction::Attack { target, attack, .. } => {
                (Some(target), matches!(attack, AttackChoice::Spell(_)))
            }
            BattleAction::LegendaryStrike { target, .. } => (Some(target), false),
            BattleAction::Area { spell, .. } => (None, !crate::own::is(&spell)),
            BattleAction::Declare { .. } => (None, true),
            BattleAction::Ready { what, .. } => (None, matches!(what, ReadyWhat::Spell { .. })),
            _ => (None, false),
        },
        _ => (None, false),
    }
}

impl Ctx<'_> {
    /// Что готовится: название, на сколько футов достаёт.
    fn readied(
        &self,
        w: &World,
        si: usize,
        t: &Token,
        what: &ReadyWhat,
        when: &ReadyWhen,
    ) -> R<(String, u16)> {
        match what {
            ReadyWhat::Move => Ok(("Движение".into(), 5)),
            ReadyWhat::Attack { attack } => match attack {
                AttackChoice::Unarmed(what) => {
                    let name = match what.as_str() {
                        "grapple" => "Захват",
                        "push" => "Оттолкнуть",
                        "prone" => "Сбить с ног",
                        _ => return Err("Неизвестный вариант удара.".into()),
                    };
                    Ok((name.into(), 5))
                }
                AttackChoice::Monster(name) if ability::save_rule(w, t, name).is_some() => {
                    Err("Подготовить можно атаку, движение или заклинание.".into())
                }
                AttackChoice::Weapon(_) | AttackChoice::Monster(_) => {
                    let rule = w.attack_rule(t, attack.clone())?;
                    let range = rule.thrown.filter(|_| rule.ranged).or(rule.range);
                    Ok((rule.name, range.map_or(5, |(near, _)| near)))
                }
                _ => Err("Подготовить можно обычную атаку.".into()),
            },
            ReadyWhat::Spell { spell, .. } => {
                let sp = rules::spell(spell).ok_or("Нет такого заклинания.")?;
                let hero = w.hero_on(t).ok_or("Выберите героя с этим заклинанием.")?;
                if has(t, turn::RAGE) {
                    return Err("В ярости нельзя творить заклинания.".into());
                }
                let row = crate::casting::hero_actions(&hero.sheet, &hero.derived)
                    .into_iter()
                    .find(|a| a.id == format!("spell:{spell}"))
                    .filter(crate::casting::can_ready)
                    .ok_or("Это заклинание не подготовить: нужно время «Действие» и цель.")?;
                if row.helpful && !matches!(when, ReadyWhen::Other { .. }) {
                    return Err("Заклинание для союзника готовят по своему условию.".into());
                }
                if let Some(why) = row.unavailable {
                    return Err(why);
                }
                let _ = si;
                let feet = crate::casting::target_range(sp, hero.sheet.level)
                    .or_else(|| range_in(&sp.range).map(|(near, _)| near))
                    .unwrap_or(0);
                let own = row.area.as_ref().map_or(5, |a| a.feet);
                Ok((
                    sp.name.clone(),
                    if sp.range.starts_with("На себя") {
                        own
                    } else {
                        feet.max(5)
                    },
                ))
            }
        }
    }

    /// «Подготовка»: потратить действие, запомнить план.
    pub(super) fn prepare(&self, actor: &str, source: &str, what: ReadyWhat, when: ReadyWhen) -> R {
        let when = match when {
            ReadyWhen::Other { text } => {
                let text: String = text.trim().chars().take(120).collect();
                if text.is_empty() {
                    return Err("Опишите, чего ждёте.".into());
                }
                ReadyWhen::Other { text }
            }
            when => when,
        };
        self.with_cost(actor, Some(source), crate::casting::ACTION, || {
            let mut w = self.lock();
            let (si, t) = w.battle_source(actor, source)?;
            let pos = w.find_token(source).ok_or(NO_TOKEN)?;
            let combat = w
                .combat
                .as_ref()
                .filter(|c| c.in_order(source))
                .ok_or("Подготовка нужна только в бою.")?
                .id
                .clone();
            let (label, feet) = self.readied(&w, si, &t, &what, &when)?;
            let mut edits = Changes::default();
            // Прежний план новый заменяет.
            drop_plan(edits.token(&w, pos));
            let mut paid = Paid::Free;
            if let ReadyWhat::Spell { spell, circle } = &what {
                let sp = rules::spell(spell).ok_or("Нет такого заклинания.")?;
                let slot = cast_slot(&w, &t, spell, *circle)?;
                // Творят его сейчас: сейчас же его можно и сорвать.
                if self.countered(&w, actor, &t, sp)? {
                    return Ok(());
                }
                paid = match (slot, w.hero_on(&t)) {
                    (Some((_, level)), _) => Paid::Slot(level),
                    (None, Some(h)) if sp.level > 0 => {
                        if crate::casting::gift(&h.sheet, sp) {
                            Paid::Gift
                        } else {
                            Paid::Initiate
                        }
                    }
                    _ => Paid::Free,
                };
                pay_spell(&w, &mut edits, &t, sp, slot);
                edits.break_concentration(&w, pos);
                let until_round = w.combat.as_ref().map_or(3, |c| c.round.saturating_add(3));
                edits.token(&w, pos).concentration = Some(Concentration {
                    area: None,
                    traits: Default::default(),
                    spell: sp.name.clone(),
                    until_round,
                    level: slot.map_or(sp.level, |s| s.1),
                });
            }
            let text = format!("{} готовится: {label} — {}.", t.name, when_text(&when));
            let plan = Plan {
                combat,
                what,
                when,
                label,
                feet,
                paid,
            };
            edits.token(&w, pos).system.set(READY, Some(&plan));
            // Чего ждёт враг, игроки не знают.
            let audience = if ability::players_side(&t) && w.player_sees(source) {
                Audience::Public
            } else {
                Audience::Master
            };
            let who = if audience == Audience::Master {
                MASTER_ID
            } else {
                actor
            };
            let record = entry(&w, who, audience, ChatBody::Text { text }, 0);
            self.commit_battle(&mut w, edits, &[record], None)
        })
    }

    /// Свой повод случился: кнопка «Сработало».
    pub(super) fn fire(&self, actor: &str, source: &str, target: Option<&str>) -> R {
        {
            let w = self.lock();
            let t = w.token(source).ok_or(NO_TOKEN)?;
            if !w.controls_token(actor, t) {
                return Err("Это не ваш токен.".into());
            }
            let plan = plan(&w, t).ok_or("Ничего не подготовлено.")?;
            if !matches!(plan.when, ReadyWhen::Other { .. }) {
                return Err(format!(
                    "Этот повод заметит сервер: {}.",
                    when_text(&plan.when)
                ));
            }
            if !reaction::ready(&w, t) {
                return Err("Реакция уже потрачена или недоступна.".into());
            }
        }
        self.release_plan(actor, source, target)
    }

    /// Выполнить подготовленное реакцией.
    pub(super) fn release_plan(&self, actor: &str, source: &str, target: Option<&str>) -> R {
        let (plan, before) = {
            let w = self.lock();
            let t = w.token(source).ok_or(NO_TOKEN)?;
            (plan(&w, t).ok_or("Ничего не подготовлено.")?, t.clone())
        };
        let goal = || target.ok_or_else(|| "Отметьте цель.".to_owned());
        match &plan.what {
            ReadyWhat::Move => self.step_aside(actor, source),
            ReadyWhat::Attack { attack } => {
                let goal = goal()?;
                self.watched(Some(source), &serde_json::Value::Null, || {
                    self.with_cost(
                        actor,
                        Some(source),
                        crate::casting::REACTION,
                        || match attack {
                            AttackChoice::Unarmed(what) => self.unarmed(actor, source, goal, what),
                            _ => self.strike(actor, source, goal, attack.clone(), None, None),
                        },
                    )
                })?;
                let mut w = self.lock();
                let Some(pos) = w.find_token(source) else {
                    return Ok(());
                };
                let mut edits = Changes::default();
                drop_plan(edits.token(&w, pos));
                self.commit_battle(&mut w, edits, &[], None)
            }
            ReadyWhat::Spell { spell, circle } => {
                let hero = self.refund(source, spell, plan.paid)?;
                self.reacting.set(true);
                self.counter.set(Counter::Passed);
                let done =
                    self.release_spell(actor, source, &hero, spell, *circle, plan.paid, target);
                self.reacting.set(false);
                self.counter.set(Counter::Ask);
                if done.is_err() {
                    self.hold_again(source, spell, plan.paid, &before)?;
                }
                done
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn release_spell(
        &self,
        actor: &str,
        source: &str,
        hero: &str,
        spell: &str,
        circle: Option<u8>,
        paid: Paid,
        target: Option<&str>,
    ) -> R {
        let id = format!("spell:{spell}");
        let row = {
            let w = self.lock();
            let h = w.hero_by_id(hero).ok_or("Героя нет.")?;
            crate::casting::hero_actions(&h.sheet, &h.derived)
                .into_iter()
                .find(|a| a.id == id)
                .ok_or("Герой не знает этого заклинания.")?
        };
        // Область — на том, кто дал повод; конус и линия — в его сторону.
        let placement = match &row.area {
            Some(a) if row.aim == crate::casting::ActionAim::Area => {
                let w = self.lock();
                let goal = w
                    .token(target.ok_or("Отметьте цель.")?)
                    .ok_or("Цели нет на карте.")?;
                let (si, _) = w.find_token(source).ok_or(NO_TOKEN)?;
                let (x, y) = center(&w.scenes[si].scene.grid, goal);
                Some(PlacedArea {
                    shape: a.shape,
                    feet: a.feet,
                    label: row.name.clone(),
                    x,
                    y,
                    tx: x,
                    ty: y,
                    more: None,
                    follow: None,
                })
            }
            _ => None,
        };
        let choice = match paid {
            Paid::Slot(level) => Some(level.to_string()),
            _ => circle.filter(|c| *c > 0).map(|c| c.to_string()),
        };
        self.watched(Some(source), &serde_json::Value::Null, || {
            self.use_action(
                actor,
                hero,
                &id,
                target.map(Into::into),
                placement,
                None,
                choice,
                None,
            )
        })
    }

    /// Вернуть удержанное заклинание в книгу: дальше его творит обычный путь,
    /// он и потратит то же самое ещё раз.
    fn refund(&self, source: &str, spell: &str, paid: Paid) -> R<String> {
        let mut w = self.lock();
        let pos = w.find_token(source).ok_or(NO_TOKEN)?;
        let index = w.scenes[pos.0].tokens[pos.1]
            .character
            .as_deref()
            .and_then(|id| w.hero_index(id))
            .ok_or("Героя нет.")?;
        let mut hero = w.hero(index);
        match paid {
            Paid::Slot(level) => {
                let used = &mut hero.sheet.slots_used[usize::from(level.clamp(1, 9) - 1)];
                *used = used.saturating_sub(1);
                hero.sheet
                    .resources_spent
                    .retain(|id, _| !id.starts_with(SLOT_TURN));
            }
            Paid::Initiate => {
                hero.sheet
                    .resources_spent
                    .remove(&format!("initiate:{spell}"));
            }
            Paid::Gift => hero.sheet.granted.push(spell.to_owned()),
            Paid::Free => {}
        }
        hero.derived.actions = crate::casting::hero_actions(&hero.sheet, &hero.derived);
        let id = hero.id.clone();
        let mut edits = Changes::default();
        edits.heroes.insert(index, hero_record(&hero));
        drop_plan(edits.token(&w, pos));
        // Если заклинание прервётся, `hold_again` вернёт всё как было.
        resist::refundable(|| self.commit_battle(&mut w, edits, &[], None))?;
        Ok(id)
    }

    /// Выпустить не вышло (цель далеко, за стеной) — заклинание удержано.
    fn hold_again(&self, source: &str, spell: &str, paid: Paid, before: &Token) -> R {
        let mut w = self.lock();
        let pos = w.find_token(source).ok_or(NO_TOKEN)?;
        let index = before
            .character
            .as_deref()
            .and_then(|id| w.hero_index(id))
            .ok_or("Героя нет.")?;
        let mut edits = Changes::default();
        match paid {
            Paid::Slot(level) => spend_cast_slot(&w, &mut edits, Some((index, level))),
            Paid::Initiate | Paid::Gift => {
                let sp = rules::spell(spell).ok_or("Нет заклинания.")?;
                spend_initiate(&w, &mut edits, index, sp);
            }
            Paid::Free => {}
        }
        let t = edits.token(&w, pos);
        t.concentration = before.concentration.clone();
        let plan: Option<Plan> = before.system.get(READY);
        t.system.set(READY, plan.as_ref());
        self.commit_battle(&mut w, edits, &[], None)
    }

    /// Движение реакцией: ядро пускает этот токен вместо того, чей ход.
    fn step_aside(&self, actor: &str, source: &str) -> R {
        self.with_cost(actor, Some(source), crate::casting::REACTION, || {
            let mut w = self.lock();
            let (_, t) = w.battle_source(actor, source)?;
            let pos = w.find_token(source).ok_or(NO_TOKEN)?;
            let speed = flight::move_speed(&w, &t);
            if speed == 0 {
                return Err("Скорость 0: двигаться нельзя.".into());
            }
            let mut combat = w.combat.clone().ok_or("Бой окончен.")?;
            combat.loose = Some(source.to_owned());
            let budget = combat.budgets.entry(source.to_owned()).or_default();
            budget.retain(|r| !r.movement);
            let mut steps = TurnResource::new(crate::casting::MOVEMENT, "движение", speed);
            steps.unit = "фт".into();
            steps.movement = true;
            budget.push(steps);
            let mut edits = Changes {
                combat: Some(combat),
                ..Default::default()
            };
            drop_plan(edits.token(&w, pos));
            let audience = if w.player_sees(source) {
                Audience::Public
            } else {
                Audience::Master
            };
            let text = format!("{} движется реакцией: до {speed} фт.", t.name);
            let record = entry(&w, actor, audience, ChatBody::Text { text }, 0);
            self.commit_battle(&mut w, edits, &[record], None)
        })
    }

    /// Движение реакцией окончено: ход продолжает тот, чья очередь.
    pub(super) fn end_move(&self, actor: &str, source: &str) -> R {
        let mut w = self.lock();
        let t = w.token(source).ok_or(NO_TOKEN)?;
        if !w.controls_token(actor, t) {
            return Err("Это не ваш токен.".into());
        }
        let mut combat = w
            .combat
            .clone()
            .filter(|c| c.loose.as_deref() == Some(source))
            .ok_or("Сейчас этот токен не движется реакцией.")?;
        combat.loose = None;
        if let Some(m) = combat
            .budgets
            .get_mut(source)
            .and_then(|list| list.iter_mut().find(|r| r.movement))
        {
            m.left = 0;
        }
        let edits = Changes {
            combat: Some(combat),
            ..Default::default()
        };
        self.commit_battle(&mut w, edits, &[], None)
    }
}
