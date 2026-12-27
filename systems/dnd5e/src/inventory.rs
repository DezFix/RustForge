//! Шаблоны предметов и намерения для инвентаря.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use rustforge_protocol::combat::RollEffect;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct ItemTemplate {
    pub kind: String,
    pub rarity: String,
    pub attunement: bool,
    pub max_charges: u16,
    pub initial_charges: Option<String>,
    pub consumable: bool,
    pub formula: Option<String>,
    pub effect: Option<RollEffect>,
    pub image: Option<String>,
    pub weight_tenths: u16,
    pub cost: String,
    pub damage: Option<String>,
    pub armor: Option<u8>,
    /// Обычный предмет SRD, которым служит этот: оружие или доспех.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub base: Option<String>,
    /// Что даёт, пока надет: выбрано из `content/props.json`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<ItemProp>>", optional)]
    pub props: Vec<ItemProp>,
    /// Добавочный урон оружия или боеприпаса при попадании.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub extra: Option<crate::sheet::DamagePart>,
    /// Боеприпас: каким обычным он служит (`arrows`, `bolts`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub ammo: Option<String>,
    /// Сигнальный боеприпас: свистит и не ранит.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub signal: bool,
}

/// Свойство предмета мастера: строка списка и выбранная величина.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "dnd5e/")]
pub struct ItemProp {
    pub prop: String,
    pub value: String,
}

/// Снимок свойств при выдаче предмета. Сохраняется вместе с героем.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct ItemInstance {
    pub template: ItemTemplate,
    pub description: String,
    pub charges: u16,
    pub attuned: bool,
    /// Заклинание, вписанное в свиток (id SRD).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub spell: Option<String>,
    /// Каким обычным оружием является это магическое (id SRD).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub base: Option<String>,
    /// Разновидность: «+2», вид сопротивления, пояс великана.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub variant: Option<String>,
}

/// Вид предмета у ягод из одноимённого заклинания.
pub const BERRIES: &str = "Чудо-ягоды";

/// Десять ягод (SRD 5.2.1): съесть одну — бонусное действие и 1 хит. Через
/// сутки исчезают: их убирает долгий отдых.
pub fn goodberries(sp: &crate::srd::Spell) -> crate::sheet::InventoryItem {
    crate::sheet::InventoryItem {
        id: String::new(),
        item: String::new(),
        name: BERRIES.into(),
        qty: 10,
        equipped: false,
        weight: Some(0.0),
        kind: Some(BERRIES.into()),
        damage: None,
        armor: None,
        cost: None,
        image: None,
        instance: Some(ItemInstance {
            template: ItemTemplate {
                kind: BERRIES.into(),
                consumable: true,
                formula: Some("1".into()),
                effect: Some(RollEffect::Healing),
                ..Default::default()
            },
            description: sp.text.clone(),
            charges: 0,
            attuned: false,
            spell: None,
            base: None,
            variant: None,
        }),
    }
}

/// Свиток заклинания SRD.
pub const SPELL_SCROLL: &str = "magic/spell-scroll";
