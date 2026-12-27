//! Схема контента правил (SRD 5.2): виды, классы, предыстории, черты,
//! снаряжение, заклинания.
//!
//! Данные лежат в `systems/dnd5e/content/srd/*.json` и читаются и сервером (расчёты листа,
//! проверка выбора), и веб-интерфейсом (конструктор, позже — вики). Формат
//! общий: у каждой записи есть `id`, `name`, `summary` (одна-две фразы) и
//! `text` (Markdown, полный текст статьи; заполняется импортом в этапе 4).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Характеристика.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "dnd5e/")]
pub enum Ability {
    Str,
    Dex,
    Con,
    Int,
    Wis,
    Cha,
}

impl Ability {
    pub const ALL: [Ability; 6] = [
        Ability::Str,
        Ability::Dex,
        Ability::Con,
        Ability::Int,
        Ability::Wis,
        Ability::Cha,
    ];

    /// Индекс в массивах `[_; 6]` (порядок как в [`Ability::ALL`]).
    pub fn index(self) -> usize {
        self as usize
    }
}

/// Навык.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub enum Skill {
    Acrobatics,
    AnimalHandling,
    Arcana,
    Athletics,
    Deception,
    History,
    Insight,
    Intimidation,
    Investigation,
    Medicine,
    Nature,
    Perception,
    Performance,
    Persuasion,
    Religion,
    SleightOfHand,
    Stealth,
    Survival,
}

impl Skill {
    pub const ALL: [Skill; 18] = [
        Skill::Acrobatics,
        Skill::AnimalHandling,
        Skill::Arcana,
        Skill::Athletics,
        Skill::Deception,
        Skill::History,
        Skill::Insight,
        Skill::Intimidation,
        Skill::Investigation,
        Skill::Medicine,
        Skill::Nature,
        Skill::Perception,
        Skill::Performance,
        Skill::Persuasion,
        Skill::Religion,
        Skill::SleightOfHand,
        Skill::Stealth,
        Skill::Survival,
    ];

