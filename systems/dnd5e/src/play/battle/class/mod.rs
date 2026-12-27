//! Умения классов, видов и черт в бою (SRD 5.2.1): что добавляется само, что
//! включают кнопкой и о чём спрашивает карточка.
//!
//! Карточки задаёт [`consult`]: действие повторяется с начала с принятым
//! ответом, поэтому сам вызов `consult` не должен зависеть от того, что меняет
//! его цена (запасы, реакция, «не спрашивать»), — такие условия проверяются
//! внутри вопроса.
use super::resist::{Price, Question, consult, pool};
use super::*;
use serde::{Deserialize, Serialize};

pub(crate) mod auras;
pub(crate) mod checks;
pub(super) mod deeds;
pub(crate) mod save;
pub(super) mod spells;
pub(super) mod strike;

/// Метка умения вместо заклинания: чужая концентрация такой эффект не снимает.
pub(super) const FEATURE: &str = "feature";
/// Ответ «Не спрашивать до конца хода».
pub(super) const HUSH: &str = "hush";

/// Что герой уже сделал в этот ход — свой или чужой (данные на токене).
const MARKS: &str = "turnMarks";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Marks {
    combat: String,
    round: u32,
    turn: usize,
    done: Vec<String>,
}

fn marks(w: &World, t: &Token) -> Option<Marks> {
    let c = w.combat.as_ref()?;
    let now = t
        .system
        .get::<Marks>(MARKS)
        .filter(|m| m.combat == c.id && (m.round, m.turn) == (c.round, c.turn));
    Some(now.unwrap_or_else(|| Marks {
        combat: c.id.clone(),
        round: c.round,
        turn: c.turn,
        done: Vec::new(),
    }))
}

/// Умение «раз в ход» уже сработало в этот ход.
pub(super) fn done(w: &World, t: &Token, id: &str) -> bool {
    marks(w, t).is_some_and(|m| m.done.iter().any(|d| d == id))
}

pub(super) fn mark(w: &World, t: &mut Token, id: &str) {
    if let Some(mut m) = marks(w, t)
        && !m.done.iter().any(|d| d == id)
    {
        m.done.push(id.into());
        t.system.set(MARKS, Some(&m));
    }
}

/// «Рефлексы вора»: в первом раунде — второй ход, на инициативе меньше на 10.
/// Он встаёт в очередь, когда вор закончил первый. `true` — очередь изменилась.
pub(super) fn quick(w: &World, c: &mut CombatState, ended: &str) -> bool {
    let thief = |t: &Token| w.hero_on(t).is_some_and(|h| h.system.sub("thief", 17));
    let mut own = c.order.iter().filter(|x| x.token == ended);
    let (Some(first), None) = (own.next(), own.next()) else {
        return false;
    };
    let initiative = first.initiative - 10;
    if c.round != 1 || !w.token(ended).is_some_and(thief) {
        return false;
    }
    let later = c.order.iter().skip(c.turn + 1);
    let at = c.turn + 1 + later.take_while(|x| x.initiative >= initiative).count();
    let token = ended.to_owned();
    c.order.insert(
        at,
        rustforge_protocol::combat::Combatant { token, initiative },
    );
    true
}

/// Со второго раунда у каждого снова один ход.
pub(super) fn slow_down(c: &mut CombatState) -> bool {
    if c.round < 2 {
        return false;
    }
    let mut seen = HashSet::new();
    let extra: Vec<usize> = (0..c.order.len())
        .filter(|&i| !seen.insert(c.order[i].token.clone()))
        .collect();
    for &i in extra.iter().rev() {
        c.order.remove(i);
        c.turn -= usize::from(c.turn > i);
    }
    !extra.is_empty()
}

/// Идёт ли сейчас ход этого токена. Вне боя ход всегда свой.
pub(super) fn own_turn(w: &World, t: &Token) -> bool {
    w.combat
        .as_ref()
        .is_none_or(|c| c.passing.is_none() && c.current() == Some(t.id.as_str()))
}

pub(super) fn round(w: &World) -> u32 {
    w.combat.as_ref().map_or(1, |c| c.round)
}

pub(super) const OUT: [&str; 5] = [
    "incapacitated",
    "stunned",
    "paralyzed",
    "petrified",
    "unconscious",
];

/// Дееспособен и в сознании.
pub(super) fn able(t: &Token) -> bool {
    !has_any(t, &OUT) && t.hp().is_none_or(|hp| hp.max == 0 || hp.current > 0)
}

