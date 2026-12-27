//! Герой: расчёт листа по правилам SRD 5.2.
//!
//! [`derive`] превращает выбор игрока ([`Sheet`]) в готовые числа ([`Derived`]):
//! характеристики, КЗ, хиты, спасброски, навыки, атаки, ячейки и пояснения
//! «откуда цифры». [`sanitize`] проверяет присланный лист и отбрасывает
//! недопустимое; [`random`] собирает готового героя; [`level_up`] повышает уровень.

pub mod forms;
mod multi;
#[cfg(test)]
mod multi_tests;
pub mod progress;
mod random;
mod roll;
mod sanitize;
#[cfg(test)]
mod tests;

use crate::sheet::Sheet;
use crate::sheet::{
    Attack, Caster, Derived, Explain, FeatureLine, Issue, Proficiency, SaveLine, SkillLine,
    SpellStats,
};
use crate::srd::{
    Ability, ArmorKind, Background, CasterKind, Class, Item, Lineage, Skill, Species, Subclass,
    WeaponProperty,
};

use crate::rules;

pub use multi::{best_die, feat_source, hit_dice, level_up, spend_dice};
pub use progress::next_level_xp;
pub use random::{random_sheet, roll_abilities};
pub use roll::sheet_formula;
pub use sanitize::{MAX_INVENTORY_ITEMS, apply_kits, assign_item_ids, sanitize};

/// Стандартный набор значений характеристик.
pub const STANDARD: [u8; 6] = [15, 14, 13, 12, 10, 8];
/// Бюджет покупки очков.
pub const POINT_BUY: u8 = 27;
pub const MAX_LEVEL: u8 = 20;

/// Цена значения при покупке очков (8–15).
pub fn point_cost(v: u8) -> Option<u8> {
    match v {
        8..=13 => Some(v - 8),
        14 => Some(7),
        15 => Some(9),
        _ => None,
    }
}

pub fn modifier(score: u8) -> i8 {
    (i16::from(score) - 10).div_euclid(2) as i8
}

pub fn prof_bonus(level: u8) -> u8 {
    2 + (level.clamp(1, 20) - 1) / 4
}

/// Ячейки полного заклинателя по уровням 1–20.
const FULL_SLOTS: [[u8; 9]; 20] = [
    [2, 0, 0, 0, 0, 0, 0, 0, 0],
    [3, 0, 0, 0, 0, 0, 0, 0, 0],
    [4, 2, 0, 0, 0, 0, 0, 0, 0],
    [4, 3, 0, 0, 0, 0, 0, 0, 0],
    [4, 3, 2, 0, 0, 0, 0, 0, 0],
    [4, 3, 3, 0, 0, 0, 0, 0, 0],
    [4, 3, 3, 1, 0, 0, 0, 0, 0],
    [4, 3, 3, 2, 0, 0, 0, 0, 0],
    [4, 3, 3, 3, 1, 0, 0, 0, 0],
    [4, 3, 3, 3, 2, 0, 0, 0, 0],
    [4, 3, 3, 3, 2, 1, 0, 0, 0],
    [4, 3, 3, 3, 2, 1, 0, 0, 0],
    [4, 3, 3, 3, 2, 1, 1, 0, 0],
    [4, 3, 3, 3, 2, 1, 1, 0, 0],
    [4, 3, 3, 3, 2, 1, 1, 1, 0],
    [4, 3, 3, 3, 2, 1, 1, 1, 0],
    [4, 3, 3, 3, 2, 1, 1, 1, 1],
    [4, 3, 3, 3, 3, 1, 1, 1, 1],
    [4, 3, 3, 3, 3, 2, 1, 1, 1],
    [4, 3, 3, 3, 3, 2, 2, 1, 1],
];

/// Ячейки и круг ячеек договора на уровне `level`.
pub fn slots(kind: CasterKind, level: u8) -> ([u8; 9], u8) {
    let l = level.clamp(1, 20);
    match kind {
        CasterKind::Full => (FULL_SLOTS[usize::from(l - 1)], 0),
        CasterKind::Half => (FULL_SLOTS[usize::from(l.div_ceil(2) - 1)], 0),
        CasterKind::Pact => {
            let (count, circle) = match l {
                1 => (1, 1),
                2 => (2, 1),
                3..=4 => (2, 2),
                5..=6 => (2, 3),
                7..=8 => (2, 4),
                9..=10 => (2, 5),
                11..=16 => (3, 5),
                _ => (4, 5),
            };
            let mut s = [0; 9];
            s[usize::from(circle - 1)] = count;
            (s, circle)
        }
    }
}

/// Класс героя со своим уровнем и подклассом.
#[derive(Clone, Copy)]
pub(crate) struct Part {
    pub class: &'static Class,
    pub subclass: Option<&'static Subclass>,
    pub level: u8,
    /// С этого класса герой начал: от него спасброски и все владения.
    pub first: bool,
}

/// Разобранный выбор героя: ссылки на записи SRD.
pub(crate) struct Ctx<'a> {
    pub sheet: &'a Sheet,
    pub species: Option<&'static Species>,
    pub lineage: Option<&'static Lineage>,
    /// Классы героя, первый — первым.
    pub parts: Vec<Part>,
    pub background: Option<&'static Background>,
    pub level: u8,
}

impl<'a> Ctx<'a> {
    pub fn new(sheet: &'a Sheet) -> Self {
        let species = rules::species(&sheet.species);
        let level = sheet.level.clamp(1, MAX_LEVEL);
        let parts = sheet.classes().enumerate().filter_map(|(i, c)| {
            let class = rules::class(c.class)?;
            Some(Part {
                class,
                subclass: (class.subclasses.iter()).find(|s| c.level >= 3 && s.id == c.subclass),
                level: c.level.clamp(1, MAX_LEVEL),
                first: i == 0,
            })
        });
        Self {
            sheet,
            species,
            lineage: species.and_then(|s| s.lineages.iter().find(|l| l.id == sheet.lineage)),
            parts: parts.collect(),
            background: rules::background(&sheet.background),
            level,
        }
    }

