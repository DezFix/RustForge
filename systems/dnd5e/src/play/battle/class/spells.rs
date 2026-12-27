//! Умения заклинателей (SRD 5.2.1): метамагия, воплощение, жрец Жизни, могучие
//! заговоры. Всё, что меняет одно сотворение, собрано в [`Arts`] и живёт, пока
//! заклинание разрешается.
use super::*;
use crate::deeds::{ELEMENTS, meta_cost};
use crate::srd::{School, Spell};
use std::cell::RefCell;

/// «Врождённое чародейство».
pub(in crate::play::battle) const INNATE: &str = "innate-sorcery";
/// «Перегрузка» следующего заклинания.
pub(super) const OVERCHANNEL: &str = "overchannel";
/// Продлённая концентрация: спасброски на неё с преимуществом.
pub(in crate::play::battle) const STEADY: &str = "steady-focus";
/// Метамагия, включённая на следующее заклинание: `meta:<вариант>`.
pub(super) const META: &str = "meta";
/// Что случится с заклинателем, когда действие сохранится.
const AFTER: &str = "after:";

#[derive(Default)]
struct Arts {
    caster: String,
    /// К каждому броску урона.
    each: i32,
    /// К одному броску урона и к урону какого вида; пусто — к любому.
    once: Vec<(i32, String)>,
    /// Заговор ранит вполовину и при промахе, и при успешном спасброске.
    potent: bool,
    /// Урон — наибольший без броска.
    full: bool,
    /// Сколько костей урона можно перебросить «Усиленным заклинанием».
    empower: u8,
    /// Сколько союзников область ещё пощадит.
    spare: u8,
    /// Одна цель спасается с помехой.
    heighten: bool,
    /// Вид урона «Преобразованного заклинания»: с чего и на что.
    transmute: Option<String>,
    /// Прибавка к лечению каждого и лечение без броска.
    mend: i32,
    mend_full: bool,
    /// «Благословенный целитель»: сколько вернётся самому.
    healer: i32,
}

thread_local! {
    static ARTS: RefCell<Option<Arts>> = const { RefCell::new(None) };
}

/// Заклинание разрешается, пока жив этот страж.
pub(in crate::play::battle) struct Casting(());

impl Drop for Casting {
    fn drop(&mut self) {
        ARTS.with(|a| *a.borrow_mut() = None);
    }
}

fn arts<T>(read: impl FnOnce(&mut Arts) -> T) -> Option<T> {
    ARTS.with(|a| a.borrow_mut().as_mut().map(read))
}

pub(super) fn meta(t: &Token, id: &str) -> bool {
    t.effects.iter().any(|e| {
        let mut parts = e.condition.split(':');
        parts.next() == Some(META) && parts.next() == Some(id)
    })
}

