//! Выбор внутри умений класса (SRD 5.2.1): метамагия, воззвания, божественный
//! порядок, добыча охотника. Здесь же заклинания, которые умения держат
//! подготовленными всегда, и те, что творятся без ячейки. Списки лежат в
//! `content/srd/options.json`, те же данные читает интерфейс.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::rules;
use crate::sheet::Sheet;
use crate::srd::Spell;

/// Один вариант: «Ускоренное заклинание».
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct FeatureOption {
    pub id: String,
    pub name: String,
    pub text: String,
    /// С какого уровня класса доступен; 0 — сразу.
    #[serde(default)]
    pub level: u8,
    /// Другой вариант этой же группы, без которого этот недоступен.
    #[serde(default)]
    pub needs: String,
}

/// Вместо готовых вариантов — заклинания: книга теней, арканум.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct SpellChoice {
    /// Списки классов; пусто — любые.
    pub classes: Vec<String>,
    pub min: u8,
    pub max: u8,
    #[serde(default)]
    pub ritual: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct OptionCount {
    pub level: u8,
    /// Сколько всего выбрано с этого уровня.
    pub count: u8,
}

/// Группа вариантов одного умения.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct OptionGroup {
    pub id: String,
    pub class: String,
    pub subclass: String,
    pub name: String,
    #[serde(default)]
    pub hint: String,
    /// «группа:вариант», без которого этой группы нет.
    #[serde(default)]
    pub needs: String,
    pub picks: Vec<OptionCount>,
    /// Когда один прежний выбор можно заменить: `level` — с новым уровнем,
    /// `rest` — после любого отдыха, `long` — после долгого; пусто — никогда.
    #[serde(default)]
    pub swap: String,
    #[serde(default)]
    pub spells: Option<SpellChoice>,
    pub options: Vec<FeatureOption>,
}

/// Заклинания, подготовленные умением.
#[derive(Debug, Clone, PartialEq, Deserialize)]
struct Always {
    class: String,
    subclass: String,
    /// «вид:наследие» — от вида, а не от класса.
    lineage: String,
    level: u8,
    needs: String,
    /// Без ячейки: `will` — сколько угодно, `day` — по счётчику.
    free: String,
    spells: Vec<String>,
}

#[derive(Deserialize)]
struct File {
    groups: Vec<OptionGroup>,
    always: Vec<Always>,
}

fn file() -> &'static File {
    static FILE: OnceLock<File> = OnceLock::new();
    FILE.get_or_init(|| {
        serde_json::from_str(include_str!("../content/srd/options.json"))
            .unwrap_or_else(|e| panic!("content/srd/options.json: {e}"))
    })
}

pub fn groups() -> &'static [OptionGroup] {
    &file().groups
}

/// Выбран ли вариант `option` в группе `group`.
pub fn picked(s: &Sheet, group: &str, option: &str) -> bool {
    let Some(g) = groups().iter().find(|g| g.id == group) else {
        return false;
    };
    count(s, g) > 0 && picks(s, group).iter().any(|o| o == option)
}

/// Что выбрано в группе.
pub fn picks<'a>(s: &'a Sheet, group: &str) -> &'a [String] {
    s.options.get(group).map_or(&[], Vec::as_slice)
}

/// «Дьявольское зрение»: насколько видит в темноте, футы.
pub const DEVILS_SIGHT: u16 = 120;

/// Воззвание колдуна.
pub fn invocation(s: &Sheet, id: &str) -> bool {
    picked(s, "invocations", id)
}

fn met(s: &Sheet, needs: &str) -> bool {
    needs
        .split_once(':')
        .is_none_or(|(group, option)| picked(s, group, option))
}

/// Уровень класса с этим подклассом (пустой — с любым); 0 — такого нет.
fn level(s: &Sheet, class: &str, subclass: &str) -> u8 {
    s.classes()
        .filter(|c| c.class == class && (subclass.is_empty() || c.subclass == subclass))
        .map(|c| c.level)
        .max()
        .unwrap_or(0)
}