    /// Первый класс героя.
    pub fn class(&self) -> Option<&'static Class> {
        self.parts.iter().find(|p| p.first).map(|p| p.class)
    }

    /// Все черты героя (id), включая черту предыстории.
    pub fn feat_ids(&self) -> impl Iterator<Item = &str> {
        let bg = self.background.map(|b| b.feat.as_str());
        // Второй боевой стиль чемпиона — та же черта.
        let style = crate::options::groups()
            .iter()
            .filter(|g| g.id == "champion-style" && crate::options::count(self.sheet, g) > 0)
            .flat_map(|g| crate::options::picks(self.sheet, &g.id));
        bg.into_iter()
            .chain(self.sheet.feats.iter().map(|f| f.feat.as_str()))
            .chain(style.map(String::as_str))
    }

    pub fn has_feat(&self, id: &str) -> bool {
        self.feat_ids().any(|f| f == id)
    }

    /// Итоговые значения характеристик (нераспределённые считаются как 10).
    pub fn scores(&self) -> [u8; 6] {
        let mut asi = [0u8; 6];
        let mut epic = [0u8; 6];
        for pick in &self.sheet.feats {
            let Some(f) = rules::feat(&pick.feat) else {
                continue;
            };
            let target = if f.ability_max > 20 {
                &mut epic
            } else {
                &mut asi
            };
            for (t, v) in target.iter_mut().zip(pick.abilities) {
                *t += v;
            }
        }
        std::array::from_fn(|i| {
            let base = match self.sheet.base[i] {
                0 => 10,
                v => v,
            };
            let s = base + self.sheet.bonus[i];
            let s = s.max((s + asi[i]).min(20));
            let s = s.max((s + epic[i]).min(30));
            // Варвар и монах 20 уровня: +4 к двум характеристикам, до 25.
            let peak: &[usize] = if self.sheet.is("barbarian", 20) {
                &[0, 2]
            } else if self.sheet.is("monk", 20) {
                &[1, 4]
            } else {
                &[]
            };
            if peak.contains(&i) {
                s.max((s + 4).min(25))
            } else {
                s
            }
        })
    }

    pub fn skill_picks(&self) -> u8 {
        let mut n = 0;
        for p in &self.parts {
            n += match p.first {
                true => p.class.skills.count,
                false => p.class.multiclass.skills,
            };
            let bonus = p.class.skill_bonus.iter().filter(|b| b.level <= p.level);
            n += bonus.map(|b| b.value).sum::<u8>();
            n += p.subclass.map_or(0, |s| s.skills);
        }
        n += self
            .species
            .and_then(|s| s.skill_choice.as_ref())
            .map_or(0, |c| c.count);
        n += 3 * self.feat_ids().filter(|f| *f == "skilled").count() as u8;
        n
    }

    /// «Оружейное мастерство» (SRD 5.2.1): сколько видов оружия освоено.
    pub fn mastery_picks(&self) -> u8 {
        let parts = self.parts.iter();
        parts.map(|p| mastery_picks(&p.class.id, p.level)).sum()
    }

    pub fn expertise_picks(&self) -> u8 {
        self.parts
            .iter()
            .flat_map(|p| p.class.expertise.iter().filter(|e| e.level <= p.level))
            .map(|e| e.value)
            .sum()
    }

    /// Навыки, которыми герой владеет.
    pub fn proficient_skills(&self) -> Vec<Skill> {
        let mut out: Vec<Skill> = self
            .background
            .map(|b| b.skills.clone())
            .unwrap_or_default();
        let own = crate::own::skills(self.sheet);
        for s in self.sheet.skills.iter().chain(&own) {
            if !out.contains(s) {
                out.push(*s);
            }
        }
        out
    }

    /// Классы, которые творят заклинания.
    pub fn casters(&self) -> impl Iterator<Item = (&Part, &'static crate::srd::Casting)> {
        let parts = self.parts.iter();
        parts.filter_map(|p| Some((p, p.class.spellcasting.as_ref()?)))
    }

    fn part(&self, class: &str) -> Option<&Part> {
        self.parts.iter().find(|p| p.class.id == class)
    }

    /// Самый высокий круг заклинаний, который готовит класс.
    pub fn max_spell_level(&self, class: &str) -> u8 {
        let Some(p) = self.part(class) else {
            return 0;
        };
        let Some(c) = &p.class.spellcasting else {
            return 0;
        };
        let (s, pact) = slots(c.kind, p.level);
        if c.kind == CasterKind::Pact {
            return pact;
        }
        s.iter().rposition(|&n| n > 0).map_or(0, |i| i as u8 + 1)
    }

    pub fn cantrips_max(&self, class: &str) -> u8 {
        let Some(p) = self.part(class) else {
            return 0;
        };
        let casting = p.class.spellcasting.as_ref();
        // «Чудотворец» и «Маг»: ещё один заговор.
        let order = match class {
            "cleric" => self.picked("divine-order", "thaumaturge"),
            "druid" => self.picked("primal-order", "magician"),
            _ => false,
        };
        casting
            .and_then(|c| c.cantrips.get(usize::from(p.level - 1)).copied())
            .unwrap_or(0)
            + u8::from(order)
    }

    fn picked(&self, group: &str, option: &str) -> bool {
        crate::options::picked(self.sheet, group, option)
    }

    pub fn prepared_max(&self, class: &str) -> u8 {
        self.part(class)
            .and_then(|p| {
                let c = p.class.spellcasting.as_ref()?;
                c.prepared.get(usize::from(p.level - 1)).copied()
            })
            .unwrap_or(0)
    }

    /// Черты, положенные по уровням классов: источник и уровень класса.
    pub fn feat_levels(&self) -> Vec<(String, u8)> {
        let mut out = Vec::new();
        for p in &self.parts {
            for l in p.class.feat_levels.iter().filter(|l| **l <= p.level) {
                let source = feat_source(self.sheet, &p.class.id, &format!("level{l}"));
                out.push((source, *l));
            }
        }
        out
    }

    /// Боевые стили, положенные классам: источники черт.
    pub fn styles(&self) -> Vec<String> {
        self.parts
            .iter()
            .filter(|p| p.class.fighting_style > 0 && p.level >= p.class.fighting_style)
            .map(|p| feat_source(self.sheet, &p.class.id, "style"))
            .collect()
    }

    /// Каким оружием герой владеет от классов.
    pub fn weapon_proficient(&self, w: &crate::srd::Weapon) -> bool {
        let class = self.parts.iter().any(|p| match p.first {
            true => weapon_proficient(p.class, w),
            false => w.martial && p.class.multiclass.martial,
        });
        class || w.martial && crate::own::martial(self.sheet)
    }

    /// Какое оружие можно выбрать для «Оружейного мастерства».
    pub fn mastery_allowed(&self, w: &crate::srd::Weapon) -> bool {
        self.weapon_proficient(w)
            && self.parts.iter().any(|p| {
                mastery_picks(&p.class.id, 1) > 0 && !(p.class.id == "barbarian" && w.ranged)
            })
    }

    pub fn equipped(&self) -> impl Iterator<Item = &'static Item> + '_ {
        self.sheet
            .inventory
            .iter()
            .filter(|i| i.equipped)
            .filter_map(|i| rules::item(&i.item))
    }
}

fn signed(v: i32) -> String {
    if v >= 0 {
        format!("+{v}")
    } else {
        format!("−{}", -v)
    }
}

/// Формула урона: «1d8» + модификатор.
fn with_mod(dice: &str, m: i32) -> String {
    match m {
        0 => dice.to_owned(),
        m if m > 0 => format!("{dice}+{m}"),
        m => format!("{dice}-{}", -m),
    }
}

/// Посчитать лист героя.
/// Вес всего инвентаря, фнт: у предметов SRD — из справочника, у своих — указанный.
pub fn carried_weight(sheet: &Sheet) -> f32 {
    let total: f32 = sheet
        .inventory
        .iter()
        .map(|it| {
            let one = rules::item(&it.item).map_or(it.weight.unwrap_or(0.0), |i| i.weight);
            one * f32::from(it.qty)
        })
        .sum();
    (total * 10.0).round() / 10.0
}

/// Сумка для сетки инвентаря: раздел, место на теле и подписи каждого предмета.
pub fn bag(sheet: &Sheet) -> Vec<crate::sheet::BagItem> {
    let mut items = bag_items(sheet);
    // Руки: надетое оружие и щит по порядку сумки; двуручное занимает обе.
    let (mut main, mut off) = (false, false);
    for (b, it) in items.iter_mut().zip(&sheet.inventory) {
        if !it.equipped {
            continue;
        }
        match hands(it) {
            2 if !main && !off => (b.main, b.off, main, off) = (true, true, true, true),
            1 if is_shield(it) && !off => (b.off, off) = (true, true),
            1 if !main => (b.main, main) = (true, true),
            1 if !off => (b.off, off) = (true, true),
            _ => {}
        }
    }
    items
}

/// Сколько рук занимает предмет: щит и одноручное — 1, двуручное — 2, прочее — 0.
pub fn hands(it: &crate::sheet::InventoryItem) -> u8 {
    use crate::srd::{ItemKind, WeaponProperty};
    if is_shield(it) {
        return 1;
    }
    // Магическое оружие держат как своё обычное; палочку, жезл и посох — рукой.
    let real = rules::item(&it.item).or_else(|| crate::worn::base(it));
    if real.is_none() && crate::worn::slot(&it.item) == Some("hand") {
        return 1;
    }
    match real {
        Some(i) if i.kind == ItemKind::Weapon => {
            let two = i
                .weapon
                .as_ref()
                .is_some_and(|w| w.properties.contains(&WeaponProperty::TwoHanded));
            if two { 2 } else { 1 }
        }
        Some(_) => 0,
        None if it.damage.is_some()
            || it
                .instance
                .as_ref()
                .is_some_and(|m| m.template.damage.is_some()) =>
        {
            let name = it.name.to_lowercase();
            if name.contains("двуруч") { 2 } else { 1 }
        }
        None => 0,
    }
}

pub fn is_shield(it: &crate::sheet::InventoryItem) -> bool {
    use crate::srd::ArmorKind;
    match crate::worn::armor(it) {
        Some((_, a)) => a.category == ArmorKind::Shield,
        None => it.armor.is_some() && word(&it.name.to_lowercase(), "щит"),
    }
}

/// Есть ли в тексте слово с этого начала: «щит», но не «защита».
fn word(text: &str, stem: &str) -> bool {
    text.split(|c: char| !c.is_alphabetic())
        .any(|w| w.starts_with(stem))
}

/// Доспех на тело (не щит).
pub fn is_body_armor(it: &crate::sheet::InventoryItem) -> bool {
    if is_shield(it) {
        return false;
    }
    match rules::item(&it.item).or_else(|| crate::worn::base(it)) {
        Some(i) => i.armor.is_some(),
        None => {
            it.armor.is_some()
                || it
                    .instance
                    .as_ref()
                    .is_some_and(|m| m.template.armor.is_some())
        }
    }
}

/// Место на теле по названию — для предметов мастера.
fn place_by_name(lower: &str) -> &'static str {
    let any = |stems: &[&str]| stems.iter().any(|s| lower.contains(s));
    if any(&["кольцо", "ring"]) {
        "ring"
    } else if any(&[
        "амулет",
        "ожерель",
        "медальон",
        "подвеск",
        "периапт",
        "amulet",
        "necklace",
        "periapt",
        "medallion",
    ]) {
        "neck"
    } else if any(&["плащ", "cloak", "мантия"]) {
        "cloak"
    } else if any(&["сапог", "ботин", "башмак", "boots"]) {
        "feet"
    } else if any(&["перчат", "рукавиц", "gloves"]) {
        "hands"
    } else if any(&["наруч", "браслет", "bracers"]) {
        "wrists"
    } else if any(&["шлем", "шляпа", "корона", "диадема", "обруч"]) {
        "head"
    } else if lower.split_whitespace().any(|w| w == "пояс") {
        "belt"
    } else {
        ""
    }
}

