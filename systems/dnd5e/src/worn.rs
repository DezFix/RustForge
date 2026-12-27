//! Надетые магические предметы: что они дают сами, пока на герое. Данные — в
//! `content/srd/worn.json`; что делается руками, там же, с причиной.

use std::sync::OnceLock;

use serde::Deserialize;

use crate::sheet::{InventoryItem, Sheet};
use crate::srd::{Ability, Armor, ArmorKind, Item, Skill};

/// Сколько колец действует разом (решение проекта: два слота).
pub const RINGS: usize = 2;
/// Сколько камней Иуна кружит вокруг головы.
pub const STONES: usize = 3;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Score {
    pub ability: Ability,
    /// Становится таким, если было меньше.
    #[serde(default)]
    pub at: u8,
    /// Увеличивается на столько, но не выше `max`.
    #[serde(default)]
    pub add: u8,
    #[serde(default)]
    pub max: u8,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillPlus {
    pub skill: Skill,
    pub bonus: i8,
}

/// Что даёт предмет. Несколько предметов складываются в один [`Gift`].
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Gift {
    pub ac: i8,
    /// Бонус к КЗ, пока нет ни доспеха, ни щита.
    pub bare_ac: i8,
    /// Без доспеха базовая КЗ — это число и Ловкость.
    pub base_ac: u8,
    /// Бонус к КЗ против дальнобойных атак.
    pub ranged_ac: i8,
    pub saves: i8,
    /// Бонус ко всем проверкам характеристик, инициатива — тоже проверка.
    pub checks: i8,
    pub skills: Vec<SkillPlus>,
    /// Преимущество в этих навыках.
    pub edges: Vec<Skill>,
    /// Преимущество на инициативу.
    pub initiative: bool,
    /// Преимущество спасбросков: `spell` — от магии, иначе id состояния.
    pub save_edges: Vec<String>,
    pub spell_attack: i8,
    pub spell_dc: i8,
    pub scores: Vec<Score>,
    /// Бонус мастерства.
    pub prof: u8,
    pub resist: Vec<String>,
    pub immune: Vec<String>,
    pub vulnerable: Vec<String>,
    /// Состояния, которых у героя не бывает.
    pub conditions: Vec<String>,
    /// Заклинания, которые не наносят урона (id SRD).
    pub proof: Vec<String>,
    pub speed_at_least: u8,
    /// Прибавка к скорости ходьбы, футы.
    pub speed: u8,
    /// Бонус к атаке и урону этим же оружием.
    pub strike: i8,
    /// Скорость не падает от тяжёлого доспеха.
    pub unburdened: bool,
    /// Труднопроходимая местность не стоит лишнего.
    pub easy_terrain: bool,
    pub climb_same: bool,
    pub swim: u16,
    pub swim_same: bool,
    pub fly_same: bool,
    pub hover: bool,
    /// Падение без урона.
    pub soft: bool,
    pub darkvision: u16,
    /// Прибавка, если тёмное зрение уже есть.
    pub darkvision_more: u16,
    pub truesight: u16,
    /// Критическое попадание по герою — обычное.
    pub no_crits: bool,
    /// Доспех не мешает Скрытности и не требует Силы.
    pub quiet: bool,
    /// Безоружный удар 1к8 рубящий, +1 к атаке и урону.
    pub claws: bool,
    /// Владение луками и бонус к их урону.
    pub bows: i8,
    pub hp_per_level: u8,
    /// С этими существами: ваши атаки с преимуществом, их — с помехой.
    pub duel: Option<crate::creature::CreatureType>,
    /// Атаки заклинаниями по герою — с помехой.
    pub spellguard: bool,
    /// Сопротивление урону от атак дальнобойным оружием.
    pub arrowproof: bool,
    /// Атаки по герою с помехой, пока он не получил урон.
    pub displaced: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Variant {
    pub id: String,
    pub label: String,
    /// Полное название предмета.
    pub name: String,
    #[serde(default)]
    pub gift: Gift,
}

/// Предмет, который действует сам, или причина, почему не действует.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Worn {
    /// id статьи без приставки `magic/`.
    pub id: String,
    /// Каким доспехом бывает: категория или id обычного доспеха.
    #[serde(default)]
    pub bases: Vec<String>,
    #[serde(default)]
    pub without: Vec<String>,
    /// Действует «при вас»: надевать не нужно, только настройка.
    #[serde(default)]
    pub carried: bool,
    #[serde(default)]
    pub except_species: String,
    #[serde(default)]
    pub gift: Gift,
    #[serde(default)]
    pub variants: Vec<Variant>,
    /// Что остаётся мастеру и почему.
    #[serde(default)]
    pub manual: String,
}

#[derive(Deserialize)]
struct Data {
    slots: std::collections::BTreeMap<String, Vec<String>>,
    items: Vec<Worn>,
}

fn data() -> &'static Data {
    static D: OnceLock<Data> = OnceLock::new();
    D.get_or_init(|| {
        serde_json::from_str(include_str!("../content/srd/worn.json"))
            .unwrap_or_else(|e| panic!("content/srd/worn.json: {e}"))
    })
}

