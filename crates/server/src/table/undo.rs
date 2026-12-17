//! Отмена последнего действия в бою (мастер): перемещение, урон, состояние,
//! действие системы. Перед каждым таким намерением ядро запоминает токены
//! сцены боя, героев, бой и состояние системы; «Отменить» возвращает их
//! и пишет в летопись, что именно отменено. Броски в летописи остаются.

use rustforge_protocol::{ActorRecord, Audience, ChatBody, ClientMsg, MASTER_ID, ServerMsg, Token};

use super::combat::CombatState;
use super::{Inner, Outbound, Table, Visibility};

/// Сколько последних действий можно отменить подряд.
const DEPTH: usize = 10;

pub(super) struct UndoPoint {
    label: String,
    scene: String,
    tokens: Vec<Token>,
    characters: Vec<ActorRecord>,
    combat: Option<CombatState>,
    state: Option<serde_json::Value>,
}

impl UndoPoint {
    fn same(&self, inner: &Inner) -> bool {
        let tokens = inner.scene(&self.scene).map(|s| &s.tokens);
        tokens.is_some_and(|t| json(t) == json(&self.tokens))
            && json(&inner.characters) == json(&self.characters)
            && json(&inner.combat) == json(&self.combat)
            && system_state(inner) == self.state
    }
}

fn json<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_default()
}

fn system_state(inner: &Inner) -> Option<serde_json::Value> {
    inner
        .system_state
        .downcast_ref::<serde_json::Value>()
        .cloned()
}

/// Что за действие — для летописи и подсказки у кнопки.
fn label(inner: &Inner, msg: &ClientMsg) -> Option<String> {
    let name = |id: &str| {
        inner
            .token(id)
            .map(|t| format!("«{}»", t.name))
            .unwrap_or_default()
    };
    Some(match msg {
        ClientMsg::MoveToken { id, .. } => format!("перемещение {}", name(id)),
        ClientMsg::ChangeHp { id, .. } => format!("изменение хитов {}", name(id)),
        ClientMsg::SetCondition { id, .. } => format!("состояние {}", name(id)),
        ClientMsg::SetElevation { id, .. } => format!("высота {}", name(id)),
        ClientMsg::NextTurn => "переход хода".into(),
        ClientMsg::ChatButton { .. } => "применение из летописи".into(),
        ClientMsg::AnswerPrompt { .. } => "ответ на реакцию".into(),
        ClientMsg::System(_) => "действие в бою".into(),
        _ => return None,
    })
}

impl Table {
    /// Снимок перед намерением, если идёт бой и намерение его меняет.
    pub(super) fn undo_point(&self, msg: &ClientMsg) -> Option<UndoPoint> {
        let inner = self.lock();
        let combat = inner.combat.as_ref()?;
        let label = label(&inner, msg)?;
        let scene = combat.scene_id.clone();
        Some(UndoPoint {
            label,
            tokens: inner.scene(&scene)?.tokens.clone(),
            scene,
            characters: inner.characters.clone(),
            combat: inner.combat.clone(),
            state: system_state(&inner),
        })
    }

    /// Запомнить снимок, если намерение что-то изменило.
    pub(super) fn keep_undo(&self, point: UndoPoint) {
        let mut inner = self.lock();
        if point.same(&inner) {
            return;
        }
        let label = point.label.clone();
        inner.undo.push(point);
        if inner.undo.len() > DEPTH {
            inner.undo.remove(0);
        }
        drop(inner);
        self.send_undo(Some(label));
    }

    pub(super) fn send_undo(&self, label: Option<String>) {
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::CombatUndo { label },
        ));
    }

    /// Бой кончился или начался заново — отменять нечего.
    pub(super) fn forget_undo(&self) {
        let had = !std::mem::take(&mut self.lock().undo).is_empty();
        if had {
            self.send_undo(None);
        }
    }

    /// «Отменить последнее действие» мастера.
    pub(super) fn undo_combat(&self) -> Result<(), String> {
        let mut inner = self.lock();
        if inner.combat.is_none() {
            inner.undo.clear();
            return Err("Боя нет — отменять нечего.".into());
        }
        let point = inner.undo.pop().ok_or("Отменять нечего.")?;
        let scene_id = point.scene.clone();
        let sd = inner.scene_mut(&scene_id).ok_or("Сцены боя больше нет.")?;
        let before = std::mem::replace(&mut sd.tokens, point.tokens.clone());
        let removed: Vec<String> = before
            .iter()
            .filter(|t| !point.tokens.iter().any(|p| p.id == t.id))
            .map(|t| t.id.clone())
            .collect();
        let changed_heroes: Vec<ActorRecord> = point
            .characters
            .iter()
            .filter(|c| {
                inner
                    .characters
                    .iter()
                    .find(|x| x.id == c.id)
                    .is_none_or(|x| json(x) != json(c))
            })
            .cloned()
            .collect();
        inner.characters = point.characters.clone();
        inner.combat = point.combat.clone();
        if let Some(state) = point.state.clone() {
            inner.system_state = Box::new(state);
        }
        let saved = inner.store.transaction(|store| {
            for id in &removed {
                store.delete_token(id)?;
            }
            for t in &point.tokens {
                store.save_token(&scene_id, t)?;
            }
            for c in &changed_heroes {
                store.save_character(&c.id, c)?;
            }
            Ok(())
        });
        if let Err(e) = saved {
            tracing::error!("не удалось сохранить отмену: {e:#}");
        }
        inner.save_combat();
        let next = inner.undo.last().map(|p| p.label.clone());
        let heroes = inner.heroes();
        drop(inner);
        for id in removed {
            self.send(Outbound::to(
                Visibility::Master,
                ServerMsg::TokenRemove {
                    scene_id: scene_id.clone(),
                    id,
                },
            ));
        }
        for token in point.tokens {
            self.send(Outbound::to(
                Visibility::Master,
                ServerMsg::TokenUpsert {
                    scene_id: scene_id.clone(),
                    token,
                },
            ));
        }
        for c in changed_heroes {
            self.send(Outbound::to(
                rustforge_system_api::character_vis(&c),
                ServerMsg::CharacterUpsert {
                    character: Box::new(c),
                },
            ));
        }
        self.send(Outbound::to(Visibility::All, ServerMsg::Heroes { heroes }));
        self.send_combat();
        self.send_undo(next);
        self.post(
            MASTER_ID,
            Audience::Public,
            ChatBody::Text {
                text: format!("Мастер отменил последнее действие: {}.", point.label),
            },
        )
    }
}
