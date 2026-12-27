//! Умения при проверках характеристик и бросках с листа: что прибавляется
//! само и чем герой ещё может исправить неудачу.
use super::*;
use crate::sheet::Proficiency;

/// Что умения меняют в броске до костей.
#[derive(Default)]
pub(in crate::play) struct Boons {
    /// Откуда преимущество.
    pub up: Vec<&'static str>,
    /// Откуда помеха.
    pub down: Option<&'static str>,
    pub flat: i32,
    /// Откуда прибавка к навыку.
    pub note: Option<&'static str>,
}

/// Что меняют в проверке заклинания на существе.
pub(in crate::play) fn spelled(t: &Token, roll: &SheetRoll, out: &mut Boons) {
    let ability = match roll {
        SheetRoll::Ability { ability } => *ability,
        SheetRoll::Skill { skill } => skill_ability(*skill),
        SheetRoll::Initiative => Ability::Dex,
        _ => return,
    };
    for m in buffs(t) {
        if m.advantage_checks.contains(&ability) && !out.up.contains(&"заклинание") {
            out.up.push("заклинание");
        }
        if m.hinder_checks.contains(&ability) {
            out.down = out.down.or(Some("заклинание"));
        }
        if let SheetRoll::Skill { skill } = roll
            && let Some(n) = m.skills.get(skill)
        {
            out.flat += i32::from(*n);
            out.note = Some("заклинание");
        }
    }
}

fn skill_ability(skill: Skill) -> Ability {
    let mut all = rules::srd().meta.skills.iter();
    all.find(|s| s.id == skill)
        .map_or(Ability::Str, |s| s.ability)
}

/// «Знание дикости»: в ярости эти навыки варвар проверяет Силой.
const PRIMAL: [Skill; 5] = [
    Skill::Acrobatics,
    Skill::Intimidation,
    Skill::Perception,
    Skill::Stealth,
    Skill::Survival,
];

pub(in crate::play) fn boons(
    w: &World,
    t: Option<&Token>,
    h: &Character,
    roll: &SheetRoll,
) -> Boons {
    let mut out = Boons::default();
    let raging = t.is_some_and(super::super::turn::raging);
    let large = t.is_some_and(|t| has(t, deeds::LARGE));
    let athlete = h.system.sub("champion", 3);
    let strong = |out: &mut Boons| {
        if raging {
            out.up.push("ярость");
        }
        if large {
            out.up.push("большая форма");
        }
    };
    let worn = match t {
        Some(t) => super::super::gear::of(w, t).unwrap_or_default(),
        None => crate::worn::total(&h.sheet),
    };
    match roll {
        SheetRoll::Initiative => {
            if worn.initiative {
                out.up.push("предмет");
            }
            if athlete {
                out.up.push("выдающийся атлет");
            }
            if h.system.is("barbarian", 7) {
                out.up.push("дикий инстинкт");
            }
        }
        SheetRoll::Ability {
            ability: Ability::Str,
        } => strong(&mut out),
        SheetRoll::Skill { skill } => {
            if worn.edges.contains(skill) {
                out.up.push("предмет");
            }
            let noisy = hero::body_armor(&h.sheet).is_some_and(|(_, a)| a.stealth_disadvantage);
            if *skill == Skill::Stealth && noisy && !worn.quiet {
                out.down = Some("доспех шумит");
            }
            let own = skill_ability(*skill);
            if own == Ability::Str {
                strong(&mut out);
            } else if raging && h.system.is("barbarian", 3) && PRIMAL.contains(skill) {
                // Сила вместо родной характеристики.
                out.flat = modifier(h, Ability::Str) - modifier(h, own);
                out.up.push("знание дикости");
            }
            if *skill == Skill::Athletics && athlete {
                out.up.push("выдающийся атлет");
            }
        }
        SheetRoll::Save { ability } => {
            if let Some(t) = t {
                let (up, down) = save::edges(w, t, *ability);
                if up {
                    out.up.push("умение");
                }
                out.down = down.then_some("потрясение");
                out.flat = auras::bonus(w, t);
            }
        }
        _ => {}
    }
    if let Some(t) = t {
        spelled(t, roll, &mut out);
    }
    out
}