/// Собрать умения, которые действуют на это сотворение.
pub(in crate::play::battle) fn begin(
    caster: &Token,
    h: &Character,
    sp: &Spell,
    slot: Option<u8>,
) -> Casting {
    if crate::own::is(&sp.id) {
        ARTS.with(|a| *a.borrow_mut() = None);
        return Casting(());
    }
    let own =
        |class: &str| h.system.casts_as(&sp.id, class) && sp.classes.iter().any(|c| c == class);
    let cantrip = sp.level == 0;
    let circle = slot.unwrap_or(sp.level);
    let cha = modifier(h, Ability::Cha);
    let wis = modifier(h, Ability::Wis);
    let int = modifier(h, Ability::Int);
    let mut a = Arts {
        caster: caster.id.clone(),
        ..Default::default()
    };
    let strong = h.system.picked("blessed-strikes", "potent-spellcasting") && own("cleric")
        || h.system.picked("elemental-fury", "potent-spellcasting") && own("druid");
    if cantrip && strong {
        a.each += wis;
    }
    if sp.id == "eldritch-blast" && crate::options::invocation(&h.sheet, "agonizing-blast") {
        a.each += cha;
    }
    let evoker = h.system.sub("evoker", 3) && own("wizard");
    let evocation = sp.school == School::Evocation;
    a.potent = evoker && cantrip;
    if evoker && evocation {
        if h.system.is("wizard", 6) {
            a.spare += 1 + circle;
        }
        if h.system.is("wizard", 10) {
            a.once.push((int, String::new()));
        }
    }
    a.full = has(caster, OVERCHANNEL) && own("wizard") && (1..=5).contains(&circle);
    if h.system.sub("draconic", 6) {
        let element = crate::options::picks(&h.sheet, "elemental-affinity");
        if let Some(kind) = element.first().map(|id| element_kind(id)) {
            a.once.push((cha, kind.into()));
        }
    }
    if h.system.picked("metamagic", "empowered") {
        a.empower = cha.max(1) as u8;
    }
    if meta(caster, "careful") {
        a.spare += cha.max(1) as u8;
    }
    a.heighten = meta(caster, "heightened");
    a.transmute = chosen(caster, "meta:transmuted").map(str::to_owned);
    if h.system.sub("life", 3) && slot.is_some() {
        a.mend = 2 + i32::from(circle);
        a.healer = i32::from(h.system.is("cleric", 6)) * (2 + i32::from(circle));
    }
    a.mend_full = h.system.sub("life", 17);
    ARTS.with(|cell| *cell.borrow_mut() = Some(a));
    Casting(())
}

/// Вид урона по id стихии из выбора героя.
pub(super) fn element_kind(id: &str) -> &'static str {
    match id {
        "acid" => "кислот",
        "cold" => "холод",
        "fire" => "огн",
        "lightning" => "электр",
        "poison" => "яд",
        _ => "зву",
    }
}

/// СЛ заклинаний с «Врождённым чародейством».
pub(in crate::play::battle) fn dc(t: &Token, h: &Character, spell: &str) -> u8 {
    let base = h.system.stats(spell).map_or(10, |s| s.dc);
    base + u8::from(has(t, INNATE) && h.system.casts_as(spell, "sorcerer"))
}

/// Вид урона после «Преобразованного заклинания».
pub(in crate::play::battle) fn kind(own: &str) -> String {
    let word = damage_kind(&own.to_lowercase());
    let elemental = ELEMENTS.iter().any(|(k, _)| *k == word);
    arts(|a| a.transmute.clone())
        .flatten()
        .filter(|_| elemental)
        .unwrap_or_else(|| own.to_owned())
}

/// Бросок урона заклинания со всеми умениями. `critical` удваивает кости.
pub(in crate::play::battle) fn damage(
    w: &mut World,
    formula: &str,
    kind: &str,
    critical: bool,
) -> R<RollResult> {
    let mut formula = formula.to_owned();
    if critical {
        formula = doubled(&formula);
    }
    let word = damage_kind(&kind.to_lowercase());
    let (full, extra, empower, caster) = arts(|a| {
        let mut extra = a.each;
        a.once.retain(|(n, only)| {
            let fits = only.is_empty() || only == word;
            if fits {
                extra += n;
            }
            !fits
        });
        (a.full, extra, a.empower, a.caster.clone())
    })
    .unwrap_or_default();
    plus(&mut formula, extra);
    let parsed = Formula::parse(&formula)?;
    let mut roll = parsed.roll(&mut w.rng);
    if full {
        for term in &mut roll.terms {
            let RollTerm::Dice { dice, subtotal, .. } = term else {
                continue;
            };
            *subtotal = 0;
            for d in dice.iter_mut() {
                d.value = faces(&formula);
                *subtotal += d.value as i32;
            }
        }
        roll.total = parsed.max();
        return Ok(roll);
    }
    if empower > 0 {
        empowered(w, &caster, &mut roll, &formula, empower)?;
    }
    Ok(roll)
}