    pub fn ability(self) -> Ability {
        use Ability::*;
        match self {
            Skill::Athletics => Str,
            Skill::Acrobatics | Skill::SleightOfHand | Skill::Stealth => Dex,
            Skill::Arcana
            | Skill::History
            | Skill::Investigation
            | Skill::Nature
            | Skill::Religion => Int,
            Skill::AnimalHandling
            | Skill::Insight
            | Skill::Medicine
            | Skill::Perception
            | Skill::Survival => Wis,
            Skill::Deception | Skill::Intimidation | Skill::Performance | Skill::Persuasion => Cha,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub enum Size {
    Small,
    Medium,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub enum School {
    Abjuration,
    Conjuration,
    Divination,
    Enchantment,
    Evocation,
    Illusion,
    Necromancy,
    Transmutation,
}

/// Весь контент правил одним целым (собирается из файлов `systems/dnd5e/content/srd`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct Srd {
    pub meta: SrdMeta,
    pub species: Vec<Species>,
    pub classes: Vec<Class>,
    pub backgrounds: Vec<Background>,
    pub feats: Vec<Feat>,
    pub items: Vec<Item>,
    pub spells: Vec<Spell>,
}

/// Справочные таблицы: названия характеристик, навыков, школ магии.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct SrdMeta {
    /// Указание источника и лицензии (CC‑BY‑4.0).
    pub source: String,
    pub abilities: Vec<AbilityInfo>,
    pub skills: Vec<SkillInfo>,
    pub schools: Vec<SchoolInfo>,
    pub alignments: Vec<String>,
    pub languages: Vec<String>,
    /// Опыт, нужный для уровней 1–20.
    pub xp: Vec<u32>,
    /// Бюджет опыта встречи на одного персонажа по уровню 1–20:
    /// низкая, средняя и высокая сложность (SRD 5.2, «Combat Encounters»).
    #[serde(default)]
    pub xp_budget: Vec<[u32; 3]>,
    /// Опыт за существо по показателю опасности («1/2» → 100).
    #[serde(default)]
    pub cr_xp: std::collections::BTreeMap<String, u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct AbilityInfo {
    pub id: Ability,
    pub name: String,
    /// Сокращение: «Сил», «Лвк».
    pub short: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct SkillInfo {
    pub id: Skill,
    pub name: String,
    pub ability: Ability,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct SchoolInfo {
    pub id: School,
    pub name: String,
}

/// Именованное свойство или умение с описанием.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct Trait {
    pub name: String,
    pub text: String,
    /// Сопротивление этим видам урона действует всегда.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub resist: Vec<String>,
}

/// Выбор навыков: `count` из `from` (пустой `from` — любые).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct SkillChoice {
    pub count: u8,
    #[serde(default)]
    pub from: Vec<Skill>,
}

// ---------------------------------------------------------------------------
// Виды
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct Species {
    pub id: String,
    pub name: String,
    pub summary: String,
    #[serde(default)]
    pub text: String,
    pub sizes: Vec<Size>,
    pub speed: u8,
    #[serde(default)]
    pub darkvision: u16,
    pub traits: Vec<Trait>,
    /// Как называется выбор наследия: «Эльфийское наследие», «Драконий предок».
    #[serde(default)]
    pub lineage_label: String,
    #[serde(default)]
    pub lineages: Vec<Lineage>,
    #[serde(default)]
    pub skill_choice: Option<SkillChoice>,
    /// Даёт черту происхождения на выбор (человек).
    #[serde(default)]
    pub origin_feat: bool,
    /// Дополнительные хиты за уровень (дварф).
    #[serde(default)]
    pub hp_per_level: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct Lineage {
    pub id: String,
    pub name: String,
    pub summary: String,
    #[serde(default)]
    pub speed: Option<u8>,
    #[serde(default)]
    pub darkvision: Option<u16>,
    /// Заговоры, которые даёт наследие (id заклинаний).
    #[serde(default)]
    pub cantrips: Vec<String>,
    /// Сопротивление этим видам урона действует всегда.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub resist: Vec<String>,
}

// ---------------------------------------------------------------------------
// Классы
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub enum ArmorKind {
    Light,
    Medium,
    Heavy,
    Shield,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub enum WeaponProperty {
    Ammunition,
    Finesse,
    Heavy,
    Light,
    Loading,
    Reach,
    Thrown,
    TwoHanded,
    Versatile,
}

impl WeaponProperty {
    pub fn name(self) -> &'static str {
        match self {
            WeaponProperty::Ammunition => "боеприпасы",
            WeaponProperty::Finesse => "фехтовальное",
            WeaponProperty::Heavy => "тяжёлое",
            WeaponProperty::Light => "лёгкое",
            WeaponProperty::Loading => "перезарядка",
            WeaponProperty::Reach => "досягаемость",
            WeaponProperty::Thrown => "метательное",
            WeaponProperty::TwoHanded => "двуручное",
            WeaponProperty::Versatile => "универсальное",
        }
    }
}

/// Владение оружием: простое, воинское, воинское с одним из свойств.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct WeaponProf {
    pub simple: bool,
    pub martial: bool,
    #[serde(default)]
    pub martial_with: Vec<WeaponProperty>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub enum CasterKind {
    /// Полный заклинатель (бард, жрец, друид, чародей, волшебник).
    Full,
    /// Половинный (паладин, следопыт): ячейки как у полного вдвое меньшего уровня.
    Half,
    /// Магия договора (колдун).
    Pact,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct Casting {
    pub ability: Ability,
    pub kind: CasterKind,
    /// Число заговоров на уровнях 1–20 (пусто — заговоров нет).
    #[serde(default)]
    pub cantrips: Vec<u8>,
    /// Число подготовленных заклинаний на уровнях 1–20.
    pub prepared: Vec<u8>,
}

/// Значение, которое появляется с уровня (`level`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct LevelValue {
    pub level: u8,
    pub value: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct Feature {
    pub level: u8,
    pub name: String,
    pub text: String,
}

/// Набор стартового снаряжения («А» или «Б»).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct Kit {
    pub label: String,
    #[serde(default)]
    pub items: Vec<KitItem>,
    /// Золото в наборе.
    #[serde(default)]
    pub gold: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct KitItem {
    /// id предмета из `items`.
    pub item: String,
    #[serde(default = "one")]
    pub qty: u16,
}

fn one() -> u16 {
    1
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct Class {
    pub id: String,
    pub name: String,
    pub summary: String,
    #[serde(default)]
    pub text: String,
    pub hit_die: u8,
    /// Основные характеристики (в конструкторе подсвечены латунью).
    pub primary: Vec<Ability>,
    pub saves: Vec<Ability>,
    pub skills: SkillChoice,
    /// Ещё навыки из списка класса по уровням (варвар 3: «Знание дикости»).
    #[serde(default)]
    pub skill_bonus: Vec<LevelValue>,
    pub armor: Vec<ArmorKind>,
    pub weapons: WeaponProf,
    /// Владение оружием словами — для листа.
    pub weapons_text: String,
    #[serde(default)]
    pub tools: String,
    pub equipment: Vec<Kit>,
    #[serde(default)]
    pub spellcasting: Option<Casting>,
    /// Защита без доспеха: 10 + Лвк + эта характеристика (варвар, монах).
    #[serde(default)]
    pub unarmored: Option<Ability>,
    /// Прибавка к скорости без тяжёлого доспеха по уровням.
    #[serde(default)]
    pub speed_bonus: Vec<LevelValue>,
    /// Что даёт класс, взятый вторым.
    #[serde(default)]
    pub multiclass: Multiclass,
    /// Уровни, на которых даётся черта (увеличение характеристик).
    pub feat_levels: Vec<u8>,
    /// Компетентность: сколько навыков на каком уровне.
    #[serde(default)]
    pub expertise: Vec<LevelValue>,
    /// Уровень, на котором выбирается боевой стиль (0 — нет).
    #[serde(default)]
    pub fighting_style: u8,
    #[serde(default)]
    pub save_grants: Vec<SaveGrant>,
    pub features: Vec<Feature>,
    /// Как называется подкласс: «Путь варвара», «Божественный домен».
    pub subclass_label: String,
    pub subclasses: Vec<Subclass>,
}

/// Класс, взятый вторым (SRD 5.2.1): требования и урезанный список владений.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, export_to = "dnd5e/")]
pub struct Multiclass {
    /// Достаточно любой из основных характеристик (воин), а не всех.
    pub any: bool,
    /// Воинское оружие.
    pub martial: bool,
    pub armor: Vec<ArmorKind>,
    /// Навыков на выбор из списка класса.
    pub skills: u8,
    pub tools: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct Subclass {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub features: Vec<Feature>,
    /// Защита без доспеха: 10 + Лвк + эта характеристика (драконий чародей).
    #[serde(default)]
    pub unarmored: Option<Ability>,
    #[serde(default)]
    pub hp_per_level: u8,
    /// Дополнительные навыки на выбор (коллегия знаний).
    #[serde(default)]
    pub skills: u8,
}

/// Владение спасбросками, которое приходит с уровнем (плут 15, монах 14).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct SaveGrant {
    pub level: u8,
    pub abilities: Vec<Ability>,
}

// ---------------------------------------------------------------------------
// Предыстории и черты
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct Background {
    pub id: String,
    pub name: String,
    pub summary: String,
    #[serde(default)]
    pub text: String,
    /// Три характеристики, к которым идут +2/+1 или +1/+1/+1.
    pub abilities: Vec<Ability>,
    /// Черта происхождения (id).
    pub feat: String,
    /// Для «Посвящённого в магию» — чей список заклинаний (id класса).
    #[serde(default)]
    pub feat_list: Option<String>,
    pub skills: Vec<Skill>,
    pub tool: String,
    pub equipment: Vec<Kit>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub enum FeatCategory {
    Origin,
    General,
    FightingStyle,
    EpicBoon,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct Feat {
    pub id: String,
    pub name: String,
    pub category: FeatCategory,
    pub summary: String,
    #[serde(default)]
    pub text: String,
    /// Минимальный уровень персонажа.
    #[serde(default)]
    pub level: u8,
    #[serde(default)]
    pub repeatable: bool,
    /// Какие характеристики черта может увеличить (пусто — никакие).
    #[serde(default)]
    pub abilities: Vec<Ability>,
    /// Сколько очков характеристик даёт (1 или 2).
    #[serde(default)]
    pub ability_points: u8,
    /// Предел характеристики после увеличения (20, у эпических даров — 30).
    #[serde(default = "twenty")]
    pub ability_max: u8,
}

fn twenty() -> u8 {
    20
}

// ---------------------------------------------------------------------------
// Снаряжение
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub enum ItemKind {
    Weapon,
    Armor,
    Gear,
    Tool,
    Ammo,
    Focus,
    Pack,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct Item {
    pub id: String,
    pub name: String,
    pub kind: ItemKind,
    /// Цена словами: «15 зм».
    pub cost: String,
    /// Вес в фунтах.
    #[serde(default)]
    pub weight: f32,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub weapon: Option<Weapon>,
    #[serde(default)]
    pub armor: Option<Armor>,
    /// Содержимое набора (для `pack`).
    #[serde(default)]
    pub contents: Vec<KitItem>,
    /// Вид общего предмета: «Лютня» — вид «Музыкального инструмента».
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub variant_of: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct Weapon {
    pub martial: bool,
    pub ranged: bool,
    /// Кость урона: «1d8»; «1» — фиксированный урон.
    pub damage: String,
    pub damage_type: String,
    #[serde(default)]
    pub versatile: Option<String>,
    #[serde(default)]
    pub properties: Vec<WeaponProperty>,
    /// Дистанция: «80/320».
    #[serde(default)]
    pub range: Option<String>,
    pub mastery: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct Armor {
    pub category: ArmorKind,
    /// Базовый КЗ (у щита — прибавка).
    pub base: u8,
    /// Предел бонуса Ловкости: `None` — без предела, `Some(0)` — не добавляется.
    #[serde(default)]
    pub dex_cap: Option<u8>,
    #[serde(default)]
    pub strength: u8,
    #[serde(default)]
    pub stealth_disadvantage: bool,
}

// ---------------------------------------------------------------------------
// Заклинания
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct Spell {
    pub id: String,
    pub name: String,
    /// 0 — заговор.
    pub level: u8,
    pub school: School,
    /// id классов, в списках которых есть заклинание.
    pub classes: Vec<String>,
    pub time: String,
    pub range: String,
    pub components: String,
    pub duration: String,
    #[serde(default)]
    pub concentration: bool,
    #[serde(default)]
    pub ritual: bool,
    pub summary: String,
    #[serde(default)]
    pub text: String,
    /// Требует броска атаки заклинанием.
    #[serde(default)]
    pub attack: bool,
    /// Спасбросок цели.
    #[serde(default)]
    pub save: Option<Ability>,
    /// Урон или лечение на базовом уровне: «8d6».
    #[serde(default)]
    pub damage: Option<String>,
}