/// После костей: удача полурослика, надёжный талант, неукротимая мощь.
pub(in crate::play) fn polish(
    w: &mut World,
    h: &Character,
    what: &SheetRoll,
    roll: &mut RollResult,
) -> R<Option<&'static str>> {
    let test = matches!(
        what,
        SheetRoll::Ability { .. }
            | SheetRoll::Skill { .. }
            | SheetRoll::Save { .. }
            | SheetRoll::Initiative
    );
    if !test {
        return Ok(None);
    }
    let mut note = None;
    if kept(roll) == 1 && h.sheet.species == "halfling" {
        luck(w, roll)?;
        note = Some("удача полурослика");
    }
    if let SheetRoll::Skill { skill } = what {
        let mut lines = h.derived.skills.iter();
        let trained = lines.any(|s| s.skill == *skill && s.prof != Proficiency::None);
        if trained && h.system.is("rogue", 7) && kept(roll) < 10 {
            set_die(roll, 10);
            note = Some("надёжный талант");
        }
    }
    // «Бойкость»: на проверках Харизмы выпавшее меньше 15 считается за 15.
    let charming = match what {
        SheetRoll::Ability { ability } => *ability == Ability::Cha,
        SheetRoll::Skill { skill } => skill_ability(*skill) == Ability::Cha,
        _ => false,
    };
    if charming && let Some(t) = on_scene(w, &h.id) {
        let floor = buffs(&t).map(|m| m.charisma_floor).max().unwrap_or(0);
        if kept(roll) < u32::from(floor) {
            set_die(roll, u32::from(floor));
            note = Some("заклинание");
        }
    }
    let strength = match what {
        SheetRoll::Ability { ability } | SheetRoll::Save { ability } => *ability == Ability::Str,
        SheetRoll::Skill { skill } => skill_ability(*skill) == Ability::Str,
        _ => false,
    };
    let score = i32::from(h.derived.scores[Ability::Str.index()]);
    if strength && h.system.is("barbarian", 18) && roll.total < score {
        roll.total = score;
        note = Some("неукротимая мощь");
    }
    Ok(note)
}

/// Бросок с листа героя: формула, состояния токена и умения. Возвращает итог
/// и подпись для летописи.
pub(in crate::play) fn from_sheet(
    w: &mut World,
    h: &Character,
    what: &SheetRoll,
) -> R<(RollResult, String)> {
    let (mut formula, mut label) = hero::sheet_formula(&h.sheet, &h.derived, what)?;
    let token = on_scene(w, &h.id);
    let boons = boons(w, token.as_ref(), h, what);
    let changed = match &token {
        Some(t) => sheet_edges(t, &boons, what, &formula),
        None => formula
            .strip_prefix("1d20")
            .filter(|_| !boons.up.is_empty() || boons.down.is_some())
            .map(|rest| {
                let dice = d20(!boons.up.is_empty(), boons.down.is_some());
                let mut why = boons.up.clone();
                why.extend(boons.down);
                (format!("{dice}{rest}"), why.join(", "))
            }),
    };
    if let Some((adjusted, reason)) = changed {
        formula = adjusted;
        label.push_str(&format!(" · {reason}"));
    }
    let mut roll = Formula::parse(&formula)?.roll(&mut w.rng);
    if let Some(note) = polish(w, h, what, &mut roll)? {
        label.push_str(&format!(" · {note}"));
    }
    Ok((roll, label))
}