/// Описание по статье инвентаря («magic/ring-of-protection»).
pub fn worn(article: &str) -> Option<&'static Worn> {
    let id = article.strip_prefix("magic/")?;
    data().items.iter().find(|w| w.id == id)
}

/// Куда надевается магический предмет SRD; `None` — не из справочника.
pub fn slot(article: &str) -> Option<&'static str> {
    let id = article.strip_prefix("magic/")?;
    let own = data()
        .slots
        .iter()
        .find(|(_, ids)| ids.iter().any(|i| i == id));
    if let Some((slot, _)) = own {
        return Some(slot);
    }
    let kind = &crate::content::magic_items()
        .iter()
        .find(|m| m.id == id)?
        .kind;
    Some(match kind.split_whitespace().next()? {
        "Кольцо" => "ring",
        "Посох" | "Жезл" | "Волшебная" => "hand",
        "Оружие" if id.starts_with("ammunition") => "",
        "Оружие" => "hand",
        "Доспех" if kind.contains("(щит)") => "shield",
        "Доспех" => "armor",
        _ => "",
    })
}

/// Обычные доспехи, которыми может быть этот предмет.
pub fn bases(w: &Worn) -> Vec<&'static Item> {
    let fits = |i: &Item, a: &Armor| {
        w.bases.iter().any(|b| match b.as_str() {
            "light" => a.category == ArmorKind::Light,
            "medium" => a.category == ArmorKind::Medium,
            "heavy" => a.category == ArmorKind::Heavy,
            id => id == i.id,
        }) && !w.without.contains(&i.id)
    };
    let mut all: Vec<_> = crate::rules::srd()
        .items
        .iter()
        .filter(|i| i.armor.as_ref().is_some_and(|a| fits(i, a)))
        .collect();
    // Названные по порядку, иначе первой — кираса: её и берём, пока мастер не
    // выбрал другое.
    let named = |i: &Item| w.bases.iter().position(|b| *b == i.id);
    all.sort_by_key(|i| named(i).unwrap_or(usize::from(i.id != "breastplate")));
    all
}

/// Свойство, которое мастер выбирает для своего предмета.
#[derive(Deserialize)]
pub struct Prop {
    pub id: String,
    pub values: Vec<PropValue>,
}

#[derive(Deserialize)]
pub struct PropValue {
    pub id: String,
    pub gift: Gift,
}

/// Списки свойств: те же данные читает интерфейс.
pub fn props() -> &'static [Prop] {
    static P: OnceLock<Vec<Prop>> = OnceLock::new();
    P.get_or_init(|| {
        serde_json::from_str(include_str!("../content/props.json"))
            .unwrap_or_else(|e| panic!("content/props.json: {e}"))
    })
}

/// Что даёт выбранная строка; `None` — такой в списках нет.
pub fn prop_gift(p: &crate::inventory::ItemProp) -> Option<&'static Gift> {
    let prop = props().iter().find(|x| x.id == p.prop)?;
    Some(&prop.values.iter().find(|v| v.id == p.value)?.gift)
}

/// Все свойства предмета мастера вместе.
pub fn made(it: &InventoryItem) -> Gift {
    it.instance
        .as_ref()
        .map(|m| sum(&m.template))
        .unwrap_or_default()
}

fn sum(t: &crate::inventory::ItemTemplate) -> Gift {
    let mut out = Gift::default();
    for g in t.props.iter().filter_map(prop_gift) {
        out.add(g);
        out.strike += g.strike;
    }
    out
}

