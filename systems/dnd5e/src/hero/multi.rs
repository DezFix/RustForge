//! Мультикласс (SRD 5.2.1): уровни по классам, требования к характеристикам,
//! общая таблица ячеек и кости хитов разных размеров.

use crate::rules;
use crate::sheet::{Caster, ExtraClass, Growth, HitDice, Sheet, SpellStats};
use crate::srd::{CasterKind, Class};

use super::{Ctx, FULL_SLOTS, MAX_LEVEL, slots};

/// Один класс героя со своим уровнем.
pub struct ClassLevel<'a> {
    pub class: &'a str,
    pub subclass: &'a str,
    pub level: u8,
}

impl Sheet {
    /// Уровень первого класса.
    pub fn first_level(&self) -> u8 {
        let extra: u8 = self.multi.iter().map(|m| m.level).sum();
        self.level.saturating_sub(extra)
    }

    /// Все классы героя, первый — первым.
    pub fn classes(&self) -> impl Iterator<Item = ClassLevel<'_>> {
        std::iter::once(ClassLevel {
            class: &self.class,
            subclass: &self.subclass,
            level: self.first_level(),
        })
        .chain(self.multi.iter().map(|m| ClassLevel {
            class: &m.class,
            subclass: &m.subclass,
            level: m.level,
        }))
    }

    /// Уровень класса; 0 — такого класса у героя нет.
    pub fn class_level(&self, class: &str) -> u8 {
        self.classes()
            .find(|c| c.class == class)
            .map_or(0, |c| c.level)
    }

    /// Заговоры и подготовленные заклинания класса.
    pub fn class_spells(&self, class: &str) -> (&[String], &[String]) {
        match self.multi.iter().find(|m| m.class == class) {
            Some(m) => (&m.cantrips, &m.spells),
            None if class == self.class => (&self.cantrips, &self.spells),
            None => (&[], &[]),
        }
    }

    /// Есть ли класс с этого уровня.
    pub fn is(&self, class: &str, level: u8) -> bool {
        self.class_level(class) >= level.max(1)
    }

    /// Есть ли подкласс с этого уровня класса (не раньше третьего).
    pub fn sub(&self, subclass: &str, level: u8) -> bool {
        self.classes()
            .any(|c| c.subclass == subclass && c.level >= level.max(3))
    }
}

/// Источник черты уровня: «level4» первого класса, «fighter:level4» другого.
pub fn feat_source(sheet: &Sheet, class: &str, what: &str) -> String {
    if class == sheet.class {
        what.to_owned()
    } else {
        format!("{class}:{what}")
    }
}

/// Чего не хватает, чтобы взять класс `new` или уйти из класса `c`.
fn lacks(c: &Class, scores: &[u8; 6]) -> Option<(crate::srd::Ability, u8)> {
    let score = |a: &crate::srd::Ability| scores[a.index()];
    let weak = c.primary.iter().filter(|a| score(a) < 13);
    if c.multiclass.any && weak.clone().count() < c.primary.len() {
        return None;
    }
    let a = weak.max_by_key(|a| score(a))?;
    Some((*a, score(a)))
}

/// Название характеристики вместе с «нужен / нужна / нужно».
fn need(a: crate::srd::Ability) -> String {
    use crate::srd::Ability;
    let word = match a {
        Ability::Int => "нужен",
        Ability::Con => "нужно",
        _ => "нужна",
    };
    format!("{word} {}", rules::ability_name(a.index()))
}

/// Класс в родительном падеже: «для плута».
fn genitive(id: &str) -> &'static str {
    match id {
        "barbarian" => "варвара",
        "bard" => "барда",
        "cleric" => "жреца",
        "druid" => "друида",
        "fighter" => "воина",
        "monk" => "монаха",
        "paladin" => "паладина",
        "ranger" => "следопыта",
        "rogue" => "плута",
        "sorcerer" => "чародея",
        "warlock" => "колдуна",
        _ => "волшебника",
    }
}

/// Какой класс может вырасти: свои — всегда, новый — с 13 в основной
/// характеристике и нового класса, и всех нынешних.
pub(super) fn growth(sheet: &Sheet, scores: &[u8; 6]) -> Vec<Growth> {
    if sheet.level >= MAX_LEVEL || rules::class(&sheet.class).is_none() {
        return Vec::new();
    }
    let own = sheet
        .classes()
        .filter_map(|c| rules::class(c.class).map(|k| (k, c.level + 1)));
    let own: Vec<_> = own.collect();
    let stuck = own.iter().find_map(|(c, _)| {
        lacks(c, scores).map(|(a, n)| format!("для {} {} 13, сейчас {n}", genitive(&c.id), need(a)))
    });
    let fresh = rules::srd()
        .classes
        .iter()
        .filter(|c| own.iter().all(|(o, _)| o.id != c.id))
        .map(|c| {
            let why = lacks(c, scores).map(|(a, n)| format!("{} 13, сейчас {n}", need(a)));
            (c, 1, why.or_else(|| stuck.clone()).unwrap_or_default())
        });
    own.iter()
        .map(|(c, level)| (*c, *level, String::new()))
        .chain(fresh)
        .map(|(c, level, why)| Growth {
            class: c.id.clone(),
            name: c.name.clone(),
            level,
            die: c.hit_die,
            why,
        })
        .collect()
}

