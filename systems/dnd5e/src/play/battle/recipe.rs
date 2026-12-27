//! Исполнитель рецептов конструктора магии ([`crate::magic`]) для одной цели.
//! Выбор целей, дальность, ячейка и концентрация — общие с групповыми
//! заклинаниями (`spell_targets`).
use std::cell::RefCell;
use std::collections::HashMap;

use super::*;
use crate::magic::{Check, Effect, Recipe};

/// Заклинания со своим кодом: рецепт им нужен только для чисел баффа.
pub(super) const NATIVE: [&str; 0] = [];

/// Что знает исполнитель о сотворении.
pub(super) struct Cast<'a> {
    pub caster: &'a Token,
    pub spell: &'a crate::srd::Spell,
    pub recipe: &'a Recipe,
    pub dc: u8,
    /// Модификатор заклинательной характеристики.
    pub modifier: i32,
    pub level: u8,
    pub circle: u8,
    pub round: u32,
    /// Выбранный вариант состояния (`Effect::Condition::or`).
    pub variant: Option<&'a str>,
    /// Действует аура по своему поводу (вход, начало, конец хода), а не
    /// само сотворение.
    pub aura: bool,
    /// Кара после критического попадания: кости урона удваиваются.
    pub critical: bool,
    /// Урон, уже брошенный за это сотворение (по номеру эффекта): один бросок
    /// на всех, кого заклинание задело разом (SRD 5.2.1).
    pub rolls: &'a RefCell<HashMap<usize, u16>>,
}

fn hits(n: u16) -> &'static str {
    match (n % 10, n % 100) {
        (_, 11..=14) => "хитов",
        (1, _) => "хит",
        (2..=4, _) => "хита",
        _ => "хитов",
    }
}