/// Место на теле, где вещи вытесняют друг друга, и сколько их помещается.
pub fn place(it: &crate::sheet::InventoryItem) -> Option<(&'static str, usize)> {
    let named = || {
        let kind = it.kind.as_deref().unwrap_or_default();
        place_by_name(&format!("{} {kind}", it.name).to_lowercase())
    };
    let slot = crate::worn::slot(&it.item).unwrap_or_else(named);
    match slot {
        "ring" => Some((slot, crate::worn::RINGS)),
        "orbit" => Some((slot, crate::worn::STONES)),
        "head" | "eyes" | "hands" | "wrists" | "feet" | "belt" | "cloak" | "robe" => {
            Some((slot, 1))
        }
        _ => None,
    }
}

fn bag_items(sheet: &Sheet) -> Vec<crate::sheet::BagItem> {
    use crate::srd::{ArmorKind, ItemKind};
    sheet
        .inventory
        .iter()
        .map(|it| {
            let srd = rules::item(&it.item);
            let magic = it.instance.as_ref();
            let template = magic.map(|m| &m.template);
            let lower = format!(
                "{} {} {}",
                it.name,
                it.kind.as_deref().unwrap_or(""),
                template.map_or("", |t| t.kind.as_str())
            )
            .to_lowercase();
            let shield = srd
                .and_then(|i| i.armor.as_ref())
                .is_some_and(|a| a.category == ArmorKind::Shield)
                || word(&lower, "щит");
            // Место магических предметов SRD известно точно.
            let place = crate::worn::slot(&it.item);
            let consumable = template.is_some_and(|t| t.consumable)
                || ["зелье", "свиток", "potion", "scroll", "эликсир"]
                    .iter()
                    .any(|w| lower.contains(w));
            let group = match srd.map(|i| &i.kind) {
                _ if consumable => "consumable",
                Some(ItemKind::Weapon) | Some(ItemKind::Ammo) => "weapon",
                Some(ItemKind::Armor) => "armor",
                _ if it.damage.is_some() || template.is_some_and(|t| t.damage.is_some()) => {
                    "weapon"
                }
                _ if it.armor.is_some() || template.is_some_and(|t| t.armor.is_some()) => "armor",
                _ if lower.contains("оружие") => "weapon",
                _ if lower.contains("доспех") => "armor",
                _ => "other",
            };
            let slot = if let Some(place) = place {
                match place {
                    "robe" => "cloak",
                    // Работает из сумки, пока герой настроен.
                    "carry" => "",
                    place => place,
                }
            } else if shield {
                "shield"
            } else if group == "armor" {
                "armor"
            } else if group == "weapon" || srd.is_some_and(|i| i.kind == ItemKind::Focus) {
                "hand"
            } else {
                place_by_name(&lower)
            };
            let weight = srd.map_or(it.weight.unwrap_or(0.0), |i| i.weight);
            let cost = srd
                .map(|i| i.cost.clone())
                .or_else(|| it.cost.clone())
                .or_else(|| template.map(|t| t.cost.clone()))
                .unwrap_or_default();
            let mut meta = Vec::new();
            if let Some(real) = crate::worn::base(it) {
                meta.push(real.name.to_lowercase());
            }
            if weight > 0.0 {
                meta.push(format!("{} фнт", weight.to_string().replace('.', ",")));
            }
            if !cost.is_empty() {
                meta.push(cost);
            }
            let kind_name = match srd.map(|i| &i.kind) {
                Some(ItemKind::Weapon) => "Оружие",
                Some(ItemKind::Armor) if shield => "Щит",
                Some(ItemKind::Armor) => "Доспех",
                Some(ItemKind::Ammo) => "Боеприпасы",
                Some(ItemKind::Tool) => "Инструмент",
                Some(ItemKind::Focus) => "Фокусировка",
                Some(ItemKind::Pack) => "Набор",
                Some(ItemKind::Gear) => "Снаряжение",
                None => "",
            };
            let kind = match template {
                Some(t) if !t.rarity.is_empty() => format!("{} · {}", t.kind, t.rarity),
                Some(t) => t.kind.clone(),
                None => it.kind.clone().unwrap_or_else(|| kind_name.into()),
            };
            let mut info = srd.map(|i| i.summary.clone()).unwrap_or_default();
            if let Some(m) = magic {
                info = m.description.clone();
            }
            let damage = it.damage.clone().or_else(|| {
                srd.and_then(|i| i.weapon.as_ref())
                    .map(|w| w.damage.clone())
            });
            if info.is_empty() {
                if let Some(d) = damage {
                    info = format!("Урон {d}");
                } else if let Some(a) = it
                    .armor
                    .or_else(|| srd.and_then(|i| i.armor.as_ref()).map(|a| a.base))
                {
                    info = format!("КЗ {a}");
                }
            }
            // Что даёт предмет мастера — готовой строкой.
            let gives = template.map(crate::worn::gives).unwrap_or_default();
            if !gives.is_empty() {
                info = format!("Даёт: {gives}. {info}");
            }
            // Что из текста предмета приложение не делает само.
            let manual = crate::worn::worn(&it.item).map_or("", |w| w.manual.as_str());
            if !manual.is_empty() {
                info = format!("{info} Вручную: {manual}").trim().to_owned();
            }
            if magic.is_some_and(|m| m.template.attunement && !m.attuned) {
                let quiet = "Вы не настроены: магия не действует, предмет служит как обычный.";
                info = format!("{quiet} {info}").trim().to_owned();
            }
            BagItemDraft {
                art: if it.item.is_empty() {
                    String::new()
                } else if it.item.contains('/') {
                    it.item.clone()
                } else {
                    format!("item/{}", it.item)
                },
                group,
                slot,
                kind,
                info,
                meta: meta.join(" · "),
            }
            .finish(it)
        })
        .collect()
}

struct BagItemDraft {
    art: String,
    group: &'static str,
    slot: &'static str,
    kind: String,
    info: String,
    meta: String,
}

fn choice(id: &str, name: &str) -> crate::sheet::Choice {
    crate::sheet::Choice {
        id: id.into(),
        name: name.into(),
    }
}

impl BagItemDraft {
    fn finish(self, it: &crate::sheet::InventoryItem) -> crate::sheet::BagItem {
        let magic = it.instance.as_ref();
        crate::sheet::BagItem {
            id: it.id.clone(),
            name: it.name.clone(),
            qty: it.qty,
            equipped: it.equipped,
            image: it.image.clone().unwrap_or_default(),
            art: self.art,
            group: self.group.into(),
            slot: self.slot.into(),
            kind: self.kind,
            info: self.info,
            meta: self.meta,
            charges: magic
                .filter(|m| m.template.max_charges > 0)
                .map(|m| format!("{} / {}", m.charges, m.template.max_charges))
                .unwrap_or_default(),
            usable: magic.is_some_and(|m| {
                m.template.consumable || m.template.max_charges > 0 || m.template.formula.is_some()
            }),
            attuned: magic.is_some_and(|m| m.attuned),
            attunement: magic.is_some_and(|m| m.template.attunement),
            main: false,
            off: false,
            kit: rules::item(&it.item).is_some_and(|i| !i.contents.is_empty()),
            bases: match crate::arms::all_bases(&it.item) {
                all if all.len() > 1 => all.iter().map(|i| choice(&i.id, &i.name)).collect(),
                _ => Vec::new(),
            },
            variants: crate::worn::variants(&it.item)
                .iter()
                .map(|v| choice(&v.id, &v.label))
                .collect(),
            scroll: it.item == crate::inventory::SPELL_SCROLL
                && magic.is_some_and(|m| m.spell.is_none()),
        }
    }
}

