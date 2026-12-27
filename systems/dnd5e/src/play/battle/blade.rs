//! «Меткий удар» и «Дубинка» (SRD 5.2.1): удар оружием от заклинательной
//! характеристики вместо Силы или Ловкости.
use super::*;
use crate::sheet::{Attack, DamagePart};
use std::cell::RefCell;

const CLUB: &str = "shillelagh";
pub(super) const GUIDED: &str = "true-strike";
const RADIANT: &str = "излучение";

thread_local! {
    /// Идёт «Меткий удар»: наносит ли он урон излучением.
    static STRIKE: RefCell<Option<bool>> = const { RefCell::new(None) };
}

struct Guided;

impl Drop for Guided {
    fn drop(&mut self) {
        STRIKE.with(|s| s.take());
    }
}

/// Оружие стало бить от этого модификатора.
fn swing(a: &mut Attack, modifier: i8) {
    let more = i32::from(modifier) - i32::from(a.ability_mod);
    a.to_hit = a.to_hit.saturating_add(more as i8);
    if more != 0 {
        a.damage = format!("{}{more:+}", a.damage);
    }
    a.ability_mod = modifier;
    a.strength = false;
}

/// Что меняют в атаке героя «Дубинка» и «Меткий удар».
pub(super) fn shape(w: &World, t: &Token, a: &mut Attack) {
    let Some(h) = w.hero_on(t) else { return };
    if h.derived.spellcasting.is_none() {
        return;
    }
    let modifier = |spell: &str| {
        let stats = h.system.stats(spell);
        stats.map_or(0, |s| h.derived.mods[s.ability.index()])
    };
    let level = h.sheet.level;
    let club = t
        .effects
        .iter()
        .find_map(|e| e.condition.strip_prefix(CLUB)?.strip_prefix(':'));
    if let Some(form) = club.filter(|_| wooden(&a.name)) {
        // Можно, но не обязательно: Сила лучше — бьём ею.
        let modifier = modifier("shillelagh");
        if modifier > a.ability_mod {
            swing(a, modifier);
        }
        let die = match level {
            0..=4 => "1d8",
            5..=10 => "1d10",
            11..=16 => "1d12",
            _ => "2d6",
        };
        let end = a.damage.find(['+', '-']).unwrap_or(a.damage.len());
        a.damage.replace_range(..end, die);
        if form == "force" {
            a.damage_type = "силовое поле".into();
        }
    }
    if let Some(radiant) = STRIKE.with(|s| *s.borrow()) {
        swing(a, modifier("true-strike"));
        if radiant {
            a.damage_type = RADIANT.into();
        }
        let dice = [5, 11, 17].iter().filter(|&&n| level >= n).count();
        if dice > 0 {
            a.extra.push(DamagePart {
                damage: format!("{dice}d6"),
                damage_type: RADIANT.into(),
            });
        }
    }
}

/// Дубина или боевой посох.
fn wooden(name: &str) -> bool {
    ["club", "quarterstaff"]
        .iter()
        .filter_map(|id| rules::item(id))
        .any(|i| i.name == name)
}

impl Ctx<'_> {
    /// «Меткий удар»: одна атака оружием действием «Магия». `form` —
    /// «номер атаки:radiant» или «номер атаки:own».
    pub(super) fn true_strike(&self, actor: &str, source: &str, target: &str, form: &str) -> R {
        let (index, kind) = form.split_once(':').ok_or("Выберите оружие.")?;
        let index = index.parse().map_err(|_| "Нет такой атаки.")?;
        let cost = self.spell_price(source, GUIDED)?;
        self.with_cost(actor, Some(source), cost, || {
            STRIKE.with(|s| s.replace(Some(kind == "radiant")));
            let _guided = Guided;
            self.strike(
                actor,
                source,
                target,
                AttackChoice::Weapon(index),
                None,
                None,
            )
        })?;
        self.start_combat_for_attack(source, Some(target));
        Ok(())
    }
}