/// Применить рецепт к одной цели; возвращает строку для чата.
pub(super) fn apply(
    w: &mut World,
    edits: &mut Changes,
    notes: &mut Vec<ChatEntry>,
    pos: (usize, usize),
    target: &Token,
    c: &Cast,
) -> R<String> {
    let mut parts = Vec::new();
    // Аура только зажигается: кто внутри, решает `zones::auras`.
    if !c.aura
        && let Some((area, _)) = c.recipe.aura()
    {
        return Ok(format!("аура {} фт", area.feet));
    }
    if !kinds::reaches(w, notes, target, c.spell) {
        return Ok(match c.recipe.check {
            Check::Save { .. } => "успешный спасбросок".into(),
            _ => "не действует".into(),
        });
    }
    if !crate::own::is(&c.spell.id) && ward::globed(w, c.caster, target, c.circle) {
        return Ok("под «Сферой неуязвимости»".into());
    }
    let mut critical = c.critical;
    let friend = ability::players_side(c.caster) == ability::players_side(target);
    let passed = match c.recipe.check {
        Check::None => false,
        // Согласная цель не сопротивляется.
        Check::Save { willing: true, .. } if friend => false,
        Check::Save { ability, .. } => {
            let ability = ability
                .or(c.spell.save)
                .ok_or("У заклинания нет спасброска.")?;
            let (ok, roll) = kinds::spell_save(w, c.caster, target, ability, c.dc, &c.spell.id)?;
            parts.push(match (crate::creature::limited(&c.spell.id), ok) {
                // Без чисел: иначе неподходящая цель выдала бы себя.
                (true, true) => "успешный спасбросок".into(),
                (true, false) => "провал".into(),
                (false, _) => format!(
                    "спасбросок {} против СЛ {} · {}",
                    kinds::rolled(ok, roll),
                    c.dc,
                    if ok { "успех" } else { "провал" }
                ),
            });
            ok
        }
        Check::Attack => {
            let stats = w
                .hero_on(c.caster)
                .and_then(|h| h.system.stats(&c.spell.id))
                .ok_or("Нет бонуса атаки заклинанием.")?;
            let ac = w.armor(target);
            let near = within(&w.scenes[pos.0].scene.grid, c.caster, target, 5);
            let pressed = c.spell.range != "Касание" && crowded(w, pos.0, c.caster);
            let kind = kinds::creature_type(w, c.caster);
            let (adv, dis) = attack_edges(c.caster, kind, target, near, pressed);
            let dis = dis || has(target, "blur");
            let innate = has(c.caster, class::spells::INNATE)
                && w.hero_on(c.caster)
                    .is_some_and(|h| h.system.casts_as(&c.spell.id, "sorcerer"));
            let adv = adv || innate;
            let bonus = i32::from(stats.attack) - exhaustion::penalty(c.caster);
            let mut roll = roll_d20(w, bonus, adv, dis, c.caster)?;
            class::lucky(w, c.caster, &mut roll)?;
            mastery::spend_marks(w, edits, c.caster, target);
            let (natural, total) = (kept(&roll), roll.total);
            let hit = natural == 20 || (natural != 1 && total >= ac);
            critical =
                natural == 20 || (hit && near && has_any(target, &["paralyzed", "unconscious"]));
            parts.push(format!(
                "атака{} {total} против КЗ {ac} · {}",
                edge_note(adv, dis),
                if critical {
                    "критическое попадание"
                } else if hit {
                    "попадание"
                } else {
                    "промах"
                }
            ));
            if !hit {
                return Ok(parts.join(" · "));
            }
            false
        }
    };
    let half = matches!(c.recipe.check, Check::Save { half: true, .. })
        || (c.spell.level == 0 && class::spells::potent());
    let rounds = if c.recipe.rounds > 0 {
        c.recipe.rounds
    } else {
        crate::magic::duration_rounds(&c.spell.duration)
    };
    if c.spell.id == "divine-word" {
        if !passed {
            let effect = kinds::divine_word(w, edits, notes, pos, c.caster, target, c.round);
            parts.push(effect);
        }
        return Ok(parts.join(" · "));
    }
    // Срок концентрации зависит от ячейки: эффект держится столько же.
    let focus = w
        .find_token(&c.caster.id)
        .filter(|_| c.spell.concentration)
        .and_then(|at| {
            let t = edits.tokens.get(&at).or_else(|| w.token(&c.caster.id))?;
            Some(t.concentration.as_ref()?.until_round)
        });
    let until = focus.unwrap_or_else(|| c.round.saturating_add(rounds.max(1)));
    // Концентрационные эффекты снимаются вместе с концентрацией; прочие
    // помнят заклинателя для повторных спасбросков.
    let effect = |condition: &str| TimedEffect {
        condition: condition.into(),
        source: Some(c.caster.id.clone()),
        until_round: until,
        drops_temp_hp: false,
        spell: Some(c.spell.id.clone()),
        circle: c.circle,
    };
    if passed && let Some(s) = &c.recipe.on_save {
        let t = edits.token(w, pos);
        t.effects.push(TimedEffect {
            until_round: if s.own_end {
                terms::own_until(w, &target.id)
            } else {
                c.round.saturating_add(1)
            },
            spell: Some(if s.own_end {
                terms::OWN_END.into()
            } else {
                c.spell.id.clone()
            }),
            ..effect(&s.id)
        });
        parts.push(condition_title(&s.id));
    }
    for (at, e) in c.recipe.effects.iter().enumerate() {
        match e {
            Effect::Damage {
                dice,
                kind,
                modifier,
                kinds,
                burst,
            } => {
                if passed && !half {
                    continue;
                }
                let formula = dice
                    .clone()
                    .or_else(|| crate::casting::spell_formula(c.spell, c.level, Some(c.circle)));
                let Some(formula) = formula else { continue };
                let known = c.rolls.borrow().get(&at).copied();
                let shared = c.recipe.check != Check::Attack;
                let chosen = c.variant.filter(|v| kinds.iter().any(|k| k == v));
                let kind = &class::spells::kind(chosen.unwrap_or(kind));
                let base = match known.filter(|_| shared) {
                    Some(n) => n,
                    None => {
                        // Критическое попадание удваивает кости урона.
                        let roll = class::spells::damage(w, &formula, kind, critical)?;
                        let flat = if *modifier { c.modifier } else { 0 };
                        let flat = flat
                            + if *burst {
                                bursts(w, &roll, c.modifier)
                            } else {
                                0
                            };
                        (roll.total + flat).clamp(0, i32::from(u16::MAX)) as u16
                    }
                };
                c.rolls.borrow_mut().insert(at, base);
                let base = match c.recipe.check {
                    Check::Save { ability, .. } => {
                        let ability = ability.or(c.spell.save).unwrap_or(Ability::Dex);
                        class::save::halved(w, target, ability, passed, half, base)
                    }
                    _ => base,
                };
                let amount = adjust_damage(w, target, base, kind);
                if amount > 0 && target.hp().is_some() {
                    edits.apply_hp(w, pos, HpChange::Damage(amount), false, notes)?;
                }
                parts.push(format!("{amount} урона"));
            }
            Effect::Heal {
                dice,
                modifier,
                downed,
            } => {
                if *downed && target.hp().is_none_or(|hp| hp.current > 0) {
                    continue;
                }
                let formula = match dice {
                    Some(d) => d.clone(),
                    None => crate::casting::spell_formula(c.spell, c.level, Some(c.circle))
                        .ok_or("Нет формулы лечения.")?,
                };
                let top = Formula::parse(&formula)?.max() + if *modifier { c.modifier } else { 0 };
                let amount = if super::max_heal(target) {
                    top
                } else {
                    i32::from(roll_amount(w, &formula, *modifier, c)?)
                };
                let amount = class::spells::mend(w, edits, target, amount, top);
                let old = target.hp().ok_or("Не заданы хиты.")?;
                edits.apply_hp(w, pos, HpChange::Heal(amount), false, notes)?;
                let healed = amount.min(old.max.saturating_sub(old.current));
                parts.push(format!("+{healed} {}", hits(healed)));
            }
            Effect::TempHp { dice, modifier } => {
                let amount = roll_amount(w, dice, *modifier, c)?;
                // Временные хиты не складываются: остаётся большее (SRD 5.2.1).
                let old = edits.token(w, pos).hp().map_or(0, |hp| hp.temp);
                if amount > old {
                    edits.apply_hp(w, pos, HpChange::SetTemp(amount), false, notes)?;
                    parts.push(format!("{amount} временных хитов"));
                } else {
                    parts.push(format!("остаются прежние {old} временных хитов"));
                }
            }
            Effect::Buff(m) => {
                // Постоянный бафф ауры держит `zones::auras`.
                if passed || (c.aura && c.recipe.constant()) {
                    continue;
                }
                // Сопротивление на выбор: вид урона — в id эффекта.
                let id = if m.resist_choice.is_empty() {
                    c.spell.id.clone()
                } else {
                    let kind = c
                        .variant
                        .filter(|v| m.resist_choice.iter().any(|k| k == v))
                        .unwrap_or(m.resist_choice[0].as_str());
                    format!("{}:{kind}", c.spell.id)
                };
                let own = format!("{}:", c.spell.id);
                let t = edits.token(w, pos);
                t.effects
                    .retain(|old| old.condition != c.spell.id && !old.condition.starts_with(&own));
                t.effects.push(effect(&id));
                parts.push("эффект наложен".into());
            }
            Effect::Forms { forms } => {
                if passed {
                    continue;
                }
                let form = c
                    .variant
                    .and_then(|v| forms.iter().find(|f| f.id == v))
                    .or(forms.first())
                    .ok_or("Нет такого варианта.")?;
                let own = format!("{}:", c.spell.id);
                let t = edits.token(w, pos);
                t.effects.retain(|old| !old.condition.starts_with(&own));
                t.effects.push(effect(&format!("{own}{}", form.id)));
                parts.push(form.title.to_lowercase());
            }
            Effect::MaxHp { dice, per_circle } => {
                // Один бросок на всех, кто разделил пир.
                let known = c.rolls.borrow().get(&at).copied();
                let more = per_circle * u16::from(c.circle.saturating_sub(c.spell.level));
                let n = match known {
                    Some(n) => n,
                    None => roll_amount(w, dice, false, c)? + more,
                };
                c.rolls.borrow_mut().insert(at, n);
                let raised = ward::raise_hp(w, edits, pos, &c.spell.id, n)?;
                parts.push(if raised > 0 {
                    format!("максимум и хиты +{raised}")
                } else {
                    "уже действует".into()
                });
            }
            Effect::Lift { feet } => {
                if passed {
                    continue;
                }
                let t = edits.token(w, pos);
                t.elevation = t.elevation.saturating_add(*feet);
                t.flying = true;
                parts.push(format!("поднят на {feet} фт"));
            }
            Effect::Dispel => parts.push(ward::dispel(w, edits, pos, c.circle, c.modifier)?),
            Effect::Uncurse => parts.push(ward::uncurse(w, edits, pos)),
            // Урон в начале хода цели: `spell_targets::turn_effects`.
            Effect::Ongoing { .. } => {}
            Effect::Condition { id, or, .. } => {
                if passed {
                    continue;
                }
                let id = match c.variant {
                    Some(v) if or.iter().any(|x| x == v) => v.to_owned(),
                    _ => id.clone(),
                };
                let id = &id;
                if kinds::immune_now(w, target, id) {
                    parts.push(format!("{}: иммунитет", condition_title(id)));
                    continue;
                }
                if kinds::warded_from(w, c.caster, target, id) {
                    parts.push(format!("{}: защита", condition_title(id)));
                    continue;
                }
                let t = edits.token(w, pos);
                if id == "prone" {
                    if !t.conditions.iter().any(|x| x == "prone") {
                        t.conditions.push("prone".into());
                    }
                } else {
                    t.effects.retain(|old| {
                        old.condition != *id || old.spell.as_deref() != Some(&c.spell.id)
                    });
                    t.effects.push(effect(id));
                }
                if matches!(
                    id.as_str(),
                    "incapacitated" | "paralyzed" | "stunned" | "unconscious"
                ) {
                    edits.break_concentration(w, pos);
                }
                parts.push(condition_title(id));
            }
            Effect::Cure { ids } => {
                // «Высшее восстановление» снимает один уровень истощения.
                let weary = exhaustion::level(edits.token(w, pos));
                if weary > 0 && ids.iter().any(|id| id == "exhaustion") {
                    exhaustion::set(edits.token(w, pos), weary - 1);
                    parts.push("истощение −1".into());
                    continue;
                }
                let t = edits.token(w, pos);
                let found = ids.iter().find(|id| {
                    t.conditions.iter().any(|x| x == *id)
                        || t.effects.iter().any(|x| x.condition == **id)
                });
                if let Some(id) = found {
                    t.conditions.retain(|x| x != id);
                    t.effects.retain(|x| x.condition != *id);
                    parts.push(format!("снято: {}", condition_title(id)));
                } else {
                    parts.push("снимать нечего".into());
                }
            }
            Effect::Light { bright, dim } => {
                let t = edits.token(w, pos);
                let mut v = t.vision.unwrap_or_default();
                v.bright = v.bright.max(*bright);
                v.dim = v.dim.max(*dim);
                v.flame = false;
                if c.spell.concentration {
                    let kept = SpellLight {
                        source: c.caster.id.clone(),
                        spell: c.spell.name.clone(),
                        before: t.vision,
                        given: v,
                    };
                    t.system.set(SPELL_LIGHT, Some(&kept));
                }
                t.vision = Some(v);
                parts.push(format!("свет {bright}/{dim} фт"));
            }
            Effect::Revive { hp } => {
                parts.push(super::revive(w, edits, pos, *hp)?);
            }
            // Призыв идёт отдельным путём (клетка и выбор существа).
            Effect::Summon { .. } | Effect::Teleport { .. } => {}
        }
    }
    Ok(parts.join(" · "))
}