/// Кости хитов: одинаковые складываются, разные считаются порознь.
pub fn hit_dice(sheet: &Sheet) -> Vec<HitDice> {
    let mut out: Vec<HitDice> = Vec::new();
    for c in sheet.classes() {
        let Some(k) = rules::class(c.class) else {
            continue;
        };
        match out.iter_mut().find(|d| d.die == k.hit_die) {
            Some(d) => d.max += c.level,
            None => out.push(HitDice {
                die: k.hit_die,
                max: c.level,
                left: 0,
            }),
        }
    }
    for (i, d) in out.iter_mut().enumerate() {
        let used = match i {
            0 => sheet.hp.dice_used,
            _ => {
                let other = sheet.hp.dice_other.get(&d.die.to_string());
                other.copied().unwrap_or(0)
            }
        };
        d.left = d.max.saturating_sub(used);
    }
    out
}

/// Кости хитов строкой: сколько осталось из скольких.
pub(super) fn dice_text(sheet: &Sheet) -> String {
    let dice = hit_dice(sheet).into_iter();
    let each = dice.map(|d| format!("{} из {} к{}", d.left, d.max, d.die));
    each.collect::<Vec<_>>().join(", ")
}

/// СЛ и атака заклинаний строкой; классов несколько — у каждого своя.
pub(super) fn magic_text(casters: &[Caster], stats: Option<&SpellStats>) -> String {
    let one = |dc: u8, attack: i8| format!("СЛ {dc} · атака {attack:+}");
    if casters.len() < 2 {
        return stats.map_or(String::new(), |s| one(s.dc, s.attack));
    }
    let each = casters
        .iter()
        .map(|c| format!("{}: {}", c.name, one(c.dc, c.attack)));
    each.collect::<Vec<_>>().join("; ")
}

/// Потратить кости хитов размера `die`.
pub fn spend_dice(sheet: &mut Sheet, die: u8, count: u8) -> Result<(), String> {
    let dice = hit_dice(sheet);
    let Some(i) = dice.iter().position(|d| d.die == die && d.left >= count) else {
        return Err("Недостаточно костей хитов.".into());
    };
    if i == 0 {
        sheet.hp.dice_used += count;
    } else {
        *sheet.hp.dice_other.entry(die.to_string()).or_default() += count;
    }
    Ok(())
}

/// Самая крупная кость хитов, которая ещё осталась.
pub fn best_die(sheet: &Sheet) -> Option<u8> {
    let left = hit_dice(sheet).into_iter().filter(|d| d.left > 0);
    left.map(|d| d.die).max()
}

/// Ячейки героя: общие, круг ячеек договора и сколько их.
pub(super) fn all_slots(ctx: &Ctx) -> ([u8; 9], u8, u8) {
    let (mut full, mut half, mut classes) = (0, 0, 0);
    let mut own = [0; 9];
    let (mut circle, mut pact) = (0, 0);
    for part in &ctx.parts {
        let Some(c) = &part.class.spellcasting else {
            continue;
        };
        let (table, top) = slots(c.kind, part.level);
        match c.kind {
            CasterKind::Pact => (circle, pact) = (top, table[usize::from(top - 1)]),
            CasterKind::Full => full += part.level,
            CasterKind::Half => half += part.level,
        }
        if c.kind != CasterKind::Pact {
            classes += 1;
            own = table;
        }
    }
    if classes > 1 {
        let total: u8 = full + half.div_ceil(2);
        own = FULL_SLOTS[usize::from(total.clamp(1, 20) - 1)];
    }
    if pact > 0 {
        own[usize::from(circle - 1)] += pact;
    }
    (own, circle, pact)
}

/// Повысить уровень: класс `class` растёт на один и прибавляет хиты.
pub fn level_up(sheet: &mut Sheet, class: &str, gain: u8) -> Result<(), String> {
    if sheet.level >= MAX_LEVEL {
        return Err("Уже 20 уровень.".into());
    }
    if rules::class(&sheet.class).is_none() {
        return Err("Сначала выберите класс.".into());
    }
    if rules::class(class).is_none() {
        return Err("Неизвестный класс.".into());
    }
    sheet.hp_rolls.truncate(usize::from(sheet.level - 1));
    sheet.hp_rolls.push(gain);
    sheet.level += 1;
    if class != sheet.class {
        match sheet.multi.iter_mut().find(|m| m.class == class) {
            Some(m) => m.level += 1,
            None => sheet.multi.push(ExtraClass {
                class: class.into(),
                level: 1,
                ..Default::default()
            }),
        }
    }
    sheet.level_hp = None;
    sheet.level_class.clear();
    Ok(())
}
