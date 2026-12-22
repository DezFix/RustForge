//! Отмена последнего действия в бою (мастер): перемещение, урон, состояние,
//! действие системы. Перед каждым таким намерением ядро запоминает токены
//! сцены боя, героев, бой и состояние системы; «Отменить» возвращает то, что
//! изменило само действие, и пишет в летопись, что именно отменено. Токены и
//! герои, которых мастер добавил, убрал или поправил позже, остаются как есть.
//! Броски в летописи остаются.

use std::collections::HashSet;

use rustforge_protocol::{ActorRecord, Audience, ChatBody, ClientMsg, MASTER_ID, ServerMsg, Token};

use super::combat::CombatState;
use super::{Inner, Outbound, Table, Visibility};

/// Сколько последних действий можно отменить подряд.
const DEPTH: usize = 10;

pub(super) struct UndoPoint {
    label: String,
    scene: String,
    /// До действия — вся сцена; в запомненной точке — только изменённые.
    tokens: Vec<Token>,
    /// Токены, появившиеся от действия (призыв).
    created: Vec<String>,
    /// Токены, которые действие убрало со сцены.
    removed: Vec<String>,
    /// Участники боя сразу после действия.
    order: HashSet<String>,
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

impl UndoPoint {
    /// Оставить только то, что изменило действие.
    fn narrow(&mut self, inner: &Inner) {
        let Some(after) = inner.scene(&self.scene).map(|s| &s.tokens) else {
            return;
        };
        let known: HashSet<&str> = self.tokens.iter().map(|t| t.id.as_str()).collect();
        self.created = after
            .iter()
            .filter(|t| !known.contains(t.id.as_str()))
            .map(|t| t.id.clone())
            .collect();
        self.removed = self
            .tokens
            .iter()
            .filter(|t| !after.iter().any(|a| a.id == t.id))
            .map(|t| t.id.clone())
            .collect();
        self.tokens
            .retain(|t| !after.iter().any(|a| a.id == t.id && json(a) == json(t)));
        self.characters.retain(|c| {
            !inner
                .characters
                .iter()
                .any(|a| a.id == c.id && json(a) == json(c))
        });
        self.order = inner
            .combat
            .iter()
            .flat_map(|c| c.order.iter().map(|x| x.token.clone()))
            .collect();
    }
}

/// Кто вступил в бой или вышел из него уже после действия (`order` — состав
/// сразу после него), остаётся в бою или вне его.
fn keep_members(combat: &mut CombatState, now: &CombatState, order: &HashSet<String>) {
    let current = combat.current().map(str::to_owned);
    combat
        .order
        .retain(|x| now.in_order(&x.token) || !order.contains(&x.token));
    for x in now.order.iter().filter(|x| !order.contains(&x.token)) {
        if combat.in_order(&x.token) {
            continue;
        }
        let at = combat
            .order
            .iter()
            .position(|o| o.initiative < x.initiative)
            .unwrap_or(combat.order.len());
        combat.order.insert(at, x.clone());
        if let Some(budget) = now.budgets.get(&x.token) {
            combat.budgets.insert(x.token.clone(), budget.clone());
        }
    }
    combat.turn = current
        .and_then(|id| combat.order.iter().position(|x| x.token == id))
        .unwrap_or_else(|| combat.turn.min(combat.order.len().saturating_sub(1)));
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
            created: Vec::new(),
            removed: Vec::new(),
            order: HashSet::new(),
            scene,
            characters: inner.characters.clone(),
            combat: inner.combat.clone(),
            state: system_state(&inner),
        })
    }

    /// Запомнить снимок, если намерение что-то изменило.
    pub(super) fn keep_undo(&self, mut point: UndoPoint) {
        let mut inner = self.lock();
        if point.same(&inner) {
            return;
        }
        point.narrow(&inner);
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
        let mut restored = Vec::new();
        for old in point.tokens {
            match sd.tokens.iter_mut().find(|t| t.id == old.id) {
                Some(now) => *now = old.clone(),
                None if point.removed.contains(&old.id) => sd.tokens.push(old.clone()),
                // Мастер убрал токен уже после действия.
                None => continue,
            }
            restored.push(old);
        }
        let removed: Vec<String> = point
            .created
            .into_iter()
            .filter(|id| sd.tokens.iter().any(|t| &t.id == id))
            .collect();
        sd.tokens.retain(|t| !removed.contains(&t.id));
        let mut changed_heroes = Vec::new();
        for old in point.characters {
            if let Some(now) = inner.characters.iter_mut().find(|c| c.id == old.id) {
                *now = old.clone();
                changed_heroes.push(old);
            }
        }
        let now = inner.combat.take();
        inner.combat = point.combat.map(|mut combat| {
            if let Some(now) = &now {
                keep_members(&mut combat, now, &point.order);
            }
            combat
        });
        if let Some(state) = point.state.clone() {
            inner.system_state = Box::new(state);
        }
        let saved = inner.store.transaction(|store| {
            for id in &removed {
                store.delete_token(id)?;
            }
            for t in &restored {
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
        for token in restored {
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
