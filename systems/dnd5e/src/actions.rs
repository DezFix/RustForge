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
    Spell(String),
    Monster(String),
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
    /// Каким обычным оружием является магическое («любое воинское»).
    WeaponBase {
        item: String,
        base: String,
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
