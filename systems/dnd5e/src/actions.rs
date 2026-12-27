//! Содержимое намерений и событий D&D 5e: что бросить с листа, атаки и
//! заклинания в бою, награды и отдых, экономика, инвентарь.
//!
//! Ядро эти типы не знает: они приходят внутри [`crate::Dnd5eMsg`] и уходят
//! внутри [`crate::Dnd5eEvent`].

use crate::economy::RecipeDraft;
use crate::{
    sheet::Sheet,
    srd::{Ability, Skill},
};
use rustforge_protocol::{
    combat::PlacedArea,
    progress::{DefeatedFoe, RestKind, RestTarget},
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// С чего начать нового героя.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub enum CharacterStart {
    /// Пустой черновик для конструктора.
    Blank,
    /// Полностью готовый случайный герой.
    Random,
    /// Лист из файла (экспорт JSON).
    Import { sheet: Box<Sheet> },
}

/// Что бросить с листа героя (формулу считает сервер).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, export_to = "dnd5e/")]
pub enum SheetRoll {
    Ability {
        ability: Ability,
    },
    Save {
        ability: Ability,
    },
    Skill {
        skill: Skill,
    },
    Initiative,
    /// Попадание оружием (индекс в `derived.attacks`).
    Attack {
        index: u8,
    },
    Damage {
        index: u8,
    },
    SpellAttack,
    /// Урон или лечение заклинания (базовый круг).
    SpellEffect {
        spell: String,
    },
    DeathSave,
    HitDie,
}

/// Чем атаковать: оружием из листа, заклинанием или действием монстра.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", content = "id", rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub enum AttackChoice {
    Weapon(u8),
    /// Дополнительная атака другим лёгким оружием — тем же номером атаки.
    Offhand(u8),
    /// «Рассечение»: удар по второму существу.
    Cleave(u8),
    Spell(String),
    Monster(String),
    /// Безоружный удар без урона: `grapple` — захват, `push` — оттолкнуть,
    /// `prone` — сбить с ног. Занимает одну атаку.
    Unarmed(String),
}

/// Что подготовлено.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, export_to = "dnd5e/")]
pub enum ReadyWhat {
    Attack {
        attack: AttackChoice,
    },
    Spell {
        spell: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        circle: Option<u8>,
    },
    /// Движение до своей скорости.
    Move,
}

/// Повод для подготовленного действия.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, export_to = "dnd5e/")]
pub enum ReadyWhen {
    /// Враг войдёт в досягаемость.
    Reach,
    /// Враг покажется.
    Appear,
    /// Враг атакует союзника.
    Ally,
    /// Враг сотворит заклинание.
    Cast,
    /// Своё условие: когда оно случилось, решает сам участник.
    Other { text: String },
}

/// Действие в бою по правилам D&D.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, export_to = "dnd5e/")]
pub enum BattleAction {
    Attack {
        source: String,
        target: String,
        attack: AttackChoice,
    },
    /// Мастер объявляет заклинание чудовища: герои могут его сорвать.
    Declare {
        source: String,
        spell: String,
    },
    Area {
        source: String,
        spell: String,
        placement: PlacedArea,
    },
    MoveImage {
        source: String,
        key: String,
        x: f32,
        y: f32,
    },
    PreviewArea {
        source: String,
        spell: String,
        placement: PlacedArea,
        request: u32,
    },
    /// Способность существа с областью: дыхание, взгляд. С `preview` только
    /// показывает, кого она заденет.
    Ability {
        source: String,
        name: String,
        placement: PlacedArea,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        preview: Option<u32>,
    },
    ApplyHit {
        entry: u32,
    },
    Effect {
        token: String,
        condition: String,
        rounds: u16,
    },
    EndConcentration {
        token: String,
    },
    /// Высвободиться из захвата: Атлетика или Акробатика против СЛ.
    Escape {
        token: String,
    },
    /// Отпустить схваченного — в любой момент и без затрат хода.
    Release {
        token: String,
        target: String,
    },
    /// «Помощь»: без навыка — отвлечь врага рядом, с навыком — помочь союзнику
    /// с проверкой.
    Help {
        token: String,
        target: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        skill: Option<Skill>,
    },
    /// «Подготовка»: что сделать и по какому поводу — реакцией до начала
    /// своего следующего хода.
    Ready {
        token: String,
        what: ReadyWhat,
        when: ReadyWhen,
    },
    /// Повод, который заметил сам участник, случился.
    Fire {
        token: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        target: Option<String>,
    },
    /// Закончить движение, сделанное реакцией.
    EndMove {
        token: String,
    },
    /// Уровень истощения (0–6) ставит мастер; шестой — смерть.
    Exhaustion {
        token: String,
        level: u8,
    },
    /// Мастер поправил, сколько раз умение существа ещё можно применить.
    SetUses {
        token: String,
        ability: String,
        left: u8,
    },
    /// Легендарное действие с открытой карточки. С `preview` только
    /// показывает, кого заденет область.
    Legendary {
        token: String,
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        target: Option<String>,
        /// Какой атакой, если их на выбор несколько.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        attack: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        placement: Option<PlacedArea>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        preview: Option<u32>,
        /// Куда телепортироваться.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        cell: Option<[i32; 2]>,
    },
    /// Атака после легендарного движения.
    LegendaryStrike {
        token: String,
        target: String,
        attack: String,
    },
    /// Существо в своём логове: на одно легендарное действие и сопротивление
    /// больше.
    Lair {
        token: String,
        on: bool,
    },
    /// «Рывок»: действие за дополнительное движение.
    Dash {
        token: String,
    },
    /// «Отход»: до конца хода движение не вызывает атак по возможности.
    Disengage {
        token: String,
    },
    /// Стандартное действие: `dodge`, `help`, `hide`, `ready`, `search`,
    /// `study`, `influence`, `utilize`.
    Standard {
        token: String,
        what: String,
    },
}