/// Сколько вариантов положено герою в группе сейчас.
pub fn count(s: &Sheet, g: &OptionGroup) -> usize {
    let level = level(s, &g.class, &g.subclass);
    if level == 0 || !met(s, &g.needs) {
        return 0;
    }
    g.picks
        .iter()
        .filter(|p| p.level <= level)
        .map(|p| usize::from(p.count))
        .max()
        .unwrap_or(0)
}

/// Самый высокий круг, на который у героя есть ячейки.
fn top_circle(s: &Sheet, class: &str) -> u8 {
    crate::hero::Ctx::new(s).max_spell_level(class)
}

fn allowed(s: &Sheet, g: &OptionGroup, id: &str, chosen: &[String]) -> bool {
    if let Some(rule) = &g.spells {
        return rules::spell(id).is_some_and(|sp| {
            (rule.min..=rule.max).contains(&sp.level)
                && (sp.level < 2 || rule.min == rule.max || sp.level <= top_circle(s, &g.class))
                && (!rule.ritual || sp.ritual)
                && (rule.classes.is_empty() || rule.classes.iter().any(|c| sp.classes.contains(c)))
        });
    }
    g.options.iter().any(|o| {
        o.id == id
            && o.level <= s.class_level(&g.class)
            && (o.needs.is_empty() || chosen.contains(&o.needs))
    })
}

/// Оставить только допустимый выбор: чужие классы, лишнее и повторы уходят.
pub fn clean(s: &mut Sheet) {
    let asked = std::mem::take(&mut s.options);
    // Группы идут по порядку файла: зависимые стоят после своих условий.
    for g in groups() {
        let max = count(s, g);
        let mut kept: Vec<String> = Vec::new();
        for id in asked.get(&g.id).into_iter().flatten() {
            if kept.len() < max && !kept.contains(id) && allowed(s, g, id, &kept) {
                kept.push(id.clone());
            }
        }
        if !kept.is_empty() {
            s.options.insert(g.id.clone(), kept);
        }
    }
    shapes(s);
}

/// Ключ листа «после отдыха выбор уже меняли».
pub const SWAPPED: &str = "swapped:";

/// Что в новом выборе заменено против правил: недостающее добирают всегда,
/// а прежнее меняют по одному и только в срок группы.
pub fn swaps(old: &Sheet, new: &Sheet, levelled: bool) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for g in groups() {
        let kept = picks(new, &g.id);
        let gone = picks(old, &g.id)
            .iter()
            .filter(|o| !kept.contains(o))
            .count();
        if gone == 0 || count(new, g) == 0 {
            continue;
        }
        let used = old
            .resources_spent
            .contains_key(&format!("{SWAPPED}{}", g.id));
        let open = if levelled {
            g.swap == "level"
        } else {
            matches!(g.swap.as_str(), "rest" | "long") && !used
        };
        // Книгу теней после отдыха собирают заново целиком.
        if !open || (gone > 1 && !g.id.starts_with("tome-")) {
            let when = match g.swap.as_str() {
                "level" => "заменить можно один вариант и только с новым уровнем",
                "rest" => "заменить можно один раз после отдыха",
                "long" => "заменить можно один вариант после долгого отдыха",
                _ => "выбор делают один раз",
            };
            return Err(format!("«{}»: {when}.", g.name));
        }
        out.push(g.id.clone());
    }
    Ok(out)
}

/// Отдых открывает замену выбора заново.
pub fn rested(s: &mut Sheet, long: bool) {
    s.resources_spent.retain(|id, _| {
        let group = id.strip_prefix(SWAPPED);
        group.is_none_or(|id| !long && groups().iter().any(|g| g.id == id && g.swap == "long"))
    });
}

/// Начало id форм, которые дают «Известные облики» друида.
pub const WILD: &str = "wild:";