/// «Чародейская вспышка»: каждая 8 добавляет ещё к8, всего не больше
/// модификатора заклинательной характеристики.
fn bursts(w: &mut World, roll: &RollResult, limit: i32) -> i32 {
    let eights = |d: &&rustforge_protocol::DieRoll| d.kept && d.value == 8;
    let mut waiting: usize = roll
        .terms
        .iter()
        .map(|t| match t {
            RollTerm::Dice { dice, .. } => dice.iter().filter(eights).count(),
            RollTerm::Flat { .. } => 0,
        })
        .sum();
    let mut total = 0;
    for _ in 0..limit.max(0) {
        if waiting == 0 {
            break;
        }
        waiting -= 1;
        let n = w.rng.i32(1..=8);
        total += n;
        waiting += usize::from(n == 8);
    }
    total
}

fn roll_amount(w: &mut World, formula: &str, modifier: bool, c: &Cast) -> R<u16> {
    let total =
        Formula::parse(formula)?.roll(&mut w.rng).total + if modifier { c.modifier } else { 0 };
    Ok(total.clamp(0, i32::from(u16::MAX)) as u16)
}

/// Свет заклинания с концентрацией на токене: каким он был до него.
const SPELL_LIGHT: &str = "spellLight";

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct SpellLight {
    /// Токен заклинателя.
    source: String,
    /// Заклинание, как оно названо в концентрации.
    spell: String,
    before: Option<rustforge_protocol::vision::TokenVision>,
    given: rustforge_protocol::vision::TokenVision,
}

