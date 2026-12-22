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
    let mut critical = false;
    let passed = match c.recipe.check {
        Check::None => false,
        Check::Save { ability, half: _ } => {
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
                .and_then(|h| h.derived.spellcasting.clone())
                .ok_or("Нет бонуса атаки заклинанием.")?;
            let ac = w.armor(target);
            let near = within(&w.scenes[pos.0].scene.grid, c.caster, target, 5);
            let pressed = c.spell.range != "Касание" && crowded(w, pos.0, c.caster);
            let kind = kinds::creature_type(w, c.caster);
            let (adv, dis) = attack_edges(c.caster, kind, target, near, pressed);
            let dis = dis || has(target, "blur");
            let bonus = i32::from(stats.attack) - exhaustion(c.caster);
            let roll = roll_d20(w, bonus, adv, dis, c.caster)?;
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
    let half = matches!(c.recipe.check, Check::Save { half: true, .. });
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
    for (at, e) in c.recipe.effects.iter().enumerate() {
        match e {
            Effect::Damage {
                dice,
                kind,
                modifier,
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
                let base = match known.filter(|_| shared) {
                    Some(n) => n,
                    None => roll_amount(w, &formula, *modifier, c)?,
                };
                c.rolls.borrow_mut().insert(at, base);
                // Критическое попадание: кости урона — дважды.
                let base = if critical {
                    let more = dice_total(&Formula::parse(&formula)?.roll(&mut w.rng));
                    base.saturating_add(more.clamp(0, i32::from(u16::MAX)) as u16)
                } else {
                    base
                };
                let amount = adjust_damage(w, target, if passed { base / 2 } else { base }, kind);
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
                let amount = if super::max_heal(target) {
                    let top =
                        Formula::parse(&formula)?.max() + if *modifier { c.modifier } else { 0 };
                    top.clamp(0, i32::from(u16::MAX)) as u16
                } else {
                    roll_amount(w, &formula, *modifier, c)?
                };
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
            Effect::Condition { id, or, .. } => {
                if passed {
                    continue;
                }
                let id = match c.variant {
                    Some(v) if or.iter().any(|x| x == v) => v.to_owned(),
                    _ => id.clone(),
                };
                let id = &id;
                if kinds::immune(target, id) {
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

/// Повторный спасбросок от состояния рецепта в конце хода цели.
pub(super) fn repeat_save(e: &TimedEffect) -> Option<crate::srd::Ability> {
    let r = crate::magic::recipe(e.spell.as_deref()?)?;
    r.effects.iter().find_map(|x| match x {
        Effect::Condition { id, repeat, or } if *id == e.condition || or.contains(&e.condition) => {
            *repeat
        }
        _ => None,
    })
}

pub(super) use crate::magic::condition_title;
