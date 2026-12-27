//! Надетые магические предметы в бою: что они меняют в бросках и уроне.
//! Сами свойства — в [`crate::worn`].
use super::*;
use crate::worn::Gift;
use std::cell::Cell;

/// Метка плаща смещения: иллюзия сбита уроном до начала своего хода.
pub(super) const BLURRED: &str = "displacement-off";

/// Спасбросок идёт от заклинания или другой магии.
pub(super) const MAGIC: &str = "spell";

thread_local! {
    /// Сейчас считается урон от дальнобойного оружия.
    static ARROW: Cell<bool> = const { Cell::new(false) };
}

/// Помнит, что урон — от дальнобойного оружия, пока жив.
pub(super) struct Arrow(bool);

impl Drop for Arrow {
    fn drop(&mut self) {
        ARROW.with(|a| a.set(self.0));
    }
}

pub(super) fn arrow(on: bool) -> Arrow {
    Arrow(ARROW.with(|a| a.replace(on)))
}

/// Что действует на герое; в чужом облике снаряжение молчит.
pub(super) fn of(w: &World, t: &Token) -> Option<Gift> {
    let hero = w.hero_on(t).filter(|_| beast_form(t).is_none())?;
    Some(crate::worn::total(&hero.sheet))
}

/// Черта «Сопротивление магии» из блока существа.
pub(super) fn resists_magic(t: &Token) -> bool {
    monster(t).is_some_and(|m| m.traits.iter().any(|a| a.name == "Сопротивление магии"))
}

/// Спасбросок от магии заклинания `caster`: его и видит защита от магии.
pub(super) fn spell_save(
    w: &mut World,
    t: &Token,
    ability: Ability,
    dc: u8,
) -> R<(bool, Option<i32>)> {
    let _magic = class::save::also(MAGIC);
    save(w, t, ability, dc)
}

/// Урон, которого нет, половина или вдвое: иммунитет, стойкость, уязвимость.
pub(super) fn shares(g: &Gift, kind: &str) -> (bool, bool, bool) {
    let any = |list: &[String]| {
        !kind.is_empty() && list.iter().any(|r| damage_kind(&r.to_lowercase()) == kind)
    };
    let shot = g.arrowproof && ARROW.with(Cell::get);
    (any(&g.immune), shot, any(&g.vulnerable))
}

/// Преимущество и помеха атаки от надетого нападающим и целью.
pub(super) fn edges(w: &World, from: &Token, to: &Token, spell: bool) -> (bool, bool) {
    let kind = |t: &Token| kinds::creature_type(w, t);
    let mine = of(w, from).and_then(|g| g.duel);
    let theirs = of(w, to);
    let up = mine.is_some() && mine == kind(to);
    let down = theirs.is_some_and(|g| {
        (g.duel.is_some() && g.duel == kind(from))
            || (spell && g.spellguard)
            || (g.displaced && !has(to, BLURRED) && walking_speed(w, to) > 0)
    });
    (up, down)
}

/// Видит ли `eye` это существо сквозь невидимость и обман: истинное или слепое
/// зрение существа и «Мантия глаз».
pub(super) fn sees_through(w: &World, si: usize, eye: &Token, t: &Token) -> bool {
    let grid = &w.scenes[si].scene.grid;
    let near = |feet: u16| feet > 0 && within(grid, eye, t, feet);
    if near(buffs(eye).map(|m| m.truesight).max().unwrap_or(0)) {
        return true;
    }
    if let Some(g) = of(w, eye) {
        return near(g.truesight);
    }
    monster(eye).is_some_and(|m| {
        let senses = m.senses.to_lowercase();
        ["слепое зрение", "истинное зрение"].iter().any(|sense| {
            senses
                .split_once(sense)
                .and_then(|(_, rest)| range_in(rest))
                .is_some_and(|(feet, _)| near(feet))
        })
    })
}

/// Плащ смещения сбит уроном: до начала следующего хода не помогает.
pub(super) fn hurt(w: &World, edits: &mut Changes, pos: (usize, usize)) {
    let t = edits.token(w, pos).clone();
    if has(&t, BLURRED) || !of(w, &t).is_some_and(|g| g.displaced) {
        return;
    }
    let until = terms::next_turn_round(w, &t.id);
    edits.token(w, pos).effects.push(TimedEffect {
        condition: BLURRED.into(),
        source: Some(t.id.clone()),
        until_round: until,
        drops_temp_hp: false,
        spell: Some(class::FEATURE.into()),
        circle: 0,
    });
}

/// «Магическая стрела» не ранит: заклинание «Щит» или «Брошь защиты».
pub(super) fn proof(w: &World, t: &Token, spell: &str) -> bool {
    (spell == "magic-missile" && has(t, "shield"))
        || of(w, t).is_some_and(|g| g.proof.iter().any(|id| id == spell))
}

/// Выстрел тратит один боеприпас из сумки, попал он или нет (SRD 5.2.1).
pub(super) fn shoot(
    w: &World,
    edits: &mut Changes,
    shooter: &Token,
    ammo: &str,
    load: Option<&str>,
) -> R<crate::sheet::InventoryItem> {
    let index = shooter.character.as_deref().and_then(|id| w.hero_index(id));
    let index = index.ok_or("Выберите героя.")?;
    let mut hero = edits
        .heroes
        .get(&index)
        .map_or_else(|| w.hero(index), parse_hero);
    let one = load.and_then(|id| crate::ammo::shoot(&mut hero.system.sheet, id));
    let one = one.ok_or_else(|| {
        let name = rules::item(ammo).map_or("боеприпасы", |i| i.name.as_str());
        format!("Закончились {}.", name.to_lowercase())
    })?;
    hero.derived = hero::derive(&hero.sheet);
    edits.stage_hero(w, index, hero, false);
    Ok(one)
}

/// Выстрел попал: особый боеприпас потом уже не подобрать.
pub(super) fn struck(
    w: &World,
    edits: &mut Changes,
    shooter: &Token,
    one: &crate::sheet::InventoryItem,
) {
    let index = shooter.character.as_deref().and_then(|id| w.hero_index(id));
    let Some(index) = index else { return };
    let mut hero = edits
        .heroes
        .get(&index)
        .map_or_else(|| w.hero(index), parse_hero);
    crate::ammo::struck(&mut hero.system.sheet, one);
    edits.stage_hero(w, index, hero, false);
}