pub fn derive(sheet: &Sheet) -> Derived {
    let ctx = Ctx::new(sheet);
    let level = ctx.level;
    let gear = crate::worn::total(sheet);
    let own = crate::own::Passive::of(sheet);
    let form = forms::active(sheet);
    let scores = forms::scores(form, gear.scores(ctx.scores()));
    let mods: [i8; 6] = scores.map(modifier);
    let m = |a: Ability| i32::from(mods[a.index()]);
    let prof = prof_bonus(level) + gear.prof;
    let p = i32::from(prof);
    let mut explain = Vec::new();

    // --- спасброски ---
    let mut save_prof: Vec<Ability> = ctx.class().map(|c| c.saves.clone()).unwrap_or_default();
    for p in &ctx.parts {
        for g in p.class.save_grants.iter().filter(|g| g.level <= p.level) {
            save_prof.extend(g.abilities.iter().copied());
        }
    }
    save_prof.extend(own.saves_known());
    // Аура защиты паладина: + Хар (минимум +1) ко всем спасброскам.
    let aura = if sheet.is("paladin", 6) {
        m(Ability::Cha).max(1)
    } else {
        0
    };
    let saves = Ability::ALL
        .iter()
        .map(|&a| {
            let proficient = save_prof.contains(&a);
            SaveLine {
                ability: a,
                proficient,
                bonus: (m(a)
                    + if proficient { p } else { 0 }
                    + aura
                    + i32::from(gear.saves)
                    + own.saves) as i8,
            }
        })
        .collect();

    // --- навыки ---
    let proficient = ctx.proficient_skills();
    let jack = sheet.is("bard", 2);
    let skills = Skill::ALL
        .iter()
        .map(|&s| {
            let prof_kind = if !proficient.contains(&s) {
                Proficiency::None
            } else if sheet.expertise.contains(&s) {
                Proficiency::Expert
            } else {
                Proficiency::Proficient
            };
            let extra = match prof_kind {
                Proficiency::None if jack => p / 2,
                Proficiency::None => 0,
                Proficiency::Proficient => p,
                Proficiency::Expert => 2 * p,
            };
            // «Чудотворец» и «Маг»: Мудрость к проверкам своего знания.
            let lore = match s {
                Skill::Arcana => {
                    ctx.picked("divine-order", "thaumaturge")
                        || ctx.picked("primal-order", "magician")
                }
                Skill::Religion => ctx.picked("divine-order", "thaumaturge"),
                Skill::Nature => ctx.picked("primal-order", "magician"),
                _ => false,
            };
            let lore = if lore { m(Ability::Wis).max(1) } else { 0 };
            let worn: i32 = i32::from(gear.checks)
                + gear
                    .skills
                    .iter()
                    .filter(|g| g.skill == s)
                    .map(|g| i32::from(g.bonus))
                    .sum::<i32>();
            SkillLine {
                skill: s,
                prof: prof_kind,
                bonus: (m(s.ability()) + extra + lore + worn + own.skill(s)) as i8,
            }
        })
        .collect::<Vec<_>>();
    let perception = skills
        .iter()
        .find(|s| s.skill == Skill::Perception)
        .map_or(0, |s| i32::from(s.bonus));

    // --- доспех и КЗ ---
    let armor = body_armor(sheet);
    let shield = shield_on(sheet);
    let dex = m(Ability::Dex);
    let (mut ac, mut ac_formula) = match armor {
        Some((item, a)) => {
            let d = match a.dex_cap {
                Some(cap) => dex.min(i32::from(cap)),
                None => dex,
            };
            let mut f = format!("{} {}", a.base, item.name.to_lowercase());
            if a.dex_cap != Some(0) {
                f.push_str(&format!(" {} Лвк", signed(d)));
            }
            (i32::from(a.base) + d, f)
        }
        None => {
            // Способов считать КЗ бывает несколько, действует один — лучший.
            // Монах защищается без доспехов только без щита.
            let ways = ctx.parts.iter().flat_map(|p| {
                let own = p
                    .class
                    .unarmored
                    .filter(|_| p.class.id != "monk" || !shield);
                [p.subclass.and_then(|s| s.unarmored), own]
            });
            match ways.flatten().max_by_key(|a| m(*a)) {
                Some(a) => (
                    10 + dex + m(a),
                    format!(
                        "10 {} Лвк {} {}",
                        signed(dex),
                        signed(m(a)),
                        rules::ability_short(a.index())
                    ),
                ),
                None => (10 + dex, format!("10 {} Лвк", signed(dex))),
            }
        }
    };
    // «Мантия архимага»: другая базовая КЗ, если она выгоднее.
    if armor.is_none() && gear.base_ac > 0 && i32::from(gear.base_ac) + dex > ac {
        ac = i32::from(gear.base_ac) + dex;
        ac_formula = format!("{} мантия {} Лвк", gear.base_ac, signed(dex));
    }
    if shield {
        ac += 2;
        ac_formula.push_str(" + 2 щит");
    }
    if !crate::worn::merged(sheet) {
        for (it, g) in crate::worn::active(sheet) {
            let bare = armor.is_none() && !shield;
            let n = i32::from(g.ac) + if bare { i32::from(g.bare_ac) } else { 0 };
            if n != 0 {
                ac += n;
                ac_formula.push_str(&format!(" {} {}", signed(n), it.name.to_lowercase()));
            }
        }
    }
    if armor.is_some() && ctx.has_feat("defense") {
        ac += 1;
        ac_formula.push_str(" + 1 оборона");
    }
    for (n, name) in &own.ac {
        ac += n;
        ac_formula.push_str(&format!(" {} {}", signed(*n), name.to_lowercase()));
    }
    explain.push(Explain {
        label: "КЗ".into(),
        value: ac.to_string(),
        formula: ac_formula,
    });

    // --- хиты ---
    let hit_die = ctx.class().map_or(8, |c| c.hit_die);
    // Хиты в форме остаются свои: считаются по своему Телосложению, и амулет
    // под звериной шкурой запас хитов не отнимает.
    let kept = crate::worn::active(sheet);
    let own_scores = kept
        .iter()
        .fold(crate::worn::Gift::default(), |mut all, (_, g)| {
            all.add(g);
            all
        })
        .scores(ctx.scores());
    let con = i32::from(modifier(own_scores[Ability::Con.index()]));
    let mut hp = (i32::from(hit_die) + con).max(1);
    for gain in sheet.hp_rolls.iter().take(usize::from(level - 1)) {
        hp += (i32::from(*gain) + con).max(1);
    }
    let mut hp_formula = format!("{hit_die} (к{hit_die}) {} Тел", signed(con));
    if level > 1 {
        let gains: i32 = sheet
            .hp_rolls
            .iter()
            .take(usize::from(level - 1))
            .map(|g| i32::from(*g))
            .sum();
        hp_formula.push_str(&format!(
            " + {gains} за уровни 2–{level} {} Тел×{}",
            signed(con),
            level - 1
        ));
    }
    let species_hp = ctx.species.map_or(0, |s| s.hp_per_level);
    if species_hp > 0 {
        hp += i32::from(species_hp) * i32::from(level);
        hp_formula.push_str(&format!(
            " + {} дварф",
            i32::from(species_hp) * i32::from(level)
        ));
    }
    for p in &ctx.parts {
        let Some(s) = p.subclass.filter(|s| s.hp_per_level > 0) else {
            continue;
        };
        let n = i32::from(s.hp_per_level) * i32::from(p.level);
        hp += n;
        hp_formula.push_str(&format!(" + {n} {}", s.name.to_lowercase()));
    }
    for (it, g) in kept.iter().filter(|(_, g)| g.hp_per_level > 0) {
        let n = i32::from(g.hp_per_level) * i32::from(level);
        hp += n;
        hp_formula.push_str(&format!(" + {n} {}", it.name.to_lowercase()));
    }
    for (n, name) in &own.hp {
        let n = n * i32::from(level);
        hp += n;
        hp_formula.push_str(&format!(" + {n} {}", name.to_lowercase()));
    }
    for (id, n) in &sheet.hp.boosts {
        hp += i32::from(*n);
        let name = rules::spell(id).map_or(id.as_str(), |s| s.name.as_str());
        hp_formula.push_str(&format!(" + {n} {}", name.to_lowercase()));
    }
    let hp_max = hp.max(1) as u16;
    explain.push(Explain {
        label: "Хиты".into(),
        value: hp_max.to_string(),
        formula: hp_formula,
    });

    // --- инициатива, скорость ---
    let alert = ctx.has_feat("alert");
    let mut initiative = dex;
    let mut init_formula = format!("{} Лвк", signed(dex));
    if alert {
        initiative += p;
        init_formula.push_str(&format!(" {} мастерство (Бдительный)", signed(p)));
    } else if jack {
        initiative += p / 2;
        init_formula.push_str(&format!(" {} мастер на все руки", signed(p / 2)));
    }
    if gear.checks != 0 {
        initiative += i32::from(gear.checks);
        init_formula.push_str(&format!(" {} надетое", signed(i32::from(gear.checks))));
    }
    if own.initiative != 0 {
        initiative += own.initiative;
        init_formula.push_str(&format!(" {} умение", signed(own.initiative)));
    }
    explain.push(Explain {
        label: "Иниц.".into(),
        value: signed(initiative),
        formula: init_formula,
    });

    let base_speed = ctx
        .lineage
        .and_then(|l| l.speed)
        .or(ctx.species.map(|s| s.speed))
        .unwrap_or(30);
    let heavy = armor.is_some_and(|(_, a)| a.category == ArmorKind::Heavy);
    let speed_bonus: u8 = ctx
        .parts
        .iter()
        .filter(|p| match p.class.id.as_str() {
            "monk" => armor.is_none() && !shield,
            _ => !heavy,
        })
        .filter_map(|p| {
            let all = p.class.speed_bonus.iter().filter(|b| b.level <= p.level);
            all.map(|b| b.value).max()
        })
        .sum();
    let mut speed = base_speed + speed_bonus;
    let mut speed_formula = format!("{base_speed} вид");
    if speed_bonus > 0 {
        speed_formula.push_str(&format!(" + {speed_bonus} класс"));
    }
    if gear.speed > 0 {
        speed += gear.speed;
        speed_formula.push_str(&format!(" + {} надетое", gear.speed));
    }
    if own.speed != 0 {
        speed = (i32::from(speed) + own.speed).clamp(0, 255) as u8;
        speed_formula.push_str(&format!(" {} умение", signed(own.speed)));
    }
    if gear.speed_at_least > speed {
        speed = gear.speed_at_least;
        speed_formula = format!("{speed} сапоги");
    }
    // Тяжёлый доспех не по силам: скорость меньше на 10 футов.
    let weak = armor.is_some_and(|(_, a)| scores[Ability::Str.index()] < a.strength);
    if weak && !gear.unburdened && !gear.quiet && form.is_none() {
        speed = speed.saturating_sub(10);
        speed_formula.push_str(" − 10 доспех не по силам");
    }
    if speed != base_speed {
        explain.push(Explain {
            label: "Скорость".into(),
            value: speed.to_string(),
            formula: speed_formula,
        });
    }
    let darkvision = ctx
        .lineage
        .and_then(|l| l.darkvision)
        .or(ctx.species.map(|s| s.darkvision))
        .unwrap_or(0);
    let darkvision = match crate::options::invocation(ctx.sheet, "devils-sight") {
        true => darkvision.max(crate::options::DEVILS_SIGHT),
        false => darkvision,
    };
    let darkvision = gear.sees_dark(darkvision.max(own.darkvision));

    // --- атаки ---
    let attacks = attacks(&ctx, &mods, prof, &gear);

    // --- заклинания ---
    let casters = casters(&ctx, &mods, prof, &gear);
    let mut spellcasting = spell_stats(&ctx, &mods, prof);
    if let Some(s) = &mut spellcasting {
        s.attack += gear.spell_attack;
        s.dc = s.dc.saturating_add_signed(gear.spell_dc);
        let mut formula = format!(
            "8 + {prof} мастерство {} {}",
            signed(m(s.ability)),
            rules::ability_short(s.ability.index())
        );
        if gear.spell_dc != 0 {
            formula.push_str(&format!(" {} надетое", signed(i32::from(gear.spell_dc))));
        }
        explain.push(Explain {
            label: "Сл заклинаний".into(),
            value: s.dc.to_string(),
            formula,
        });
    }

    let mut features = features(&ctx);
    if !crate::worn::merged(sheet) {
        for (it, g) in crate::worn::active(sheet) {
            let text = g.describe();
            if !text.is_empty() {
                features.push(FeatureLine {
                    name: it.name.clone(),
                    text,
                    source: "Надето".into(),
                });
            }
        }
    }
    let class = ctx.class();
    // «Игровой набор (на выбор)»: выбранный в наборе вид.
    let gaming = ctx
        .sheet
        .kit_picks
        .get("gaming-set")
        .and_then(|id| rules::item(id))
        .map(|i| format!("Игровой набор ({})", i.name.to_lowercase()));
    // «Один ремесленный инструмент» монаха — вид, выбранный в наборе.
    let craft = ctx
        .sheet
        .kit_picks
        .get("artisans-tools")
        .and_then(|id| rules::item(id))
        .map(|i| i.name.clone());
    let second = ctx.parts.iter().filter(|p| !p.first);
    let mut tools: Vec<String> = [
        class.map(|c| match &craft {
            Some(name) if c.tools.starts_with("Один ремесленный") => name.clone(),
            _ => c.tools.clone(),
        }),
        ctx.background.map(|b| match &gaming {
            Some(g) if b.tool.starts_with("Игровой набор") => g.clone(),
            _ => b.tool.clone(),
        }),
    ]
    .into_iter()
    .flatten()
    .filter(|t| !t.is_empty())
    .collect();
    for p in second.clone() {
        let tool = &p.class.multiclass.tools;
        if !tool.is_empty() && !tools.contains(tool) {
            tools.push(tool.clone());
        }
    }
    for tool in own.tools() {
        if !tools.iter().any(|t| t == tool) {
            tools.push(tool.to_owned());
        }
    }
    let armor_prof = class.map_or(String::new(), |c| {
        let more = [
            (ctx.picked("divine-order", "protector"), ArmorKind::Heavy),
            (ctx.picked("primal-order", "warden"), ArmorKind::Medium),
        ];
        let known: Vec<ArmorKind> = c
            .armor
            .iter()
            .copied()
            .chain(more.into_iter().filter(|(on, _)| *on).map(|(_, a)| a))
            .chain(
                second
                    .clone()
                    .flat_map(|p| p.class.multiclass.armor.clone()),
            )
            .chain(own.armor())
            .collect();
        let kinds = [
            (ArmorKind::Light, "лёгкие"),
            (ArmorKind::Medium, "средние"),
            (ArmorKind::Heavy, "тяжёлые"),
            (ArmorKind::Shield, "щиты"),
        ];
        let names = kinds.iter().filter(|(k, _)| known.contains(k));
        names.map(|(_, name)| *name).collect::<Vec<_>>().join(", ")
    });

    let current = sheet.hp.current.map_or(hp_max, |c| c.min(hp_max));
    let mut d = Derived {
        resources: progress::resources(sheet, &mods),
        line: line(&ctx),
        scores,
        mods,
        prof,
        ac: ac.clamp(0, 99) as u8,
        hp_max,
        hp: current,
        hit_die,
        hit_dice: hit_dice(sheet),
        dice_text: multi::dice_text(sheet),
        growth: multi::growth(sheet, &own_scores),
        initiative: initiative as i8,
        speed,
        darkvision,
        passive_perception: (10 + perception).max(0) as u8,
        carried: carried_weight(sheet),
        bag: bag(sheet),
        attuned: sheet
            .inventory
            .iter()
            .filter(|i| i.instance.as_ref().is_some_and(|m| m.attuned))
            .count() as u8,
        capacity: u16::from(scores[Ability::Str.index()]) * 15,
        saves,
        skills,
        attacks,
        actions: Vec::new(),
        magic_text: multi::magic_text(&casters, spellcasting.as_ref()),
        spellcasting,
        casters,
        features,
        armor_prof: if armor_prof.is_empty() {
            "нет".into()
        } else {
            armor_prof
        },
        weapon_prof: class.map_or(String::new(), |c| {
            let more = ctx
                .parts
                .iter()
                .any(|p| !p.first && p.class.multiclass.martial);
            let more = more || crate::own::martial(sheet);
            if martial_order(sheet) || more && !c.weapons.martial {
                "простое и воинское оружие".into()
            } else {
                c.weapons_text.clone()
            }
        }),
        tool_prof: tools.join(", "),
        explain,
        skill_picks: ctx.skill_picks(),
        expertise_picks: ctx.expertise_picks(),
        mastery_picks: ctx.mastery_picks(),
        issues: Vec::new(),
    };
    d.issues = issues(&ctx, &d);
    forms::apply(form, &mut d);
    d.actions = crate::casting::hero_actions(sheet, &d);
    d
}

