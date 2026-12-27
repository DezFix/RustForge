//! Умения-действия (SRD 5.2.1): что делают кнопки и переключатели из
//! [`crate::deeds`].
use super::super::ability::{Aim, Feat};
use super::*;
use crate::abilities::{Inflicted, SaveAbility, Term};
use crate::casting::{ACTION, BONUS, MOVEMENT};
use rustforge_protocol::combat::TurnResource;

/// «Большая форма» голиафа.
pub(in crate::play::battle) const LARGE: &str = "large-form";
/// Действие от «Всплеска действий»: всё, кроме заклинаний.
pub(in crate::play::battle) const SURGE: &str = "surge";
/// «Превосходная защита» монаха: сопротивление всему, кроме силового поля.
pub(in crate::play::battle) const SUPERIOR: &str = "superior-defense";
/// Эффект «до первого урона»: конец метки срока.
pub(in crate::play::battle) const HURT: &str = ":hurt";
/// «Удар по орде»: ещё одна атака по другому существу рядом с первым.
pub(in crate::play::battle) const HORDE: &str = "horde";

/// Кто применяет умение.
struct Me {
    pos: (usize, usize),
    t: Token,
    h: Character,
}

impl Me {
    fn pay(
        &self,
        w: &World,
        edits: &mut Changes,
        records: &mut Vec<ChatEntry>,
        id: &str,
        n: u8,
    ) -> R {
        let price = Price::Pool { id: id.into(), n };
        super::super::resist::charge(w, edits, records, &self.t.id, &price)
    }

    /// Изменить лист героя.
    fn sheet(&self, w: &World, edits: &mut Changes, run: impl FnOnce(&mut Character)) -> R {
        let index = w.hero_index(&self.h.id).ok_or("Героя нет.")?;
        let mut hero = edits
            .heroes
            .get(&index)
            .map_or_else(|| w.hero(index), parse_hero);
        run(&mut hero);
        hero.derived = hero::derive(&hero.sheet);
        edits.stage_hero(w, index, hero, false);
        Ok(())
    }
}

/// Выбор игрока к действию.
#[derive(Default)]
pub(in crate::play::battle) struct Pick {
    pub choice: Option<String>,
    pub target: Option<String>,
    pub targets: Vec<String>,
    pub placement: Option<PlacedArea>,
    pub cell: Option<[i32; 2]>,
}

/// Живой раненый союзник (или сам герой) в пределах `feet`.
fn friends<'a>(w: &'a World, me: &Me, feet: u16) -> Vec<(usize, &'a Token)> {
    let sd = &w.scenes[me.pos.0];
    let side = ability::players_side(&me.t);
    sd.tokens
        .iter()
        .enumerate()
        .filter(|(_, t)| {
            ability::players_side(t) == side
                && t.hp().is_some_and(|hp| hp.max > 0)
                && t.health.as_deref() != Some("Мёртв")
                && (t.id == me.t.id || within(&sd.scene.grid, &me.t, t, feet))
        })
        .collect()
}

fn goal(
    w: &World,
    actor: &str,
    me: &Me,
    id: Option<&str>,
    feet: u16,
) -> R<((usize, usize), Token)> {
    let id = id.ok_or("Выберите цель.")?;
    let sd = &w.scenes[me.pos.0];
    let ti = sd
        .tokens
        .iter()
        .position(|t| t.id == id)
        .filter(|_| actor == MASTER_ID || id == me.t.id || w.player_sees(id))
        .ok_or("Цель недоступна.")?;
    let t = sd.tokens[ti].clone();
    if t.id != me.t.id {
        if !within(&sd.scene.grid, &me.t, &t, feet) {
            return Err(format!("Цель дальше {feet} фт."));
        }
        let walls = segs(&sd.walls, |b| b.sight);
        let grid = &sd.scene.grid;
        if geo::blocked(center(grid, &me.t), center(grid, &t), &walls) {
            return Err("Цель закрыта стеной.".into());
        }
    }
    Ok(((me.pos.0, ti), t))
}

/// Цена «Дикого спутника»: облик, а когда их нет — младшая свободная ячейка.
fn companion_price(w: &World, hero: &Character) -> R<Price> {
    if hero.pool("wild-shape") > 0 {
        let id = "wild-shape".into();
        return Ok(Price::Pool { id, n: 1 });
    }
    let level =
        crate::casting::slot_for(&hero.sheet, &hero.derived, 1)?.ok_or("Нет свободной ячейки.")?;
    check_slot_turn(w, &hero.id, Some(level))?;
    Ok(Price::Slot { level })
}

fn save_rule(save: Ability, dc: u8) -> SaveAbility {
    SaveAbility {
        save,
        dc: Some(dc),
        area: None,
        range: 0,
        enemies: false,
        damage: Vec::new(),
        half: false,
        conditions: Vec::new(),
        repeat: false,
        width: 5,
        spares: None,
        exhaustion: 0,
        push: 0,
        note: String::new(),
    }
}

/// Дать на этот ход запас ударов или действий.
fn grant(w: &World, edits: &mut Changes, token: &str, id: &str, label: &str, n: u16) {
    if let Some(c) = &w.combat {
        let combat = edits.combat.get_or_insert_with(|| c.clone());
        let budget = combat.budgets.entry(token.to_owned()).or_default();
        budget.retain(|r| r.id != id);
        budget.push(TurnResource::new(id, label, n));
    }
}

fn disengage(w: &World, edits: &mut Changes, pos: (usize, usize)) {
    let t = edits.token(w, pos);
    lift(t, flight::DISENGAGED);
    t.effects
        .push(effect(flight::DISENGAGED, &t.id.clone(), round(w) + 2, ""));
}

/// «Рывок»: ещё одна скорость движения.
fn run(w: &World, edits: &mut Changes, me: &Me) {
    let speed = flight::move_speed(w, &me.t);
    if let Some(c) = &w.combat {
        edits
            .combat
            .get_or_insert_with(|| c.clone())
            .grant(&me.t.id, MOVEMENT, speed);
    }
}

