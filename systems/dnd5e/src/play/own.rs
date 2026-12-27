//! Своё содержимое мастера в мире: сохранить, удалить, показать игрокам.

use super::*;
use crate::hero::derive;
use crate::msg::Dnd5eEvent;
use crate::own::{self, OwnContent};
use rustforge_protocol::MASTER_ID;

pub(crate) const META_OWN: &str = "own_content";

/// Столько записей хватит любой кампании, а список уходит каждому игроку.
const MAX_OWN: usize = 200;

/// Что видит участник: мастер — всё, игроки — открытое и то, чем уже
/// пользуется герой одного из них.
pub(crate) fn own_for(world: &World, viewer: &str) -> Vec<OwnContent> {
    let all = &world.dnd().own;
    if viewer == MASTER_ID {
        return all.clone();
    }
    let heroes = world.all_heroes();
    let played = |id: &str| {
        let mut own = heroes.iter().filter(|h| h.owner.is_some());
        own.any(|h| own::used(&h.sheet).contains(&id))
    };
    let seen = all.iter().filter(|c| c.open || played(&c.id));
    seen.cloned().collect()
}

/// Игрок не берёт черновик: он его и не видит. Уже взятое остаётся.
pub(super) fn check_drafts(actor: &str, old: &crate::sheet::Sheet, new: &crate::sheet::Sheet) -> R {
    if actor == MASTER_ID {
        return Ok(());
    }
    let had = own::used(old);
    let taken = own::used(new).into_iter().filter(|id| !had.contains(id));
    let mut closed = taken.filter_map(own::content).filter(|c| !c.open);
    closed.next().map_or(Ok(()), |_| {
        Err("Этого выбора в мире нет: спросите мастера.".into())
    })
}

impl Ctx<'_> {
    pub(crate) fn save_own(&self, actor: &str, content: OwnContent) -> R {
        if actor != MASTER_ID {
            return Err("Это может только мастер.".into());
        }
        let content = own::clean(content)?;
        let mut w = self.lock();
        let mut all = w.dnd().own.clone();
        match all.iter().position(|c| c.id == content.id) {
            Some(i) => {
                let old = &all[i];
                let moved = old.kind != content.kind || old.class != content.class;
                if moved && !users(&w, &content.id).is_empty() {
                    return Err(in_use(&w, &content.id, "сменить вид или класс"));
                }
                all[i] = content.clone();
            }
            None if all.len() >= MAX_OWN => return Err("В мире уже слишком много своего.".into()),
            None => all.push(content.clone()),
        }
        store_own(&mut w, all)?;
        own::register(&content);
        // Правка сразу меняет умение у всех, кто им пользуется.
        let changed: Vec<_> = users(&w, &content.id)
            .into_iter()
            .map(|i| {
                w.edit_hero(i, |c| {
                    c.derived = derive(&c.sheet);
                })
            })
            .collect();
        for c in &changed {
            w.persist(|s| s.save_character(&c.id, c));
        }
        self.show_own(&w);
        drop(w);
        changed.iter().for_each(|c| self.character_changed(c));
        Ok(())
    }

    pub(crate) fn delete_own(&self, actor: &str, id: &str) -> R {
        if actor != MASTER_ID {
            return Err("Это может только мастер.".into());
        }
        let mut w = self.lock();
        let mut all = w.dnd().own.clone();
        if !all.iter().any(|c| c.id == id) {
            return Err("Такой записи нет.".into());
        }
        if !users(&w, id).is_empty() {
            return Err(in_use(&w, id, "удалить"));
        }
        let given = |c: &&OwnContent| c.feat == id;
        if let Some(b) = all.iter().find(given) {
            return Err(format!("Эту черту даёт предыстория «{}».", b.name));
        }
        all.retain(|c| c.id != id);
        store_own(&mut w, all)?;
        own::forget(id);
        self.show_own(&w);
        Ok(())
    }

    /// Мастеру — весь список, игрокам — открытое.
    fn show_own(&self, w: &World) {
        for (to, viewer) in [(Visibility::Master, MASTER_ID), (Visibility::Players, "")] {
            let content = own_for(w, viewer);
            self.send(Outbound::to(to, Dnd5eEvent::OwnContent { content }.into()));
        }
    }
}

fn store_own(w: &mut World, all: Vec<OwnContent>) -> R {
    let json = serde_json::to_string(&all).map_err(|e| e.to_string())?;
    w.store
        .set_meta(META_OWN, &json)
        .map_err(|e| format!("Не удалось сохранить: {e}"))?;
    w.dnd_mut().own = all;
    Ok(())
}

/// Номера героев, у которых есть эта запись.
fn users(w: &World, id: &str) -> Vec<usize> {
    let heroes = w.all_heroes().into_iter().enumerate();
    heroes
        .filter(|(_, h)| own::used(&h.sheet).contains(&id))
        .map(|(i, _)| i)
        .collect()
}

fn in_use(w: &World, id: &str, what: &str) -> String {
    let names: Vec<String> = users(w, id)
        .into_iter()
        .map(|i| hero_name(&w.hero(i)))
        .collect();
    format!("Нельзя {what}: это есть у героев: {}.", names.join(", "))
}