/// Формы «Дикого облика» в листе — ровно выбранные звери.
fn shapes(s: &mut Sheet) {
    use crate::hero::forms;
    let want = picks(s, "wild-shapes").to_vec();
    let known = |id: &str| id.strip_prefix(WILD).map(|b| want.iter().any(|w| w == b));
    s.forms.retain(|f| known(&f.id) != Some(false));
    for beast in &want {
        let id = format!("{WILD}{beast}");
        if !s.forms.iter().any(|f| f.id == id)
            && let Some(m) = forms::beast(beast)
        {
            s.forms.push(forms::from_beast(id, m));
        }
    }
    if !s.form.is_empty() && !s.forms.iter().any(|f| f.id == s.form) {
        s.form.clear();
    }
}

/// Группы, где выбрано не всё: название и сколько осталось.
pub fn missing(s: &Sheet) -> Vec<(&'static OptionGroup, usize)> {
    groups()
        .iter()
        .map(|g| (g, count(s, g).saturating_sub(picks(s, &g.id).len())))
        .filter(|(_, left)| *left > 0)
        .collect()
}

/// Случайный допустимый выбор — для быстрых героев и заготовок.
pub fn fill(s: &mut Sheet, mut pick: impl FnMut(usize) -> usize) {
    for g in groups() {
        let want = count(s, g);
        let mut chosen = picks(s, &g.id).to_vec();
        while chosen.len() < want {
            let ids: Vec<&String> = match &g.spells {
                Some(_) => rules::srd().spells.iter().map(|sp| &sp.id).collect(),
                None => g.options.iter().map(|o| &o.id).collect(),
            };
            let free: Vec<&String> = ids
                .into_iter()
                .filter(|id| !chosen.contains(id) && allowed(s, g, id, &chosen))
                .filter(|id| {
                    let (cantrips, spells) = s.class_spells(&g.class);
                    g.spells.is_none() || !cantrips.contains(id) && !spells.contains(id)
                })
                .collect();
            let Some(id) = free.get(pick(free.len().max(1))) else {
                break;
            };
            chosen.push((*id).clone());
        }
        if !chosen.is_empty() {
            s.options.insert(g.id.clone(), chosen);
        }
    }
    shapes(s);
}

fn always(s: &Sheet) -> impl Iterator<Item = &'static Always> + '_ {
    file().always.iter().filter(move |a| {
        // Заклинания вида приходят с уровнем героя, умения — с уровнем класса.
        let level = match a.class.as_str() {
            "" => s.level,
            class => level(s, class, &a.subclass),
        };
        a.level <= level
            && level > 0
            && a.lineage
                .split_once(':')
                .is_none_or(|(species, line)| species == s.species && line == s.lineage)
            && met(s, &a.needs)
    })
}

/// Группы, выбор которых — заклинания, и всегда подготовленные заклинания.
pub fn spells(s: &Sheet) -> Vec<String> {
    let mut out: Vec<String> = always(s).flat_map(|a| a.spells.iter().cloned()).collect();
    for g in groups()
        .iter()
        .filter(|g| g.spells.is_some() && count(s, g) > 0)
    {
        out.extend(picks(s, &g.id).iter().cloned());
    }
    out.extend(crate::own::spells(s));
    out
}

/// Класс, умение которого держит заклинание подготовленным.
pub fn source(s: &Sheet, spell: &str) -> Option<&'static str> {
    let has = |list: &[String]| list.iter().any(|id| id == spell);
    always(s)
        .find(|a| !a.class.is_empty() && has(&a.spells))
        .map(|a| a.class.as_str())
        .or_else(|| {
            let mut all = groups().iter().filter(|g| g.spells.is_some());
            all.find(|g| count(s, g) > 0 && has(picks(s, &g.id)))
                .map(|g| g.class.as_str())
        })
        .or_else(|| crate::own::source(s, spell))
}

/// Бесплатное применение заклинания.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Free {
    /// Сколько угодно раз.
    AtWill,
    /// Из запаса листа с этим id.
    Pool(String),
}

/// Запас бесплатных применений заклинания.
fn free_pool(id: &str) -> String {
    format!("free:{id}")
}