/// «Эльф · Следопыт 5 · Солдат».
fn line(ctx: &Ctx) -> String {
    let mut parts = Vec::new();
    if let Some(s) = ctx.species {
        parts.push(s.name.clone());
    }
    let classes: Vec<_> = (ctx.parts.iter())
        .map(|p| format!("{} {}", p.class.name, p.level))
        .collect();
    if !classes.is_empty() {
        parts.push(classes.join(" / "));
    }
    if let Some(b) = ctx.background {
        parts.push(b.name.clone());
    }
    parts.join(" · ")
}

/// Стандартные языки SRD 5.2.1, из которых герой выбирает два (кроме Общего).
pub fn standard_languages() -> &'static [String] {
    let all = &rules::srd().meta.languages;
    &all[1..all.len().min(10)]
}

/// Число видов оружия для «Оружейного мастерства» по классу и уровню.
pub fn mastery_picks(class: &str, level: u8) -> u8 {
    match class {
        "fighter" => match level {
            0..=3 => 3,
            4..=9 => 4,
            10..=15 => 5,
            _ => 6,
        },
        "barbarian" => match level {
            0..=3 => 2,
            4..=9 => 3,
            _ => 4,
        },
        "paladin" | "ranger" | "rogue" => 2,
        _ => 0,
    }
}