/// «8d6+3» → «16d6+3».
fn doubled(formula: &str) -> String {
    let mut out = String::new();
    let mut digits = String::new();
    for c in formula.chars() {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        if c == 'd' {
            out.push_str(&(digits.parse::<u32>().unwrap_or(1) * 2).to_string());
        } else {
            out.push_str(&digits);
        }
        digits.clear();
        out.push(c);
    }
    out + &digits
}

/// Сколько граней у первой кости формулы.
fn faces(formula: &str) -> u32 {
    let tail = formula.split_once('d').map_or("", |(_, t)| t);
    let n: String = tail.chars().take_while(char::is_ascii_digit).collect();
    n.parse().unwrap_or(6)
}

/// «Усиленное заклинание»: перебросить низкие кости, если игрок согласен.
fn empowered(w: &mut World, caster: &str, roll: &mut RollResult, formula: &str, limit: u8) -> R {
    let sides = faces(formula);
    let low = |v: u32| v * 2 <= sides;
    let count = roll
        .terms
        .iter()
        .filter_map(|t| match t {
            RollTerm::Dice { dice, .. } => Some(dice.iter().filter(|d| d.kept && low(d.value))),
            RollTerm::Flat { .. } => None,
        })
        .flatten()
        .count()
        .min(usize::from(limit));
    let answer = consult(|| {
        let me = w.token(caster)?;
        let h = w.hero_on(me)?;
        if count == 0 || h.pool("sorcery") == 0 || done(w, me, HUSH) {
            return None;
        }
        let text = format!("наносит заклинанием {} урона.", roll.total);
        let mut q = Question::new(me, "Усиленное заклинание", text);
        q.pass = "Оставить".into();
        let label = format!("Перебросить низкие кости: {count} · 1 очко");
        Some(q.option("empowered", label, pool("sorcery", 1)))
    })?;
    if answer.is_none() {
        return Ok(());
    }
    let mut left = count;
    let die = Formula::parse(&format!("1d{sides}"))?;
    for term in &mut roll.terms {
        let RollTerm::Dice { dice, subtotal, .. } = term else {
            continue;
        };
        let mut order: Vec<usize> = (0..dice.len()).filter(|&i| low(dice[i].value)).collect();
        order.sort_by_key(|&i| dice[i].value);
        for i in order.into_iter().take(left) {
            let value = die.roll(&mut w.rng).total as u32;
            let change = value as i32 - dice[i].value as i32;
            dice[i].value = value;
            *subtotal += change;
            roll.total += change;
            left -= 1;
        }
    }
    Ok(())
}

/// Заговор мощного воплощения: половина урона и без попадания.
pub(in crate::play::battle) fn potent() -> bool {
    arts(|a| a.potent).unwrap_or(false)
}

/// «Лепка заклинаний», «Аккуратное заклинание»: союзник в области невредим.
pub(in crate::play::battle) fn spares(w: &World, t: &Token) -> bool {
    arts(|a| {
        let friend = w
            .token(&a.caster)
            .is_some_and(|c| ability::players_side(c) == ability::players_side(t));
        let ok = friend && a.spare > 0;
        a.spare -= u8::from(ok);
        ok
    })
    .unwrap_or(false)
}

/// «Повышенное заклинание»: первая цель спасается с помехой.
pub(in crate::play::battle) fn heightened(t: &Token) -> bool {
    arts(|a| a.caster != t.id && std::mem::take(&mut a.heighten)).unwrap_or(false)
}

/// Лечение заклинанием: прибавка «Ученика жизни» цели.
pub(in crate::play::battle) fn mend(
    w: &World,
    edits: &mut Changes,
    t: &Token,
    rolled: i32,
    max: i32,
) -> u16 {
    let Some((full, add, healer, caster)) =
        arts(|a| (a.mend_full, a.mend, a.healer, a.caster.clone()))
    else {
        return rolled.clamp(0, i32::from(u16::MAX)) as u16;
    };
    // Самому целителю — раз за заклинание и только за чужое лечение.
    if healer > 0
        && caster != t.id
        && let Some(me) = w.find_token(&caster)
    {
        arts(|a| a.healer = 0);
        later(edits.token(w, me), "heal", healer);
    }
    let base = if full { max } else { rolled };
    (base + add).clamp(0, i32::from(u16::MAX)) as u16
}

