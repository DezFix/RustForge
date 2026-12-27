//! Что не подпускает заклинания и удары к цели (SRD 5.2.1): «Сфера
//! неуязвимости», «Упругая сфера», «Сопротивление» — и что поднимает её в
//! воздух или даёт запас хитов.
use super::*;
use std::cell::RefCell;

const GLOBE: &str = "globe-of-invulnerability";
/// Существо внутри «Упругой сферы».
pub(super) const SEALED: &str = "sealed";

/// Когда («раунд, ход») и какой урон существа смягчило «Сопротивление».
type Softened = Option<(String, u32, usize, u16)>;

thread_local! {
    static SOFTENED: RefCell<Softened> = const { RefCell::new(None) };
}

/// Заклинание этого круга не проходит сквозь «Сферу неуязвимости»: цель
/// внутри, заклинатель снаружи.
pub(super) fn globed(w: &World, caster: &Token, t: &Token, circle: u8) -> bool {
    let shared = |source: &Option<String>| {
        caster
            .effects
            .iter()
            .any(|e| e.condition == GLOBE && e.source == *source)
    };
    t.effects.iter().filter(|e| e.condition == GLOBE).any(|e| {
        let held = e
            .source
            .as_deref()
            .and_then(|id| w.token(id))
            .and_then(|c| c.concentration.as_ref())
            .map_or(6, |c| c.level.max(6));
        !shared(&e.source) && circle < held
    })
}

/// Между этими существами стенка «Упругой сферы».
pub(super) fn sealed(a: &Token, b: &Token) -> bool {
    a.id != b.id && (has(a, SEALED) || has(b, SEALED))
}

thread_local! {
    /// Кто уже получил этот урон по «Охраняющим связям».
    static BOUND: RefCell<Vec<(usize, usize)>> = const { RefCell::new(Vec::new()) };
}

/// Передача урона по «Охраняющей связи»: взаимные связи не гоняют его по
/// кругу.
pub(super) struct Link;

impl Link {
    pub(super) fn pass(from: (usize, usize), to: (usize, usize)) -> Option<Self> {
        BOUND.with(|b| {
            let mut b = b.borrow_mut();
            if from == to || b.contains(&to) {
                return None;
            }
            b.push(from);
            Some(Self)
        })
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        BOUND.with(|b| b.borrow_mut().pop());
    }
}

/// Держит ли существо в воздухе заклинание.
pub(super) fn aloft(t: &Token) -> bool {
    t.effects
        .iter()
        .any(|e| crate::magic::recipe(&e.condition).is_some_and(|r| r.lifts()))
}

/// Газообразная форма: ни атак, ни заклинаний.
pub(super) fn harmless(t: &Token) -> bool {
    buffs(t).any(|m| m.harmless)
}

/// «Сопротивление»: урон выбранного вида меньше на 1к4, раз за ход.
pub(super) fn softened(w: &World, t: &Token, kind: &str, n: u16) -> u16 {
    let fits = t.effects.iter().any(|e| {
        e.condition.split_once(':').is_some_and(|(id, chosen)| {
            chosen == kind && crate::magic::mods(id).is_some_and(|m| m.soften)
        })
    });
    if !fits || n == 0 {
        return n;
    }
    if let Some(c) = &w.combat {
        // Действие, прерванное вопросом, считается заново: тот же урон в тот
        // же ход смягчается снова так же.
        let now = (t.id.clone(), c.round, c.turn, n);
        let done = SOFTENED.with(|s| {
            let mut last = s.borrow_mut();
            let done = last
                .as_ref()
                .is_some_and(|l| (&l.0, l.1, l.2) == (&now.0, now.1, now.2) && l.3 != n);
            if !done {
                *last = Some(now);
            }
            done
        });
        if done {
            return n;
        }
    }
    // Мир здесь только читают: копия костей даёт то же число при повторе.
    n.saturating_sub(w.rng.clone().u16(1..=4))
}

/// Ключ прибавок к максимуму хитов у существа без листа героя.
const BOOSTS: &str = "hpBoosts";
type Boosts = std::collections::BTreeMap<String, u16>;

/// Поднять максимум и текущие хиты. Одно заклинание дважды не
/// складывается: остаётся большее. Возвращает, на сколько стало больше.
pub(super) fn raise_hp(
    w: &World,
    edits: &mut Changes,
    pos: (usize, usize),
    spell: &str,
    n: u16,
) -> R<u16> {
    let t = edits.token(w, pos).clone();
    let index = t.character.as_deref().and_then(|id| w.hero_index(id));
    if let Some(i) = index {
        let mut hero = edits.heroes.get(&i).map_or_else(|| w.hero(i), parse_hero);
        let current = hero.derived.hp;
        let hp = &mut hero.system.sheet.hp;
        let more = n.saturating_sub(hp.boosts.get(spell).copied().unwrap_or(0));
        if more > 0 {
            hp.boosts.insert(spell.into(), n);
            // «Подмога» поднимает и того, у кого 0 хитов.
            hp.current = Some(current + more);
            hp.death_successes = 0;
            hp.death_failures = 0;
            hero.derived = hero::derive(&hero.sheet);
            edits.stage_hero(w, i, hero, false);
        }
        return Ok(more);
    }
    let mut hp = t.hp().filter(|hp| hp.max > 0).ok_or("Не заданы хиты.")?;
    let mut boosts: Boosts = t.system.get(BOOSTS).unwrap_or_default();
    let more = n.saturating_sub(boosts.get(spell).copied().unwrap_or(0));
    if more > 0 {
        boosts.insert(spell.into(), n);
        hp.max = hp.max.saturating_add(more);
        hp.current = hp.current.saturating_add(more);
        let t = edits.token(w, pos);
        t.set_hp(Some(hp));
        t.system.set(BOOSTS, Some(&boosts));
    }
    Ok(more)
}