/// Что даёт предмет мастера — готовой строкой для статьи и карточки.
pub fn gives(t: &crate::inventory::ItemTemplate) -> String {
    let mut all = vec![sum(t).describe()];
    if let Some(e) = &t.extra {
        let dice = e.damage.replace('d', "к");
        all.push(format!("при попадании ещё {dice} {}", e.damage_type));
    }
    if t.signal {
        all.push("свистит, слышно за 600 футов, без урона".into());
    }
    all.retain(|x| !x.is_empty());
    all.join("; ")
}

/// Обычный предмет, которым является магический: оружие или доспех.
pub fn base(it: &InventoryItem) -> Option<&'static Item> {
    if let Some(id) = it.instance.as_ref().and_then(|m| m.template.base.as_ref()) {
        return crate::rules::item(id);
    }
    let all = match (crate::arms::arm(&it.item), worn(&it.item)) {
        (Some(arm), _) => crate::arms::bases(arm),
        (None, Some(w)) => bases(w),
        _ => return None,
    };
    let chosen = it.instance.as_ref().and_then(|m| m.base.as_deref());
    all.iter()
        .find(|i| chosen == Some(&i.id))
        .or(all.first())
        .copied()
}

/// Доспех или щит: обычный из SRD или основа магического.
pub fn armor(it: &InventoryItem) -> Option<(&'static Item, &'static Armor)> {
    let item = crate::rules::item(&it.item).or_else(|| base(it))?;
    Some((item, item.armor.as_ref()?))
}

/// Варианты предмета («+1», «огонь»): выбирает мастер.
pub fn variants(article: &str) -> &'static [Variant] {
    worn(article)
        .map(|w| w.variants.as_slice())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| crate::arms::variants(article))
}

/// Выбранный вариант; старый предмет без выбора — первый.
pub fn variant(it: &InventoryItem) -> Option<&'static Variant> {
    let all = variants(&it.item);
    let chosen = it.instance.as_ref().and_then(|m| m.variant.as_deref());
    all.iter().find(|v| chosen == Some(&v.id)).or(all.first())
}

/// Действует ли предмет: надет (или просто при герое) и настроен.
fn works(it: &InventoryItem, w: Option<&Worn>) -> bool {
    let tuned = it
        .instance
        .as_ref()
        .is_none_or(|m| m.attuned || !m.template.attunement);
    tuned && (it.equipped || w.is_some_and(|w| w.carried))
}

/// Действующие предметы героя: название и что дают. Одинаковые предметы не
/// складываются («Сочетание магических эффектов», SRD 5.2.1).
pub fn active(sheet: &Sheet) -> Vec<(&InventoryItem, Gift)> {
    let mut seen: Vec<(&str, &str)> = Vec::new();
    let mut out = Vec::new();
    for it in &sheet.inventory {
        let Some(w) = worn(&it.item) else {
            // Предмет мастера: свойства выбраны списком.
            let own = it
                .instance
                .as_ref()
                .is_some_and(|m| !m.template.props.is_empty());
            let key = if it.item.is_empty() {
                it.id.as_str()
            } else {
                it.item.as_str()
            };
            if own && works(it, None) && !seen.contains(&(key, "")) {
                seen.push((key, ""));
                out.push((it, made(it)));
            }
            continue;
        };
        if !works(it, Some(w))
            || (!w.except_species.is_empty() && w.except_species == sheet.species)
        {
            // Дварфу пояс дварфов даёт только Телосложение.
            if works(it, Some(w)) {
                let scores = w.gift.scores.clone();
                out.push((
                    it,
                    Gift {
                        scores,
                        ..Gift::default()
                    },
                ));
            }
            continue;
        }
        let pick = variant(it).filter(|_| !w.variants.is_empty());
        let key = (w.id.as_str(), pick.map_or("", |v| v.id.as_str()));
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        let mut gift = w.gift.clone();
        if let Some(v) = pick {
            gift.add(&v.gift);
        }
        out.push((it, gift));
    }
    out
}

/// Всё надетое вместе.
pub fn total(sheet: &Sheet) -> Gift {
    let mut out = Gift::default();
    // В зверином облике снаряжение сливается с телом и не действует.
    if merged(sheet) {
        return out;
    }
    for (_, g) in active(sheet) {
        out.add(&g);
    }
    out
}

/// Снаряжение слилось с телом: облик зверя без своего оружия.
pub fn merged(sheet: &Sheet) -> bool {
    crate::hero::forms::active(sheet).is_some_and(|f| !f.beast.is_empty() && !f.keep_weapons)
}