fn temp(
    w: &mut World,
    edits: &mut Changes,
    records: &mut Vec<ChatEntry>,
    pos: (usize, usize),
    n: i32,
) -> R {
    let n = n.max(0) as u16;
    if edits.token(w, pos).hp().is_some_and(|hp| hp.temp < n) {
        edits.apply_hp(w, pos, HpChange::SetTemp(n), false, records)?;
    }
    Ok(())
}

fn roll(w: &mut World, dice: &str) -> R<i32> {
    Ok(Formula::parse(dice)?.roll(&mut w.rng).total)
}

/// Переключатель: тот же вариант выключается, другой — заменяет.
fn flip(t: &mut Token, id: &str, on: TimedEffect) -> bool {
    let own = |e: &TimedEffect| {
        e.condition == id
            || e.condition
                .strip_prefix(id)
                .is_some_and(|rest| rest.starts_with(':'))
    };
    let same = t.effects.iter().any(|e| e.condition == on.condition);
    t.effects.retain(|e| !own(e));
    if !same {
        t.effects.push(on);
    }
    !same
}

/// Кого способность существа ещё и лечит: раненый союзник в области.
fn neediest(w: &World, me: &Me, area: &PlacedArea) -> Option<(usize, usize)> {
    let grid = &w.scenes[me.pos.0].scene.grid;
    let px = grid.size as f32 / grid.feet.max(1) as f32;
    friends(w, me, u16::MAX)
        .into_iter()
        .filter(|(_, t)| includes(area, px, center(grid, t)))
        .filter_map(|(ti, t)| Some((ti, t.hp()?)))
        .filter(|(_, hp)| hp.current < hp.max)
        .min_by_key(|(_, hp)| u32::from(hp.current) * 1000 / u32::from(hp.max.max(1)))
        .map(|(ti, _)| (me.pos.0, ti))
}

/// Вид урона дыхания: по предку драконорождённого.
fn breath_kind(h: &Character) -> String {
    let sheet = &h.sheet;
    crate::rules::species(&sheet.species)
        .and_then(|s| s.lineages.iter().find(|l| l.id == sheet.lineage))
        .and_then(|l| l.resist.first().cloned())
        .unwrap_or_else(|| "огонь".into())
}

