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

/// КЗ и атаки НПЦ.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct NpcSheet {
    #[serde(default)]
    pub ac: u8,
    #[serde(default)]
    pub attacks: Vec<NpcAttack>,
}

/// Наибольшее число атак НПЦ.
pub const MAX_NPC_ATTACKS: usize = 12;

impl NpcSheet {
    /// Лист из данных заготовки; числа приводятся в пределы.
    pub fn of(t: &TokenTemplate) -> Option<Self> {
        let raw = serde_json::Value::Object(t.system.npc.data.0.clone());
        let mut s: Self = serde_json::from_value(raw).ok()?;
        if s.ac == 0 && s.attacks.is_empty() {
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