impl Gift {
    pub fn add(&mut self, o: &Gift) {
        self.ac += o.ac;
        self.bare_ac += o.bare_ac;
        self.base_ac = self.base_ac.max(o.base_ac);
        self.ranged_ac += o.ranged_ac;
        self.saves += o.saves;
        self.checks += o.checks;
        self.skills.extend(o.skills.iter().cloned());
        self.edges.extend(&o.edges);
        self.initiative |= o.initiative;
        self.save_edges.extend(o.save_edges.iter().cloned());
        self.spell_attack += o.spell_attack;
        self.spell_dc += o.spell_dc;
        self.scores.extend(o.scores.iter().cloned());
        self.prof += o.prof;
        self.resist.extend(o.resist.iter().cloned());
        self.immune.extend(o.immune.iter().cloned());
        self.vulnerable.extend(o.vulnerable.iter().cloned());
        self.conditions.extend(o.conditions.iter().cloned());
        self.proof.extend(o.proof.iter().cloned());
        self.speed_at_least = self.speed_at_least.max(o.speed_at_least);
        self.speed += o.speed;
        self.unburdened |= o.unburdened;
        self.easy_terrain |= o.easy_terrain;
        self.climb_same |= o.climb_same;
        self.swim = self.swim.max(o.swim);
        self.swim_same |= o.swim_same;
        self.fly_same |= o.fly_same;
        self.hover |= o.hover;
        self.soft |= o.soft;
        self.darkvision = self.darkvision.max(o.darkvision);
        self.darkvision_more = self.darkvision_more.max(o.darkvision_more);
        self.truesight = self.truesight.max(o.truesight);
        self.no_crits |= o.no_crits;
        self.quiet |= o.quiet;
        self.claws |= o.claws;
        self.bows += o.bows;
        self.hp_per_level += o.hp_per_level;
        self.duel = self.duel.or(o.duel);
        self.spellguard |= o.spellguard;
        self.arrowproof |= o.arrowproof;
        self.displaced |= o.displaced;
    }

    /// Характеристики с надетым: сначала прибавки, потом «становится N».
    pub fn scores(&self, own: [u8; 6]) -> [u8; 6] {
        let mut out = own;
        for s in &self.scores {
            let v = &mut out[s.ability.index()];
            *v = (*v).max((*v + s.add).min(s.max));
        }
        for s in &self.scores {
            let v = &mut out[s.ability.index()];
            *v = (*v).max(s.at);
        }
        out
    }

    /// Тёмное зрение с надетым.
    pub fn sees_dark(&self, own: u16) -> u16 {
        if own > 0 && self.darkvision_more > 0 {
            (own + self.darkvision_more).max(self.darkvision)
        } else {
            own.max(self.darkvision)
        }
    }