impl Ctx<'_> {
    /// Общая обвязка умения: цена хода, герой, запись в летописи.
    fn feature(
        &self,
        actor: &str,
        source: &str,
        cost: &str,
        run: impl FnOnce(&mut World, &mut Changes, &mut Vec<ChatEntry>, &Me) -> R<String>,
    ) -> R {
        let act = || {
            let mut w = self.lock();
            let (_, t) = w.battle_source(actor, source)?;
            let me = Me {
                pos: w.find_token(source).ok_or(NO_TOKEN)?,
                h: w.hero_on(&t).ok_or("Нет героя.")?,
                t,
            };
            let mut edits = Changes::default();
            let mut reports = Vec::new();
            let text = run(&mut w, &mut edits, &mut reports, &me)?;
            let audience = if w.player_sees(source) {
                Audience::Public
            } else {
                Audience::Master
            };
            let mut records = Vec::new();
            if !text.is_empty() {
                let body = ChatBody::Text {
                    text: format!("{} · {text}", me.t.name),
                };
                records.push(entry(&w, actor, audience, body, 0));
            }
            for mut report in reports {
                report.id = w.next_chat.saturating_add(records.len() as u32);
                records.push(report);
            }
            self.commit_battle(&mut w, edits, &records, None)
        };
        if cost == REPLY {
            act()
        } else if cost.is_empty() {
            let w = self.lock();
            if let Some(wait) = w.awaiting() {
                return Err(wait.reason.clone());
            }
            let t = w.token(source).ok_or(NO_TOKEN)?;
            if actor != MASTER_ID && !own_turn(&w, t) {
                return Err("Сейчас не ваш ход.".into());
            }
            drop(w);
            act()
        } else {
            self.with_cost(actor, Some(source), cost, act)
        }
    }

    /// Умение-действие из списка героя.
    pub(in crate::play::battle) fn deed(
        &self,
        actor: &str,
        hero: &str,
        source: &str,
        id: &str,
        pick: Pick,
    ) -> R {
        let choice = pick.choice.clone().unwrap_or_default();
        let target = pick.target.as_deref();
        if let Some(kind) = id.strip_prefix("meta:") {
            return self.metamagic(actor, source, kind, &choice);
        }
        match id {
            "action-surge" => self.feature(actor, source, "", |w, edits, reports, me| {
                if w.combat.is_none() {
                    return Err("«Всплеск действий» нужен только в бою.".into());
                }
                if done(w, &me.t, SURGE) {
                    return Err("«Всплеск действий» — раз в ход.".into());
                }
                me.pay(w, edits, reports, "action-surge", 1)?;
                mark(w, edits.token(w, me.pos), SURGE);
                grant(w, edits, source, SURGE, "всплеск", 1);
                Ok("Всплеск действий: ещё одно действие".into())
            }),
            "tactical" => self.feature(actor, source, "", |w, edits, _, me| {
                let kinds = ["push", "sap", "slow"];
                let kind = kinds
                    .iter()
                    .find(|k| **k == choice)
                    .ok_or("Выберите свойство.")?;
                let on = this_turn(w, &format!("tactical:{kind}"), source);
                flip(edits.token(w, me.pos), "tactical", on);
                Ok(String::new())
            }),
            "overchannel" => self.feature(actor, source, "", |w, edits, _, me| {
                let on = effect(spells::OVERCHANNEL, source, u32::MAX, "");
                flip(edits.token(w, me.pos), spells::OVERCHANNEL, on);
                Ok(String::new())
            }),
            "reckless" => self.feature(actor, source, "", |w, edits, _, me| {
                if super::super::turn::struck(w, &me.t) {
                    return Err("Решают до первой атаки хода.".into());
                }
                let on = till_next(w, strike::RECKLESS, source);
                let on = flip(edits.token(w, me.pos), strike::RECKLESS, on);
                Ok(if on {
                    "Безрассудная атака".into()
                } else {
                    String::new()
                })
            }),
            "brutal" => self.feature(actor, source, "", |w, edits, _, me| {
                if !has(&me.t, strike::RECKLESS) {
                    return Err("Сначала включите «Безрассудную атаку».".into());
                }
                if done(w, &me.t, "brutal") {
                    return Err("«Жестокий удар» в этом ходу уже был.".into());
                }
                let t = edits.token(w, me.pos);
                let picked: Vec<&str> = choice.split('+').collect();
                let known = |id: &&str| {
                    let mut all = crate::deeds::BRUTAL.iter();
                    all.any(|e| e.0 == *id && e.2 <= me.h.sheet.class_level("barbarian"))
                };
                let two = me.h.system.is("barbarian", 17);
                if !picked.iter().all(known) || picked.len() > 1 + usize::from(two) {
                    return Err("Нет такого удара.".into());
                }
                let same = picked.iter().all(|id| has(t, &format!("brutal:{id}")));
                t.effects.retain(|e| !e.condition.starts_with("brutal:"));
                if !same {
                    for id in picked {
                        lay(t, this_turn(w, &format!("brutal:{id}"), source));
                    }
                }
                Ok(String::new())
            }),
            "divine-spark" => self.divine_spark(actor, source, target, &choice),
            "preserve-life" => self.preserve_life(actor, source),
            "divine-intervention" => self.feature(actor, source, "", |w, edits, reports, me| {
                let sp = rules::spell(&choice)
                    .filter(|sp| (1..=5).contains(&sp.level))
                    .filter(|sp| sp.classes.iter().any(|c| c == "cleric"))
                    .ok_or("Выберите заклинание жреца до 5 круга.")?;
                me.pay(w, edits, reports, "divine-intervention", 1)?;
                me.sheet(w, edits, |hero| hero.sheet.granted.push(sp.id.clone()))?;
                Ok(format!(
                    "Божественное вмешательство: «{}» без ячейки",
                    sp.name
                ))
            }),
            "steady-aim" => self.steady_aim(actor, source),
            "fast-hands" => self.feature(actor, source, BONUS, |w, edits, _, me| {
                if choice == "utilize" {
                    return Ok("Быстрые руки: использует предмет".into());
                }
                let skill = Skill::SleightOfHand;
                let (total, edge) = check(w, &me.t, skill)?;
                help::spend_aid(w, edits, source, skill);
                Ok(format!(
                    "Быстрые руки · {}: {total}{edge}",
                    rules::skill_name(skill)
                ))
            }),
            "intimidating-presence" => {
                let (dc, own) = {
                    let w = self.lock();
                    let h = w.token(source).and_then(|t| w.hero_on(t)).ok_or(NO_TOKEN)?;
                    (dc(&h, Ability::Str), h.pool(id) > 0)
                };
                let mut rule = save_rule(Ability::Wis, dc);
                rule.area = Some(crate::casting::Area {
                    shape: AreaShape::Sphere,
                    feet: 30,
                    count: None,
                });
                rule.enemies = true;
                rule.repeat = true;
                rule.conditions = vec![Inflicted {
                    id: "frightened",
                    rounds: Some(10),
                    term: Term::Rounds,
                }];
                let feat = Feat {
                    name: "Пугающее присутствие",
                    head: "Пугающее присутствие",
                    rule,
                    leap: None,
                    price: pool(if own { id } else { "rage" }, 1),
                };
                self.around(actor, source, BONUS, feat)
            }
            "lay-on-hands" => self.lay_on_hands(actor, source, target, &choice),
            "divine-sense" => self.feature(actor, source, BONUS, |w, edits, reports, me| {
                me.pay(w, edits, reports, oath(&me.h), 1)?;
                let text = kinds::sense(w, me.pos.0, &me.t, "Божественное чувство", 60);
                whisper(w, reports, &me.h, text);
                Ok("Божественное чувство".into())
            }),
            "abjure-foes" => self.abjure(actor, source, &pick),
            "sacred-weapon" => self.feature(actor, source, "", |w, edits, reports, me| {
                me.pay(w, edits, reports, oath(&me.h), 1)?;
                let on = effect(strike::SACRED, source, round(w) + 100, "");
                lay(edits.token(w, me.pos), on);
                let cha = modifier(&me.h, Ability::Cha).max(1);
                Ok(format!("Священное оружие: +{cha} к атакам на 10 минут"))
            }),
            "holy-nimbus" => self.feature(actor, source, BONUS, |w, edits, reports, me| {
                if me.h.pool("holy-nimbus") > 0 {
                    me.pay(w, edits, reports, "holy-nimbus", 1)?;
                } else {
                    let price = Price::Slot { level: 5 };
                    super::super::resist::charge(w, edits, reports, source, &price)?;
                }
                let on = effect(auras::NIMBUS, source, round(w) + 100, "");
                lay(edits.token(w, me.pos), on);
                Ok("Святой нимб: аура сияет 10 минут".into())
            }),
            "martial-strike" => {
                let target = target.ok_or("Выберите цель.")?;
                let fist = self.fist(source)?;
                self.with_cost(actor, Some(source), BONUS, || {
                    self.strike(actor, source, target, fist, None, None)
                })?;
                self.start_combat_for_attack(source, Some(target));
                Ok(())
            }
            "flurry" => self.feature(actor, source, BONUS, |w, edits, reports, me| {
                if w.combat.is_none() {
                    return Err("«Шквал ударов» нужен только в бою.".into());
                }
                me.pay(w, edits, reports, "focus", 1)?;
                let n = if me.h.system.is("monk", 10) { 3 } else { 2 };
                grant(w, edits, source, strike::FLURRY, "шквал", n);
                Ok(format!("Шквал ударов: {n} безоружных удара"))
            }),
            "patient-defense" => self.feature(actor, source, BONUS, |w, edits, reports, me| {
                me.pay(w, edits, reports, "focus", 1)?;
                disengage(w, edits, me.pos);
                let dodge = effect("dodging", source, round(w) + 2, "");
                lay(edits.token(w, me.pos), dodge);
                if me.h.system.is("monk", 10) {
                    let die = martial_die(me.h.sheet.class_level("monk"));
                    let n = roll(w, &format!("2d{die}"))?;
                    temp(w, edits, reports, me.pos, n)?;
                }
                Ok("Терпеливая защита: Отход и Уклонение".into())
            }),
            "wind-step" => {
                let free = {
                    let w = self.lock();
                    let t = w.token(source).ok_or(NO_TOKEN)?;
                    w.combat.is_some()
                        && w.hero_on(t).is_some_and(|h| h.system.sub("open-hand", 11))
                        && !left(&w, source, BONUS)
                        && !done(&w, t, "wind-step")
                };
                let cost = if free { "" } else { BONUS };
                self.feature(actor, source, cost, |w, edits, reports, me| {
                    me.pay(w, edits, reports, "focus", 1)?;
                    mark(w, edits.token(w, me.pos), "wind-step");
                    disengage(w, edits, me.pos);
                    run(w, edits, me);
                    Ok("Шаг ветра: Отход и Рывок".into())
                })
            }
            "wholeness" => self.feature(actor, source, BONUS, |w, edits, reports, me| {
                me.pay(w, edits, reports, "wholeness", 1)?;
                let die = martial_die(me.h.sheet.class_level("monk"));
                let wis = modifier(&me.h, Ability::Wis);
                let n = roll(w, &format!("1d{die}{wis:+}"))?.max(1) as u16;
                edits.apply_hp(w, me.pos, HpChange::Heal(n), false, reports)?;
                Ok(format!("Целостность тела: +{n} хитов"))
            }),
            "superior-defense" => self.feature(actor, source, "", |w, edits, reports, me| {
                me.pay(w, edits, reports, "focus", 3)?;
                let on = effect(SUPERIOR, source, round(w) + 10, "");
                lay(edits.token(w, me.pos), on);
                Ok("Превосходная защита: сопротивление всему, кроме силового поля".into())
            }),
            "quiver-end" => self.quiver(actor, source),
            "tireless" => self.feature(actor, source, ACTION, |w, edits, reports, me| {
                me.pay(w, edits, reports, "tireless", 1)?;
                let wis = modifier(&me.h, Ability::Wis).max(1);
                let n = roll(w, &format!("1d8+{wis}"))?;
                temp(w, edits, reports, me.pos, n)?;
                Ok(format!("Неутомимый: {n} временных хитов"))
            }),
            "natures-veil" => self.feature(actor, source, BONUS, |w, edits, reports, me| {
                me.pay(w, edits, reports, "natures-veil", 1)?;
                let until = terms::next_turn_round(w, source);
                let on = effect("invisible", source, until, terms::SOURCE_END);
                lay(edits.token(w, me.pos), on);
                Ok("Покров природы: невидимость".into())
            }),
            "inspire" => self.feature(actor, source, BONUS, |w, edits, reports, me| {
                let (at, t) = goal(w, actor, me, target, 60)?;
                if t.id == me.t.id {
                    return Err("Вдохновляют другого, а не себя.".into());
                }
                if inspired(&t).is_some() {
                    return Err(format!("У {} уже есть кость вдохновения.", t.name));
                }
                me.pay(w, edits, reports, "bardic-inspiration", 1)?;
                let die = bardic_die(me.h.sheet.class_level("bard"));
                let on = effect(&format!("bardic:{die}"), source, round(w) + 600, "");
                lay(edits.token(w, at), on);
                Ok(format!("Бардовское вдохновение → {}: 1к{die}", t.name))
            }),
            "inspiration-font" => self.feature(actor, source, "", |w, edits, reports, me| {
                let level: u8 = choice.parse().map_err(|_| "Выберите ячейку.")?;
                let price = Price::Slot { level };
                super::super::resist::charge(w, edits, reports, source, &price)?;
                refund(w, edits, me, "bardic-inspiration", 1)?;
                Ok(format!(
                    "ячейка {level} круга становится костью вдохновения"
                ))
            }),
            "wild-shape" => {
                let back = {
                    let w = self.lock();
                    w.token(source)
                        .and_then(|t| w.hero_on(t))
                        .is_some_and(|h| !h.sheet.form.is_empty())
                };
                self.change_form(actor, hero, (!back).then_some(choice))
            }
            "wild-companion" => {
                let rule = crate::summons::rule("find-familiar").ok_or("Нет такого призыва.")?;
                let cell = pick.cell.ok_or("Выберите клетку на карте.")?;
                self.with_cost(actor, Some(source), ACTION, || {
                    // Чем платить, известно до призыва: без цены никто не придёт.
                    let price = {
                        let w = self.lock();
                        let t = w.token(source).ok_or(NO_TOKEN)?;
                        companion_price(&w, &w.hero_on(t).ok_or("Нет героя.")?)?
                    };
                    let means = crate::summons::Means::Feature;
                    self.summon(actor, hero, rule, &choice, cell, source, means)?;
                    self.feature(actor, source, "", |w, edits, reports, _| {
                        super::super::resist::charge(w, edits, reports, source, &price)?;
                        Ok("Дикий спутник".into())
                    })
                })
            }
            "wild-resurgence" => self.feature(actor, source, "", |w, edits, reports, me| {
                if let Some(level) = choice.strip_prefix("shape:") {
                    if me.h.pool("wild-shape") > 0 {
                        return Err("Облики ещё есть.".into());
                    }
                    if done(w, &me.t, "wild-resurgence") {
                        return Err("«Дикое возрождение» — раз в ход.".into());
                    }
                    let level: u8 = level.parse().map_err(|_| "Выберите ячейку.")?;
                    let price = Price::Slot { level };
                    super::super::resist::charge(w, edits, reports, source, &price)?;
                    refund(w, edits, me, "wild-shape", 1)?;
                    mark(w, edits.token(w, me.pos), "wild-resurgence");
                    return Ok(format!("Дикое возрождение: облик за ячейку {level} круга"));
                }
                me.pay(w, edits, reports, "wild-slot", 1)?;
                me.pay(w, edits, reports, "wild-shape", 1)?;
                me.sheet(w, edits, |hero| make_slot(&mut hero.sheet, 1))?;
                Ok("Дикое возрождение: ячейка 1 круга за облик".into())
            }),
            "lands-aid" => self.lands_aid(actor, source, pick.placement),
            "natures-sanctuary" => self.sanctuary(actor, source, pick.placement),
            "innate-sorcery" => self.feature(actor, source, BONUS, |w, edits, reports, me| {
                if me.h.pool("innate-sorcery") > 0 {
                    me.pay(w, edits, reports, "innate-sorcery", 1)?;
                } else if me.h.system.is("sorcerer", 7) {
                    me.pay(w, edits, reports, "sorcery", 2)?;
                } else {
                    return Err("Нужен долгий отдых.".into());
                }
                let on = effect(spells::INNATE, source, round(w) + 10, "");
                lay(edits.token(w, me.pos), on);
                Ok("Врождённое чародейство: СЛ +1 и преимущество атакам заклинаниями".into())
            }),
            "sorcery-font" => {
                let (what, level) = choice.split_once(':').ok_or("Выберите обмен.")?;
                let level: u8 = level.parse().map_err(|_| "Выберите обмен.")?;
                let make = what == "slot";
                let cost = if make { BONUS } else { "" };
                self.feature(actor, source, cost, |w, edits, reports, me| {
                    if !make {
                        let price = Price::Slot { level };
                        super::super::resist::charge(w, edits, reports, source, &price)?;
                        refund(w, edits, me, "sorcery", level)?;
                        return Ok(format!("ячейка {level} круга → {level} очк. чародейства"));
                    }
                    let (price, from) = crate::deeds::MAKE_SLOT
                        .get(usize::from(level.wrapping_sub(1)))
                        .copied()
                        .ok_or("Такую ячейку не создать.")?;
                    if me.h.sheet.class_level("sorcerer") < from {
                        return Err(format!("Ячейка {level} круга — с {from} уровня."));
                    }
                    me.pay(w, edits, reports, "sorcery", price)?;
                    me.sheet(w, edits, |hero| make_slot(&mut hero.sheet, level))?;
                    Ok(format!("{price} очк. чародейства → ячейка {level} круга"))
                })
            }
            "magical-cunning" => self.feature(actor, source, "", |w, edits, reports, me| {
                if w.combat.is_some() {
                    return Err("Обряд длится минуту: в бою не успеть.".into());
                }
                let stats = me.h.derived.spellcasting.as_ref();
                let pact = stats.map_or(0, |s| s.pact_level).max(1);
                let i = usize::from(pact - 1);
                let max = stats.map_or(0, |s| s.pact);
                me.pay(w, edits, reports, "magical-cunning", 1)?;
                let back = if me.h.system.is("warlock", 20) {
                    max
                } else {
                    max.div_ceil(2)
                };
                me.sheet(w, edits, |hero| {
                    let used = &mut hero.sheet.slots_used[i];
                    *used = used.saturating_sub(back);
                })?;
                Ok(format!("Магическая хитрость: ячеек договора до +{back}"))
            }),
            "breath-cone" | "breath-line" => self.breath(actor, source, id, pick.placement),
            "stonecunning" => self.feature(actor, source, BONUS, |w, edits, reports, me| {
                me.pay(w, edits, reports, "stonecunning", 1)?;
                let text = kinds::sense(w, me.pos.0, &me.t, "Знание камня", 60);
                whisper(w, reports, &me.h, text);
                Ok("Знание камня: чувство вибрации 60 фт на 10 минут".into())
            }),
            "large-form" => self.feature(actor, source, BONUS, |w, edits, reports, me| {
                me.pay(w, edits, reports, LARGE, 1)?;
                let on = effect(LARGE, source, round(w) + 100, "");
                lay(edits.token(w, me.pos), on);
                Ok("Большая форма на 10 минут".into())
            }),
            "cloud-jaunt" => self.feature(actor, source, BONUS, |w, edits, reports, me| {
                let cell = pick.cell.ok_or("Выберите клетку для телепортации.")?;
                spell_targets::landing(w, &me.t, 30, cell, true)?;
                me.pay(w, edits, reports, "giant", 1)?;
                let t = edits.token(w, me.pos);
                [t.col, t.row] = cell;
                spell_targets::let_go(t);
                Ok("Прыжок облака".into())
            }),
            "adrenaline" => self.feature(actor, source, BONUS, |w, edits, reports, me| {
                me.pay(w, edits, reports, "adrenaline", 1)?;
                run(w, edits, me);
                let n = me.h.derived.prof;
                temp(w, edits, reports, me.pos, i32::from(n))?;
                Ok(format!("Прилив адреналина: Рывок и {n} временных хитов"))
            }),
            _ => Err("Неизвестное умение.".into()),
        }
    }

    /// Метамагия на следующее заклинание: один вариант, под «Врождённым
    /// чародейством» с 7 уровня — два.
    fn metamagic(&self, actor: &str, source: &str, kind: &str, choice: &str) -> R {
        self.feature(actor, source, "", |w, edits, _, me| {
            let t = edits.token(w, me.pos);
            let id = format!("{}:{kind}", spells::META);
            let on = if kind == "transmuted" {
                let mut all = crate::deeds::ELEMENTS.iter();
                let (element, _) = all.find(|e| e.0 == choice).ok_or("Выберите стихию.")?;
                format!("{id}:{element}")
            } else {
                id.clone()
            };
            let on = flip(t, &id, effect(&on, source, u32::MAX, ""));
            let most = if has(t, spells::INNATE) && me.h.system.is("sorcerer", 7) {
                2
            } else {
                1
            };
            let live = |e: &TimedEffect| e.condition.starts_with("meta:");
            let mut extra = t.effects.iter().filter(|e| live(e)).count();
            // Лишний вариант — самый старый: новый важнее.
            t.effects.retain(|e| {
                let drop = live(e) && extra > most;
                extra -= usize::from(drop);
                !drop
            });
            let cost: u8 = t
                .effects
                .iter()
                .filter_map(|e| e.condition.strip_prefix("meta:"))
                .map(|m| crate::deeds::meta_cost(m.split(':').next().unwrap_or(m)))
                .sum();
            if on && cost > me.h.pool("sorcery") {
                return Err("Не хватает очков чародейства.".into());
            }
            Ok(String::new())
        })
    }

    fn fist(&self, source: &str) -> R<AttackChoice> {
        let w = self.lock();
        let h = w.token(source).and_then(|t| w.hero_on(t)).ok_or(NO_TOKEN)?;
        let i = h.derived.attacks.iter().position(|a| a.name == UNARMED);
        Ok(AttackChoice::Weapon(
            i.ok_or("Нет безоружного удара.")? as u8
        ))
    }

    /// Способность в области вокруг героя.
    fn around(&self, actor: &str, source: &str, cost: &str, feat: Feat) -> R {
        let placement = PlacedArea {
            shape: AreaShape::Sphere,
            feet: 0,
            x: 0.0,
            y: 0.0,
            tx: 0.0,
            ty: 0.0,
            label: String::new(),
            more: None,
            follow: None,
        };
        self.with_cost(actor, Some(source), cost, || {
            let aim = Aim::Area {
                placement,
                preview: None,
            };
            self.perform_feat(actor, source, feat, aim)
        })
    }

    fn divine_spark(&self, actor: &str, source: &str, target: Option<&str>, kind: &str) -> R {
        self.feature(actor, source, ACTION, |w, edits, reports, me| {
            let (at, t) = goal(w, actor, me, target, 30)?;
            let level = me.h.sheet.class_level("cleric");
            let dice = 1 + u8::from(level >= 7) + u8::from(level >= 13) + u8::from(level >= 18);
            let wis = modifier(&me.h, Ability::Wis);
            me.pay(w, edits, reports, "channel-divinity", 1)?;
            let n = roll(w, &format!("{dice}d8{wis:+}"))?.max(0) as u16;
            if kind == "heal" {
                edits.apply_hp(w, at, HpChange::Heal(n), false, reports)?;
                return Ok(format!("Божественная искра → {}: +{n} хитов", t.name));
            }
            let kind = if kind == "necrotic" {
                "некрот"
            } else {
                "излучен"
            };
            let dc = dc(&me.h, Ability::Wis);
            let from = cover::From::Creature(&me.t);
            let t = cover::sheltered(w, at.0, from, &t);
            let (ok, value) = super::super::save(w, &t, Ability::Con, dc)?;
            let n = adjust_damage(w, &t, if ok { n / 2 } else { n }, kind);
            if n > 0 && t.hp().is_some_and(|hp| hp.max > 0) {
                edits.apply_hp(w, at, HpChange::Damage(n), false, reports)?;
            }
            Ok(format!(
                "Божественная искра → {}: Тел {} против СЛ {dc}, {n} урона",
                t.name,
                kinds::rolled(ok, value)
            ))
        })
    }

    /// «Сохранение жизни»: хиты достаются самым раненым, поровну по мере
    /// лечения, и никому — выше половины максимума.
    fn preserve_life(&self, actor: &str, source: &str) -> R {
        self.feature(actor, source, ACTION, |w, edits, reports, me| {
            let mut hurt: Vec<(usize, String, u16, u16, u16)> = friends(w, me, 30)
                .into_iter()
                .filter_map(|(ti, t)| {
                    let hp = t.hp()?;
                    let half = hp.max / 2;
                    (hp.current < half).then(|| (ti, t.name.clone(), hp.current, half, 0))
                })
                .collect();
            if hurt.is_empty() {
                return Err("Рядом нет раненых ниже половины хитов.".into());
            }
            me.pay(w, edits, reports, "channel-divinity", 1)?;
            let mut left = u16::from(me.h.sheet.class_level("cleric")) * 5;
            while left > 0 {
                let next = hurt
                    .iter_mut()
                    .filter(|(_, _, now, half, given)| now + given < *half)
                    .min_by_key(|(_, _, now, half, given)| {
                        u32::from(now + given) * 1000 / u32::from(*half)
                    });
                let Some(row) = next else { break };
                row.4 += 1;
                left -= 1;
            }
            let mut names = Vec::new();
            for (ti, name, _, _, n) in hurt.into_iter().filter(|h| h.4 > 0) {
                edits.apply_hp(w, (me.pos.0, ti), HpChange::Heal(n), false, reports)?;
                names.push(format!("{name} +{n}"));
            }
            Ok(format!("Сохранение жизни: {}", names.join(", ")))
        })
    }

    fn steady_aim(&self, actor: &str, source: &str) -> R {
        self.feature(actor, source, BONUS, |w, edits, _, me| {
            if let Some(c) = &w.combat {
                if c.movement(source).is_some_and(|m| m.left < m.max) {
                    return Err("Прицеливаются, пока не двигались в этот ход.".into());
                }
                let combat = edits.combat.get_or_insert_with(|| c.clone());
                let budget = combat.budgets.entry(source.to_owned()).or_default();
                for m in budget.iter_mut().filter(|r| r.movement) {
                    m.left = 0;
                }
            }
            let aim = this_turn(w, strike::AIMED, source);
            lay(edits.token(w, me.pos), aim);
            Ok("Точное прицеливание: преимущество следующей атаки".into())
        })
    }

    fn lay_on_hands(&self, actor: &str, source: &str, target: Option<&str>, choice: &str) -> R {
        self.feature(actor, source, BONUS, |w, edits, reports, me| {
            let (at, t) = goal(w, actor, me, target.or(Some(source)), 5)?;
            let (heal, list) = choice.split_once('|').unwrap_or((choice, ""));
            let left = u16::from(me.h.pool("lay-on-hands"));
            let cures: Vec<&str> = list
                .split(',')
                .filter(|id| {
                    let mut all = crate::deeds::CURES.iter();
                    all.any(|c| c.0 == *id && c.2 <= me.h.sheet.class_level("paladin"))
                })
                .collect();
            let price = 5 * cures.len() as u16;
            let hp = t
                .hp()
                .filter(|hp| hp.max > 0)
                .ok_or("У цели не заданы хиты.")?;
            // Без числа — сколько не хватает, но не больше запаса.
            let need = hp.max.saturating_sub(hp.current);
            let heal = heal
                .parse::<u16>()
                .unwrap_or(left.saturating_sub(price))
                .min(need);
            if heal + price == 0 {
                return Err("Лечить нечего: хиты целы.".into());
            }
            if heal + price > left {
                return Err(format!("В запасе только {left}."));
            }
            me.pay(w, edits, reports, "lay-on-hands", (heal + price) as u8)?;
            if heal > 0 {
                edits.apply_hp(w, at, HpChange::Heal(heal), false, reports)?;
            }
            let mut notes = Vec::new();
            if heal > 0 {
                notes.push(format!("+{heal} хитов"));
            }
            for id in cures {
                let goal = edits.token(w, at);
                goal.conditions.retain(|c| c != id);
                lift(goal, id);
                notes.push(format!("снято: {}", crate::magic::condition_title(id)));
            }
            Ok(format!("Возложение рук → {}: {}", t.name, notes.join(", ")))
        })
    }

    fn abjure(&self, actor: &str, source: &str, pick: &Pick) -> R {
        self.feature(actor, source, ACTION, |w, edits, reports, me| {
            let most = modifier(&me.h, Ability::Cha).max(1) as usize;
            let ids: Vec<&String> = pick.targets.iter().chain(&pick.target).collect();
            if ids.is_empty() || ids.len() > most {
                return Err(format!("Выберите от 1 до {most} врагов."));
            }
            me.pay(w, edits, reports, oath(&me.h), 1)?;
            let dc = dc(&me.h, Ability::Cha);
            for id in ids {
                let (at, t) = goal(w, actor, me, Some(id), 60)?;
                let _guard = save::against(&["frightened"]);
                let (ok, value) = super::super::save(w, &t, Ability::Wis, dc)?;
                let mut line = format!(
                    "{} · Отречение врагов: Мдр {} против СЛ {dc}",
                    t.name,
                    kinds::rolled(ok, value)
                );
                if ok {
                    line.push_str(" · успех");
                } else if kinds::immune_now(w, &t, "frightened") {
                    line.push_str(" · Испуг: иммунитет");
                } else {
                    let term = format!("{FEATURE}{HURT}");
                    let target = edits.token(w, at);
                    for condition in ["frightened", strike::DAZED] {
                        lay(target, effect(condition, source, round(w) + 10, &term));
                    }
                    line.push_str(" · испуг");
                }
                say(w, reports, &t, line);
            }
            Ok("Отречение врагов".into())
        })
    }

    fn quiver(&self, actor: &str, source: &str) -> R {
        self.feature(actor, source, ACTION, |w, edits, reports, me| {
            let at = kinds::everyone(w)
                .into_iter()
                .find(|&(si, ti)| {
                    strike::marked(&w.scenes[si].tokens[ti], strike::QUIVERING, source)
                })
                .ok_or("Вибраций ни в ком нет: начните их ударом.")?;
            let t = w.scenes[at.0].tokens[at.1].clone();
            let dc = dc(&me.h, Ability::Wis);
            lift(edits.token(w, at), strike::QUIVERING);
            let (ok, value) = super::super::save(w, &t, Ability::Con, dc)?;
            let n = roll(w, "10d12")?.max(0) as u16;
            let n = adjust_damage(w, &t, if ok { n / 2 } else { n }, "силов");
            if n > 0 && t.hp().is_some_and(|hp| hp.max > 0) {
                edits.apply_hp(w, at, HpChange::Damage(n), false, reports)?;
            }
            Ok(format!(
                "Дрожащая ладонь → {}: Тел {} против СЛ {dc}, {n} урона",
                t.name,
                kinds::rolled(ok, value)
            ))
        })
    }

    /// Кого накроет область умения, ещё до применения.
    pub(in crate::play::battle) fn preview_feat(
        &self,
        actor: &str,
        source: &str,
        action: &str,
        placement: PlacedArea,
        request: u32,
    ) -> R {
        let feat = match action {
            "breath-cone" | "breath-line" => self.breath_feat(source, action)?.1,
            "lands-aid" => self.land_feat(source)?.1,
            "natures-sanctuary" => {
                let mut rule = save_rule(Ability::Dex, 0);
                rule.area = Some(crate::casting::Area {
                    shape: AreaShape::Cube,
                    feet: 15,
                    count: None,
                });
                rule.range = 120;
                Feat {
                    name: "Святилище природы",
                    head: "Святилище природы",
                    rule,
                    leap: None,
                    price: Vec::new(),
                }
            }
            _ => return Err("У умения нет области.".into()),
        };
        let aim = Aim::Area {
            placement,
            preview: Some(request),
        };
        self.perform_feat(actor, source, feat, aim)
    }

    /// Кости и правило «Помощи земли».
    fn land_feat(&self, source: &str) -> R<(String, Feat<'static>)> {
        let (dice, dc) = {
            let w = self.lock();
            let h = w.token(source).and_then(|t| w.hero_on(t)).ok_or(NO_TOKEN)?;
            let dice = match h.sheet.class_level("druid") {
                ..=9 => 2,
                10..=13 => 3,
                _ => 4,
            };
            (format!("{dice}d6"), dc(&h, Ability::Wis))
        };
        let mut rule = save_rule(Ability::Con, dc);
        rule.area = Some(crate::casting::Area {
            shape: AreaShape::Sphere,
            feet: 10,
            count: None,
        });
        rule.range = 60;
        rule.enemies = true;
        rule.half = true;
        rule.damage = vec![(dice.clone(), "некрот".into())];
        let feat = Feat {
            name: "Помощь земли",
            head: "Помощь земли",
            rule,
            leap: None,
            price: pool("wild-shape", 1),
        };
        Ok((dice, feat))
    }

    fn lands_aid(&self, actor: &str, source: &str, placement: Option<PlacedArea>) -> R {
        let placement = placement.ok_or("Поставьте шаблон области на карту.")?;
        let (dice, feat) = self.land_feat(source)?;
        let healed = placement.clone();
        self.with_cost(actor, Some(source), ACTION, || {
            let aim = Aim::Area {
                placement,
                preview: None,
            };
            self.perform_feat(actor, source, feat, aim)?;
            self.feature(actor, source, "", |w, edits, reports, me| {
                let area = PlacedArea {
                    shape: AreaShape::Sphere,
                    feet: 10,
                    more: None,
                    ..healed
                };
                let Some(at) = neediest(w, me, &area) else {
                    return Ok(String::new());
                };
                let n = roll(w, &dice)? as u16;
                edits.apply_hp(w, at, HpChange::Heal(n), false, reports)?;
                let name = &w.scenes[at.0].tokens[at.1].name;
                Ok(format!("Помощь земли → {name}: +{n} хитов"))
            })
        })
    }

    /// «Святилище природы»: куб на карте, союзники в нём под укрытием.
    fn sanctuary(&self, actor: &str, source: &str, placement: Option<PlacedArea>) -> R {
        let mut area = placement.ok_or("Поставьте шаблон области на карту.")?;
        self.feature(actor, source, ACTION, |w, edits, reports, me| {
            let grid = &w.scenes[me.pos.0].scene.grid;
            let px = grid.size as f32 / grid.feet.max(1) as f32;
            if ![area.x, area.y].into_iter().all(f32::is_finite)
                || geo::dist(center(grid, &me.t), (area.x, area.y)) > 120.0 * px
            {
                return Err("Куб ставят не дальше 120 фт.".into());
            }
            area.shape = AreaShape::Cube;
            area.feet = 15;
            area.more = None;
            area.label = "Святилище природы".into();
            me.pay(w, edits, reports, "wild-shape", 1)?;
            let until = round(w) + 10;
            let me = edits.token(w, me.pos);
            me.system.set(auras::GROUND, Some(&(area.clone(), until)));
            Ok("Святилище природы: союзникам в кубе укрытие и сопротивление".into())
        })
    }

    /// Цена хода и правило «Оружия дыхания».
    fn breath_feat(&self, source: &str, id: &str) -> R<(&'static str, Feat<'static>)> {
        let (cost, rule) = {
            let w = self.lock();
            let h = w.token(source).and_then(|t| w.hero_on(t)).ok_or(NO_TOKEN)?;
            let level = h.sheet.level;
            let dice = 1 + u8::from(level >= 5) + u8::from(level >= 11) + u8::from(level >= 17);
            let mut rule = save_rule(Ability::Dex, dc(&h, Ability::Con));
            let (shape, feet) = if id == "breath-line" {
                (AreaShape::Line, 30)
            } else {
                (AreaShape::Cone, 15)
            };
            rule.area = Some(crate::casting::Area {
                shape,
                feet,
                count: None,
            });
            rule.half = true;
            rule.damage = vec![(format!("{dice}d10"), breath_kind(&h))];
            let more = left(&w, source, ability::MULTI);
            (if more { ability::MULTI } else { ACTION }, rule)
        };
        let feat = Feat {
            name: "Оружие дыхания",
            head: "Оружие дыхания",
            rule,
            leap: None,
            price: pool("breath", 1),
        };
        Ok((cost, feat))
    }

    fn breath(&self, actor: &str, source: &str, id: &str, placement: Option<PlacedArea>) -> R {
        let placement = placement.ok_or("Поставьте шаблон области на карту.")?;
        let (cost, feat) = self.breath_feat(source, id)?;
        self.with_cost(actor, Some(source), cost, || {
            let aim = Aim::Area {
                placement,
                preview: None,
            };
            self.perform_feat(actor, source, feat, aim)
        })?;
        // Дыхание заменяет одну атаку: остальные атаки действия остаются.
        if cost == ACTION {
            self.open_extra_attacks(source);
        }
        self.start_combat_for_attack(source, None);
        Ok(())
    }
}

