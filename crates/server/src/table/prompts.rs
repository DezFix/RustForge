//! Бой ждёт решения участника (реакция): кому показать, таймер и продолжение
//! прерванного перехода. Что решают и чем это кончится, знает система.

use std::time::{Duration, Instant};

use rustforge_protocol::combat::{CombatPrompt, PROMPT_PASS};
use rustforge_protocol::{MASTER_ID, ServerMsg};
use serde_json::Value;

use super::settings::CORE;
use super::{Inner, Outbound, Table, Visibility};

/// Сколько секунд даётся на решение, если мастер не менял параметр.
const DEFAULT_SECONDS: u16 = 20;

/// Решение, которое уже показали.
pub(super) struct ShownPrompt {
    id: String,
    to: Vec<String>,
    /// Когда таймер ответит отказом; `None` — ждём без таймера.
    until: Option<Instant>,
    total: u16,
}

impl Inner {
    /// Кто решает: мастер и игроки, чей это токен.
    fn prompt_readers(&self, token: &str) -> Vec<String> {
        let mut to = vec![MASTER_ID.to_owned()];
        if let Some(t) = self.token(token).filter(|_| self.player_sees(token)) {
            to.extend(
                self.players
                    .iter()
                    .map(|p| p.stored.id.clone())
                    .filter(|p| self.controls_token(p, t)),
            );
        }
        to
    }

    fn prompt(&self) -> Option<CombatPrompt> {
        let wait = self.awaiting()?;
        let shown = self.shown_prompt.as_ref().filter(|s| s.id == wait.id);
        Some(CombatPrompt {
            id: wait.id.clone(),
            token: wait.token.clone(),
            name: self.token(&wait.token)?.name.clone(),
            who: wait.who.clone(),
            text: wait.text.clone(),
            options: wait.options.clone(),
            title: wait.title.clone(),
            pass: wait.pass.clone(),
            kind: wait.kind.clone(),
            seconds: shown.and_then(|s| s.until).map(|until| {
                until
                    .saturating_duration_since(Instant::now())
                    .as_secs_f32()
                    .ceil() as u16
            }),
            total: shown.map_or(0, |s| s.total),
        })
    }

    pub(super) fn prompt_for(&self, viewer: &str) -> Option<CombatPrompt> {
        let prompt = self.prompt()?;
        self.prompt_readers(&prompt.token)
            .iter()
            .any(|p| p == viewer)
            .then_some(prompt)
    }

    fn prompt_seconds(&self) -> u16 {
        self.settings
            .get(CORE, "reactionSeconds")
            .and_then(Value::as_f64)
            .map_or(DEFAULT_SECONDS, |v| v as u16)
    }
}

impl Table {
    pub(super) fn answer_prompt(&self, actor: &str, id: &str, option: &str) -> Result<(), String> {
        let inner = self.lock();
        let wait = inner
            .awaiting()
            .filter(|w| w.id == id)
            .ok_or("Это решение уже принято.")?;
        if !inner.prompt_readers(&wait.token).iter().any(|p| p == actor) {
            return Err("Решает владелец токена.".into());
        }
        if option != PROMPT_PASS && !wait.options.iter().any(|o| o.id == option) {
            return Err("Такого решения нет.".into());
        }
        let system = inner.system.clone();
        drop(inner);
        system.answer_prompt(self, actor, option)
    }

    /// После каждого намерения: продолжить прерванный переход, показать новое
    /// решение или убрать принятое. `true` — что-то изменилось.
    pub(super) fn settle_prompt(&self) -> bool {
        let mut moved = false;
        // Переход может прерваться снова; больше уходов, чем врагов, не бывает.
        for _ in 0..32 {
            if !self.resume_walk() {
                break;
            }
            moved = true;
        }
        moved |= self.pass_turn();
        let mut inner = self.lock();
        let now = inner
            .awaiting()
            .map(|w| (w.id.clone(), w.token.clone(), w.patient));
        if now.as_ref().map(|(id, ..)| id) == inner.shown_prompt.as_ref().map(|s| &s.id) {
            return moved;
        }
        if let Some(old) = inner.shown_prompt.take() {
            self.send(Outbound::to(
                Visibility::Only(old.to),
                ServerMsg::CombatPrompt { prompt: None },
            ));
        }
        if let Some((id, token, patient)) = now {
            let total = if patient { 0 } else { inner.prompt_seconds() };
            let wait = Duration::from_secs(total.into());
            let to = inner.prompt_readers(&token);
            inner.shown_prompt = Some(ShownPrompt {
                id: id.clone(),
                to: to.clone(),
                until: (total > 0).then(|| Instant::now() + wait),
                total,
            });
            let prompt = inner.prompt();
            self.send(Outbound::to(
                Visibility::Only(to),
                ServerMsg::CombatPrompt { prompt },
            ));
            if total > 0 {
                self.arm_prompt(id, wait);
            }
        }
        drop(inner);
        self.send_combat();
        true
    }

    fn arm_prompt(&self, id: String, wait: Duration) {
        let Ok(rt) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let me = self.me.clone();
        rt.spawn(async move {
            tokio::time::sleep(wait).await;
            if let Some(table) = me.upgrade() {
                table.prompt_timeout(id);
            }
        });
    }

    /// Время вышло — реакция пропущена. На паузе игроки ответить не могут,
    /// поэтому таймер ждёт конца паузы.
    pub(super) fn prompt_timeout(&self, id: String) {
        {
            let inner = self.lock();
            if inner.awaiting().is_none_or(|w| w.id != id) {
                return;
            }
            if inner.paused {
                drop(inner);
                self.arm_prompt(id, Duration::from_secs(5));
                return;
            }
        }
        if let Err(e) = self.answer_prompt(MASTER_ID, &id, PROMPT_PASS) {
            tracing::warn!("таймер реакции: {e}");
        }
        self.settle_prompt();
        self.sync_players();
    }

    /// Все решили — токен идёт дальше, если ещё может.
    fn resume_walk(&self) -> bool {
        let mut inner = self.lock();
        if inner.awaiting().is_some() {
            return false;
        }
        let Some(combat) = &mut inner.world.combat else {
            return false;
        };
        let Some(walk) = combat.walk.clone() else {
            return false;
        };
        // Кто-то двигается реакцией — прерванный переход подождёт.
        if combat.loose.as_ref().is_some_and(|id| *id != walk.token) {
            return false;
        }
        let current = combat.mover() == Some(walk.token.as_str());
        let place = inner.find_token(&walk.token).filter(|&(si, ti)| {
            let t = &inner.scenes[si].tokens[ti];
            current && !inner.system.is_down(t) && inner.system.can_act(t)
        });
        let done = match place {
            Some((si, ti)) => {
                let result = match &walk.passage {
                    Some(zone) => {
                        // Все ответили: прерванный уход больше не ждёт.
                        let inner = &mut *inner;
                        self.pass(inner, zone, &walk.token, false)
                    }
                    None => {
                        let by = walk.by.as_deref().unwrap_or(MASTER_ID);
                        self.walk_in_combat(&mut inner, MASTER_ID, si, ti, walk.to, Some(by))
                    }
                };
                if let Err(e) = result {
                    tracing::debug!("переход после реакции не продолжен: {e}");
                }
                inner
                    .world
                    .combat
                    .as_ref()
                    .is_none_or(|c| c.walk.as_ref() == Some(&walk))
            }
            None => true,
        };
        if done && let Some(combat) = &mut inner.world.combat {
            combat.walk = None;
            inner.save_combat();
        }
        drop(inner);
        self.send_combat();
        true
    }
}