    /// Что предмет даёт, словами: для листа.
    pub fn describe(&self) -> String {
        use crate::rules::{ability_name, skill_name};
        let mut out: Vec<String> = Vec::new();
        let mut plus = |label: &str, n: i8| {
            if n != 0 {
                out.push(format!("{label} {n:+}"));
            }
        };
        plus("КЗ", self.ac);
        plus("КЗ без доспеха и щита", self.bare_ac);
        plus("КЗ против дальнобойных атак", self.ranged_ac);
        plus("спасброски", self.saves);
        plus("проверки характеристик", self.checks);
        plus("атака и урон этим оружием", self.strike);
        plus("атака заклинаниями", self.spell_attack);
        plus("СЛ заклинаний", self.spell_dc);
        plus("бонус мастерства", self.prof as i8);
        plus("урон луков", self.bows);
        plus("хиты за уровень", self.hp_per_level as i8);
        for s in &self.skills {
            out.push(format!("{} {:+}", skill_name(s.skill), s.bonus));
        }
        for s in &self.scores {
            let name = ability_name(s.ability.index());
            out.push(if s.at > 0 {
                format!("{name} {}", s.at)
            } else {
                format!("{name} +{} (до {})", s.add, s.max)
            });
        }
        let mut list = |label: &str, items: Vec<String>| {
            if !items.is_empty() {
                out.push(format!("{label}: {}", items.join(", ")));
            }
        };
        let mut up: Vec<String> = self.edges.iter().map(|s| skill_name(*s).into()).collect();
        if self.initiative {
            up.push("инициатива".into());
        }
        up.extend(self.save_edges.iter().map(|s| match s.as_str() {
            "spell" => "спасброски от магии".into(),
            id => format!(
                "спасброски от состояния «{}»",
                crate::magic::condition_title(id)
            ),
        }));
        if let Some(k) = self.duel {
            up.push(format!("атаки против: {}", k.title().to_lowercase()));
        }
        list("преимущество", up);
        list("сопротивление", self.resist.clone());
        let mut proof = self.immune.clone();
        proof.extend(
            self.conditions
                .iter()
                .map(|c| format!("«{}»", crate::magic::condition_title(c))),
        );
        proof.extend(
            self.proof
                .iter()
                .filter_map(|id| Some(format!("«{}»", crate::rules::spell(id)?.name))),
        );
        list("иммунитет", proof);
        list("уязвимость", self.vulnerable.clone());
        let flags = [
            (
                self.base_ac > 0,
                format!("КЗ без доспеха {} + Лвк", self.base_ac),
            ),
            (
                self.speed_at_least > 0,
                format!("скорость не ниже {} фт", self.speed_at_least),
            ),
            (self.speed > 0, format!("скорость +{} фт", self.speed)),
            (self.unburdened, "тяжёлый доспех не замедляет".into()),
            (
                self.easy_terrain,
                "труднопроходимая местность не мешает".into(),
            ),
            (self.climb_same, "лазание со своей скоростью".into()),
            (self.swim > 0, format!("плавание {} фт", self.swim)),
            (self.swim_same, "плавание со своей скоростью".into()),
            (self.fly_same, "полёт со своей скоростью, парение".into()),
            (self.soft, "падение без урона".into()),
            (
                self.darkvision > 0,
                format!("тёмное зрение {} фт", self.darkvision),
            ),
            (
                self.truesight > 0,
                format!("истинное зрение {} фт", self.truesight),
            ),
            (
                self.no_crits,
                "критические попадания по вам — обычные".into(),
            ),
            (
                self.quiet,
                "доспех не мешает Скрытности и не требует Силы".into(),
            ),
            (self.claws, "безоружный удар 1к8 рубящий, +1".into()),
            (
                self.spellguard,
                "атаки заклинаниями по вам с помехой".into(),
            ),
            (
                self.arrowproof,
                "сопротивление урону дальнобойного оружия".into(),
            ),
            (
                self.displaced,
                "атаки по вам с помехой, пока вы не ранены в этом раунде".into(),
            ),
        ];
        out.extend(flags.into_iter().filter(|(on, _)| *on).map(|(_, t)| t));
        out.join("; ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hero::{UNARMED, derive};
    use crate::inventory::{ItemInstance, ItemTemplate};
    use crate::sheet::Derived;

    /// Надетый и настроенный магический предмет.
    fn magic(id: &str, variant: Option<&str>, base: Option<&str>) -> InventoryItem {
        let m = crate::content::magic_items()
            .iter()
            .find(|m| m.id == id)
            .unwrap_or_else(|| panic!("нет статьи {id}"));
        InventoryItem {
            id: format!("m-{id}-{}", variant.unwrap_or("")),
            item: format!("magic/{id}"),
            name: m.name.clone(),
            qty: 1,
            equipped: true,
            weight: None,
            kind: None,
            damage: None,
            armor: None,
            cost: None,
            image: None,
            instance: Some(ItemInstance {
                template: ItemTemplate {
                    kind: m.kind.clone(),
                    attunement: m.attunement,
                    ..Default::default()
                },
                description: String::new(),
                charges: 0,
                attuned: m.attunement,
                spell: None,
                base: base.map(str::to_owned),
                variant: variant.map(str::to_owned),
            }),
        }
    }

    fn plain(id: &str) -> InventoryItem {
        InventoryItem {
            item: id.into(),
            id: id.into(),
            name: id.into(),
            instance: None,
            ..magic("ring-of-protection", None, None)
        }
    }

    /// Воин 5 уровня: все характеристики 10.
    fn fighter(items: Vec<InventoryItem>) -> Sheet {
        Sheet {
            class: "fighter".into(),
            species: "human".into(),
            level: 5,
            base: [10; 6],
            hp_rolls: vec![6; 4],
            inventory: items,
            ..Default::default()
        }
    }

    fn with(items: Vec<InventoryItem>) -> Derived {
        derive(&fighter(items))
    }

    fn save(d: &Derived, a: Ability) -> i8 {
        d.saves.iter().find(|s| s.ability == a).unwrap().bonus
    }

    #[test]
    fn a_ring_of_protection_helps_only_when_worn_and_attuned() {
        let ring = magic("ring-of-protection", None, None);
        let bare = with(vec![]);
        let d = with(vec![ring.clone()]);
        assert_eq!((d.ac, bare.ac), (11, 10));
        assert_eq!(save(&d, Ability::Wis), save(&bare, Ability::Wis) + 1);
        assert!(
            d.explain
                .iter()
                .any(|e| e.label == "КЗ" && e.formula.contains("+1"))
        );
        let mut off = ring.clone();
        off.equipped = false;
        assert_eq!(with(vec![off]).ac, 10);
        let mut foreign = ring.clone();
        foreign.instance.as_mut().unwrap().attuned = false;
        assert_eq!(with(vec![foreign]).ac, 10);
        // Два одинаковых кольца не складываются, кольцо и плащ — да.
        assert_eq!(with(vec![ring.clone(), ring.clone()]).ac, 11);
        let cloak = magic("cloak-of-protection", None, None);
        assert_eq!(with(vec![ring, cloak]).ac, 12);
    }

    #[test]
    fn magic_armor_uses_its_base_and_bonus() {
        let plate = magic("armor-1-2-or-3", Some("plus-2"), Some("plate-armor"));
        assert_eq!(with(vec![plate.clone()]).ac, 20);
        let shield = magic("shield-1-2-or-3", Some("plus-1"), None);
        assert_eq!(with(vec![plate, shield.clone()]).ac, 23);
        assert_eq!(with(vec![shield]).ac, 13);
        assert_eq!(with(vec![magic("dwarven-plate", None, None)]).ac, 20);
        // Без выбора — кираса +1.
        assert_eq!(with(vec![magic("armor-1-2-or-3", None, None)]).ac, 15);
    }

    /// Без настройки остаются немагические свойства: меч бьёт как обычный,
    /// доспех защищает как обычный (SRD 5.2.1, «Настройка»).
    #[test]
    fn an_unattuned_item_is_an_ordinary_one() {
        let foreign = |id, base| {
            let mut it = magic(id, None, base);
            it.instance.as_mut().unwrap().attuned = false;
            it
        };
        let hit = |it: InventoryItem| {
            let name = it.name.clone();
            let d = with(vec![it]);
            let a = d.attacks.iter().find(|a| a.name == name).cloned();
            a.unwrap_or_else(|| panic!("нет атаки «{name}»"))
        };
        let own = hit(magic("holy-avenger", None, Some("longsword")));
        assert_eq!((own.to_hit, own.damage.as_str()), (6, "1d8+3"));
        let other = hit(foreign("holy-avenger", Some("longsword")));
        assert_eq!((other.to_hit, other.damage.as_str()), (3, "1d8"));
        assert_eq!(other.arm, None, "без настройки магия клинка молчит");
        let plate = foreign("armor-of-invulnerability", Some("plate-armor"));
        let d = with(vec![plate.clone()]);
        assert_eq!(d.ac, 18);
        let warned = |d: &Derived| d.bag[0].info.starts_with("Вы не настроены");
        assert!(warned(&d), "{}", d.bag[0].info);
        let mut tuned = plate;
        tuned.instance.as_mut().unwrap().attuned = true;
        assert!(!warned(&with(vec![tuned])));
        assert!(
            total(&fighter(vec![foreign("armor-of-invulnerability", None)]))
                .resist
                .is_empty()
        );
    }

    #[test]
    fn heavy_armor_beyond_strength_slows() {
        assert_eq!(with(vec![plain("plate-armor")]).speed, 20);
        let mithral = magic("mithral-armor", None, Some("plate-armor"));
        assert_eq!(with(vec![mithral]).speed, 30);
        let boots = magic("boots-of-striding-and-springing", None, None);
        assert_eq!(with(vec![plain("plate-armor"), boots]).speed, 30);
        let ogre = magic("gauntlets-of-ogre-power", None, None);
        assert_eq!(with(vec![plain("plate-armor"), ogre]).speed, 30);
    }

    #[test]
    fn scores_become_what_the_item_says() {
        let d = with(vec![magic("amulet-of-health", None, None)]);
        assert_eq!(d.scores[Ability::Con.index()], 19);
        assert_eq!(d.hp_max, with(vec![]).hp_max + 4 * 5);
        let belt = |v: &str| with(vec![magic("belt-of-giant-strength", Some(v), None)]).scores[0];
        assert_eq!((belt("hill"), belt("storm")), (21, 29));
        let mut strong = fighter(vec![magic("ioun-stone", Some("strength"), None)]);
        strong.base[0] = 19;
        assert_eq!(derive(&strong).scores[0], 20);
        strong.inventory = vec![magic("gauntlets-of-ogre-power", None, None)];
        strong.base[0] = 20;
        assert_eq!(derive(&strong).scores[0], 20);
    }

    #[test]
    fn checks_skills_and_initiative() {
        let bare = with(vec![]);
        let mut stone = magic("stone-of-good-luck-luckstone", None, None);
        // «При вас»: надевать не нужно.
        stone.equipped = false;
        let d = with(vec![stone]);
        assert_eq!(d.initiative, bare.initiative + 1);
        assert_eq!(d.skills[0].bonus, bare.skills[0].bonus + 1);
        assert_eq!(d.passive_perception, bare.passive_perception + 1);
        let d = with(vec![magic("gloves-of-thievery", None, None)]);
        let of = |d: &Derived| {
            let mut all = d.skills.iter();
            all.find(|s| s.skill == Skill::SleightOfHand).unwrap().bonus
        };
        assert_eq!(of(&d), of(&bare) + 5);
        let d = with(vec![magic("ioun-stone", Some("mastery"), None)]);
        assert_eq!(d.prof, bare.prof + 1);
    }

    #[test]
    fn bracers_and_robe_work_without_armor() {
        let bracers = magic("bracers-of-defense", None, None);
        assert_eq!(with(vec![bracers.clone()]).ac, 12);
        assert_eq!(with(vec![bracers.clone(), plain("shield")]).ac, 12);
        assert_eq!(with(vec![bracers, plain("chain-shirt")]).ac, 13);
        let robe = magic("robe-of-the-archmagi", None, None);
        assert_eq!(with(vec![robe.clone()]).ac, 15);
        let mut mage = fighter(vec![robe]);
        mage.class = "wizard".into();
        mage.base[3] = 16;
        let s = derive(&mage).spellcasting.unwrap();
        assert_eq!((s.dc, s.attack), (16, 8));
    }

    #[test]
    fn senses_and_resistances() {
        let goggles = magic("goggles-of-night", None, None);
        assert_eq!(with(vec![goggles.clone()]).darkvision, 60);
        let mut elf = fighter(vec![goggles]);
        elf.species = "elf".into();
        elf.lineage = "high-elf".into();
        assert_eq!(derive(&elf).darkvision, 120);
        let ring = fighter(vec![magic("ring-of-resistance", Some("fire"), None)]);
        assert_eq!(total(&ring).resist, ["огонь"]);
        assert!(crate::hero::resists(&ring).contains(&"огонь".to_owned()));
        // Дварфу пояс даёт только Телосложение.
        let mut dwarf = fighter(vec![magic("belt-of-dwarvenkind", None, None)]);
        assert_eq!(total(&dwarf).resist, ["яд"]);
        dwarf.species = "dwarf".into();
        assert!(total(&dwarf).resist.is_empty());
        assert_eq!(derive(&dwarf).scores[2], 12);
    }

    #[test]
    fn weapons_of_every_kind() {
        let hit = |d: &Derived, name: &str| {
            let mut all = d.attacks.iter();
            let a = all.find(|a| a.name.contains(name)).unwrap();
            (a.to_hit, a.damage.clone(), a.damage_type.clone())
        };
        let mut w = magic("weapon-1-2-or-3", Some("plus-3"), Some("greatsword"));
        w.name = "Оружие +3".into();
        let d = with(vec![w]);
        assert_eq!(hit(&d, "Оружие +3").0, 6);
        assert_eq!(hit(&d, "Оружие +3").1, "2d6+3");
        let d = with(vec![magic("staff-of-striking", None, None)]);
        assert_eq!(hit(&d, "").1, "1d6+3");
        let d = with(vec![
            magic("bracers-of-archery", None, None),
            plain("longbow"),
        ]);
        assert_eq!(hit(&d, "Длинный лук").1, "1d8+2");
        let d = with(vec![magic("demon-armor", None, None)]);
        assert_eq!(hit(&d, UNARMED), (4, "1d8+1".into(), "рубящий".into()));
        let axe = with(vec![magic("berserker-axe", None, None)]);
        assert_eq!(axe.hp_max, with(vec![]).hp_max + 5);
    }

    #[test]
    fn a_beast_shape_swallows_the_gear() {
        let mut s = fighter(vec![
            magic("ring-of-protection", None, None),
            magic("amulet-of-health", None, None),
        ]);
        let own = derive(&s);
        let wolf = crate::content::monsters().iter().find(|m| m.id == "wolf");
        let wolf = wolf.unwrap();
        s.forms = vec![crate::hero::forms::from_beast("f".into(), wolf)];
        s.form = "f".into();
        let d = derive(&s);
        assert_eq!(d.ac, wolf.ac);
        assert_eq!(d.hp_max, own.hp_max);
        assert!(!d.features.iter().any(|f| f.source == "Надето"));
    }

    #[test]
    fn places_on_the_body() {
        for (id, place) in [
            ("ring-of-protection", "ring"),
            ("cloak-of-protection", "cloak"),
            ("robe-of-stars", "robe"),
            ("staff-of-power", "hand"),
            ("wand-of-fear", "hand"),
            ("ring-of-telekinesis", "ring"),
            ("shield-1-2-or-3", "shield"),
            ("armor-1-2-or-3", "armor"),
            ("boots-of-speed", "feet"),
            ("potions-of-healing", ""),
        ] {
            assert_eq!(slot(&format!("magic/{id}")), Some(place), "{id}");
        }
        // «Защита» — не щит.
        let ring = magic("ring-of-protection", None, None);
        assert!(!crate::hero::is_shield(&ring));
        let bag = with(vec![ring, magic("boots-of-elvenkind", None, None)]).bag;
        assert_eq!(
            (bag[0].slot.as_str(), bag[1].slot.as_str()),
            ("ring", "feet")
        );
    }

    /// Числа в данных — те же, что в статьях.
    #[test]
    fn data_matches_the_articles() {
        let all = crate::content::magic_items();
        for w in &data().items {
            let m = all.iter().find(|m| m.id == w.id);
            let m = m.unwrap_or_else(|| panic!("нет статьи {}", w.id));
            for v in w.variants.iter().map(|v| &v.gift).chain([&w.gift]) {
                let has = |n: i8| {
                    let words = [format!("+{n}"), format!("увеличиваются на {n}")];
                    m.id.contains("1-2-or-3") || words.iter().any(|w| m.text.contains(w))
                };
                for n in [
                    v.ac,
                    v.bare_ac,
                    v.ranged_ac,
                    v.saves,
                    v.checks,
                    v.spell_attack,
                ] {
                    assert!(n == 0 || has(n), "{}: +{n}", w.id);
                }
                for s in &v.scores {
                    let n = s.at.max(s.add);
                    assert!(m.text.contains(&n.to_string()), "{}: {n}", w.id);
                }
                for n in [v.darkvision, v.truesight, v.swim] {
                    assert!(n == 0 || m.text.contains(&n.to_string()), "{}: {n}", w.id);
                }
            }
            if !w.bases.is_empty() {
                assert!(!bases(w).is_empty(), "{}", w.id);
            }
        }
        for ids in data().slots.values() {
            for id in ids {
                assert!(all.iter().any(|m| &m.id == id), "нет статьи {id}");
            }
        }
    }

    /// Каждый предмет с постоянным свойством либо действует, либо назван
    /// причиной, почему его ведёт мастер.
    #[test]
    fn nothing_passive_is_forgotten() {
        let once = ["Зель", "Свит", "Масло"];
        let words = [
            "получаете бонус +",
            "обладаете сопротивлением",
            "обладаете Сопротивлением",
            "вы совершаете с преимуществом",
            "вы совершаете с Преимуществом",
        ];
        for m in crate::content::magic_items() {
            let article = format!("magic/{}", m.id);
            if once.iter().any(|k| m.kind.starts_with(k)) {
                continue;
            }
            if words.iter().any(|w| m.text.contains(w)) {
                let known = worn(&article).is_some() || crate::arms::arm(&article).is_some();
                assert!(known, "{} — {}", m.id, m.name);
            }
        }
    }
}
