//! Слой «Рисунки»: линии, фигуры и подписи участников на сцене.

use rustforge_protocol::drawing::{DrawingDraft, MAX_PER_SCENE};
use rustforge_protocol::{MASTER_ID, ServerMsg};

use super::{Outbound, Table};

type R = Result<(), String>;

impl Table {
    /// Игрок рисует только на активной сцене; мастер — на любой.
    pub(super) fn draw(
        &self,
        actor: &str,
        scene_id: &str,
        id: Option<String>,
        draft: DrawingDraft,
    ) -> R {
        let mut inner = self.lock();
        if actor != MASTER_ID && !super::settings::core_flag(&inner.settings, "playerDrawing") {
            return Err("Мастер запретил игрокам рисовать на карте.".into());
        }
        let scene_id = if actor == MASTER_ID {
            inner.scene(scene_id).ok_or("Такой сцены нет.")?;
            scene_id.to_owned()
        } else if scene_id == inner.scene_id_for(actor) {
            scene_id.to_owned()
        } else {
            return Err("Рисовать можно только на сцене, где сейчас игра.".into());
        };
        let id = inner.fresh_id(id)?;
        let color = inner.author(actor).color;
        let drawing = draft.into_drawing(id, actor.to_owned(), color)?;
        let sd = inner.scene_mut(&scene_id).ok_or("Такой сцены нет.")?;
        if sd.drawings.len() >= MAX_PER_SCENE {
            return Err("На сцене слишком много рисунков — сотрите старые.".into());
        }
        sd.drawings.push(drawing.clone());
        inner.persist(|s| s.save_drawing(&scene_id, &drawing));
        let to = inner.vis(&scene_id);
        drop(inner);
        self.send(Outbound::to(
            to,
            ServerMsg::DrawingUpsert { scene_id, drawing },
        ));
        Ok(())
    }

    /// Свой рисунок стирает автор, любой — мастер.
    pub(super) fn erase_drawing(&self, actor: &str, id: &str) -> R {
        let mut inner = self.lock();
        let sd = inner
            .scenes
            .iter_mut()
            .find(|s| s.drawings.iter().any(|d| d.id == id))
            .ok_or("Такого рисунка нет.")?;
        let d = sd.drawings.iter().find(|d| d.id == id).unwrap();
        if actor != MASTER_ID && d.author != actor {
            return Err("Чужой рисунок стирает только мастер.".into());
        }
        sd.drawings.retain(|d| d.id != id);
        let scene_id = sd.scene.id.clone();
        let ids = vec![id.to_owned()];
        inner.persist(|s| s.delete_drawings(&ids));
        let to = inner.vis(&scene_id);
        drop(inner);
        self.send(Outbound::to(to, ServerMsg::DrawingRemove { scene_id, ids }));
        Ok(())
    }

    /// Стереть свои рисунки сцены (мастер с `all` — все).
    pub(super) fn clear_drawings(&self, actor: &str, scene_id: &str, all: bool) -> R {
        let mut inner = self.lock();
        let scene_id = if actor == MASTER_ID {
            scene_id.to_owned()
        } else {
            inner.scene_id_for(actor).to_owned()
        };
        let sd = inner.scene_mut(&scene_id).ok_or("Такой сцены нет.")?;
        let everyone = all && actor == MASTER_ID;
        let ids: Vec<String> = sd
            .drawings
            .iter()
            .filter(|d| everyone || d.author == actor)
            .map(|d| d.id.clone())
            .collect();
        if ids.is_empty() {
            return Ok(());
        }
        sd.drawings.retain(|d| !ids.contains(&d.id));
        inner.persist(|s| s.delete_drawings(&ids));
        let to = inner.vis(&scene_id);
        drop(inner);
        self.send(Outbound::to(to, ServerMsg::DrawingRemove { scene_id, ids }));
        Ok(())
    }
}