/// Отложить последствие для самого заклинателя до сохранения действия.
fn later(t: &mut Token, what: &str, n: i32) {
    if n > 0 {
        let id = t.id.clone();
        t.effects
            .push(effect(&format!("{AFTER}{what}:{n}"), &id, u32::MAX, ""));
    }
}

/// Дальность с «Далёким заклинанием» и воззваниями.
pub(in crate::play::battle) fn reach(t: &Token, h: &Character, sp: &Spell, feet: u16) -> u16 {
    let mut feet = feet;
    if sp.id == "eldritch-blast" && crate::options::invocation(&h.sheet, "eldritch-spear") {
        feet += 30 * u16::from(h.sheet.class_level("warlock"));
    }
    let wide = h.system.is("druid", 15) && h.system.picked("elemental-fury", "potent-spellcasting");
    if sp.level == 0 && wide && feet >= 10 && h.system.casts_as(&sp.id, "druid") {
        feet += 300;
    }
    if !meta(t, "distant") {
        feet
    } else if feet <= 5 {
        30
    } else {
        feet.saturating_mul(2)
    }
}

/// Без слов и жестов: ни «Тишина», ни «Контрзаклинание» не мешают.
pub(in crate::play::battle) fn subtle(t: &Token) -> bool {
    meta(t, "subtle")
}

/// Во сколько раз дольше держится заклинание.
pub(in crate::play::battle) fn longer(t: &Token) -> u32 {
    if meta(t, "extended") { 2 } else { 1 }
}

/// Круг для числа целей: «Удвоенное заклинание» считает на один выше.
pub(in crate::play::battle) fn aimed_circle(t: &Token, spell: &str, circle: u8) -> u8 {
    circle + u8::from(meta(t, "twinned") && !DARTS.contains(&spell))
}

/// Здесь с кругом растёт число снарядов, а не целей: удваивать нечего.
const DARTS: [&str; 2] = ["magic-missile", "scorching-ray"];

/// Меняет ли вариант метамагии это заклинание: лишнее не тратится.
fn fits(id: &str, sp: &Spell, circle: u8, level: u8) -> bool {
    let long = ["минут", "час", "дн"]
        .iter()
        .any(|w| sp.duration.contains(w));
    match id {
        "quickened" => crate::casting::spell_cost(sp) == crate::casting::ACTION,
        "distant" => sp.range.contains("фт") || sp.range == "Касание",
        "careful" | "heightened" => sp.save.is_some(),
        "extended" => long,
        "transmuted" => {
            let kind = damage_kind(crate::casting::damage_type(&sp.id));
            sp.damage.is_some() && ELEMENTS.iter().any(|(k, _)| *k == kind)
        }
        "twinned" => {
            let most = |c| crate::casting::group_limit(&sp.id, c, level);
            !DARTS.contains(&sp.id.as_str()) && most(circle + 1) > most(circle)
        }
        _ => true,
    }
}

/// Чем платит сотворение: «Ускоренное заклинание» — бонусным действием.
pub(in crate::play::battle) fn cost(w: &World, source: &str, sp: &Spell) -> R<&'static str> {
    let own = crate::casting::spell_cost(sp);
    let Some(t) = w.token(source).filter(|t| meta(t, "quickened")) else {
        return Ok(own);
    };
    if own != crate::casting::ACTION {
        return Ok(own);
    }
    let hero = t.character.as_deref().unwrap_or_default();
    check_slot_turn(w, hero, Some(1))?;
    Ok(crate::casting::BONUS)
}

