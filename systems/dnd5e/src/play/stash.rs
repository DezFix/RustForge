//! Общая сумка группы: предметы и монеты, которые видят все. Брать может
//! любой игрок; каждое действие остаётся в летописи.

use rustforge_protocol::{Audience, ChatBody, MASTER_ID};

use super::economy::{EconomyWorld, change_coins, coins_text, storable};
use super::inventory::{add_to_bag, take};
use super::*;
use crate::economy::Stash;
use crate::hero::derive;
use crate::house::HouseRules;
use crate::msg::{Dnd5eEvent, StashAction};
use crate::sheet::InventoryItem;

pub(crate) const META_STASH: &str = "party_stash";
pub(crate) const META_HOUSE: &str = "house_rules";

impl Ctx<'_> {
    pub(crate) fn set_house_rules(&self, actor: &str, rules: HouseRules) -> R {
        if actor != MASTER_ID {
            return Err("Это может только мастер.".into());
        }
        let mut inner = self.lock();
        let json = serde_json::to_string(&rules).map_err(|e| e.to_string())?;
        inner
            .store
            .set_meta(META_HOUSE, &json)
            .map_err(|e| format!("Не удалось сохранить правило: {e}"))?;
        inner.dnd_mut().house = rules;
        self.send(Outbound::to(
            Visibility::All,
            Dnd5eEvent::HouseRules { rules }.into(),
        ));
        Ok(())
    }

    pub(crate) fn stash_act(&self, actor: &str, action: StashAction) -> R {
        let mut inner = self.lock();
        let mut stash = inner.dnd().stash.clone();
        let mut edits = Changes::default();
        let name = |hero: &Character| hero_name(hero);
        let many = |n: u16| match n {
            1 => String::new(),
            n => format!(" ×{n}"),
        };
        let text = match action {
            StashAction::Put {
                hero,
                item,
                quantity,
            } => {
                let (hi, mut hero) = inner.economy_hero(actor, &hero)?;
                let it = storable(take(&mut hero.sheet.inventory, &item, quantity)?);
                let text = format!(
                    "{} кладёт в общую сумку: {}{}.",
                    name(&hero),
                    it.name,
                    many(it.qty)
                );
                add_to_bag(&mut stash.items, it)?;
                hero.derived = derive(&hero.sheet);
                edits.stage_hero(&inner, hi, hero, false);
                text
            }
            StashAction::Take {
                hero,
                item,
                quantity,
            } => {
                let (hi, mut hero) = inner.economy_hero(actor, &hero)?;
                let it = storable(take(&mut stash.items, &item, quantity)?);
                let text = format!(
                    "{} берёт из общей сумки: {}{}.",
                    name(&hero),
                    it.name,
                    many(it.qty)
                );
                add_to_bag(&mut hero.sheet.inventory, it)?;
                hero.derived = derive(&hero.sheet);
                edits.stage_hero(&inner, hi, hero, false);
                text
            }
            StashAction::PutCoins { hero, coins } => {
                let (hi, mut hero) = inner.economy_hero(actor, &hero)?;
                positive(coins)?;
                change_coins(&mut hero.sheet.coins, -i64::from(coins))?;
                change_coins(&mut stash.coins, i64::from(coins))?;
                let text = format!(
                    "{} кладёт в общую сумку {}.",
                    name(&hero),
                    coins_text(coins.into())
                );
                edits.stage_hero(&inner, hi, hero, false);
                text
            }
            StashAction::TakeCoins { hero, coins } => {
                let (hi, mut hero) = inner.economy_hero(actor, &hero)?;
                positive(coins)?;
                change_coins(&mut stash.coins, -i64::from(coins))
                    .map_err(|_| "В общей сумке столько нет.")?;
                change_coins(&mut hero.sheet.coins, i64::from(coins))?;
                let text = format!(
                    "{} берёт из общей сумки {}.",
                    name(&hero),
                    coins_text(coins.into())
                );
                edits.stage_hero(&inner, hi, hero, false);
                text
            }
            StashAction::Split => {
                // Те же герои, что в окне «Группа»: и игроков, и мастера.
                let heroes = inner.all_heroes().into_iter().enumerate();
                let party: Vec<_> = heroes.filter(|(_, c)| !c.draft && c.approved).collect();
                let share = stash
                    .coins
                    .copper()
                    .checked_div(party.len() as u64)
                    .filter(|n| *n > 0)
                    .ok_or("Делить нечего.")?;
                let count = party.len();
                let names: Vec<_> = party.iter().map(|(_, c)| name(c)).collect();
                for (hi, mut hero) in party {
                    change_coins(&mut hero.sheet.coins, share as i64)?;
                    edits.stage_hero(&inner, hi, hero, false);
                }
                change_coins(&mut stash.coins, -((share * count as u64) as i64))?;
                let left = match stash.coins.copper() {
                    0 => String::new(),
                    n => format!(" В сумке осталось {}.", coins_text(n)),
                };
                format!(
                    "Монеты общей сумки разделены поровну, по {}: {}.{left}",
                    coins_text(share),
                    names.join(", ")
                )
            }
        };
        let record = entry(&inner, actor, Audience::Public, ChatBody::Text { text }, 0);
        self.keep_stash(&mut edits, &mut stash);
        self.commit_changes(&mut inner, edits, &[record], None, false)?;
        self.show_stash(&mut inner, stash);
        Ok(())
    }

    /// Записать сумку вместе с остальными изменениями.
    pub(super) fn keep_stash(&self, edits: &mut Changes, stash: &mut Stash) {
        stack(&mut stash.items);
        let json = serde_json::to_string(stash).expect("сумка сериализуется");
        edits.meta.push((META_STASH.into(), json));
    }

    pub(super) fn show_stash(&self, inner: &mut World, stash: Stash) {
        inner.dnd_mut().stash = stash.clone();
        self.send(Outbound::to(
            Visibility::All,
            Dnd5eEvent::Stash { stash }.into(),
        ));
    }
}

/// В сумке одинаковое лежит одной строкой: и три копья, и пять зелий.
fn stack(items: &mut Vec<InventoryItem>) {
    let mut out: Vec<InventoryItem> = Vec::new();
    for it in items.drain(..) {
        let twin = out.iter_mut().find(|x| {
            crate::ammo::same(x, &it) && x.image == it.image && x.qty.checked_add(it.qty).is_some()
        });
        match twin {
            Some(x) => x.qty += it.qty,
            None => out.push(it),
        }
    }
    *items = out;
}

fn positive(coins: u32) -> R {
    if coins == 0 {
        return Err("Укажите, сколько монет.".into());
    }
    Ok(())
}