/// Горит ли на токене свет, который держат концентрацией токены `casters`.
pub(super) fn lit_by(t: &Token, casters: &[String]) -> bool {
    t.system
        .get::<SpellLight>(SPELL_LIGHT)
        .is_some_and(|l| casters.contains(&l.source))
}

/// Погасить свет, чей заклинатель больше не сосредоточен.
pub(crate) fn douse_ended(w: &World, edits: &mut Changes) {
    for (si, sd) in w.scenes.iter().enumerate() {
        for (ti, old) in sd.tokens.iter().enumerate() {
            let t = edits.tokens.get(&(si, ti)).unwrap_or(old);
            let Some(light) = t.system.get::<SpellLight>(SPELL_LIGHT) else {
                continue;
            };
            let held = w.find_token(&light.source).is_some_and(|pos| {
                let caster = &w.scenes[pos.0].tokens[pos.1];
                let caster = edits.tokens.get(&pos).unwrap_or(caster);
                let focus = caster.concentration.as_ref();
                focus.is_some_and(|c| c.spell == light.spell)
            });
            if !held {
                douse(edits.token(w, (si, ti)));
            }
        }
    }
}

/// Погасить свет заклинания. Свет, который мастер с тех пор поправил сам,
/// остаётся.
pub(super) fn douse(t: &mut Token) {
    let Some(light) = t.system.get::<SpellLight>(SPELL_LIGHT) else {
        return;
    };
    if t.vision == Some(light.given) {
        t.vision = light.before;
    }
    t.system.set::<SpellLight>(SPELL_LIGHT, None);
}