/// Токен героя на сценах игроков; из нескольких — видимый.
pub(in crate::play) fn on_scene(w: &World, hero: &str) -> Option<Token> {
    let tokens = w.watched_scenes().flat_map(|sd| &sd.tokens);
    tokens
        .filter(|t| t.character.as_deref() == Some(hero))
        .min_by_key(|t| t.hidden)
        .cloned()
}

/// Чем исправить неудачу: id, подпись, цена сразу.
pub(in crate::play) type Fix = (String, String, Vec<Price>);

/// Умения, которые тратятся, только если помогли: id и запас.
const ON_SUCCESS: [(&str, &str); 2] = [
    ("tactical-mind", "second-wind"),
    ("peerless", "bardic-inspiration"),
];

/// Запас, который спишут при успехе с этим умением.
pub(in crate::play) fn owed(id: &str) -> Option<Price> {
    let mut all = ON_SUCCESS.iter();
    all.find(|(i, _)| *i == id).map(|(_, p)| Price::Pool {
        id: (*p).into(),
        n: 1,
    })
}

/// Что герой может добавить к неудачной проверке или спасброску, которому не
/// хватило `gap`.
pub(in crate::play) fn fixes(
    me: Option<&Token>,
    h: &Character,
    save: bool,
    gap: i32,
    used: &[String],
) -> Vec<Fix> {
    let mut out: Vec<Fix> = Vec::new();
    let fresh = |id: &str| !used.iter().any(|u| u.split(':').next() == Some(id));
    let mut add = |id: &str, label: String, price: Vec<Price>| out.push((id.into(), label, price));
    if save {
        let left = h.pool("indomitable");
        if fresh("indomitable") && left > 0 {
            let level = h.sheet.class_level("fighter");
            let label = format!("Упорный: перебросить с бонусом +{level} · осталось {left}");
            add("indomitable", label, pool("indomitable", 1));
        }
        if fresh("survivor") && h.system.is("monk", 14) && h.pool("focus") > 0 {
            let label = "Дисциплинированный выживший: перебросить · 1 очко";
            add("survivor", label.into(), pool("focus", 1));
        }
    } else {
        let left = h.pool("second-wind");
        if fresh("tactical-mind") && h.system.is("fighter", 2) && left > 0 && gap <= 10 {
            let label = format!("Тактический ум: +1к10 · второе дыхание, если поможет ({left})");
            add("tactical-mind", label, Vec::new());
        }
        let die = bardic_die(h.sheet.class_level("bard"));
        if fresh("peerless")
            && h.system.sub("lore", 14)
            && h.pool("bardic-inspiration") > 0
            && gap <= i32::from(die)
        {
            let label = format!("Непревзойдённое мастерство: +1к{die}");
            add("peerless", label, Vec::new());
        }
    }
    if let Some((id, die)) = me.and_then(inspired).filter(|(_, d)| gap <= i32::from(*d))
        && fresh("bardic")
    {
        let label = format!("Бардовское вдохновение: +1к{die}");
        add(&format!("bardic:{die}"), label, drop_effect(&id));
    }
    if fresh("dark-luck") && gap <= 10 && h.pool("dark-luck") > 0 {
        add(
            "dark-luck",
            "Удача тёмного: +1к10".into(),
            pool("dark-luck", 1),
        );
    }
    if fresh("fate") && gap <= 8 && h.pool("boon-of-fate") > 0 {
        add("fate", "Дар судьбы: +2к4".into(), pool("boon-of-fate", 1));
    }
    if fresh("luck") && h.pool("stroke-of-luck") > 0 {
        add(
            "luck",
            "Удача: на к20 — 20".into(),
            pool("stroke-of-luck", 1),
        );
    }
    out
}