/// Заклинание сотворено: списать метамагию и перегрузку.
pub(in crate::play::battle) fn settle(
    w: &World,
    edits: &mut Changes,
    caster: &Token,
    sp: &Spell,
    slot: Option<u8>,
) {
    let (Some(pos), Some(h)) = (w.find_token(&caster.id), w.hero_on(caster)) else {
        return;
    };
    let circle = slot.unwrap_or(sp.level);
    let level = h.sheet.level;
    let used = |e: &TimedEffect| {
        let id = e.condition.strip_prefix("meta:")?;
        let id = id.split(':').next().unwrap_or(id);
        fits(id, sp, circle, level).then(|| id.to_owned())
    };
    let ids: Vec<String> = caster.effects.iter().filter_map(used).collect();
    let mut costs: Vec<u8> = ids.iter().map(|id| meta_cost(id)).collect();
    if !costs.is_empty() {
        // «Тайный апофеоз»: раз в ход один вариант бесплатно.
        costs.sort_unstable();
        if h.system.is("sorcerer", 20) && has(caster, INNATE) && !done(w, caster, "apotheosis") {
            costs.pop();
            mark(w, edits.token(w, pos), "apotheosis");
        }
        let total: u8 = costs.iter().sum();
        if let Some(index) = w.hero_index(&h.id) {
            let mut hero = edits
                .heroes
                .get(&index)
                .map_or_else(|| w.hero(index), parse_hero);
            *hero
                .sheet
                .resources_spent
                .entry("sorcery".into())
                .or_default() += total;
            // После ускоренного заклинания ячейку в этот ход не потратить.
            if ids.iter().any(|id| id == "quickened")
                && let Some(combat) = &w.combat
            {
                let spent = &mut hero.sheet.resources_spent;
                spent.insert(slot_turn_key(combat), 1);
            }
            hero.derived = hero::derive(&hero.sheet);
            edits.stage_hero(w, index, hero, false);
        }
        let long = meta(caster, "extended") && sp.concentration;
        let me = edits.token(w, pos);
        me.effects.retain(|e| used(e).is_none());
        if long {
            let id = me.id.clone();
            let mut steady = effect(STEADY, &id, u32::MAX, "");
            steady.spell = Some(sp.id.clone());
            lay(me, steady);
        }
    }
    let strong = has(caster, OVERCHANNEL)
        && (1..=5).contains(&circle)
        && h.system.casts_as(&sp.id, "wizard");
    if strong && let Some(index) = w.hero_index(&h.id) {
        let mut hero = edits
            .heroes
            .get(&index)
            .map_or_else(|| w.hero(index), parse_hero);
        let used = hero
            .sheet
            .resources_spent
            .entry(OVERCHANNEL.into())
            .or_default();
        *used += 1;
        // Первый раз после долгого отдыха — без вреда, дальше 2к12 за круг,
        // 3к12, 4к12…
        let dice = i32::from(if *used > 1 { *used } else { 0 }) * i32::from(circle);
        hero.derived = hero::derive(&hero.sheet);
        edits.stage_hero(w, index, hero, false);
        let me = edits.token(w, pos);
        lift(me, OVERCHANNEL);
        later(me, "burn", dice);
    }
    // «Могучие заговоры» жреца с 14 уровня: временные хиты.
    if sp.level == 0
        && sp.damage.is_some()
        && h.system.is("cleric", 14)
        && h.system.picked("blessed-strikes", "potent-spellcasting")
        && h.system.casts_as(&sp.id, "cleric")
    {
        later(edits.token(w, pos), "temp", 2 * modifier(&h, Ability::Wis));
    }
}