/// Эффект умения: `term` — особый срок из [`terms`].
pub(super) fn effect(condition: &str, source: &str, until: u32, term: &str) -> TimedEffect {
    TimedEffect {
        condition: condition.into(),
        source: Some(source.into()),
        until_round: until,
        drops_temp_hp: false,
        spell: Some(if term.is_empty() { FEATURE } else { term }.into()),
        circle: 0,
    }
}

/// До конца этого хода `source`.
pub(super) fn this_turn(w: &World, condition: &str, source: &str) -> TimedEffect {
    effect(condition, source, round(w), terms::SOURCE_END)
}

/// До начала следующего хода `source`.
pub(super) fn till_next(w: &World, condition: &str, source: &str) -> TimedEffect {
    effect(condition, source, terms::next_turn_round(w, source), "")
}

/// Наложить эффект вместо такого же от того же существа.
pub(super) fn lay(t: &mut Token, e: TimedEffect) {
    t.effects
        .retain(|old| old.condition != e.condition || old.source != e.source);
    t.effects.push(e);
}

pub(super) fn lift(t: &mut Token, condition: &str) {
    t.effects.retain(|e| e.condition != condition);
}

/// Хвост эффекта «начало:хвост»: выбранный вариант переключателя.
pub(super) fn chosen<'a>(t: &'a Token, prefix: &str) -> Option<&'a str> {
    t.effects
        .iter()
        .find_map(|e| e.condition.strip_prefix(prefix)?.strip_prefix(':'))
}

pub(super) fn modifier(h: &Character, a: Ability) -> i32 {
    i32::from(h.derived.mods[a.index()])
}

/// СЛ умения: 8 + модификатор + бонус мастерства.
pub(super) fn dc(h: &Character, a: Ability) -> u8 {
    (8 + modifier(h, a) + i32::from(h.derived.prof)).clamp(0, 30) as u8
}

/// Бонус к урону от ярости.
pub(super) fn rage_bonus(level: u8) -> i32 {
    match level {
        ..=8 => 2,
        9..=15 => 3,
        _ => 4,
    }
}

/// Кость боевых искусств монаха.
pub(super) fn martial_die(level: u8) -> u8 {
    match level {
        ..=4 => 6,
        5..=10 => 8,
        11..=16 => 10,
        _ => 12,
    }
}

/// Кость бардовского вдохновения.
pub(super) fn bardic_die(level: u8) -> u8 {
    match level {
        ..=4 => 6,
        5..=9 => 8,
        10..=14 => 10,
        _ => 12,
    }
}