/// «Защитник» жреца и «Страж» друида владеют воинским оружием.
fn martial_order(sheet: &Sheet) -> bool {
    crate::options::picked(sheet, "divine-order", "protector")
        || crate::options::picked(sheet, "primal-order", "warden")
}

fn weapon_proficient(c: &Class, w: &crate::srd::Weapon) -> bool {
    if !w.martial {
        return c.weapons.simple;
    }
    c.weapons.martial
        || c.weapons
            .martial_with
            .iter()
            .any(|p| w.properties.contains(p))
}

fn attacks(ctx: &Ctx, mods: &[i8; 6], prof: u8, gear: &crate::worn::Gift) -> Vec<Attack> {
    let str_m = i32::from(mods[Ability::Str.index()]);
    let dex_m = i32::from(mods[Ability::Dex.index()]);
    let p = i32::from(prof);
    let monk_level = ctx.sheet.class_level("monk");
    let monk = monk_level > 0;
    let archery = ctx.has_feat("archery");
    let two_weapons = ctx.has_feat("two-weapon-fighting");
    let mut weapons: Vec<&Item> = ctx.equipped().filter(|i| i.weapon.is_some()).collect();
    let arms: Vec<_> = ctx
        .sheet
        .inventory
        .iter()
        .filter(|i| i.equipped)
        .filter_map(|i| Some((i, crate::arms::arm(&i.item), i.instance.as_ref()?)))
        .filter(|(_, arm, m)| arm.is_some() || m.template.base.is_some())
        // Без настройки магия молчит, а бить можно как обычным оружием.
        .map(|(i, arm, m)| (i, arm, m.attuned || !m.template.attunement))
        .collect();
    // Оружие из сумки тоже в списке: по правилам 2024 его достают как часть
    // атаки. Сначала то, что в руках.
    for item in ctx
        .sheet
        .inventory
        .iter()
        .filter(|i| !i.equipped)
        .filter_map(|i| rules::item(&i.item))
        .filter(|i| i.weapon.is_some())
    {
        if !weapons.iter().any(|w| w.id == item.id) {
            weapons.push(item);
        }
    }
    let mut seen = Vec::new();
    let mut out = Vec::new();
    let strike =
        |name: &str, id: &str, w: &crate::srd::Weapon, arm: Option<&crate::arms::Arm>, plus: i8| {
            let plus = i32::from(plus);
            let sun = arm.is_some_and(|a| a.id == "sun-blade");
            // «Наручи стрельбы»: владение луками и +2 к их урону.
            let bow = gear.bows != 0 && matches!(id, "longbow" | "shortbow");
            let hurt = plus + if bow { i32::from(gear.bows) } else { 0 };
            let finesse = sun || w.properties.contains(&WeaponProperty::Finesse);
            let monk_weapon =
                monk && !w.ranged && (!w.martial || w.properties.contains(&WeaponProperty::Light));
            // «Договор клинка»: рукопашным оружием договора бьют Харизмой.
            let pact = !w.ranged && crate::options::invocation(ctx.sheet, "pact-of-the-blade");
            let own = if w.ranged {
                dex_m
            } else if finesse || monk_weapon {
                str_m.max(dex_m)
            } else {
                str_m
            };
            let ability = if pact {
                own.max(i32::from(mods[Ability::Cha.index()]))
            } else {
                own
            };
            // «Солнечным клинком» владеет и тот, кто владеет короткими мечами.
            let proficient = ctx.weapon_proficient(w)
                || martial_order(ctx.sheet)
                || pact
                || bow
                || sun
                    && rules::item("shortsword")
                        .and_then(|i| i.weapon.as_ref())
                        .is_some_and(|w| ctx.weapon_proficient(w));
            let mut to_hit = ability + plus + if proficient { p } else { 0 };
            if archery && w.ranged {
                to_hit += 2;
            }
            let mut notes = Vec::new();
            if let Some(r) = &w.range {
                notes.push(format!("дист. {r}"));
            }
            if w.properties.contains(&WeaponProperty::Reach) {
                notes.push("досягаемость 10 фт".into());
            }
            if let Some(v) = &w.versatile {
                notes.push(format!("двумя руками {}", with_mod(v, ability + hurt)));
            }
            if !proficient {
                notes.push("без владения".into());
            }
            // «Лук энергии» создаёт стрелы сам.
            let ammo = ammo_of(id).filter(|_| arm.is_none_or(|a| a.id != "energy-bow"));
            let load = ammo.and_then(|a| crate::ammo::loaded(ctx.sheet, a));
            let shots = ammo.map(|_| load.map_or(0, |i| i.qty));
            let signal = load.is_some_and(crate::ammo::signal);
            if let (Some(item), Some(n)) = (ammo.and_then(rules::item), shots) {
                let name = load.map_or(&item.name, |i| &i.name);
                notes.push(format!("{}: {n}", name.to_lowercase()));
            }
            let bare = with_mod(&w.damage, ability + hurt);
            let loads = ammo.map_or_else(Vec::new, |a| {
                crate::ammo::loads(ctx.sheet, a, &bare, &w.damage_type)
            });
            let tip = load.map_or(0, |i| i32::from(crate::ammo::plus(i)));
            let (to_hit, hurt) = (to_hit + tip, hurt + tip);
            let mastered = ctx.sheet.masteries.iter().any(|m| m == id);
            if mastered {
                notes.push(format!("мастерство: {}", w.mastery.to_lowercase()));
            }
            Attack {
                extra: load
                    .and_then(crate::ammo::extra)
                    .cloned()
                    .into_iter()
                    .collect(),
                load: load.map(|i| i.id.clone()),
                loads,
                signal,
                mastery: mastered.then(|| w.mastery.clone()),
                ability_mod: ability.clamp(-10, 10) as i8,
                mastery_dc: (8 + ability + p).clamp(0, 30) as u8,
                offhand: w.properties.contains(&WeaponProperty::Light).then(|| {
                    let own = if two_weapons { ability } else { ability.min(0) };
                    with_mod(&w.damage, own + hurt)
                }),
                cleave: (mastered && w.mastery == "Рассечение")
                    .then(|| with_mod(&w.damage, ability.min(0) + hurt)),
                loading: w.properties.contains(&WeaponProperty::Loading),
                strength: !w.ranged && ability == str_m,
                finesse,
                two_handed: !w.ranged && w.properties.contains(&WeaponProperty::TwoHanded),
                monk: monk_weapon,
                pact,
                ammo: ammo.map(str::to_owned),
                shots,
                name: name.to_owned(),
                to_hit: to_hit as i8,
                damage: with_mod(&w.damage, ability + hurt),
                damage_type: if sun {
                    "излучение".into()
                } else if arm.is_some_and(|a| a.id == "energy-bow") {
                    "силовое поле".into()
                } else {
                    w.damage_type.clone()
                },
                note: notes.join(", "),
                ranged: w.ranged,
                arm: arm.map(|a| format!("magic/{}", a.id)),
            }
        };
    for item in weapons {
        if seen.contains(&item.id) {
            continue;
        }
        seen.push(item.id.clone());
        if let Some(w) = &item.weapon {
            out.push(strike(&item.name, &item.id, w, None, 0));
        }
    }
    for (item, arm, tuned) in arms {
        let arm = arm.filter(|_| tuned);
        let base = crate::worn::base(item);
        let Some(w) = base.and_then(|b| b.weapon.as_ref()) else {
            continue;
        };
        let id = base.map_or("", |b| b.id.as_str());
        let made = item.instance.as_ref().map(|m| &m.template);
        // Свои кости урона у оружия мастера.
        let own = made
            .filter(|t| t.base.is_some())
            .and_then(|t| t.damage.clone());
        let w = &crate::srd::Weapon {
            damage: own.unwrap_or_else(|| w.damage.clone()),
            ..w.clone()
        };
        let plus = match arm {
            Some(a) => crate::arms::plus(a, item),
            None if tuned => crate::worn::made(item).strike,
            None => 0,
        };
        let mut melee = strike(&item.name, id, w, arm, plus);
        if tuned {
            melee.extra.extend(made.and_then(|t| t.extra.clone()));
        }
        // «Дварфийский метатель» бьёт и в руке, и в броске.
        let thrown = arm
            .is_some_and(|a| a.id == "dwarven-thrower")
            .then(|| Attack {
                name: format!("{} · бросок", item.name),
                note: "дист. 20/60, возвращается в руку".into(),
                ranged: true,
                ..melee.clone()
            });
        out.push(melee);
        out.extend(thrown);
    }
    // Безоружный удар есть у всех.
    let (dmg, ability) = if monk {
        let die = match monk_level {
            1..=4 => "1d6",
            5..=10 => "1d8",
            11..=16 => "1d10",
            _ => "1d12",
        };
        let a = str_m.max(dex_m);
        (with_mod(die, a), a)
    } else {
        ((1 + str_m).max(0).to_string(), str_m)
    };
    // «Доспех демона»: когти вместо кулаков; у монаха берём кость больше.
    let claws = i32::from(gear.claws);
    let dmg = match (gear.claws, monk_level >= 11) {
        (true, false) => with_mod("1d8", ability + 1),
        (true, true) => with_mod(if monk_level >= 17 { "1d12" } else { "1d10" }, ability + 1),
        _ => dmg,
    };
    out.push(Attack {
        name: UNARMED.into(),
        to_hit: (ability + p + claws) as i8,
        damage: dmg,
        damage_type: if gear.claws {
            "рубящий"
        } else {
            "дробящий"
        }
        .into(),
        note: String::new(),
        ranged: false,
        arm: None,
        mastery: None,
        extra: Vec::new(),
        ability_mod: 0,
        mastery_dc: 0,
        offhand: None,
        cleave: None,
        loading: false,
        strength: ability == str_m,
        finesse: false,
        two_handed: false,
        monk,
        pact: false,
        ammo: None,
        shots: None,
        load: None,
        loads: Vec::new(),
        signal: false,
    });
    out
}