/// Последствия для заклинателя: «Благословенный целитель», отдача перегрузки.
pub(super) fn aftermath(w: &mut World, edits: &mut Changes, reports: &mut Vec<ChatEntry>) -> R {
    let due: Vec<_> = edits
        .tokens
        .iter()
        .flat_map(|(pos, t)| {
            let list = t.effects.iter();
            list.filter_map(|e| Some((*pos, e.condition.strip_prefix(AFTER)?.to_owned())))
        })
        .collect();
    for (pos, what) in due {
        let t = edits.token(w, pos);
        t.effects.retain(|e| !e.condition.starts_with(AFTER));
        let t = t.clone();
        let (kind, n) = what.split_once(':').unwrap_or_default();
        let n: u16 = n.parse().unwrap_or(0);
        match kind {
            "heal" => {
                edits.apply_hp(w, pos, HpChange::Heal(n), false, reports)?;
                let text = format!("{} · Благословенный целитель: +{n} хитов", t.name);
                say(w, reports, &t, text);
            }
            "temp" => {
                if t.hp().is_some_and(|hp| hp.temp < n) {
                    edits.apply_hp(w, pos, HpChange::SetTemp(n), false, reports)?;
                }
            }
            _ => {
                // Этот урон не ослабляет ни сопротивление, ни иммунитет.
                let n = Formula::parse(&format!("{n}d12"))?.roll(&mut w.rng).total as u16;
                edits.apply_hp(w, pos, HpChange::Damage(n), false, reports)?;
                let text = format!("{} · Перегрузка: {n} урона некротической энергией", t.name);
                say(w, reports, &t, text);
            }
        }
    }
    Ok(())
}

/// Слово силы на одну цель: исцелить или убить.
pub(in crate::play::battle) fn power_word(
    w: &mut World,
    edits: &mut Changes,
    reports: &mut Vec<ChatEntry>,
    pos: (usize, usize),
    spell: &str,
) -> R<String> {
    let t = w.scenes[pos.0].tokens[pos.1].clone();
    let hp = t
        .hp()
        .filter(|hp| hp.max > 0)
        .ok_or("У цели не заданы хиты.")?;
    if spell == "power-word-heal" {
        edits.apply_hp(w, pos, HpChange::Heal(hp.max), false, reports)?;
        let t = edits.token(w, pos);
        let cures = ["charmed", "frightened", "paralyzed", "poisoned", "stunned"];
        t.conditions.retain(|id| !cures.contains(&id.as_str()));
        t.effects.retain(|e| !cures.contains(&e.condition.as_str()));
        return Ok("полное исцеление".into());
    }
    if hp.current <= 100 {
        kinds::slay(w, edits, pos);
        return Ok("смерть".into());
    }
    let n = Formula::parse("12d12")?.roll(&mut w.rng).total as u16;
    let n = adjust_damage(w, &t, n, "псих");
    edits.apply_hp(w, pos, HpChange::Damage(n), false, reports)?;
    Ok(format!("{n} урона психической энергией"))
}

/// «Слова творения»: кого ещё накроет слово силы — в 10 футах от первой цели.
pub(in crate::play::battle) fn second_word(
    w: &World,
    caster: &Token,
    goal: &Token,
    spell: &str,
) -> R<Option<String>> {
    if spell == "spare-the-dying" {
        return Ok(None);
    }
    consult(|| {
        let me = w.token(&caster.id)?;
        w.hero_on(me).filter(|h| h.system.is("bard", 20))?;
        let (si, _) = w.find_token(&goal.id)?;
        let sd = &w.scenes[si];
        let friendly = spell == "power-word-heal";
        let side = ability::players_side(me);
        let mut q = Question::new(me, "Слова творения", "может выбрать вторую цель рядом.");
        q.pass = "Без второй цели".into();
        for t in &sd.tokens {
            let fits = t.id != goal.id
                && (ability::players_side(t) == side) == friendly
                && t.hp()
                    .is_some_and(|hp| hp.max > 0 && (friendly || hp.current > 0))
                && within(&sd.scene.grid, goal, t, 10)
                && (!side || w.player_sees(&t.id));
            if fits {
                q = q.option(&t.id, t.name.clone(), Vec::new());
            }
        }
        Some(q)
    })
}