/// Какое заклинание держит эффект на существе.
fn spell_of(w: &World, e: &TimedEffect) -> Option<&'static crate::srd::Spell> {
    // Умения мастера не рассеять: это не заклинания.
    let named = |id: &str| {
        let sp = rules::spell(id.split(':').next().unwrap_or(id));
        sp.filter(|sp| !crate::own::is(&sp.id))
    };
    e.spell
        .as_deref()
        .and_then(named)
        .or_else(|| named(&e.condition))
        // «Удержание личности» метит цель только состоянием: заклинание
        // помнит концентрация того, кто его наложил.
        .or_else(|| {
            let caster = w.token(e.source.as_deref()?)?;
            let held = caster.concentration.as_ref()?;
            rules::srd().spells.iter().find(|s| s.name == held.spell)
        })
}

/// «Рассеивание магии»: заклинания не выше круга ячейки кончаются сами, для
/// остальных — проверка заклинательной характеристики, СЛ 10 + круг.
pub(super) fn dispel(
    w: &mut World,
    edits: &mut Changes,
    pos: (usize, usize),
    circle: u8,
    modifier: i32,
) -> R<String> {
    let t = edits.token(w, pos).clone();
    let mut found: std::collections::BTreeMap<&'static str, (u8, &'static str)> =
        Default::default();
    for e in &t.effects {
        if let Some(sp) = spell_of(w, e) {
            let held = found.entry(&sp.id).or_insert((sp.level, &sp.name));
            held.0 = held.0.max(e.circle);
        }
    }
    if found.is_empty() {
        return Ok("заклинаний на цели нет".into());
    }
    let mut said = Vec::new();
    for (id, (level, name)) in found {
        let mut line = format!("«{name}»");
        let ends = level <= circle || {
            let dc = 10 + i32::from(level);
            let roll = Formula::parse(&format!("1d20{modifier:+}"))?.roll(&mut w.rng);
            line.push_str(&format!(" {} против СЛ {dc}", roll.total));
            roll.total >= dc
        };
        line.push_str(if ends {
            " рассеяно"
        } else {
            " держится"
        });
        said.push(line);
        if ends {
            let kept: Vec<_> = t
                .effects
                .iter()
                .filter(|e| spell_of(w, e).is_none_or(|s| s.id != id))
                .cloned()
                .collect();
            edits.token(w, pos).effects.retain(|e| kept.contains(e));
            for e in t.effects.iter().filter(|e| !kept.contains(e)) {
                let_go(w, edits, e.source.as_deref(), name);
            }
        }
    }
    Ok(said.join(", "))
}

/// Заклинание `spell` больше ни на ком не держится: концентрация `caster` на
/// нём кончается. Область остаётся, пока её не рассеют саму.
fn let_go(w: &World, edits: &mut Changes, caster: Option<&str>, spell: &str) {
    let Some(pos) = caster.and_then(|id| w.find_token(id)) else {
        return;
    };
    let holds = edits
        .token(w, pos)
        .concentration
        .as_ref()
        .is_some_and(|c| c.spell == spell && c.area.is_none());
    if !holds {
        return;
    }
    let mut left = false;
    for (si, sd) in w.scenes.iter().enumerate() {
        for (ti, t) in sd.tokens.iter().enumerate() {
            let now = edits.tokens.get(&(si, ti)).unwrap_or(t);
            left |= now.effects.iter().any(|e| {
                e.source.as_deref() == caster && spell_of(w, e).is_some_and(|s| s.name == spell)
            });
        }
    }
    if !left {
        edits.break_concentration(w, pos);
    }
}

/// «Снятие проклятия»: что из наложенного — проклятие.
pub(super) fn uncurse(w: &World, edits: &mut Changes, pos: (usize, usize)) -> String {
    let curse = |e: &TimedEffect| {
        spell_of(w, e).is_some_and(|s| matches!(s.id.as_str(), "bestow-curse" | "hex"))
    };
    let t = edits.token(w, pos);
    let before = t.effects.len();
    t.effects.retain(|e| !curse(e));
    if t.effects.len() < before {
        "проклятие снято".into()
    } else {
        "проклятий от заклинаний нет".into()
    }
}
