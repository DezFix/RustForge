//! X-карта и «границы и вуали». Имя автора не попадает ни в сообщения,
//! ни в базу, ни в журнал сервера.

use rustforge_protocol::safety::{Boundary, BoundaryAction};
use rustforge_protocol::{MASTER_ID, ServerMsg};

use super::{Outbound, Table, Visibility, new_id};

const META_BOUNDARIES: &str = "boundaries";
const MAX_TOPICS: usize = 100;

type R = Result<(), String>;

pub(super) fn load(store: &rustforge_storage::Store) -> Vec<Boundary> {
    store
        .meta(META_BOUNDARIES)
        .ok()
        .flatten()
        .and_then(|j| serde_json::from_str(&j).ok())
        .unwrap_or_default()
}

impl Table {
    /// Кто-то из игроков просит остановить сцену: мастер узнаёт только это.
    pub(super) fn x_card(&self) -> R {
        self.send(Outbound::to(Visibility::Master, ServerMsg::XCard));
        Ok(())
    }

    pub(super) fn boundary_act(&self, actor: &str, action: BoundaryAction) -> R {
        let inner = self.lock();
        let mut list = load(&inner.store);
        match action {
            BoundaryAction::Add { text, level } => {
                let text = text.trim();
                if text.is_empty() || text.chars().count() > 120 {
                    return Err("Тема — от 1 до 120 знаков.".into());
                }
                if list.len() >= MAX_TOPICS {
                    return Err("Тем уже слишком много.".into());
                }
                let same = text.to_lowercase();
                match list.iter_mut().find(|b| b.text.to_lowercase() == same) {
                    // Строже можно сделать всегда, мягче — только мастеру.
                    Some(b) if b.kind == level => return Err("Такая тема уже есть.".into()),
                    Some(b)
                        if actor == MASTER_ID
                            || level == rustforge_protocol::safety::BoundaryKind::Line =>
                    {
                        b.kind = level;
                    }
                    Some(_) => return Err("Эта тема уже граница — это строже вуали.".into()),
                    None => list.push(Boundary {
                        id: new_id(),
                        kind: level,
                        text: text.to_owned(),
                    }),
                }
            }
            BoundaryAction::Remove { id } => {
                if actor != MASTER_ID {
                    return Err("Убрать тему может только мастер.".into());
                }
                list.retain(|b| b.id != id);
            }
        }
        let json = serde_json::to_string(&list).map_err(|e| e.to_string())?;
        inner.store.set_meta(META_BOUNDARIES, &json).map_err(|e| {
            tracing::error!("не удалось сохранить границы и вуали: {e:#}");
            "Не удалось сохранить тему.".to_owned()
        })?;
        drop(inner);
        self.send(Outbound::to(
            Visibility::All,
            ServerMsg::Boundaries { boundaries: list },
        ));
        Ok(())
    }
}