/// Полёт снаряда или вспышка заклинания на сцене.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct BattleVisual {
    pub from: [f32; 2],
    pub to: [f32; 2],
    pub area: Option<PlacedArea>,
    pub marks: Vec<BattleMark>,
    #[serde(default)]
    pub blocked: bool,
}

/// Отметка на цели после атаки или заклинания.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "dnd5e/")]
pub struct BattleMark {
    pub point: [f32; 2],
    /// Попадание атаки или провал спасброска.
    pub hit: bool,
}

/// КЗ и скорость токена, как их считает сервер, с причинами.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct TokenDefense {
    pub ac: i32,
    /// «13 доспех, +5 «Щит», +2 укрытие наполовину».
    pub ac_note: String,
    pub speed: u16,
    /// Почему скорость меньше обычной (пусто — обычная).
    pub speed_note: String,
    /// Тип существа — только мастеру.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub creature: Option<crate::creature::CreatureType>,
    /// Заклинания существа бестиария (id) — только мастеру.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub spells: Vec<String>,
    /// Умения со счётом — тому, кто управляет существом.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<AbilityUses>>", optional)]
    pub uses: Vec<AbilityUses>,
    /// Легендарные действия — тому, кто управляет существом.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub legendary: Option<LegendaryInfo>,
}

/// Запас легендарных действий и что из них сейчас доступно.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct LegendaryInfo {
    pub left: u8,
    pub max: u8,
    /// Существо в логове; `None` — логова у него нет.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub lair: Option<bool>,
    /// До его хода не спрашивать.
    pub muted: bool,
    /// Почему сейчас нельзя ни одного.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub blocked: Option<String>,
    pub actions: Vec<LegendaryAct>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct LegendaryAct {
    pub name: String,
    /// Полный текст блока.
    pub text: String,
    pub brief: String,
    pub aim: LegendaryAim,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub area: Option<rustforge_protocol::wiki::Area>,
    /// Атаки на выбор, если удар — сразу.
    pub strikes: Vec<String>,
    /// Почему это действие недоступно.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub refusal: Option<String>,
}

/// Что указать на карте, выбрав легендарное действие.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub enum LegendaryAim {
    /// Ничего: заклинание или движение.
    Now,
    Target,
    Area,
    Cell,
}

/// Умение существа с пределом: «Перезарядка 5–6», «3/день».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct AbilityUses {
    /// Название из блока или `spell/<id>`.
    pub key: String,
    pub left: u8,
    pub max: u8,
    /// Перезарядка: наименьшее число на к6; `None` — «N/день» или отдых.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub die: Option<u8>,
    /// Заклинания, которые тратят этот счётчик.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub spells: Vec<String>,
}

/// Награды за бой, отдых и траты ресурсов героя.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, export_to = "dnd5e/")]
pub enum ProgressAction {
    PreviewReward,
    FinishCombat {
        combat: String,
        awards: Vec<XpAward>,
        /// Добыча: предметы героям или в общую сумку.
        #[serde(default)]
        #[ts(as = "Option<Vec<LootDrop>>", optional)]
        loot: Vec<LootDrop>,
        /// Монеты в общую сумку, в медных.
        #[serde(default)]
        #[ts(as = "Option<u32>", optional)]
        coins: u32,
        /// Собрать выпущенные боеприпасы (SRD 5.2.1: половина).
        #[serde(default)]
        #[ts(as = "Option<bool>", optional)]
        gather: bool,
    },
    Rest {
        kind_of_rest: RestKind,
        heroes: Vec<RestTarget>,
    },
    SpendResource {
        hero: String,
        resource: String,
    },
}

