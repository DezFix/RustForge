//! Герой: расчёт листа по правилам SRD 5.2.
//!
//! [`derive`] превращает выбор игрока ([`Sheet`]) в готовые числа ([`Derived`]):
//! характеристики, КЗ, хиты, спасброски, навыки, атаки, ячейки и пояснения
//! «откуда цифры». [`sanitize`] проверяет присланный лист и отбрасывает
//! недопустимое; [`random`] собирает готового героя; [`level_up`] повышает уровень.

pub mod forms;
pub mod progress;
mod random;
mod roll;
mod sanitize;
#[cfg(test)]
mod tests;

use crate::sheet::Sheet;
use crate::sheet::{
    Attack, Derived, Explain, FeatureLine, Issue, Proficiency, SaveLine, SkillLine, SpellStats,
};
use crate::srd::{
    Ability, ArmorKind, Background, CasterKind, Class, Item, Lineage, Skill, Species, Subclass,
    WeaponProperty,
};

use crate::rules;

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

/// Разобранный выбор героя: ссылки на записи SRD.
pub(crate) struct Ctx<'a> {
    pub sheet: &'a Sheet,
    pub species: Option<&'static Species>,
    pub lineage: Option<&'static Lineage>,
    pub class: Option<&'static Class>,
    pub subclass: Option<&'static Subclass>,
    pub background: Option<&'static Background>,
    pub level: u8,
}

impl<'a> Ctx<'a> {
    pub fn new(sheet: &'a Sheet) -> Self {
        let species = rules::species(&sheet.species);
        let class = rules::class(&sheet.class);
        let level = sheet.level.clamp(1, MAX_LEVEL);
        Self {
            sheet,
            species,
            lineage: species.and_then(|s| s.lineages.iter().find(|l| l.id == sheet.lineage)),
            class,
            subclass: class
                .filter(|_| level >= 3)
                .and_then(|c| c.subclasses.iter().find(|s| s.id == sheet.subclass)),
            background: rules::background(&sheet.background),
            level,
        }
    }

    /// Все черты героя (id), включая черту предыстории.
    pub fn feat_ids(&self) -> impl Iterator<Item = &str> {
        let bg = self.background.map(|b| b.feat.as_str());
        bg.into_iter()
            .chain(self.sheet.feats.iter().map(|f| f.feat.as_str()))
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
            s.max((s + epic[i]).min(30))
        })
    }

    pub fn skill_picks(&self) -> u8 {
        let mut n = self.class.map_or(0, |c| {
            let bonus = c.skill_bonus.iter().filter(|b| b.level <= self.level);
            c.skills.count + bonus.map(|b| b.value).sum::<u8>()
        });
        n += self
            .species
            .and_then(|s| s.skill_choice.as_ref())
            .map_or(0, |c| c.count);
        n += self.subclass.map_or(0, |s| s.skills);
        n += 3 * self.feat_ids().filter(|f| *f == "skilled").count() as u8;
        n
    }

    /// «Оружейное мастерство» (SRD 5.2.1): сколько видов оружия освоено.
    pub fn mastery_picks(&self) -> u8 {
        mastery_picks(self.class.map(|c| c.id.as_str()), self.level)
    }

    pub fn expertise_picks(&self) -> u8 {
        self.class.map_or(0, |c| {
            c.expertise
                .iter()
                .filter(|e| e.level <= self.level)
                .map(|e| e.value)
                .sum()
        })
    }

    /// Навыки, которыми герой владеет.
    pub fn proficient_skills(&self) -> Vec<Skill> {
        let mut out: Vec<Skill> = self
            .background
            .map(|b| b.skills.clone())
            .unwrap_or_default();
        for s in &self.sheet.skills {
            if !out.contains(s) {
                out.push(*s);
            }
        }
        out
    }

    pub fn caster(&self) -> Option<&'static crate::srd::Casting> {
        self.class.and_then(|c| c.spellcasting.as_ref())
    }

    /// Самый высокий круг заклинаний, доступный классу.
    pub fn max_spell_level(&self) -> u8 {
        let Some(c) = self.caster() else {
            return 0;
        };
        let (s, pact) = slots(c.kind, self.level);
        if c.kind == CasterKind::Pact {
            return pact;
        }
        s.iter().rposition(|&n| n > 0).map_or(0, |i| i as u8 + 1)
    }

    pub fn cantrips_max(&self) -> u8 {
        self.caster()
            .and_then(|c| c.cantrips.get(usize::from(self.level - 1)).copied())
            .unwrap_or(0)
    }

    pub fn prepared_max(&self) -> u8 {
        self.caster()
            .and_then(|c| c.prepared.get(usize::from(self.level - 1)).copied())
            .unwrap_or(0)
    }

    /// Уровни, на которых классу положена черта (уже достигнутые).
    pub fn feat_levels(&self) -> Vec<u8> {
        self.class.map_or(Vec::new(), |c| {
            c.feat_levels
                .iter()
                .copied()
                .filter(|l| *l <= self.level)
                .collect()
        })
    }

    /// Нужен ли боевой стиль на этом уровне.
    pub fn needs_style(&self) -> bool {
        self.class
            .is_some_and(|c| c.fighting_style > 0 && self.level >= c.fighting_style)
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
    match rules::item(&it.item) {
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
    match rules::item(&it.item) {
        Some(i) => i
            .armor
            .as_ref()
            .is_some_and(|a| a.category == ArmorKind::Shield),
        None => it.armor.is_some() && it.name.to_lowercase().contains("щит"),
    }
}

/// Доспех на тело (не щит).
pub fn is_body_armor(it: &crate::sheet::InventoryItem) -> bool {
    if is_shield(it) {
        return false;
    }
    match rules::item(&it.item) {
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
                || lower.contains("щит");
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
            let slot = if shield {
                "shield"
            } else if group == "armor" {
                "armor"
            } else if group == "weapon" || srd.is_some_and(|i| i.kind == ItemKind::Focus) {
                "hand"
            } else if lower.contains("кольц") || lower.contains("ring") {
                "ring"
            } else if [
                "амулет",
                "ожерель",
                "медальон",
                "подвеск",
                "периапт",
                "amulet",
                "necklace",
                "periapt",
                "medallion",
            ]
            .iter()
            .any(|w| lower.contains(w))
            {
                "neck"
            } else if lower.contains("плащ") || lower.contains("cloak") || lower.contains("мантия")
            {
                "cloak"
            } else {
                ""
            };
            let weight = srd.map_or(it.weight.unwrap_or(0.0), |i| i.weight);
            let cost = srd
                .map(|i| i.cost.clone())
                .or_else(|| it.cost.clone())
                .or_else(|| template.map(|t| t.cost.clone()))
                .unwrap_or_default();
            let mut meta = Vec::new();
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
        }
    }
}