impl Ctx<'_> {
    /// «Гром бури» голиафа: 1к8 звуком тому, кто ранил.
    pub(in crate::play::battle) fn storm(&self, actor: &str, source: &str, foe: &str) -> R {
        self.feature(actor, source, REPLY, |w, edits, reports, me| {
            let (at, t) = goal(w, actor, me, Some(foe), 60)?;
            me.pay(w, edits, reports, "giant", 1)?;
            let n = roll(w, "1d8")? as u16;
            let n = adjust_damage(w, &t, n, "зву");
            if n > 0 && t.hp().is_some_and(|hp| hp.max > 0) {
                edits.apply_hp(w, at, HpChange::Damage(n), false, reports)?;
            }
            Ok(format!("Гром бури → {}: {n} урона", t.name))
        })
    }
}

/// Цена хода уже уплачена: умение разыгрывается реакцией.
const REPLY: &str = "reply";

/// Вернуть в запас `n` единиц.
fn refund(w: &World, edits: &mut Changes, me: &Me, id: &str, n: u8) -> R {
    me.sheet(w, edits, |hero| {
        let spent = &mut hero.sheet.resources_spent;
        let left = spent.get(id).copied().unwrap_or(0).saturating_sub(n);
        if left == 0 {
            spent.remove(id);
        } else {
            spent.insert(id.into(), left);
        }
    })
}

/// Созданная ячейка: сперва возвращается потраченная, лишняя живёт до
/// долгого отдыха.
fn make_slot(s: &mut crate::sheet::Sheet, circle: u8) {
    let used = &mut s.slots_used[usize::from(circle - 1)];
    if *used > 0 {
        *used -= 1;
    } else {
        *s.resources_spent
            .entry(format!("{}{circle}", hero::MADE_SLOT))
            .or_default() += 1;
    }
}

/// Записка владельцу героя и мастеру.
fn whisper(w: &World, reports: &mut Vec<ChatEntry>, h: &Character, text: String) {
    let to = Audience::Whisper {
        to: h.owner.iter().cloned().collect(),
    };
    reports.push(kinds::note(w, to, text, reports.len()));
}

/// Запас «Проведения божественной силы» паладина.
fn oath(h: &Character) -> &'static str {
    hero::progress::channel(&h.sheet, "paladin")
}