/// Эффект заклинания, которое кончается от урона по цели.
pub(super) fn until_hurt(e: &TimedEffect) -> bool {
    let recipe = e.spell.as_deref().and_then(crate::magic::recipe);
    recipe.is_some_and(|r| {
        r.effects.iter().any(|x| {
            matches!(x, Effect::Condition { id, or, until_hurt: true, .. }
                if *id == e.condition || or.contains(&e.condition))
        })
    })
}

/// Длящийся урон на существе: заклинание, кости с учётом круга, вид урона и
/// спасбросок, который его заканчивает.
pub(super) type Ongoing = (TimedEffect, String, String, Option<crate::srd::Ability>);

pub(super) fn ongoing(t: &Token) -> Vec<Ongoing> {
    let mut out: Vec<Ongoing> = Vec::new();
    for e in &t.effects {
        let Some(sp) = e.spell.as_deref().and_then(rules::spell) else {
            continue;
        };
        if out.iter().any(|(x, ..)| x.spell == e.spell) {
            continue;
        }
        let recipe = crate::magic::recipe(&sp.id);
        let found = recipe.and_then(|r| {
            r.effects.iter().find_map(|x| match x {
                Effect::Ongoing { dice, kind, end } => Some((dice, kind, *end)),
                _ => None,
            })
        });
        let Some((dice, kind, end)) = found else {
            continue;
        };
        let more = e.circle.saturating_sub(sp.level);
        let dice = match dice.split_once('d') {
            Some((n, die)) => format!("{}d{die}", n.parse::<u8>().unwrap_or(1) + more),
            None => dice.clone(),
        };
        out.push((e.clone(), dice, kind.clone(), end));
    }
    out
}

/// Повторный спасбросок от состояния рецепта в конце хода цели.
pub(super) fn repeat_save(e: &TimedEffect) -> Option<crate::srd::Ability> {
    let r = crate::magic::recipe(e.spell.as_deref()?)?;
    r.effects.iter().find_map(|x| match x {
        Effect::Condition { id, repeat, or, .. }
            if *id == e.condition || or.contains(&e.condition) =>
        {
            *repeat
        }
        _ => None,
    })
}

pub(super) use crate::magic::condition_title;
