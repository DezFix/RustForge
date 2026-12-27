//! Умения при спасброске: преимущества, аура паладина, «Увёртливость» и
//! карточка после провала.
use super::*;
use crate::creature::CreatureType;
use std::cell::{Cell, RefCell};

thread_local! {
    /// От каких состояний идёт спасбросок.
    static AGAINST: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
    /// Чья это способность: тип существа.
    static FOE: Cell<Option<CreatureType>> = const { Cell::new(None) };
}

/// Помнит, от чего спасается цель, пока жив.
pub(in crate::play::battle) struct Against(Vec<&'static str>);

impl Drop for Against {
    fn drop(&mut self) {
        AGAINST.with(|a| *a.borrow_mut() = std::mem::take(&mut self.0));
    }
}

/// Спасбросок от этих состояний: храбрость, наследие фей, стойкость дварфа.
pub(in crate::play::battle) fn against(list: &[&'static str]) -> Against {
    Against(AGAINST.with(|a| std::mem::replace(&mut *a.borrow_mut(), list.to_vec())))
}

/// То же, но не забывая уже названное.
pub(in crate::play::battle) fn also(id: &'static str) -> Against {
    let mut list = AGAINST.with(|a| a.borrow().clone());
    list.push(id);
    against(&list)
}

/// Имя состояния из правил как постоянная строка.
pub(in crate::play::battle) fn state(id: &str) -> Option<&'static str> {
    ["charmed", "frightened", "poisoned"]
        .into_iter()
        .find(|s| *s == id)
}

pub(in crate::play::battle) struct By(Option<CreatureType>);

impl Drop for By {
    fn drop(&mut self) {
        FOE.with(|f| f.set(self.0));
    }
}

/// Спасбросок навязало существо этого типа.
pub(in crate::play::battle) fn by(kind: Option<CreatureType>) -> By {
    By(FOE.with(|f| f.replace(kind)))
}

fn facing(id: &str) -> bool {
    AGAINST.with(|a| a.borrow().contains(&id))
}

/// Герой на токене в своём облике или в «Диком облике».
fn hero(w: &World, t: &Token) -> Option<Character> {
    w.hero_on(t).filter(|_| beast_form(t).is_none())
}

/// Преимущество и помеха от умений цели.
pub(in crate::play::battle) fn edges(w: &World, t: &Token, ability: Ability) -> (bool, bool) {
    let down = has(t, strike::STAGGERED) || buffs(t).any(|m| m.hinder_saves.contains(&ability));
    let Some(h) = hero(w, t) else {
        let magic = facing(super::super::gear::MAGIC) && super::super::gear::resists_magic(t);
        return (magic, down);
    };
    let worn = crate::worn::total(&h.sheet);
    let mind = matches!(ability, Ability::Int | Ability::Wis | Ability::Cha);
    let up = (ability == Ability::Dex && h.system.is("barbarian", 2) && able(t))
        || (ability == Ability::Str && super::super::turn::raging(t))
        || (ability == Ability::Str && has(t, deeds::LARGE))
        || (mind && h.sheet.species == "gnome")
        || AGAINST.with(|a| {
            let from = a.borrow();
            worn.save_edges.iter().any(|e| from.contains(&e.as_str()))
        })
        || (h.sheet.species == "halfling" && facing("frightened"))
        || (h.sheet.species == "elf" && facing("charmed"))
        || (h.sheet.species == "dwarf" && facing("poisoned"))
        || (has(t, auras::NIMBUS)
            && matches!(
                FOE.with(Cell::get),
                Some(CreatureType::Fiend | CreatureType::Undead)
            ));
    (up, down)
}

/// «Увёртливость» плута и монаха: спасбросок Ловкости на половину урона.
pub(in crate::play::battle) fn evades(w: &World, t: &Token, ability: Ability) -> bool {
    ability == Ability::Dex
        && able(t)
        && hero(w, t).is_some_and(|h| h.system.is("rogue", 7) || h.system.is("monk", 7))
}

/// Урон после спасброска: целиком, половина или ничего.
pub(crate) fn halved(
    w: &World,
    t: &Token,
    ability: Ability,
    passed: bool,
    half: bool,
    n: u16,
) -> u16 {
    match (passed, half, half && evades(w, t, ability)) {
        (true, _, true) | (true, false, _) => 0,
        (true, true, false) | (false, _, true) => n / 2,
        (false, _, false) => n,
    }
}

/// Провал: чем герой ещё может его исправить.
pub(in crate::play::battle) fn rescue(
    w: &mut World,
    t: &Token,
    ability: Ability,
    dc: u8,
    roll: &mut RollResult,
) -> R {
    let need = i32::from(dc);
    let mut used: Vec<String> = Vec::new();
    while roll.total < need {
        let gap = need - roll.total;
        let answer = consult(|| {
            let me = w.token(&t.id)?;
            let h = hero(w, me)?;
            // Сложность игрок не узнаёт: только «не хватило».
            let text = format!(
                "спасбросок {}: {} — не хватило.",
                super::super::resist::of_ability(ability),
                roll.total
            );
            let mut q = Question::new(me, "Провал", text);
            q.pass = "Принять провал".into();
            q.options = checks::fixes(Some(me), &h, true, gap, &used);
            Some(q)
        })?;
        let Some(id) = answer else { break };
        let Some(h) = hero(w, t) else { break };
        checks::mend(w, &h, &id, roll)?;
        used.push(id);
    }
    if roll.total < need && (facing("charmed") || facing("frightened")) {
        countercharm(w, t, roll)?;
    }
    Ok(())
}

/// «Контрочарование»: бард в 30 футах реакцией даёт переброс с преимуществом.
fn countercharm(w: &mut World, t: &Token, roll: &mut RollResult) -> R {
    let Some((si, _)) = w.find_token(&t.id) else {
        return Ok(());
    };
    let sd = &w.scenes[si];
    let side = ability::players_side(t);
    let bards: Vec<String> = sd
        .tokens
        .iter()
        .filter(|b| {
            ability::players_side(b) == side
                && within(&sd.scene.grid, b, t, 30)
                && hero(w, b).is_some_and(|h| h.system.is("bard", 7))
        })
        .map(|b| b.id.clone())
        .collect();
    for bard in bards {
        let answer = consult(|| {
            let bard = w.token(&bard)?;
            let text = "проваливает спасбросок от испуга или очарования.";
            let mut q = Question::new(bard, "Контрочарование", text);
            q.who = t.name.clone();
            super::super::reaction::ready(w, bard).then(|| {
                let label = "Перебросить с преимуществом";
                q.option("again", label, vec![Price::Reaction])
            })
        })?;
        if answer.is_some() {
            let value = Formula::parse("2d20kh1")?.roll(&mut w.rng).total as u32;
            set_die(roll, value);
            break;
        }
    }
    Ok(())
}

thread_local! {
    /// Кто уже бросил спасбросок с помехой «Потрясающего удара».
    static SHAKY: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Спасбросок с помехой сделан: метка снимется, когда действие сохранится.
pub(in crate::play::battle) fn steadied(t: &Token) {
    if has(t, strike::STAGGERED) {
        SHAKY.with(|s| s.borrow_mut().push(t.id.clone()));
    }
}

pub(in crate::play::battle) fn forget() {
    SHAKY.with(|s| s.borrow_mut().clear());
}

pub(super) fn settle(w: &World, edits: &mut Changes) {
    for id in SHAKY.with(|s| std::mem::take(&mut *s.borrow_mut())) {
        if let Some(pos) = w.find_token(&id) {
            lift(edits.token(w, pos), strike::STAGGERED);
        }
    }
}

/// «Самовосстановление» монаха: в конце хода проходит одно из трёх состояний.
pub(in crate::play::battle) fn mend_self(
    w: &World,
    edits: &mut Changes,
    pos: (usize, usize),
) -> Option<String> {
    let t = &w.scenes[pos.0].tokens[pos.1];
    hero(w, t).filter(|h| h.system.is("monk", 10))?;
    let list = [
        ("charmed", "очарование"),
        ("frightened", "испуг"),
        ("poisoned", "отравление"),
    ];
    let bound = |id: &str| {
        t.conditions.iter().any(|c| c == id) || t.effects.iter().any(|e| e.condition == id)
    };
    let (id, name) = list.into_iter().find(|(id, _)| bound(id))?;
    let me = edits.token(w, pos);
    me.conditions.retain(|c| c != id);
    lift(me, id);
    Some(format!("{} · Самовосстановление: проходит {name}", t.name))
}

/// «Медленное падение»: реакцией урон меньше на пять уровней монаха.
pub(in crate::play::battle) fn soften_fall(
    w: &World,
    edits: &mut Changes,
    t: &Token,
    dealt: u16,
    reports: &mut Vec<ChatEntry>,
) -> R<u16> {
    let fit = |w: &World| {
        let me = w.token(&t.id)?;
        let h = hero(w, me).filter(|h| h.system.is("monk", 4) && dealt > 0)?;
        // Вне боя реакция всегда при герое.
        let ready = w.combat.is_none() || super::super::reaction::ready(w, me);
        (ready && able(me)).then(|| u16::from(h.sheet.class_level("monk")) * 5)
    };
    let less = |n: u16| Ok(dealt.saturating_sub(n));
    if !super::super::resist::busy() || w.combat.is_none() {
        // Спросить посреди этого действия нельзя: беречь реакцию незачем.
        let Some(n) = fit(w) else { return Ok(dealt) };
        if w.combat.is_some() {
            super::super::resist::charge(w, edits, reports, &t.id, &Price::Reaction)?;
        }
        return less(n);
    }
    let answer = consult(|| {
        let n = fit(w)?;
        let text = format!("падает: {dealt} урона.");
        let q = Question::new(t, "Медленное падение", text);
        Some(q.option("slow", format!("Урон меньше на {n}"), vec![Price::Reaction]))
    })?;
    match (answer, hero(w, t)) {
        (Some(_), Some(h)) => less(u16::from(h.sheet.class_level("monk")) * 5),
        _ => Ok(dealt),
    }
}

/// Умение не даёт наложить на героя это состояние.
pub(in crate::play::battle) fn shielded(w: &World, t: &Token, condition: &str) -> bool {
    let own = hero(w, t).is_some_and(|h| {
        let rage = super::super::turn::raging(t) && h.system.sub("berserker", 6);
        match condition {
            "charmed" | "frightened" => rage,
            "poisoned" => h.system.sub("land", 10),
            _ => false,
        }
    });
    own || match condition {
        "frightened" => auras::covers(w, t, "", 10),
        "charmed" => auras::covers(w, t, "devotion", 7),
        _ => false,
    }
}