/// Ключ листа «создано ячеек этого круга»: живут до долгого отдыха.
pub const MADE_SLOT: &str = "made-slot:";

fn spell_stats(ctx: &Ctx, mods: &[i8; 6], prof: u8) -> Option<SpellStats> {
    let p = i32::from(prof);
    if let Some((part, c)) = ctx.casters().next() {
        let (mut slots, pact_level, pact) = multi::all_slots(ctx);
        // Лишние ячейки, созданные из очков чародейства.
        for (i, n) in slots.iter_mut().enumerate() {
            let made = format!("{MADE_SLOT}{}", i + 1);
            *n += ctx.sheet.resources_spent.get(&made).copied().unwrap_or(0);
        }
        let m = i32::from(mods[c.ability.index()]);
        return Some(SpellStats {
            ability: c.ability,
            dc: (8 + p + m).max(0) as u8,
            attack: (p + m) as i8,
            slots,
            pact_level,
            pact,
            cantrips_max: ctx.cantrips_max(&part.class.id),
            prepared_max: ctx.prepared_max(&part.class.id),
            max_level: ctx.max_spell_level(&part.class.id),
        });
    }
    // Не заклинатель, но есть заклинания от черты или вида.
    let feat_list = ctx
        .background
        .filter(|b| b.feat == "magic-initiate")
        .and_then(|b| b.feat_list.clone())
        .or_else(|| {
            ctx.sheet
                .feats
                .iter()
                .find(|f| f.feat == "magic-initiate")
                .map(|f| f.list.clone())
        });
    let ability = match (feat_list.as_deref(), ctx.lineage) {
        (Some("wizard"), _) => Ability::Int,
        (Some(_), _) => Ability::Wis,
        (None, Some(l)) if !l.cantrips.is_empty() => Ability::Int,
        _ => crate::own::casting(ctx.sheet)?,
    };
    let m = i32::from(mods[ability.index()]);
    Some(SpellStats {
        ability,
        dc: (8 + p + m).max(0) as u8,
        attack: (p + m) as i8,
        slots: [0; 9],
        pact_level: 0,
        pact: 0,
        cantrips_max: 0,
        prepared_max: 0,
        max_level: 0,
    })
}

/// Виды урона, к которым у героя врождённое сопротивление (вид, наследие).
pub fn resists(sheet: &Sheet) -> Vec<String> {
    let mut worn = crate::worn::total(sheet).resist;
    worn.extend(crate::own::Passive::of(sheet).resist);
    let Some(s) = rules::species(&sheet.species) else {
        return worn;
    };
    let own = s.traits.iter().flat_map(|t| &t.resist);
    let line = s.lineages.iter().filter(|l| l.id == sheet.lineage);
    let mut out: Vec<String> = own.chain(line.flat_map(|l| &l.resist)).cloned().collect();
    out.extend(chosen_resists(sheet).map(str::to_owned));
    out.append(&mut worn);
    out
}

/// Сопротивления от выбора внутри умений: стихия дракона, «Стойкость
/// исчадия», «Защита природы».
fn chosen_resists(sheet: &Sheet) -> impl Iterator<Item = &'static str> {
    use crate::options::picks;
    let kind = |id: &str| match id {
        "acid" => "кислота",
        "bludgeoning" => "дробящий",
        "cold" | "polar" => "холод",
        "fire" | "arid" => "огонь",
        "lightning" | "temperate" => "электричество",
        "necrotic" => "некротический",
        "piercing" => "колющий",
        "poison" | "tropical" => "яд",
        "psychic" => "психический",
        "radiant" => "излучение",
        "slashing" => "рубящий",
        _ => "звук",
    };
    let groups = [
        ("draconic", 6, "elemental-affinity"),
        ("fiend", 10, "fiendish-resilience"),
        ("land", 10, "circle-land"),
    ];
    groups
        .into_iter()
        .filter(|(sub, level, _)| sheet.sub(sub, *level))
        .flat_map(|(_, _, group)| picks(sheet, group))
        .map(|id| kind(id))
        .collect::<Vec<_>>()
        .into_iter()
}

/// Чем стреляет это оружие: id боеприпаса SRD.
pub fn ammo_of(weapon: &str) -> Option<&'static str> {
    Some(match weapon {
        "longbow" | "shortbow" => "arrows",
        "light-crossbow" | "heavy-crossbow" | "hand-crossbow" => "bolts",
        "sling" => "sling-bullets",
        "blowgun" => "needles",
        "musket" | "pistol" => "firearm-bullets",
        _ => return None,
    })
}

/// Удар кулаком: есть у всех.
pub const UNARMED: &str = "Безоружный удар";

/// Сколько атак даёт действие «Атака» («Дополнительная атака», SRD 5.2.1).
pub fn attacks_per_action(sheet: &Sheet) -> u16 {
    // От нескольких классов атаки не складываются: берётся лучшее.
    let of = |c: multi::ClassLevel| match (c.class, c.level) {
        ("fighter", 20..) => 4,
        ("fighter", 11..) => 3,
        ("fighter" | "barbarian" | "monk" | "paladin" | "ranger", 5..) => 2,
        ("warlock", _) if crate::options::invocation(sheet, "devouring-blade") => 3,
        ("warlock", _) if crate::options::invocation(sheet, "thirsting-blade") => 2,
        _ => 1,
    };
    sheet.classes().map(of).max().unwrap_or(1)
}

/// Рывок и Отход бонусным действием: плут и монах со 2 уровня.
pub fn nimble(sheet: &Sheet) -> bool {
    sheet.is("rogue", 2) || sheet.is("monk", 2)
}

/// Надет ли тяжёлый доспех.
pub fn heavy_armor(sheet: &Sheet) -> bool {
    body_armor(sheet).is_some_and(|(_, a)| a.category == ArmorKind::Heavy)
}

/// Надетый доспех: обычный или магический; из нескольких — лучший.
pub fn body_armor(sheet: &Sheet) -> Option<(&'static Item, &'static crate::srd::Armor)> {
    worn_armor(sheet)
        .filter(|(_, a)| a.category != ArmorKind::Shield)
        .max_by_key(|(_, a)| a.base)
}

/// Щит на руке.
pub fn shield_on(sheet: &Sheet) -> bool {
    worn_armor(sheet).any(|(_, a)| a.category == ArmorKind::Shield)
}

fn worn_armor(
    sheet: &Sheet,
) -> impl Iterator<Item = (&'static Item, &'static crate::srd::Armor)> + '_ {
    sheet
        .inventory
        .iter()
        .filter(|i| i.equipped)
        .filter_map(crate::worn::armor)
}

/// Лёгкое оружие в руках — названиями атак. Два одинаковых клинка из одной
/// стопки — два названия, если для второго есть свободная рука.
pub fn held_light(sheet: &Sheet) -> Vec<String> {
    let light = |i: &crate::sheet::InventoryItem| -> Option<String> {
        let (weapon, name) = match crate::arms::arm(&i.item) {
            Some(_) => (crate::worn::base(i)?.weapon.as_ref()?, i.name.clone()),
            None => match rules::item(&i.item) {
                Some(item) => (item.weapon.as_ref()?, item.name.clone()),
                None => (crate::worn::base(i)?.weapon.as_ref()?, i.name.clone()),
            },
        };
        weapon
            .properties
            .contains(&WeaponProperty::Light)
            .then_some(name)
    };
    let (mut busy, mut held, mut spare) = (0, Vec::new(), Vec::new());
    for i in sheet.inventory.iter().filter(|i| i.equipped) {
        match light(i) {
            Some(name) => {
                if i.qty > 1 {
                    spare.push(name.clone());
                }
                held.push(name);
            }
            None => busy += usize::from(hands(i)),
        }
    }
    // Второй клинок из стопки — только в руку, где нет другого оружия.
    held.append(&mut spare);
    held.truncate(2_usize.saturating_sub(busy));
    held
}

