//! Ауры паладина (SRD 5.2.1): защита, отвага, преданность, святой нимб.
use super::*;

/// «Кара защиты»: в ауре укрытие наполовину.
pub(in crate::play::battle) const SMITE_WARD: &str = "smite-ward";
/// «Святой нимб».
pub(in crate::play::battle) const NIMBUS: &str = "holy-nimbus";

/// «Святилище природы»: куб на карте и до какого раунда он стоит.
pub(super) const GROUND: &str = "naturesSanctuary";

/// Радиус ауры паладина этого уровня; 0 — ауры ещё нет.
pub(crate) fn radius(h: &crate::sheet::HeroData) -> u16 {
    match h.sheet.class_level("paladin") {
        ..=5 => 0,
        6..=17 => 10,
        _ => 30,
    }
}

/// Паладины, чья аура накрывает `t`, — он сам тоже.
fn around<'a>(w: &'a World, t: &Token) -> impl Iterator<Item = (&'a Token, Character)> {
    let si = w.find_token(&t.id).map(|(si, _)| si);
    let side = ability::players_side(t);
    let t = t.clone();
    si.into_iter()
        .flat_map(|si| w.scenes[si].tokens.iter().map(move |p| (si, p)))
        .filter(move |(_, p)| p.character.is_some() && ability::players_side(p) == side && able(p))
        .filter_map(|(si, p)| Some((si, p, w.hero_on(p)?)))
        .filter(move |(si, p, h)| {
            let feet = radius(&h.system);
            feet > 0 && (p.id == t.id || within(&w.scenes[*si].scene.grid, p, &t, feet))
        })
        .map(|(_, p, h)| (p, h))
}

fn grace(h: &Character) -> i32 {
    modifier(h, Ability::Cha).max(1)
}

/// Прибавка чужой ауры к спасброску: своя уже в листе, складывать их нельзя.
pub(in crate::play::battle) fn bonus(w: &World, t: &Token) -> i32 {
    let own = w
        .hero_on(t)
        .filter(|h| radius(&h.system) > 0 && beast_form(t).is_none())
        .map_or(0, |h| grace(&h));
    // Недееспособный паладин ауру не держит.
    let base = if able(t) { own } else { 0 };
    let best = around(w, t).map(|(_, h)| grace(&h)).max().unwrap_or(0);
    best.max(base) - own
}

/// Накрывает ли `t` аура паладина этого подкласса и уровня.
pub(in crate::play::battle) fn covers(w: &World, t: &Token, subclass: &str, level: u8) -> bool {
    around(w, t).any(|(_, h)| {
        if subclass.is_empty() {
            h.system.is("paladin", level)
        } else {
            h.system.sub(subclass, level)
        }
    })
}

/// «Кара защиты» сотворена: укрытие до начала следующего хода паладина.
pub(super) fn guard_smite(w: &World, edits: &mut Changes, me: (usize, usize)) {
    let id = w.scenes[me.0].tokens[me.1].id.clone();
    let ward = till_next(w, SMITE_WARD, &id);
    lay(edits.token(w, me), ward);
}

/// Укрытие наполовину от «Кары защиты» и «Святилища природы».
pub(in crate::play::battle) fn shelter(w: &World, t: &Token) -> i32 {
    let smite = around(w, t).any(|(p, _)| has(p, SMITE_WARD));
    2 * i32::from(smite || ground(w, t).is_some())
}

/// Друид, в чьём «Святилище природы» стоит `t`.
pub(super) fn ground(w: &World, t: &Token) -> Option<Character> {
    let (si, _) = w.find_token(&t.id)?;
    let sd = &w.scenes[si];
    let grid = &sd.scene.grid;
    let px = grid.size as f32 / grid.feet.max(1) as f32;
    let owner = sd.tokens.iter().find(|p| {
        ability::players_side(p) == ability::players_side(t)
            && p.system
                .get::<(PlacedArea, u32)>(GROUND)
                .is_some_and(|(area, until)| {
                    until > round(w) && includes(&area, px, center(grid, t))
                })
    })?;
    w.hero_on(owner)
}

/// Начался ход: «Святой нимб» жжёт врагов в ауре.
pub(super) fn sear(
    w: &mut World,
    edits: &mut Changes,
    records: &mut Vec<ChatEntry>,
    pos: (usize, usize),
) -> R {
    let t = w.scenes[pos.0].tokens[pos.1].clone();
    let side = ability::players_side(&t);
    let grid = &w.scenes[pos.0].scene.grid;
    let burn = w.scenes[pos.0]
        .tokens
        .iter()
        .filter(|p| has(p, NIMBUS) && ability::players_side(p) != side && able(p))
        .filter_map(|p| Some((p, w.hero_on(p)?)))
        .filter(|(p, h)| within(grid, p, &t, radius(&h.system)))
        .map(|(_, h)| grace(&h) + i32::from(h.derived.prof))
        .max();
    let Some(n) = burn.filter(|_| t.hp().is_some_and(|hp| hp.current > 0)) else {
        return Ok(());
    };
    let n = adjust_damage(w, &t, n.max(0) as u16, "излучен");
    if n > 0 {
        edits.apply_hp(w, pos, HpChange::Damage(n), false, records)?;
        say(
            w,
            records,
            &t,
            format!("{} · Святой нимб: {n} урона излучением", t.name),
        );
    }
    Ok(())
}
