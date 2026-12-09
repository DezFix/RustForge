//! Заклинания и действия героя: формы областей, ячейки и общий список
//! действий для листа, хотбара и окна «Действия».

use rustforge_protocol::wiki::{Area, AreaShape};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::rules;
use crate::sheet::{Derived, Sheet};

/// Заклинание с автоматической областью.
pub(crate) struct AreaRule {
    pub shape: AreaShape,
    pub feet: u16,
    /// Дальность центра, футы; 0 — область от заклинателя.
    pub range: u16,
    pub half: bool,
    pub damage: &'static str,
    pub condition: Option<&'static str>,
    pub rounds: u32,
}

/// Заклинание по одной цели без броска атаки: урон со спасброском,
/// лечение или «Волшебная стрела». Решает сервер ([`crate::play`]).
pub fn targeted(sp: &crate::srd::Spell) -> bool {
    sp.damage.is_some()
        && !sp.attack
        && sp.range != "На себя"
        && area_rule(&sp.id).is_none()
        && (sp.save.is_some() || heals(sp) || sp.id == "magic-missile")
}

/// Заклинание восстанавливает хиты.
pub fn heals(sp: &crate::srd::Spell) -> bool {
    sp.summary.contains("восстанавлива")
}

pub(crate) fn area_rule(id: &str) -> Option<AreaRule> {
    use AreaShape::*;
    let (shape, feet, range, damage) = match id {
        "fireball" => (Sphere, 20, 150, "огн"),
        "burning-hands" => (Cone, 15, 0, "огн"),
        "cone-of-cold" => (Cone, 60, 0, "холод"),
        "lightning-bolt" => (Line, 100, 0, "электр"),
        "shatter" => (Sphere, 10, 60, "зву"),
        "web" => {
            return Some(AreaRule {
                shape: Cube,
                feet: 20,
                range: 60,
                half: false,
                damage: "",
                condition: Some("restrained"),
                rounds: 600,
            });
        }
        _ => return None,
    };
    Some(AreaRule {
        shape,
        feet,
        range,
        half: true,
        damage,
        condition: None,
        rounds: 0,
    })
}

/// Все заклинания героя: класс, предыстория, черты, народ.
pub fn known_spells(s: &Sheet) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let lineage = rules::species(&s.species)
        .and_then(|sp| sp.lineages.iter().find(|l| l.id == s.lineage))
        .map(|l| l.cantrips.clone())
        .unwrap_or_default();
    for id in s
        .cantrips
        .iter()
        .chain(&s.spells)
        .chain(&s.background_feat.spells)
        .chain(s.feats.iter().flat_map(|f| &f.spells))
        .chain(&lineage)
    {
        if !out.contains(id) {
            out.push(id.clone());
        }
    }
    out
}

/// Свободные ячейки круга `level` (1–9).
pub fn free_slots(s: &Sheet, d: &Derived, level: u8) -> u8 {
    let Some(sc) = &d.spellcasting else {
        return 0;
    };
    let i = usize::from(level.clamp(1, 9) - 1);
    sc.slots[i].saturating_sub(s.slots_used[i])
}

/// Ячейка для заклинания круга `level`: самая низкая свободная того же
/// или большего круга. Заговор ячейку не тратит (`None`).
pub fn slot_for(s: &Sheet, d: &Derived, level: u8) -> Result<Option<u8>, String> {
    if level == 0 {
        return Ok(None);
    }
    (level..=9)
        .find(|&l| free_slots(s, d, l) > 0)
        .map(Some)
        .ok_or_else(|| format!("Нет свободной ячейки {level} круга или выше."))
}

/// Потратить ячейку круга `level`.
pub fn spend_slot(s: &mut Sheet, level: u8) {
    let i = usize::from(level.clamp(1, 9) - 1);
    s.slots_used[i] = s.slots_used[i].saturating_add(1);
}

/// Раздел списка действий.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub enum ActionGroup {
    Attack,
    Spell,
    Item,
}