/// Арканум творится только своим применением: ячейкой договора его не поднять.
pub fn arcanum(s: &Sheet, id: &str) -> bool {
    ["arcanum-6", "arcanum-7", "arcanum-8", "arcanum-9"]
        .iter()
        .any(|g| picked(s, g, id))
}

/// Чем оплатить заклинание вместо ячейки, если для этого есть умение.
pub fn free(s: &Sheet, sp: &Spell) -> Option<Free> {
    if sp.level == 0 {
        return None;
    }
    let will = always(s).any(|a| a.free == "will" && a.spells.contains(&sp.id))
        || picked(s, "spell-mastery-1", &sp.id)
        || picked(s, "spell-mastery-2", &sp.id);
    if will {
        return Some(Free::AtWill);
    }
    if let Some(p) = pools(s).into_iter().find(|p| p.id == free_pool(&sp.id)) {
        return Some(Free::Pool(p.id));
    }
    // «Естественное восстановление»: одно заклинание круга земли без ячейки.
    let land =
        s.sub("land", 6) && always(s).any(|a| a.subclass == "land" && a.spells.contains(&sp.id));
    land.then(|| Free::Pool("natural-recovery".into()))
}

/// Запас умения: id, название, максимум и сколько вернёт короткий отдых.
pub struct Pool {
    pub id: String,
    pub name: String,
    pub max: u8,
    pub short: u8,
}