pub fn derive(sheet: &Sheet) -> Derived {
    let ctx = Ctx::new(sheet);
    let level = ctx.level;
    let own_scores = ctx.scores();
    let form = forms::active(sheet);
    let scores = forms::scores(form, own_scores);
    let mods: [i8; 6] = scores.map(modifier);
    let m = |a: Ability| i32::from(mods[a.index()]);
    let prof = prof_bonus(level);
    let p = i32::from(prof);
    let mut explain = Vec::new();

    // --- спасброски ---
    let mut save_prof: Vec<Ability> = ctx.class.map(|c| c.saves.clone()).unwrap_or_default();
    if let Some(c) = ctx.class {
        for g in c.save_grants.iter().filter(|g| g.level <= level) {
            save_prof.extend(g.abilities.iter().copied());
        }
    }
    // Аура защиты паладина: + Хар (минимум +1) ко всем спасброскам.
    let aura = if ctx.class.is_some_and(|c| c.id == "paladin") && level >= 6 {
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
                bonus: (m(a) + if proficient { p } else { 0 } + aura) as i8,
            }
        })
        .collect();

    // --- навыки ---
    let proficient = ctx.proficient_skills();
    let jack = ctx.class.is_some_and(|c| c.id == "bard") && level >= 2;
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
            SkillLine {
                skill: s,
                prof: prof_kind,
                bonus: (m(s.ability()) + extra) as i8,
            }
        })
        .collect::<Vec<_>>();
    let perception = skills
        .iter()
        .find(|s| s.skill == Skill::Perception)
        .map_or(0, |s| i32::from(s.bonus));

    // --- доспех и КЗ ---
    let armor = ctx
        .equipped()
        .filter(|i| {
            i.armor
                .as_ref()
                .is_some_and(|a| a.category != ArmorKind::Shield)
        })
        .max_by_key(|i| i.armor.as_ref().map_or(0, |a| a.base));
    let shield = ctx.equipped().any(|i| {
        i.armor
            .as_ref()
            .is_some_and(|a| a.category == ArmorKind::Shield)
    });
    let dex = m(Ability::Dex);
    let (mut ac, mut ac_formula) = match armor.and_then(|i| i.armor.as_ref().map(|a| (i, a))) {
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
            let unarmored = ctx
                .subclass
                .and_then(|s| s.unarmored)
                .or(ctx.class.and_then(|c| c.unarmored));
            // Монах защищается без доспехов только без щита.
            let monk_shield = ctx.class.is_some_and(|c| c.id == "monk") && shield;
            match unarmored.filter(|_| !monk_shield) {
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
    if shield {
        ac += 2;
        ac_formula.push_str(" + 2 щит");
    }
    if armor.is_some() && ctx.has_feat("defense") {
        ac += 1;
        ac_formula.push_str(" + 1 оборона");
    }
    explain.push(Explain {
        label: "КЗ".into(),
        value: ac.to_string(),
        formula: ac_formula,
    });

    // --- хиты ---
    let hit_die = ctx.class.map_or(8, |c| c.hit_die);
    // Хиты в форме остаются свои: считаются по своему Телосложению.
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
    if let Some(s) = ctx.subclass.filter(|s| s.hp_per_level > 0) {
        hp += i32::from(s.hp_per_level) * i32::from(level);
        hp_formula.push_str(&format!(
            " + {} {}",
            i32::from(s.hp_per_level) * i32::from(level),
            s.name.to_lowercase()
        ));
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
    let heavy = armor
        .and_then(|i| i.armor.as_ref())
        .is_some_and(|a| a.category == ArmorKind::Heavy);
    let monk = ctx.class.is_some_and(|c| c.id == "monk");
    let speed_bonus = ctx
        .class
        .and_then(|c| {
            c.speed_bonus
                .iter()
                .filter(|b| b.level <= level)
                .map(|b| b.value)
                .max()
        })
        .filter(|_| {
            if monk {
                armor.is_none() && !shield
            } else {
                !heavy
            }
        })
        .unwrap_or(0);
    let speed = base_speed + speed_bonus;
    if speed_bonus > 0 {
        explain.push(Explain {
            label: "Скорость".into(),
            value: speed.to_string(),
            formula: format!("{base_speed} вид + {speed_bonus} класс"),
        });
    }
    let darkvision = ctx
        .lineage
        .and_then(|l| l.darkvision)
        .or(ctx.species.map(|s| s.darkvision))
        .unwrap_or(0);

    // --- атаки ---
    let attacks = attacks(&ctx, &mods, prof);

    // --- заклинания ---
    let spellcasting = spell_stats(&ctx, &mods, prof);
    if let Some(s) = &spellcasting {
        explain.push(Explain {
            label: "Сл заклинаний".into(),
            value: s.dc.to_string(),
            formula: format!(
                "8 + {prof} мастерство {} {}",
                signed(m(s.ability)),
                rules::ability_short(s.ability.index())
            ),
        });
    }

    let features = features(&ctx);
    let class = ctx.class;
    // «Игровой набор (на выбор)»: выбранный в наборе вид.
    let gaming = ctx
        .sheet
        .kit_picks
        .get("gaming-set")
        .and_then(|id| rules::item(id))
        .map(|i| format!("Игровой набор ({})", i.name.to_lowercase()));
    let tools: Vec<String> = [
        class.map(|c| c.tools.clone()),
        ctx.background.map(|b| match &gaming {
            Some(g) if b.tool.starts_with("Игровой набор") => g.clone(),
            _ => b.tool.clone(),
        }),
    ]
    .into_iter()
    .flatten()
    .filter(|t| !t.is_empty())
    .collect();
    let armor_prof = class.map_or(String::new(), |c| {
        c.armor
            .iter()
            .map(|a| match a {
                ArmorKind::Light => "лёгкие",
                ArmorKind::Medium => "средние",
                ArmorKind::Heavy => "тяжёлые",
                ArmorKind::Shield => "щиты",
            })
            .collect::<Vec<_>>()
            .join(", ")
    });

    let current = sheet.hp.current.map_or(hp_max, |c| c.min(hp_max));
    let mut d = Derived {
        resources: progress::resources(sheet, mods[Ability::Cha.index()]),
        line: line(&ctx),
        scores,
        mods,
        prof,
        ac: ac.clamp(0, 99) as u8,
        hp_max,
        hp: current,
        hit_die,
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
        spellcasting,
        features,
        armor_prof: if armor_prof.is_empty() {
            "нет".into()
        } else {
            armor_prof
        },
        weapon_prof: class.map_or(String::new(), |c| c.weapons_text.clone()),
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
    if let Some(c) = ctx.class {
        parts.push(format!("{} {}", c.name, ctx.level));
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
pub fn mastery_picks(class: Option<&str>, level: u8) -> u8 {
    match class {
        Some("fighter") => match level {
            0..=3 => 3,
            4..=9 => 4,
            10..=15 => 5,
            _ => 6,
        },
        Some("barbarian") => match level {
            0..=3 => 2,
            4..=9 => 3,
            _ => 4,
        },
        Some("paladin" | "ranger" | "rogue") => 2,
        _ => 0,
    }
}

/// Какое оружие класс может выбрать для «Оружейного мастерства»: варвар —
/// рукопашное простое и воинское, плут — то, которым владеет; прочие — любое
/// простое и воинское, которым владеют.
pub fn mastery_allowed(class: Option<&Class>, w: &crate::srd::Weapon) -> bool {
    let Some(c) = class else {
        return false;
    };
    mastery_picks(Some(&c.id), 1) > 0
        && weapon_proficient(class, w)
        && !(c.id == "barbarian" && w.ranged)
}

fn weapon_proficient(class: Option<&Class>, w: &crate::srd::Weapon) -> bool {
    let Some(c) = class else {
        return false;
    };
    if !w.martial {
        return c.weapons.simple;
    }
    c.weapons.martial
        || c.weapons
            .martial_with
            .iter()
            .any(|p| w.properties.contains(p))
}

fn attacks(ctx: &Ctx, mods: &[i8; 6], prof: u8) -> Vec<Attack> {
    let str_m = i32::from(mods[Ability::Str.index()]);
    let dex_m = i32::from(mods[Ability::Dex.index()]);
    let p = i32::from(prof);
    let monk = ctx.class.is_some_and(|c| c.id == "monk");
    let archery = ctx.has_feat("archery");
    let mut weapons: Vec<&Item> = ctx.equipped().filter(|i| i.weapon.is_some()).collect();
    let arms: Vec<_> = ctx
        .sheet
        .inventory
        .iter()
        .filter(|i| i.equipped)
        .filter_map(|i| Some((i, crate::arms::arm(&i.item)?, i.instance.as_ref()?)))
        .filter(|(_, _, m)| m.attuned || !m.template.attunement)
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
    let strike = |name: &str, id: &str, w: &crate::srd::Weapon, arm: Option<&crate::arms::Arm>| {
        let sun = arm.is_some_and(|a| a.id == "sun-blade");
        let plus = arm.map_or(0, |a| i32::from(a.plus));
        let finesse = sun || w.properties.contains(&WeaponProperty::Finesse);
        let monk_weapon =
            monk && !w.ranged && (!w.martial || w.properties.contains(&WeaponProperty::Light));
        let ability = if w.ranged {
            dex_m
        } else if finesse || monk_weapon {
            str_m.max(dex_m)
        } else {
            str_m
        };
        // «Солнечным клинком» владеет и тот, кто владеет короткими мечами.
        let proficient = weapon_proficient(ctx.class, w)
            || sun
                && rules::item("shortsword")
                    .and_then(|i| i.weapon.as_ref())
                    .is_some_and(|w| weapon_proficient(ctx.class, w));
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
            notes.push(format!("двумя руками {}", with_mod(v, ability + plus)));
        }
        if !proficient {
            notes.push("без владения".into());
        }
        let mastered = ctx.sheet.masteries.iter().any(|m| m == id);
        if mastered {
            notes.push(format!("мастерство: {}", w.mastery.to_lowercase()));
        }
        Attack {
            extra: Vec::new(),
            mastery: mastered.then(|| w.mastery.clone()),
            ability_mod: ability.clamp(-10, 10) as i8,
            mastery_dc: (8 + ability + p).clamp(0, 30) as u8,
            name: name.to_owned(),
            to_hit: to_hit as i8,
            damage: with_mod(&w.damage, ability + plus),
            damage_type: if sun {
                "излучение".into()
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
            out.push(strike(&item.name, &item.id, w, None));
        }
    }
    for (item, arm, magic) in arms {
        let bases = crate::arms::bases(arm);
        let base = bases
            .iter()
            .find(|b| magic.base.as_deref() == Some(&b.id))
            .or(bases.first());
        let Some(w) = base.and_then(|b| b.weapon.as_ref()) else {
            continue;
        };
        let melee = strike(&item.name, base.map_or("", |b| b.id.as_str()), w, Some(arm));
        // «Дварфийский метатель» бьёт и в руке, и в броске.
        let thrown = (arm.id == "dwarven-thrower").then(|| Attack {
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
        let die = match ctx.level {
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
    out.push(Attack {
        name: "Безоружный удар".into(),
        to_hit: (ability + p) as i8,
        damage: dmg,
        damage_type: "дробящий".into(),
        note: String::new(),
        ranged: false,
        arm: None,
        mastery: None,
        extra: Vec::new(),
        ability_mod: 0,
        mastery_dc: 0,
    });
    out
}

fn spell_stats(ctx: &Ctx, mods: &[i8; 6], prof: u8) -> Option<SpellStats> {
    let p = i32::from(prof);
    if let Some(c) = ctx.caster() {
        let (slots, pact) = slots(c.kind, ctx.level);
        let m = i32::from(mods[c.ability.index()]);
        return Some(SpellStats {
            ability: c.ability,
            dc: (8 + p + m).max(0) as u8,
            attack: (p + m) as i8,
            slots,
            pact_level: pact,
            cantrips_max: ctx.cantrips_max(),
            prepared_max: ctx.prepared_max(),
            max_level: ctx.max_spell_level(),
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
        _ => return None,
    };
    let m = i32::from(mods[ability.index()]);
    Some(SpellStats {
        ability,
        dc: (8 + p + m).max(0) as u8,
        attack: (p + m) as i8,
        slots: [0; 9],
        pact_level: 0,
        cantrips_max: 0,
        prepared_max: 0,
        max_level: 0,
    })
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
    if let Some(c) = ctx.class {
        let generic = |name: &str| name == "Увеличение характеристик" || name == "Эпический дар";
        for f in c
            .features
            .iter()
            .filter(|f| f.level <= ctx.level && !generic(&f.name))
        {
            out.push(FeatureLine {
                name: f.name.clone(),
                text: f.text.clone(),
                source: format!("{} {}", c.name, f.level),
            });
        }
        if let Some(sc) = ctx.subclass {
            for f in sc.features.iter().filter(|f| f.level <= ctx.level) {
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
    match ctx.sheet.class.as_str() {
        "rogue" => langs.push("Воровской жаргон".into()),
        "druid" => langs.push("Друидический".into()),
        _ => {}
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

/// Что ещё не выбрано — по шагам конструктора.
fn issues(ctx: &Ctx, d: &Derived) -> Vec<Issue> {
    let s = ctx.sheet;
    let mut out = Vec::new();
    let mut add = |step: u8, text: &str| {
        out.push(Issue {
            step,
            text: text.to_owned(),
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
    match ctx.class {
        None => add(2, "Выберите класс."),
        Some(c) => {
            if ctx.level >= 3 && ctx.subclass.is_none() {
                add(
                    2,
                    &format!("Выберите: {}.", c.subclass_label.to_lowercase()),
                );
            }
            if ctx.needs_style() && !s.feats.iter().any(|f| f.source == "style") {
                add(2, "Выберите боевой стиль.");
            }
            let masteries = ctx.mastery_picks().saturating_sub(s.masteries.len() as u8);
            if masteries > 0 {
                add(
                    2,
                    &format!("Выберите оружие для «Оружейного мастерства»: ещё {masteries}."),
                );
            }
            for l in ctx.feat_levels() {
                let src = format!("level{l}");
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
    if ctx.class.is_some() && s.class_kit.is_none() {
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
    if let Some(sp) = &d.spellcasting {
        if (s.cantrips.len() as u8) < sp.cantrips_max {
            add(7, "Выберите заговоры.");
        }
        if (s.spells.len() as u8) < sp.prepared_max {
            add(7, "Выберите подготовленные заклинания.");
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
    out
}

/// Повысить уровень: +1 уровень и прибавка хитов (`gain` — бросок или среднее).
pub fn level_up(sheet: &mut Sheet, gain: u8) -> Result<(), String> {
    if sheet.level >= MAX_LEVEL {
        return Err("Уже 20 уровень.".into());
    }
    if rules::class(&sheet.class).is_none() {
        return Err("Сначала выберите класс.".into());
    }
    sheet.hp_rolls.truncate(usize::from(sheet.level - 1));
    sheet.hp_rolls.push(gain);
    sheet.level += 1;
    sheet.level_hp = None;
    Ok(())
}

/// Среднее значение кости хитов (за уровень): к10 → 6.
pub fn average_hp(hit_die: u8) -> u8 {
    hit_die / 2 + 1
}
