//! Неполный лист НПЦ мастера: КЗ и атаки. Лежит в заготовке (`TemplateNpc.data`),
//! токен ссылается на заготовку, бой берёт числа отсюда. Игрокам заготовки
//! не уходят.

use rustforge_protocol::{Token, TokenTemplate};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Атака НПЦ одной кнопкой: попадание и урон.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct NpcAttack {
    pub name: String,
    /// Бонус попадания.
    pub bonus: i8,
    /// Урон: «1d6+2».
    pub damage: String,
    /// Вид урона: «рубящий», «огонь».
    #[serde(default)]
    pub kind: String,
    /// Дистанция в футах; 0 — рукопашная (досягаемость 5 фт).
    #[serde(default)]
    pub range: u16,
}

/// Товар торговца: статья предмета вики, запас и цена в медных монетах
/// (0 — цена из статьи).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct NpcGood {
    pub article: String,
    pub name: String,
    pub quantity: u16,
    #[serde(default)]
    pub price: u32,
}

/// КЗ, атаки, заклинания и товары НПЦ.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct NpcSheet {
    #[serde(default)]
    pub ac: u8,
    /// Тип существа; пусто — как у существа бестиария, иначе гуманоид.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub creature: Option<crate::creature::CreatureType>,
    #[serde(default)]
    pub attacks: Vec<NpcAttack>,
    /// Заклинания (id SRD или мира) — мастер творит их карточкой.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spells: Vec<String>,
    /// Торговец: токен с этой заготовки сразу ставится лавкой.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub merchant: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub goods: Vec<NpcGood>,
}

/// Цена «15 зм» в медных монетах.
pub fn copper(cost: &str) -> u32 {
    let mut parts = cost.split_whitespace();
    let n: f64 = parts
        .next()
        .and_then(|n| n.replace([',', '\u{a0}'], ".").parse().ok())
        .unwrap_or(0.0);
    let rate = match parts.next().unwrap_or("") {
        u if u.starts_with("пм") => 1000.0,
        u if u.starts_with("зм") => 100.0,
        u if u.starts_with("эм") => 50.0,
        u if u.starts_with("см") => 10.0,
        _ => 1.0,
    };
    (n * rate).round().clamp(0.0, 99_999_900.0) as u32
}

/// Наибольшее число атак НПЦ.
pub const MAX_NPC_ATTACKS: usize = 12;

impl NpcSheet {
    /// Лист из данных заготовки; числа приводятся в пределы.
    pub fn of(t: &TokenTemplate) -> Option<Self> {
        let raw = serde_json::Value::Object(t.system.npc.data.0.clone());
        let mut s: Self = serde_json::from_value(raw).ok()?;
        if s.ac == 0
            && s.attacks.is_empty()
            && s.spells.is_empty()
            && !s.merchant
            && s.creature.is_none()
        {
            return None;
        }
        s.ac = if s.ac == 0 { 10 } else { s.ac.min(30) };
        s.attacks.retain(|a| !a.name.trim().is_empty());
        s.attacks.truncate(MAX_NPC_ATTACKS);
        for a in &mut s.attacks {
            a.name = a.name.trim().chars().take(40).collect();
            a.bonus = a.bonus.clamp(-10, 30);
            a.damage = a.damage.trim().chars().take(40).collect();
            a.kind = a.kind.trim().chars().take(20).collect();
            a.range = a.range.min(1000);
        }
        s.spells.truncate(40);
        s.goods.truncate(60);
        if !s.merchant {
            s.goods.clear();
        }
        Some(s)
    }

    /// Лист НПЦ токена: по его заготовке.
    pub fn of_token<'a>(
        templates: impl IntoIterator<Item = &'a TokenTemplate>,
        token: &Token,
    ) -> Option<Self> {
        let id = token.template.as_deref()?;
        templates
            .into_iter()
            .find(|t| t.id == id)
            .and_then(Self::of)
    }
}