/// Опыт одному герою.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct XpAward {
    pub hero: String,
    pub xp: u32,
}

/// Предложенная награда за бой.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct CombatReward {
    pub combat: String,
    pub scene_id: String,
    pub foes: Vec<DefeatedFoe>,
    pub awards: Vec<XpAward>,
    /// Снаряжение поверженных: предложение, лишнее мастер убирает.
    #[serde(default)]
    pub loot: Vec<crate::economy::Stock>,
    /// Кто сколько выстрелил и сколько можно собрать.
    #[serde(default)]
    pub arrows: Vec<SpentAmmo>,
}

/// Предмет добычи: сколько и кому (`None` — в общую сумку).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "dnd5e/")]
pub struct LootDrop {
    pub article: String,
    pub quantity: u16,
    #[serde(default)]
    pub to: Option<String>,
}

/// Боеприпасы, выпущенные героем в бою.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "dnd5e/")]
pub struct SpentAmmo {
    pub hero: String,
    pub shot: u16,
    pub back: u16,
}

/// Магазины, сундуки и рецепты.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, export_to = "dnd5e/")]
pub enum EconomyAction {
    /// Включить или выключить экономику мира (настройка системы, только мастер).
    SetEconomy {
        enabled: bool,
    },
    SetShop {
        token: String,
        enabled: bool,
    },
    SetOffer {
        token: String,
        article: String,
        quantity: u16,
        price: u32,
        payout: Option<u32>,
    },
    RemoveOffer {
        token: String,
        article: String,
    },
    CreateChest {
        id: Option<String>,
        scene: String,
        x: f32,
        y: f32,
    },
    SetChest {
        chest: String,
        name: String,
        locked: bool,
        hidden: bool,
    },
    SetLoot {
        chest: String,
        article: String,
        quantity: u16,
    },
    OpenChest {
        chest: String,
    },
    Loot {
        chest: String,
        hero: String,
        article: String,
    },
    Buy {
        token: String,
        hero: String,
        article: String,
        /// Сколько штук (по умолчанию одну).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        quantity: Option<u16>,
    },
    /// Правила лавки (мастер): скупка за полцены, торговля издалека, хроника.
    SetShopRules {
        token: String,
        buys_all: bool,
        remote: bool,
        announce: bool,
    },
    Sell {
        token: String,
        hero: String,
        item: String,
    },
    SaveRecipe {
        id: Option<String>,
        draft: RecipeDraft,
    },
    RemoveRecipe {
        id: String,
    },
    /// Игрок просит мастера начать работу на целые дни.
    AskCraft {
        hero: String,
        recipe: String,
    },
    Craft {
        hero: String,
        recipe: String,
    },
}

/// Действие с инвентарём героя.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, export_to = "dnd5e/")]
pub enum InventoryAction {
    Add {
        article: String,
        quantity: u16,
    },
    AddCustom {
        name: String,
        weight: f32,
        cost: String,
        damage: Option<String>,
        armor: Option<u8>,
    },
    Drop {
        item: String,
        quantity: u16,
    },
    /// Положить на землю: на клетке героя появляется мешок, его подбирают как сундук.
    Ground {
        item: String,
        quantity: u16,
    },
    DraftQuantity {
        item: String,
        quantity: u16,
    },
    Transfer {
        item: String,
        quantity: u16,
        to: String,
    },
    Equip {
        item: String,
        equipped: bool,
    },
    Attune {
        item: String,
        attuned: bool,
    },
    /// Каким обычным оружием или доспехом является магическое.
    WeaponBase {
        item: String,
        base: String,
    },
    /// Разновидность магического предмета («+2», «огонь»): выбирает мастер.
    Variant {
        item: String,
        variant: String,
    },
    Image {
        item: String,
        asset: Option<String>,
    },
    Recharge {
        item: String,
    },
    Use {
        item: String,
        /// Устарело: заклинание свитка хранится в самом свитке.
        #[serde(default)]
        spell: Option<String>,
        charges: u16,
    },
    /// Чем стрелять: боеприпас из сумки запоминается для своего оружия.
    Load {
        item: String,
    },
    /// Собрать половину боеприпасов, выпущенных в бою (SRD 5.2.1).
    Gather,
    /// Распаковать набор снаряжения: его содержимое ложится в сумку отдельными предметами.
    Unpack {
        item: String,
    },
    /// Мастер вписывает заклинание в свиток.
    ScrollSpell {
        item: String,
        spell: String,
    },
}