/// Вид урона, который ранит эту цель сильнее; при равенстве — первый.
pub(super) fn best(w: &World, t: &Token, kinds: &[&'static str]) -> &'static str {
    let hurt = |k: &str| adjust_damage(w, t, 100, k);
    let top = kinds.iter().map(|k| hurt(k)).max().unwrap_or(0);
    kinds
        .iter()
        .copied()
        .find(|k| hurt(k) == top)
        .unwrap_or_default()
}

/// Добавить к запасу движения этого хода; `safe` — эти футы не провоцируют
/// атак по возможности.
pub(super) fn stride(w: &World, edits: &mut Changes, pos: (usize, usize), feet: u16, safe: bool) {
    let t = edits.token(w, pos);
    let id = t.id.clone();
    if safe {
        let left = safe_feet(w, t) + feet;
        t.system.set(SAFE, Some(&(round(w), left)));
    }
    if let Some(c) = &w.combat {
        edits
            .combat
            .get_or_insert_with(|| c.clone())
            .grant(&id, crate::casting::MOVEMENT, feet);
    }
}

/// Сколько футов в этот ход пройдут без атак по возможности.
const SAFE: &str = "safeFeet";

pub(super) fn safe_feet(w: &World, t: &Token) -> u16 {
    t.system
        .get::<(u32, u16)>(SAFE)
        .filter(|(at, _)| *at == round(w) && own_turn(w, t))
        .map_or(0, |(_, feet)| feet)
}

impl Ctx<'_> {
    /// Токен прошёл путь: безопасные футы тратятся первыми.
    pub(crate) fn tread(&self, w: &mut World, id: &str, path: &[[i32; 2]]) -> R {
        let Some(pos) = w.find_token(id).filter(|_| path.len() > 1) else {
            return Ok(());
        };
        let had = safe_feet(w, &w.scenes[pos.0].tokens[pos.1]);
        if had == 0 {
            return Ok(());
        }
        let feet = w.scenes[pos.0].scene.grid.feet as usize * (path.len() - 1);
        let left = had.saturating_sub(feet.min(usize::from(u16::MAX)) as u16);
        let mut edits = Changes::default();
        let spent = (round(w), left);
        let now = (left > 0).then_some(&spent);
        edits.token(w, pos).system.set(SAFE, now);
        self.commit_battle(w, edits, &[], None)
    }
}

/// Запись о сработавшем умении для всех, кто видит токен.
pub(super) fn say(w: &World, reports: &mut Vec<ChatEntry>, t: &Token, text: String) {
    let audience = if w.player_sees(&t.id) {
        Audience::Public
    } else {
        Audience::Master
    };
    reports.push(kinds::note(w, audience, text, reports.len()));
}

pub(super) fn left(w: &World, token: &str, id: &str) -> bool {
    super::turn::left(w, token, id)
}

/// Кость вдохновения на токене: сколько граней.
pub(super) fn inspired(t: &Token) -> Option<(String, u8)> {
    t.effects.iter().find_map(|e| {
        let die = e.condition.strip_prefix("bardic:")?.parse().ok()?;
        Some((e.condition.clone(), die))
    })
}

pub(super) fn drop_effect(condition: &str) -> Vec<Price> {
    vec![Price::Effect {
        condition: condition.into(),
    }]
}

pub(super) fn reacts(mut price: Vec<Price>) -> Vec<Price> {
    price.push(Price::Reaction);
    price
}

/// Перебросить кость к20 в готовом броске: оставленная получает `value`.
pub(super) fn set_die(roll: &mut RollResult, value: u32) {
    let old = kept(roll);
    if let Some(RollTerm::Dice { dice, subtotal, .. }) = roll.terms.first_mut()
        && let Some(d) = dice.iter_mut().find(|d| d.kept)
    {
        d.value = value;
        let change = value as i32 - old as i32;
        *subtotal += change;
        roll.total += change;
    }
}

/// Дописать к броску прибавку: в летописи она видна отдельным слагаемым.
pub(super) fn add_flat(roll: &mut RollResult, n: i32) {
    roll.total += n;
    roll.formula.push_str(&format!("{n:+}"));
    roll.terms.push(RollTerm::Flat {
        negative: n < 0,
        value: n.unsigned_abs(),
    });
}

/// Добавить к формуле урона число.
pub(super) fn plus(formula: &mut String, n: i32) {
    if n != 0 {
        formula.push_str(&format!("{n:+}"));
    }
}

/// Перед сохранением действия: отложенные последствия умений.
pub(super) fn settle(w: &mut World, edits: &mut Changes, records: &mut Vec<ChatEntry>) -> R {
    save::settle(w, edits);
    spells::aftermath(w, edits, records)?;
    blessing(w, edits, records)
}

/// «Благословение тёмного»: враг пал от руки колдуна или рядом с ним.
fn blessing(w: &mut World, edits: &mut Changes, records: &mut Vec<ChatEntry>) -> R {
    let up = |t: &Token| t.hp().is_some_and(|hp| hp.max > 0 && hp.current > 0);
    let down = |t: &Token| t.hp().is_some_and(|hp| hp.max > 0 && hp.current == 0);
    let fallen: Vec<(usize, Token)> = edits
        .tokens
        .iter()
        .filter(|((si, ti), t)| down(t) && up(&w.scenes[*si].tokens[*ti]))
        .map(|((si, _), t)| (*si, t.clone()))
        .collect();
    for (si, foe) in fallen {
        let sd = &w.scenes[si];
        let found = sd.tokens.iter().enumerate().filter_map(|(ti, t)| {
            let near = within(&sd.scene.grid, t, &foe, 10);
            let mine = w.combat.is_some() && own_turn(w, t);
            let fits = t.character.is_some()
                && ability::players_side(t) != ability::players_side(&foe)
                && able(t)
                && (near || mine);
            let h = w.hero_on(t).filter(|h| fits && h.system.sub("fiend", 3))?;
            let n = modifier(&h, Ability::Cha) + i32::from(h.sheet.class_level("warlock"));
            Some(((si, ti), t.clone(), n.max(1) as u16))
        });
        for (pos, t, n) in found.collect::<Vec<_>>() {
            if edits.token(w, pos).hp().is_some_and(|hp| hp.temp < n) {
                edits.apply_hp(w, pos, HpChange::SetTemp(n), false, records)?;
                let text = format!("{} · Благословение тёмного: {n} временных хитов", t.name);
                say(w, records, &t, text);
            }
        }
    }
    Ok(())
}

/// Чем герой удержится на ногах при нуле хитов: сколько останется и почему.
pub(super) fn stands(w: &mut World, t: &Token, hero: &mut Character) -> R<Option<(u16, String)>> {
    if beast_form(t).is_some() {
        return Ok(None);
    }
    let level = hero.sheet.class_level("barbarian");
    if hero.system.is("barbarian", 11) && super::turn::raging(t) {
        let key = "relentless-rage";
        let used = hero.sheet.resources_spent.get(key).copied().unwrap_or(0);
        let dc = 10 + 5 * used.min(4);
        let (ok, value) = super::save(w, t, Ability::Con, dc)?;
        if ok {
            hero.sheet.resources_spent.insert(key.into(), used + 1);
            let left = u16::from(level) * 2;
            let text = format!(
                "{} · Неукротимая ярость: {} против СЛ {dc}, остаётся {left} хитов",
                t.name,
                kinds::rolled(ok, value)
            );
            return Ok(Some((left.min(hero.derived.hp_max), text)));
        }
    }
    let key = "relentless-endurance";
    if hero.pool(key) > 0 {
        *hero.sheet.resources_spent.entry(key.into()).or_default() += 1;
        let text = format!("{} · Неукротимость орка: остаётся 1 хит", t.name);
        return Ok(Some((1, text)));
    }
    Ok(None)
}

/// «Неумолимый охотник»: урон не прерывает «Метку охотника».
pub(super) fn unbroken(w: &World, t: &Token, focus: &Concentration) -> bool {
    rules::spell("hunters-mark").is_some_and(|s| s.name == focus.spell)
        && w.hero_on(t).is_some_and(|h| h.system.is("ranger", 13))
}

/// Спасбросок на концентрацию с преимуществом.
pub(super) fn focused(w: &World, t: &Token, focus: &Concentration) -> bool {
    let steady = t.effects.iter().any(|e| {
        let sp = e.spell.as_deref().and_then(rules::spell);
        e.condition == spells::STEADY && sp.is_some_and(|s| s.name == focus.spell)
    });
    steady
        || w.hero_on(t)
            .is_some_and(|h| crate::options::invocation(&h.sheet, "eldritch-mind"))
}

/// Осталось только действие «Всплеска действий».
pub(super) fn surging(w: &World, token: &str) -> bool {
    left(w, token, deeds::SURGE) && !left(w, token, crate::casting::ACTION)
}

/// Умение вдвое уменьшает урон этого вида.
pub(super) fn softens(w: &World, t: &Token, kind: &str) -> bool {
    if kind.is_empty() {
        return false;
    }
    let braced = t.effects.iter().any(|e| {
        let own = e.condition.strip_prefix("hunter-resist:");
        own == Some(kind) || (e.condition == deeds::SUPERIOR && kind != "силов")
    });
    braced
        || auras::ground(w, t).is_some_and(|h| {
            // «Святилище природы» делится сопротивлением «Защиты природы».
            let land = crate::options::picks(&h.sheet, "circle-land");
            let own = match land.first().map(String::as_str) {
                Some("arid") => "огн",
                Some("polar") => "холод",
                Some("temperate") => "электр",
                Some("tropical") => "яд",
                _ => "",
            };
            own == kind
        })
}

/// Начался ход: умения, которые срабатывают сами или спрашивают один раз за бой.
pub(super) fn dawn(
    w: &mut World,
    edits: &mut Changes,
    records: &mut Vec<ChatEntry>,
    pos: (usize, usize),
) -> R {
    auras::sear(w, edits, records, pos)?;
    let t = w.scenes[pos.0].tokens[pos.1].clone();
    let Some(index) = t.character.as_deref().and_then(|id| w.hero_index(id)) else {
        return Ok(());
    };
    let first = w.combat.as_ref().is_some_and(|c| {
        let old = t.system.get::<String>(MUSTER);
        old.as_deref() != Some(c.id.as_str())
    });
    if first {
        muster(w, edits, records, pos, index)?;
        let id = w.combat.as_ref().map(|c| c.id.clone());
        edits.token(w, pos).system.set(MUSTER, id.as_ref());
    }
    let h = w.hero(index);
    if !h.system.sub("champion", 10) || h.derived.hp == 0 {
        return Ok(());
    }
    // «Героический воин»: без вдохновения ход не начинается.
    if !h.sheet.inspiration {
        let mut hero = staged(w, edits, index);
        hero.sheet.inspiration = true;
        edits.stage_hero(w, index, hero, false);
        say(
            w,
            records,
            &t,
            format!("{} · Героический воин: вдохновение", t.name),
        );
    }
    let hp = t.hp().unwrap_or_default();
    if h.system.sub("champion", 18) && hp.current * 2 <= hp.max {
        let n = (5 + modifier(&h, Ability::Con)).max(1) as u16;
        edits.apply_hp(w, pos, HpChange::Heal(n), false, records)?;
        say(w, records, &t, format!("{} · Выживший: +{n} хитов", t.name));
    }
    Ok(())
}

/// В каком бою герой уже получил умения «при броске инициативы».
const MUSTER: &str = "musterFight";

fn staged(w: &World, edits: &Changes, index: usize) -> Character {
    let ready = edits.heroes.get(&index);
    ready.map_or_else(|| w.hero(index), parse_hero)
}

/// Умения «при броске инициативы»: срабатывают в первый ход боя.
fn muster(
    w: &mut World,
    edits: &mut Changes,
    records: &mut Vec<ChatEntry>,
    pos: (usize, usize),
    index: usize,
) -> R {
    let t = w.scenes[pos.0].tokens[pos.1].clone();
    let h = w.hero(index);
    let spent = |id: &str| h.sheet.resources_spent.get(id).copied().unwrap_or(0);
    // Вернуть запас целиком за раз до долгого отдыха — по желанию.
    let whole = [
        (
            "persistent-rage",
            "rage",
            "Постоянная ярость",
            "Вернуть все ярости",
        ),
        (
            "uncanny-metabolism",
            "focus",
            "Необычный метаболизм",
            "Вернуть все очки и подлечиться",
        ),
    ];
    let mut refreshed = false;
    for (id, pool_id, title, label) in whole {
        let answer = consult(|| {
            let me = w.token(&t.id)?;
            if h.pool(id) == 0 || spent(pool_id) == 0 {
                return None;
            }
            let q = Question::new(me, title, "вступает в бой.");
            Some(q.option("yes", label, pool(id, 1)))
        })?;
        if answer.is_none() {
            continue;
        }
        refreshed = true;
        let mut hero = staged(w, edits, index);
        hero.sheet.resources_spent.remove(pool_id);
        hero.derived = hero::derive(&hero.sheet);
        edits.stage_hero(w, index, hero, false);
        if id == "uncanny-metabolism" {
            let level = h.sheet.class_level("monk");
            let die = martial_die(level);
            let n = Formula::parse(&format!("1d{die}+{level}"))?;
            let n = n.roll(&mut w.rng).total as u16;
            edits.apply_hp(w, pos, HpChange::Heal(n), false, records)?;
        }
    }
    // Не меньше стольких единиц к началу боя.
    let floor = [
        (h.system.is("bard", 18), "bardic-inspiration", 2),
        (h.system.is("monk", 15) && !refreshed, "focus", 4),
        (h.system.is("druid", 20), "wild-shape", 1),
    ];
    for (on, id, least) in floor {
        if !on || h.pool(id) >= least {
            continue;
        }
        let mut hero = staged(w, edits, index);
        let back = least - h.pool(id);
        hero.sheet
            .resources_spent
            .insert(id.into(), spent(id).saturating_sub(back));
        hero.derived = hero::derive(&hero.sheet);
        edits.stage_hero(w, index, hero, false);
    }
    Ok(())
}

/// «Везение» полурослика: единица на к20 перебрасывается.
pub(super) fn lucky(w: &mut World, t: &Token, roll: &mut RollResult) -> R {
    if kept(roll) != 1 || !w.hero_on(t).is_some_and(|h| h.sheet.species == "halfling") {
        return Ok(());
    }
    luck(w, roll)
}

/// Перебросить единицу.
fn luck(w: &mut World, roll: &mut RollResult) -> R {
    let mut value = Formula::parse("1d20")?.roll(&mut w.rng).total as u32;
    // С помехой остаётся меньшая из двух костей.
    if let Some(RollTerm::Dice {
        dice,
        keep: Some(keep),
        ..
    }) = roll.terms.first()
        && keep.starts_with("kl")
    {
        let other = dice.iter().find(|d| !d.kept).map_or(20, |d| d.value);
        value = value.min(other);
    }
    set_die(roll, value);
    Ok(())
}