/// Применить выбранное из [`fixes`] к броску.
pub(in crate::play) fn mend(w: &mut World, h: &Character, id: &str, roll: &mut RollResult) -> R {
    let dice = match id {
        "indomitable" | "survivor" => {
            let value = Formula::parse("1d20")?.roll(&mut w.rng).total as u32;
            set_die(roll, value);
            if id == "indomitable" {
                add_flat(roll, i32::from(h.sheet.class_level("fighter")));
            }
            return Ok(());
        }
        "luck" => {
            set_die(roll, 20);
            return Ok(());
        }
        "tactical-mind" | "dark-luck" => "1d10".to_owned(),
        "peerless" => format!("1d{}", bardic_die(h.sheet.class_level("bard"))),
        "fate" => "2d4".into(),
        other => {
            let (_, die) = other.split_once(':').ok_or("Нет такого умения.")?;
            format!("1d{die}")
        }
    };
    let n = Formula::parse(&dice)?.roll(&mut w.rng).total;
    add_flat(roll, n);
    Ok(())
}

/// Проверка навыка в бою против известной сложности: после неудачи герой
/// решает карточкой. Третье — что списать, раз умения помогли.
pub(in crate::play::battle) fn against(
    w: &mut World,
    t: &Token,
    skill: Skill,
    dc: i32,
) -> R<(i32, &'static str, Vec<Price>)> {
    let (mut roll, note) = check_roll(w, t, skill)?;
    let mut used: Vec<String> = Vec::new();
    while roll.total < dc {
        let gap = dc - roll.total;
        let answer = consult(|| {
            let me = w.token(&t.id)?;
            let h = w.hero_on(me).filter(|_| beast_form(me).is_none())?;
            let name = rules::skill_name(skill);
            let text = format!("проверка «{name}»: {} — не хватило.", roll.total);
            let mut q = Question::new(me, "Неудача", text);
            q.pass = "Принять неудачу".into();
            q.options = fixes(Some(me), &h, false, gap, &used);
            Some(q)
        })?;
        let Some(id) = answer else { break };
        let Some(h) = w.hero_on(t) else { break };
        mend(w, &h, &id, &mut roll)?;
        used.push(id);
    }
    if roll.total < dc {
        used.clear();
    }
    Ok((
        roll.total,
        note,
        used.iter().filter_map(|id| owed(id)).collect(),
    ))
}

/// Списать цену помогших умений вместе с действием.
pub(in crate::play::battle) fn settle(
    w: &World,
    edits: &mut Changes,
    token: &str,
    price: &[Price],
) -> R {
    for p in price {
        super::super::resist::charge(w, edits, &mut Vec::new(), token, p)?;
    }
    Ok(())
}

/// Списать цену с листа героя: его токена на сцене может и не быть.
pub(in crate::play) fn pay(
    w: &World,
    edits: &mut Changes,
    h: &Character,
    token: Option<&Token>,
    price: &[Price],
) -> R {
    let index = w.hero_index(&h.id).ok_or("Выберите героя.")?;
    for p in price {
        match (p, token) {
            (Price::Pool { id, n }, _) => {
                let mut hero = staged(w, edits, index);
                for _ in 0..*n {
                    super::super::turn::spend_pool(&mut hero, id)?;
                }
                hero.derived = hero::derive(&hero.sheet);
                edits.stage_hero(w, index, hero, false);
            }
            (_, Some(t)) => super::super::resist::charge(w, edits, &mut Vec::new(), &t.id, p)?,
            _ => {}
        }
    }
    Ok(())
}

/// Формула инициативы с состояниями токена и умениями героя.
pub(crate) fn initiative(w: &World, t: &Token, plain: &str) -> String {
    let hero = w.hero_on(t);
    let what = SheetRoll::Initiative;
    let boons = hero
        .as_ref()
        .map(|h| boons(w, Some(t), h, &what))
        .unwrap_or_default();
    let formula = sheet_edges(t, &boons, &what, plain).map_or(plain.into(), |(f, _)| f);
    // Полурослик перебрасывает единицу на к20.
    match hero.filter(|h| h.sheet.species == "halfling") {
        Some(_) => formula.replacen("d20", "d20r1", 1),
        None => formula,
    }
}