fn features(ctx: &Ctx) -> Vec<FeatureLine> {
    let mut out = Vec::new();
    if let Some(s) = ctx.species {
        for t in &s.traits {
            out.push(FeatureLine {
                name: t.name.clone(),
                text: t.text.clone(),
                source: s.name.clone(),
            });
        }
        if let Some(l) = ctx.lineage {
            out.push(FeatureLine {
                name: format!("{}: {}", s.lineage_label, l.name),
                text: l.summary.clone(),
                source: s.name.clone(),
            });
        }
    }
    for p in &ctx.parts {
        let c = p.class;
        let generic = |name: &str| name == "Увеличение характеристик" || name == "Эпический дар";
        for f in c
            .features
            .iter()
            .filter(|f| f.level <= p.level && !generic(&f.name))
        {
            out.push(FeatureLine {
                name: f.name.clone(),
                text: f.text.clone(),
                source: format!("{} {}", c.name, f.level),
            });
        }
        if let Some(sc) = p.subclass {
            for f in sc.features.iter().filter(|f| f.level <= p.level) {
                out.push(FeatureLine {
                    name: f.name.clone(),
                    text: f.text.clone(),
                    source: format!("{} {}", sc.name, f.level),
                });
            }
        }
    }
    // Языки: Общий, два стандартных на выбор и то, что даёт класс.
    let mut langs = vec!["Общий".to_owned()];
    langs.extend(ctx.sheet.languages.iter().cloned());
    if ctx.sheet.is("rogue", 1) {
        langs.push("Воровской жаргон".into());
    }
    if ctx.sheet.is("druid", 1) {
        langs.push("Друидический".into());
    }
    out.push(FeatureLine {
        name: "Языки".into(),
        text: langs.join(", "),
        source: "Персонаж".into(),
    });
    for id in ctx.feat_ids() {
        if let Some(f) = rules::feat(id)
            && f.id != "ability-score-improvement"
        {
            out.push(FeatureLine {
                name: f.name.clone(),
                text: f.summary.clone(),
                source: "Черта".into(),
            });
        }
    }
    out
}

/// Заклинания каждого класса: СЛ и атака по его характеристике.
fn casters(ctx: &Ctx, mods: &[i8; 6], prof: u8, gear: &crate::worn::Gift) -> Vec<Caster> {
    let own = |(p, c): (&Part, &crate::srd::Casting)| {
        let bonus = i32::from(prof) + i32::from(mods[c.ability.index()]);
        Caster {
            class: p.class.id.clone(),
            name: p.class.name.clone(),
            ability: c.ability,
            dc: ((8 + bonus).max(0) as u8).saturating_add_signed(gear.spell_dc),
            attack: bonus as i8 + gear.spell_attack,
            cantrips_max: ctx.cantrips_max(&p.class.id),
            prepared_max: ctx.prepared_max(&p.class.id),
            max_level: ctx.max_spell_level(&p.class.id),
        }
    };
    ctx.casters().map(own).collect()
}

/// Что ещё не выбрано — по шагам конструктора.
fn issues(ctx: &Ctx, d: &Derived) -> Vec<Issue> {
    let s = ctx.sheet;
    let mut out = Vec::new();
    let mut add = |step: u8, text: &str| {
        out.push(Issue {
            step,
            text: text.to_owned(),
            later: false,
        })
    };
    // 1. Вид
    match ctx.species {
        None => add(1, "Выберите вид."),
        Some(sp) => {
            if !sp.lineages.is_empty() && ctx.lineage.is_none() {
                add(
                    1,
                    &format!("Выберите: {}.", sp.lineage_label.to_lowercase()),
                );
            }
            if sp.origin_feat && !s.feats.iter().any(|f| f.source == "species") {
                add(1, "Выберите черту происхождения.");
            }
        }
    }
    // 2. Класс
    match ctx.class() {
        None => add(2, "Выберите класс."),
        Some(_) => {
            for p in ctx.parts.iter().filter(|p| unpicked(p)) {
                let label = p.class.subclass_label.to_lowercase();
                add(2, &format!("Выберите: {label}."));
            }
            for style in ctx.styles() {
                if !s.feats.iter().any(|f| f.source == style) {
                    add(2, "Выберите боевой стиль.");
                }
            }
            let masteries = ctx.mastery_picks().saturating_sub(s.masteries.len() as u8);
            if masteries > 0 {
                add(
                    2,
                    &format!("Выберите оружие для «Оружейного мастерства»: ещё {masteries}."),
                );
            }
            for (src, l) in ctx.feat_levels() {
                match s.feats.iter().find(|f| f.source == src) {
                    None => add(2, &format!("Выберите черту {l} уровня.")),
                    Some(pick) => {
                        let need = rules::feat(&pick.feat).map_or(0, |f| f.ability_points);
                        if pick.abilities.iter().sum::<u8>() < need {
                            add(2, &format!("Распределите прибавку черты {l} уровня."));
                        }
                    }
                }
            }
        }
    }
    // 3. Предыстория
    if ctx.background.is_none() {
        add(3, "Выберите предысторию.");
    }
    if s.languages.len() < 2 {
        add(3, "Выберите два языка кроме Общего.");
    }
    // 4. Характеристики
    if s.base.contains(&0) {
        add(4, "Распределите все шесть значений.");
    }
    if ctx.background.is_some() && s.bonus.iter().sum::<u8>() < 3 {
        add(
            4,
            "Распределите бонусы предыстории (+2 и +1 или +1 трижды).",
        );
    }
    // 5. Навыки
    if (s.skills.len() as u8) < d.skill_picks {
        add(
            5,
            &format!(
                "Выберите навыки: ещё {}.",
                d.skill_picks - s.skills.len() as u8
            ),
        );
    }
    if (s.expertise.len() as u8) < d.expertise_picks {
        add(5, "Выберите навыки с компетентностью.");
    }
    // 6. Снаряжение
    if ctx.class().is_some() && s.class_kit.is_none() {
        add(6, "Выберите снаряжение класса.");
    }
    if ctx.background.is_some() && s.background_kit.is_none() {
        add(6, "Выберите снаряжение предыстории.");
    }
    // «Игровой набор (на выбор)» и подобное: вид выбирается в мастере героя.
    for it in &s.inventory {
        let generic = rules::item(&it.item).is_some_and(|i| {
            rules::items().any(|v| v.variant_of.as_deref() == Some(i.id.as_str()))
        });
        if generic {
            add(6, &format!("Выберите вид: «{}».", it.name));
        }
    }
    // 7. Заклинания
    for c in &d.casters {
        let (cantrips, spells) = s.class_spells(&c.class);
        let of = match d.casters.len() {
            1 => String::new(),
            _ => format!(" ({})", c.name.to_lowercase()),
        };
        if (cantrips.len() as u8) < c.cantrips_max {
            add(7, &format!("Выберите заговоры{of}."));
        }
        if (spells.len() as u8) < c.prepared_max {
            add(7, &format!("Выберите подготовленные заклинания{of}."));
        }
    }
    let initiate = |p: &crate::sheet::FeatPick| {
        let (c, l) = sanitize::initiate_counts(&p.spells);
        c < 2 || l < 1
    };
    let bg_initiate = ctx.background.is_some_and(|b| b.feat == "magic-initiate");
    if (bg_initiate && initiate(&s.background_feat))
        || s.feats
            .iter()
            .any(|f| f.feat == "magic-initiate" && initiate(f))
    {
        add(7, "Выберите заклинания черты «Посвящённый в магию».");
    }
    // 8. Облик
    if s.name.trim().is_empty() {
        add(8, "Дайте герою имя.");
    }
    // Выбор внутри умений: метамагия, воззвания, божественный порядок.
    if !ctx.parts.iter().any(unpicked) {
        out.extend(
            crate::options::missing(s)
                .into_iter()
                .map(|(g, left)| Issue {
                    step: 2,
                    text: if left > 1 {
                        format!("Не выбрано: {}, ещё {left}.", g.name.to_lowercase())
                    } else {
                        format!("Не выбрано: {}.", g.name.to_lowercase())
                    },
                    later: true,
                }),
        );
    }
    out
}

/// Подкласс положен, но ещё не выбран.
fn unpicked(p: &Part) -> bool {
    p.level >= 3 && p.subclass.is_none()
}

/// Среднее значение кости хитов (за уровень): к10 → 6.
pub fn average_hp(hit_die: u8) -> u8 {
    hit_die / 2 + 1
}