/// На что направлено действие.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub enum ActionAim {
    /// Без цели: эффект на себя или бросок.
    None,
    /// Выбранный токен.
    Token,
    /// Шаблон области на карте.
    Area,
    /// Клетка на карте и выбор из `choices` (призыв существа).
    Cell,
}

/// Вариант выбора для действия (существо призыва).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct ActionChoice {
    pub id: String,
    pub name: String,
}

/// Действие героя из общего списка системы.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct HeroAction {
    /// `weapon:0`, `spell:fireball`, `item:<id в инвентаре>`.
    pub id: String,
    pub group: ActionGroup,
    pub name: String,
    /// «+5 · 1d8+3 рубящий», «3 круг · ячеек 2 · 8d6».
    pub detail: String,
    pub aim: ActionAim,
    /// Форма шаблона для `aim: area`.
    #[serde(default)]
    pub area: Option<Area>,
    #[serde(default)]
    pub ranged: bool,
    /// Круг заклинания (0 — заговор или не заклинание).
    #[serde(default)]
    pub level: u8,
    /// Почему действие сейчас недоступно.
    #[serde(default)]
    pub unavailable: Option<String>,
    /// Ресурс хода, который тратит действие в бою: `action`, `bonus`, `reaction`.
    #[serde(default)]
    pub cost: String,
    /// Из чего выбирать для `aim: cell` (существа призыва).
    #[serde(default)]
    pub choices: Vec<ActionChoice>,
}

/// Ресурсы хода D&D 5e.
pub const ACTION: &str = "action";
pub const BONUS: &str = "bonus";
pub const REACTION: &str = "reaction";
pub const MOVEMENT: &str = "movement";

/// Чем платит заклинание: по времени накладывания из SRD.
pub fn spell_cost(sp: &crate::srd::Spell) -> &'static str {
    let time = sp.time.to_lowercase();
    if time.starts_with("бонусное") {
        BONUS
    } else if time.starts_with("реакция") {
        REACTION
    } else {
        ACTION
    }
}

/// Чем платит предмет: зелье пьют бонусным действием, остальное — действие.
pub fn item_cost(t: &crate::inventory::ItemTemplate, item: &str) -> &'static str {
    if t.kind.to_lowercase() == "зелье" || item.contains("potion") {
        BONUS
    } else {
        ACTION
    }
}

/// Подпись траты для строки действия (обычное действие не подписывается).
fn cost_note(cost: &str) -> Option<&'static str> {
    match cost {
        BONUS => Some("бонусное"),
        REACTION => Some("реакция"),
        _ => None,
    }
}