/// Запасы бесплатных применений заклинаний от умений и наследия.
pub fn pools(s: &Sheet) -> Vec<Pool> {
    let mut out: BTreeMap<String, Pool> = BTreeMap::new();
    let mut add = |id: &str, max: u8, short: u8| {
        if let Some(sp) = rules::spell(id) {
            out.entry(id.to_owned()).or_insert_with(|| Pool {
                id: free_pool(id),
                name: format!("«{}» без ячейки", sp.name),
                max,
                short,
            });
        }
    };
    for a in always(s).filter(|a| a.free == "day") {
        for id in &a.spells {
            let max = match id.as_str() {
                "hunters-mark" => match s.class_level("ranger") {
                    1..=4 => 2,
                    5..=8 => 3,
                    9..=12 => 4,
                    13..=16 => 5,
                    _ => 6,
                },
                "speak-with-animals" if a.lineage == "gnome:forest" => {
                    crate::hero::prof_bonus(s.level)
                }
                _ => 1,
            };
            add(id, max, 0);
        }
    }
    for id in ["arcanum-6", "arcanum-7", "arcanum-8", "arcanum-9"] {
        for spell in picks(s, id).iter().filter(|spell| picked(s, id, spell)) {
            add(spell, 1, 0);
        }
    }
    for spell in picks(s, "signature-spells") {
        if picked(s, "signature-spells", spell) {
            add(spell, 1, 1);
        }
    }
    for id in crate::own::free_spells(s) {
        if rules::spell(id).is_some_and(|sp| sp.level > 0) {
            add(id, 1, 0);
        }
    }
    out.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hero(class: &str, subclass: &str, level: u8) -> Sheet {
        Sheet {
            class: class.into(),
            subclass: subclass.into(),
            level,
            ..Default::default()
        }
    }

    fn choose(s: &mut Sheet, group: &str, ids: &[&str]) {
        s.options
            .insert(group.into(), ids.iter().map(|i| (*i).into()).collect());
        clean(s);
    }

    /// Все ссылки файла ведут на существующие классы, подклассы и заклинания.
    #[test]
    fn data_points_to_real_records() {
        for g in groups() {
            let class = rules::class(&g.class).unwrap_or_else(|| panic!("{}: класс", g.id));
            assert!(
                g.subclass.is_empty() || class.subclasses.iter().any(|s| s.id == g.subclass),
                "{}",
                g.id
            );
            assert!(g.spells.is_some() || g.options.len() >= usize::from(g.picks[0].count));
            for o in &g.options {
                assert!(o.needs.is_empty() || g.options.iter().any(|x| x.id == o.needs));
            }
        }
        for a in &file().always {
            for id in &a.spells {
                assert!(rules::spell(id).is_some(), "{id}");
            }
            if let Some((species, line)) = a.lineage.split_once(':') {
                let sp = rules::species(species).expect(species);
                assert!(sp.lineages.iter().any(|l| l.id == line), "{}", a.lineage);
            }
        }
    }

    #[test]
    fn only_allowed_options_stay() {
        let mut s = hero("sorcerer", "", 2);
        choose(
            &mut s,
            "metamagic",
            &["quickened", "quickened", "нет", "subtle", "twinned"],
        );
        assert_eq!(picks(&s, "metamagic"), ["quickened", "subtle"]);
        s.class = "wizard".into();
        clean(&mut s);
        assert!(s.options.is_empty(), "чужой класс");
    }

    #[test]
    fn invocations_need_level_and_their_pact() {
        let mut s = hero("warlock", "", 5);
        choose(
            &mut s,
            "invocations",
            &["thirsting-blade", "pact-of-the-blade", "witch-sight"],
        );
        assert_eq!(picks(&s, "invocations"), ["pact-of-the-blade"]);
        choose(
            &mut s,
            "invocations",
            &["pact-of-the-blade", "thirsting-blade"],
        );
        assert_eq!(picks(&s, "invocations").len(), 2);
    }

    #[test]
    fn tome_cantrips_come_with_the_pact() {
        let mut s = hero("warlock", "", 1);
        choose(&mut s, "tome-cantrips", &["guidance"]);
        assert!(s.options.is_empty());
        s.options.insert(
            "tome-cantrips".into(),
            vec!["guidance".into(), "fireball".into()],
        );
        choose(&mut s, "invocations", &["pact-of-the-tome"]);
        assert!(spells(&s).contains(&"guidance".to_owned()));
        assert!(!spells(&s).contains(&"fireball".to_owned()));
    }

    #[test]
    fn missing_choices_are_counted() {
        let mut s = hero("cleric", "", 1);
        assert_eq!(missing(&s)[0].1, 1);
        choose(&mut s, "divine-order", &["protector"]);
        assert!(missing(&s).is_empty());
        assert!(missing(&hero("barbarian", "", 20)).is_empty());
    }

    #[test]
    fn domain_spells_grow_with_level() {
        let s = hero("cleric", "life", 5);
        let known = spells(&s);
        for id in ["aid", "bless", "revivify"] {
            assert!(known.contains(&id.to_owned()), "{id}");
        }
        assert!(!known.contains(&"death-ward".to_owned()));
        let mut land = hero("druid", "land", 3);
        choose(&mut land, "circle-land", &["polar"]);
        assert!(spells(&land).contains(&"ray-of-frost".to_owned()));
    }

    #[test]
    fn free_casts_know_their_price() {
        let sp = |id: &str| rules::spell(id).unwrap();
        let ranger = hero("ranger", "", 5);
        assert_eq!(
            free(&ranger, sp("hunters-mark")),
            Some(Free::Pool("free:hunters-mark".into()))
        );
        assert_eq!(pools(&ranger)[0].max, 3);
        let mut warlock = hero("warlock", "", 11);
        choose(&mut warlock, "invocations", &["armor-of-shadows"]);
        choose(&mut warlock, "arcanum-6", &["true-seeing"]);
        assert_eq!(free(&warlock, sp("mage-armor")), Some(Free::AtWill));
        assert!(arcanum(&warlock, "true-seeing"));
        assert_eq!(free(&warlock, sp("fireball")), None);
    }

    #[test]
    fn quick_heroes_get_every_choice() {
        for c in &rules::srd().classes {
            let mut s = hero(&c.id, &c.subclasses[0].id, 20);
            fill(&mut s, |n| n / 2);
            assert!(missing(&s).is_empty(), "{}: {:?}", c.id, missing(&s).len());
            let before = s.options.clone();
            clean(&mut s);
            assert_eq!(s.options, before, "{}", c.id);
        }
    }
}
