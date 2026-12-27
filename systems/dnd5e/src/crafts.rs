//! Ремесло SRD 5.2.1 («Crafting Nonmagical Items»): что каким инструментом
//! делают. Сырьё — половина цены предмета, работа — день (8 часов) за каждые
//! 10 зм цены, неполный день считается целым.
use crate::economy::{Recipe, RecipeDraft};
use crate::rules;
use crate::srd::Ability;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// Минут работы в дне.
pub const WORKDAY: u32 = 480;

/// Готовые рецепты: зелье лечения и всё немагическое снаряжение.
pub fn recipes() -> &'static [Recipe] {
    static R: OnceLock<Vec<Recipe>> = OnceLock::new();
    R.get_or_init(|| {
        let table: BTreeMap<String, Vec<String>> =
            serde_json::from_str(include_str!("../content/srd/crafts.json")).expect("crafts.json");
        // Зелье лечения — отдельное правило: день и 25 зм.
        let potion = recipe(
            "srd-healing-potion".into(),
            "Зелье лечения",
            "magic/potions-of-healing".into(),
            "herbalism-kit",
            (2500, 1, 1),
        );
        let gear = table.iter().flat_map(|(tool, items)| {
            items.iter().filter_map(move |id| {
                let item = rules::item(id)?;
                Some(recipe(
                    format!("srd-{tool}-{id}"),
                    &item.name,
                    format!("item/{id}"),
                    tool,
                    terms(&item.cost),
                ))
            })
        });
        std::iter::once(potion).chain(gear).collect()
    })
}

/// Цена «1 зм за 20» → сырьё в медных монетах, дни работы, сколько выходит.
fn terms(cost: &str) -> (u32, u32, u16) {
    let price = crate::npc::copper(cost);
    let batch = cost
        .split_once(" за ")
        .and_then(|(_, n)| n.trim().parse().ok())
        .unwrap_or(1);
    (price / 2, price.div_ceil(1000).max(1), batch)
}

fn recipe(
    id: String,
    name: &str,
    output: String,
    tool: &str,
    (material_cost, days, quantity): (u32, u32, u16),
) -> Recipe {
    Recipe {
        id,
        draft: RecipeDraft {
            name: name.into(),
            output,
            quantity,
            materials: Vec::new(),
            material_cost,
            tool: format!("item/{tool}"),
            minutes: days * WORKDAY,
            ability: Ability::Int,
            dc: None,
        },
    }
}

/// Сколько минут пройдёт в календаре: работают 8 часов в сутки.
pub fn elapsed(minutes: u32) -> u32 {
    let nights = minutes.saturating_sub(1) / WORKDAY;
    minutes.saturating_add(nights * (1440 - WORKDAY))
}

/// «5 дн.» или «1 ч 30 мин» работы.
pub fn work(minutes: u32) -> String {
    if minutes >= WORKDAY && minutes.is_multiple_of(WORKDAY) {
        return format!("{} дн. работы", minutes / WORKDAY);
    }
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} мин. работы"),
        (h, 0) => format!("{h} ч работы"),
        (h, m) => format!("{h} ч {m} мин. работы"),
    }
}

/// Строка «Ремесло» в статье предмета: инструменты и срок.
pub fn fact(item: &str) -> Option<String> {
    let output = format!("item/{item}");
    let found: Vec<&Recipe> = recipes()
        .iter()
        .filter(|r| r.draft.output == output)
        .collect();
    let first = &found.first()?.draft;
    let tools: Vec<&str> = found
        .iter()
        .filter_map(|r| rules::item(r.draft.tool.strip_prefix("item/")?))
        .map(|i| i.name.as_str())
        .collect();
    Some(format!("{} · {}", tools.join(" или "), work(first.minutes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(id: &str) -> &'static RecipeDraft {
        &recipes().iter().find(|r| r.id == id).unwrap().draft
    }

    #[test]
    fn cost_and_time_follow_the_srd() {
        // Примеры из правил: латы — 750 зм сырья, тяжёлый арбалет — 5 дней.
        let plate = draft("srd-smiths-tools-plate-armor");
        assert_eq!(
            (plate.material_cost, plate.minutes),
            (75_000, 150 * WORKDAY)
        );
        assert_eq!(
            draft("srd-woodcarvers-tools-heavy-crossbow").minutes,
            5 * WORKDAY
        );
        // Доля дня — целый день; цена стрел — за 20 штук.
        let arrows = draft("srd-woodcarvers-tools-arrows");
        assert_eq!(
            (arrows.material_cost, arrows.minutes, arrows.quantity),
            (50, WORKDAY, 20)
        );
        assert_eq!(draft("srd-healing-potion").material_cost, 2500);
    }

    #[test]
    fn every_recipe_names_real_items_and_tools() {
        let table: BTreeMap<String, Vec<String>> =
            serde_json::from_str(include_str!("../content/srd/crafts.json")).unwrap();
        for (tool, items) in &table {
            assert!(rules::item(tool).is_some(), "{tool}");
            for id in items {
                assert!(rules::item(id).is_some(), "{id}");
            }
        }
        let ids: std::collections::HashSet<_> = recipes().iter().map(|r| &r.id).collect();
        assert_eq!(ids.len(), recipes().len());
    }

    #[test]
    fn nights_pass_between_days_of_work() {
        assert_eq!(elapsed(60), 60);
        assert_eq!(elapsed(WORKDAY), WORKDAY);
        assert_eq!(elapsed(2 * WORKDAY), 1440 + WORKDAY);
    }
}