/// Список действий героя: оружие, заклинания, расходники.
pub fn hero_actions(s: &Sheet, d: &Derived) -> Vec<HeroAction> {
    let mut out = Vec::new();
    for (i, a) in d.attacks.iter().enumerate() {
        out.push(HeroAction {
            id: format!("weapon:{i}"),
            group: ActionGroup::Attack,
            name: a.name.clone(),
            detail: format!("{:+} · {} {}", a.to_hit, a.damage, a.damage_type),
            aim: ActionAim::Token,
            area: None,
            ranged: a.ranged,
            level: 0,
            unavailable: None,
            cost: ACTION.into(),
            choices: Vec::new(),
        });
    }
    out.push(HeroAction {
        id: "dash:".into(),
        group: ActionGroup::Attack,
        name: "Рывок".into(),
        detail: format!("+{} фт движения", d.speed),
        aim: ActionAim::None,
        area: None,
        ranged: false,
        level: 0,
        unavailable: None,
        cost: ACTION.into(),
        choices: Vec::new(),
    });
    let mut spells: Vec<_> = known_spells(s)
        .iter()
        .filter_map(|id| rules::spell(id))
        .collect();
    spells.sort_by(|a, b| a.level.cmp(&b.level).then_with(|| a.name.cmp(&b.name)));
    for sp in spells {
        let area = area_rule(&sp.id);
        let summon = crate::summons::rule(&sp.id);
        let mut detail = vec![if sp.level == 0 {
            "заговор".to_owned()
        } else {
            let free: u8 = (sp.level..=9).map(|l| free_slots(s, d, l)).sum();
            format!("{} круг · ячеек {free}", sp.level)
        }];
        detail.extend(sp.damage.clone());
        if area.is_some() {
            detail.push("область".into());
        }
        let cost = spell_cost(sp);
        detail.extend(cost_note(cost).map(str::to_owned));
        out.push(HeroAction {
            id: format!("spell:{}", sp.id),
            group: ActionGroup::Spell,
            name: sp.name.clone(),
            detail: detail.join(" · "),
            aim: if summon.is_some() {
                ActionAim::Cell
            } else if area.is_some() {
                ActionAim::Area
            } else if sp.attack && sp.damage.is_some() || targeted(sp) {
                ActionAim::Token
            } else {
                ActionAim::None
            },
            area: area.as_ref().map(|r| Area {
                shape: r.shape,
                feet: r.feet,
            }),
            ranged: sp.range != "Касание",
            level: sp.level,
            unavailable: if summon.is_some_and(|r| r.ritual) {
                None
            } else {
                slot_for(s, d, sp.level).err()
            },
            cost: cost.into(),
            choices: summon.map(crate::summons::choices).unwrap_or_default(),
        });
    }
    for it in &s.inventory {
        let Some(inst) = &it.instance else { continue };
        let t = &inst.template;
        if !(t.consumable || t.max_charges > 0 || t.formula.is_some()) {
            continue;
        }
        let scroll = it.item == crate::inventory::SPELL_SCROLL;
        let scroll_spell = inst.spell.as_deref().and_then(rules::spell);
        let mut detail = Vec::new();
        if it.qty > 1 {
            detail.push(format!("×{}", it.qty));
        }
        if t.max_charges > 0 {
            detail.push(format!("зарядов {}", inst.charges));
        }
        if let Some(sp) = scroll_spell {
            detail.extend(sp.damage.clone());
        } else if let Some(f) = &t.formula {
            detail.push(f.clone());
        }
        let cost = item_cost(t, &it.item);
        detail.extend(cost_note(cost).map(str::to_owned));
        let unavailable = if t.attunement && !inst.attuned {
            Some("Сначала настройтесь на предмет.".to_owned())
        } else if t.max_charges > 0 && inst.charges == 0 {
            Some("Нет зарядов.".to_owned())
        } else if scroll && scroll_spell.is_none() {
            Some("Мастер ещё не вписал заклинание в свиток.".to_owned())
        } else {
            None
        };
        out.push(HeroAction {
            id: format!("item:{}", it.id),
            group: ActionGroup::Item,
            name: it.name.clone(),
            detail: detail.join(" · "),
            aim: ActionAim::None,
            area: None,
            ranged: false,
            level: 0,
            unavailable,
            cost: cost.into(),
            choices: Vec::new(),
        });
    }
    out
}

#[cfg(test)]
mod cost_tests {
    use super::*;

    #[test]
    fn spells_and_items_pay_with_the_right_turn_resource() {
        let cost = |id: &str| spell_cost(rules::spell(id).expect("заклинание SRD"));
        assert_eq!(cost("shield"), REACTION, "Щит — реакция");
        assert_eq!(cost("healing-word"), BONUS, "Лечащее слово — бонусное");
        assert_eq!(cost("fire-bolt"), ACTION);
        let potion = crate::inventory::ItemTemplate {
            kind: "Зелье".into(),
            ..Default::default()
        };
        assert_eq!(
            item_cost(&potion, "potion-of-healing"),
            BONUS,
            "зелье — бонусное"
        );
        let rope = crate::inventory::ItemTemplate::default();
        assert_eq!(item_cost(&rope, "rope"), ACTION);
    }
}
