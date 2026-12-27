//! Бой: инициатива, хиты и состояния токенов, урон и лечение из летописи,
//! шаблоны областей заклинаний.
//!
//! Для казуальной игры всё считает сервер: инициатива бросается сама
//! (с бонусами героев и монстров), «Применить» сам вычитает хиты, временные
//! хиты снимаются первыми. Точные хиты врагов игрокам не уходят — только словом.

use rustforge_protocol::combat::{Combatant, HpChange, TurnResource};
use rustforge_protocol::{Audience, ButtonWho, ChatBody, ClientMsg, MASTER_ID, ServerMsg};

use super::{Inner, Outbound, Table, Visibility};
pub(super) use rustforge_system_api::{CombatState, mask_token};

type R = Result<(), String>;

pub(super) use rustforge_system_api::META_COMBAT;

impl Table {
    pub(super) fn combat_act(&self, actor: &str, msg: ClientMsg) -> R {
        let is_master = actor == MASTER_ID;
        match msg {
            ClientMsg::NextTurn => self.next_turn(actor),
            ClientMsg::ChangeHp { id, change } => self.change_hp(actor, &id, change),
            ClientMsg::SetCondition { id, condition, on } => {
                self.set_condition(actor, &id, &condition, on)
            }
            ClientMsg::ChatButton {
                entry,
                button,
                tokens,
            } => self.chat_button(actor, entry, &button, &tokens),
            ClientMsg::AreaTemplate { scene_id, template } => {
                let template = template.filter(|t| {
                    [t.x, t.y, t.tx, t.ty].iter().all(|v| v.is_finite()) && t.feet <= 1000
                });
                self.marker(actor, &scene_id, |by, color, scene_id| {
                    ServerMsg::AreaTemplate {
                        by,
                        color,
                        scene_id,
                        template,
                    }
                })
            }
            _ if !is_master => Err("Это может только мастер.".into()),
            ClientMsg::StartCombat {
                scene_id,
                group,
                surprised,
            } => self.start_combat_with(&scene_id, group, surprised),
            ClientMsg::RollInitiative => self.roll_all_initiative(),
            ClientMsg::EndCombat => {
                let mut inner = self.lock();
                let system = inner.system.clone();
                system.end_combat(self, &mut inner.world)?;
                drop(inner);
                self.send_combat();
                Ok(())
            }
            ClientMsg::SetInitiative { token, value } => self.edit_combat(|c| {
                let x = c
                    .order
                    .iter_mut()
                    .find(|x| x.token == token)
                    .ok_or("Этого токена нет в бою.")?;
                x.initiative = value.clamp(-20, 99);
                Ok(())
            }),
            ClientMsg::JoinCombat { token } => {
                let roll = self.lock().roll_initiative(&token, false);
                let resources = self.lock().turn_resources(&token);
                self.edit_combat(|c| {
                    if !c.order.iter().any(|x| x.token == token) {
                        // Вернулся в тот же бой — прежняя инициатива и ресурсы хода.
                        let back = c.benched.remove(&token);
                        c.order.push(Combatant {
                            token: token.clone(),
                            initiative: back.as_ref().map_or(roll, |b| b.initiative),
                        });
                        match back {
                            Some(b) if !b.budget.is_empty() => {
                                c.budgets.insert(token.clone(), b.budget);
                            }
                            _ => c.reset(&token, resources),
                        }
                    }
                    Ok(())
                })
            }
            ClientMsg::LeaveCombat { token } => {
                // Выбывает тот, чей сейчас ход, — ход переходит к следующему.
                let passes = self
                    .lock()
                    .combat
                    .as_ref()
                    .is_some_and(|c| c.order.len() > 1 && c.current() == Some(token.as_str()));
                if passes {
                    self.skip_turn()?;
                }
                self.edit_combat(|c| {
                    if let Some(x) = c.order.iter().find(|x| x.token == token) {
                        let benched = rustforge_system_api::Benched {
                            initiative: x.initiative,
                            budget: c.budgets.get(&token).cloned().unwrap_or_default(),
                        };
                        c.benched.insert(token.clone(), benched);
                    }
                    c.order.retain(|x| x.token != token);
                    c.budgets.remove(&token);
                    c.queue.retain(|w| w.token != token);
                    if let Some(between) = &mut c.passing
                        && between.mover.as_ref() == Some(&token)
                    {
                        between.mover = None;
                    }
                    Ok(())
                })
            }
            _ => Ok(()),
        }
    }

    pub(super) fn start_combat(&self, scene_id: &str) -> R {
        self.start_combat_with(scene_id, false, Vec::new())
    }

    /// Начать бой; `group` — одинаковые существа ходят на одной инициативе,
    /// `surprised` — кто застигнут врасплох.
    fn start_combat_with(&self, scene_id: &str, group: bool, mut surprised: Vec<String>) -> R {
        let mut inner = self.lock();
        let sd = inner.scene(scene_id).ok_or("Такой сцены нет.")?;
        if sd.scene.map_kind == rustforge_protocol::travel::MapKind::World {
            return Err("Для боя откройте тактическую карту.".into());
        }
        let starting_defeated = sd
            .tokens
            .iter()
            .filter(|t| inner.system.is_down(t))
            .map(|t| t.id.clone())
            .collect();
        let ids: Vec<String> = sd
            .tokens
            .iter()
            .filter(|t| inner.system.can_act(t))
            .map(|t| t.id.clone())
            .collect();
        if ids.is_empty() {
            return Err("На сцене нет токенов, способных действовать.".into());
        }
        let system = inner.system.clone();
        system.end_combat(self, &mut inner.world)?;
        // Общая инициатива: «Гоблин-воин 1» и «Гоблин-воин 2» — один бросок.
        // Застигнутые врасплох бросают отдельно от остальных.
        let mut shared: std::collections::HashMap<(String, bool), i32> = Default::default();
        surprised.retain(|id| ids.contains(id));
        let order = ids
            .into_iter()
            .map(|id| {
                let late = surprised.contains(&id);
                let kin = inner
                    .token(&id)
                    .filter(|t| group && t.character.is_none())
                    .map(|t| (kin_name(&t.name), late));
                let initiative = match kin {
                    Some(kin) => match shared.get(&kin) {
                        Some(&v) => v,
                        None => {
                            let v = inner.roll_initiative(&id, late);
                            shared.insert(kin, v);
                            v
                        }
                    },
                    None => inner.roll_initiative(&id, late),
                };
                Combatant {
                    token: id,
                    initiative,
                }
            })
            .collect();
        let mut c = CombatState {
            id: super::new_id(),
            scene_id: scene_id.to_owned(),
            round: 1,
            turn: 0,
            order,
            budgets: Default::default(),
            starting_defeated,
            death_saves: Default::default(),
            archived_foes: Default::default(),
            benched: Default::default(),
            waiting: None,
            queue: Vec::new(),
            walk: None,
            loose: None,
            passing: None,
            surprised,
        };
        sort(&mut c, &inner);
        c.turn = c
            .order
            .iter()
            .position(|x| {
                inner
                    .token(&x.token)
                    .is_some_and(|t| inner.system.can_act(t))
            })
            .unwrap_or(0);
        inner.reset_all(&mut c);
        inner.combat = Some(c);
        inner.save_combat();
        drop(inner);
        self.send_combat();
        self.announce_initiative()
    }

    fn roll_all_initiative(&self) -> R {
        let mut inner = self.lock();
        let Some(mut c) = inner.combat.take() else {
            return Err("Боя нет.".into());
        };
        // Лишний ход, который система дала участнику, начинается заново.
        let mut seen = std::collections::HashSet::new();
        c.order.retain(|x| {
            seen.insert(x.token.clone())
                && inner
                    .token(&x.token)
                    .is_some_and(|t| inner.system.can_act(t))
        });
        for x in &mut c.order {
            x.initiative = inner.roll_initiative(&x.token, c.surprised.contains(&x.token));
        }
        sort(&mut c, &inner);
        c.turn = c
            .order
            .iter()
            .position(|x| {
                inner
                    .token(&x.token)
                    .is_some_and(|t| inner.system.can_act(t))
            })
            .unwrap_or(0);
        inner.reset_all(&mut c);
        inner.combat = Some(c);
        inner.save_combat();
        drop(inner);
        self.send_combat();
        self.announce_initiative()
    }

    /// Порядок ходов в летописи: игрокам — без скрытых токенов.
    fn announce_initiative(&self) -> R {
        let inner = self.lock();
        let Some(c) = &inner.combat else {
            return Ok(());
        };
        let line = |hidden_too: bool| {
            c.order
                .iter()
                .filter_map(|x| {
                    let t = inner.token(&x.token)?;
                    (hidden_too || inner.player_sees(&t.id)).then(|| {
                        let late = if c.surprised.contains(&x.token) {
                            " (врасплох)"
                        } else {
                            ""
                        };
                        format!("{} {}{late}", t.name, x.initiative)
                    })
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        let public = line(false);
        let full = line(true);
        drop(inner);
        self.post(
            MASTER_ID,
            Audience::Public,
            ChatBody::Text {
                text: format!("Бой! Инициатива: {public}."),
            },
        )?;
        if full != public {
            self.post(
                MASTER_ID,
                Audience::Master,
                ChatBody::Text {
                    text: format!("С учётом скрытых: {full}."),
                },
            )?;
        }
        Ok(())
    }

    fn edit_combat(&self, f: impl FnOnce(&mut CombatState) -> R) -> R {
        let mut inner = self.lock();
        let Some(mut c) = inner.combat.take() else {
            return Err("Боя нет.".into());
        };
        let current = c.order.get(c.turn).map(|x| x.token.clone());
        // Который это ход участника: система могла дать ему два.
        let earlier = c.order.iter().take(c.turn);
        let nth = earlier
            .filter(|x| Some(&x.token) == current.as_ref())
            .count();
        let result = f(&mut c);
        sort(&mut c, &inner);
        // Ход остаётся у того же токена.
        let next = current.as_ref().and_then(|id| {
            let own = c.order.iter().enumerate().filter(|(_, x)| &x.token == id);
            own.map(|(i, _)| i).take(nth + 1).last()
        });
        c.turn = next.unwrap_or(0);
        if next.is_none()
            && let Some(id) = c.current().map(str::to_owned)
        {
            let resources = inner.turn_resources(&id);
            c.reset(&id, resources);
        }
        inner.combat = Some(c);
        inner.save_combat();
        drop(inner);
        self.send_combat();
        result
    }

    fn next_turn(&self, actor: &str) -> R {
        let mut inner = self.lock();
        let Some(c) = &inner.combat else {
            return Err("Боя нет.".into());
        };
        if let Some(wait) = inner.awaiting() {
            return Err(wait.reason.clone());
        }
        if let Some(t) = c
            .passing
            .as_ref()
            .and_then(|_| c.mover())
            .and_then(|id| inner.token(id))
        {
            return Err(format!("Сначала закончите движение: {}.", t.name));
        }
        if actor != MASTER_ID {
            if let Some(t) = c.loose.as_ref().and_then(|id| inner.token(id)) {
                return Err(format!("Подождите: {} движется реакцией.", t.name));
            }
            let current = c.order.get(c.turn).and_then(|x| inner.token(&x.token));
            if current.is_none_or(|t| !inner.controls_token(actor, t)) {
                return Err("Сейчас не ваш ход.".into());
            }
        }
        let ended = c.current().map(str::to_owned);
        let c = inner.combat.as_mut().expect("бой есть");
        (c.waiting, c.walk, c.loose, c.passing) = (None, None, None, None);
        c.queue.clear();
        if let Some(id) = &ended {
            let system = inner.system.clone();
            system.turn_ending(self, &mut inner.world, id)?;
            // Кто-то вмешается — ход передаст `settle_prompt`.
            if inner.combat.as_ref().is_some_and(|c| c.passing.is_some()) {
                drop(inner);
                self.send_combat();
                return Ok(());
            }
        }
        self.advance(inner, ended.as_deref())
    }

    /// Передать ход дальше без вмешательства между ходами.
    fn skip_turn(&self) -> R {
        let mut inner = self.lock();
        let c = inner.combat.as_mut().ok_or("Боя нет.")?;
        // Промежуток после хода: его конец система уже обработала.
        let ended = match &c.passing {
            Some(_) => None,
            None => c.current().map(str::to_owned),
        };
        (c.waiting, c.walk, c.loose, c.passing) = (None, None, None, None);
        c.queue.clear();
        self.advance(inner, ended.as_deref())
    }

    /// Все решили и никто не движется — законченный ход переходит дальше.
    /// `true` — перешёл.
    pub(super) fn pass_turn(&self) -> bool {
        let mut inner = self.lock();
        if inner.awaiting().is_some() {
            return false;
        }
        let Some(c) = &inner.combat else {
            return false;
        };
        let moves = c.mover().is_some_and(|id| inner.token(id).is_some());
        if c.passing.is_none() || moves {
            return false;
        }
        let c = inner.combat.as_mut().expect("бой есть");
        // Того, кого спрашивали, убрали со сцены — черёд следующего.
        if c.waiting.is_some() && !c.queue.is_empty() {
            c.waiting = Some(c.queue.remove(0));
            inner.save_combat();
            drop(inner);
            return self.pass_turn();
        }
        (c.waiting, c.walk, c.loose, c.passing) = (None, None, None, None);
        c.queue.clear();
        if let Err(e) = self.advance(inner, None) {
            tracing::warn!("ход не передан: {e}");
            self.deny(MASTER_ID, Err(e));
        }
        true
    }

    /// Сдвинуть очередь. `ended` — чей ход кончается сейчас; `None` — его
    /// конец уже обработан.
    fn advance(&self, mut inner: std::sync::MutexGuard<'_, Inner>, ended: Option<&str>) -> R {
        let mut c = inner.combat.take().expect("бой есть");
        let mut new_round = false;
        // Пропускаем токены, которых уже нет на сцене.
        for _ in 0..c.order.len().max(1) {
            c.turn += 1;
            if c.turn >= c.order.len() {
                c.turn = c
                    .order
                    .iter()
                    .position(|x| {
                        inner
                            .token(&x.token)
                            .is_some_and(|t| inner.system.can_act(t))
                    })
                    .unwrap_or(0);
                c.round += 1;
                c.death_saves.clear();
                new_round = true;
            }
            if c.order.get(c.turn).is_some_and(|x| {
                inner
                    .token(&x.token)
                    .is_some_and(|t| inner.system.can_act(t))
            }) {
                break;
            }
        }
        let round = c.round;
        let scene = c.scene_id.clone();
        // В начале хода участник получает ресурсы заново.
        if let Some(id) = c.current().map(str::to_owned) {
            let resources = inner.turn_resources(&id);
            c.reset(&id, resources);
        }
        inner.combat = Some(c);
        inner.save_combat();
        let started = inner
            .combat
            .as_ref()
            .and_then(|c| c.order.get(c.turn))
            .map(|x| x.token.clone());
        let system = inner.system.clone();
        if new_round {
            system.new_round(self, &mut inner.world, &scene, round)?;
        }
        system.turn_changed(self, &mut inner.world, ended, started.as_deref())?;
        if let Some(id) = &started {
            self.turn_zones(&mut inner, id);
        }
        drop(inner);
        self.send_combat();
        if new_round {
            self.post(
                MASTER_ID,
                Audience::Public,
                ChatBody::Text {
                    text: format!("Раунд {round}."),
                },
            )?;
        }
        Ok(())
    }

    /// Изменить хиты токена по правилам системы (для тестов).
    #[cfg(test)]
    pub(super) fn resolve_hp(&self, id: &str, c: HpChange) -> R {
        let mut inner = self.lock();
        let system = inner.system.clone();
        system.change_hp(self, &mut inner.world, id, c)
    }

    /// Разослать бой мастеру; игрокам он уходит из `sync_players` —
    /// без скрытых токенов и тех, что под туманом или вне зрения.
    pub(super) fn send_combat(&self) {
        let master = self.lock().combat_view(true);
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::Combat { combat: master },
        ));
    }

    // ------------------------------------------------------------------
    // Хиты и состояния
    // ------------------------------------------------------------------

    /// Хиты напрямую правит только мастер; у игроков они меняются
    /// результатом действия (урон, лечение, отдых).
    fn change_hp(&self, actor: &str, id: &str, c: HpChange) -> R {
        if actor != MASTER_ID {
            return Err("Хиты меняет мастер или результат действия.".into());
        }
        let mut inner = self.lock();
        inner.token(id).ok_or("Такого токена нет.")?;
        let system = inner.system.clone();
        system.change_hp(self, &mut inner.world, id, c)
    }

    fn set_condition(&self, actor: &str, id: &str, condition: &str, on: bool) -> R {
        if !self.system.is_condition(condition) {
            return Err("Нет такого состояния.".into());
        }
        if actor != MASTER_ID {
            return Err("Состояния ставит мастер или результат действия.".into());
        }
        let mut inner = self.lock();
        let (si, ti) = inner.find_token(id).ok_or("Такого токена нет.")?;
        let tok = &mut inner.scenes[si].tokens[ti];
        let before = tok.clone();
        tok.conditions.retain(|c| c != condition);
        if on {
            tok.conditions.push(condition.to_owned());
        }
        let token = tok.clone();
        let scene_id = inner.scenes[si].scene.id.clone();
        inner.save_token(&scene_id, &token);
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::TokenUpsert { scene_id, token },
        ));
        let system = inner.system.clone();
        system.token_edited(self, &mut inner.world, &before)
    }

    /// Кнопка карточки летописи: запись должна быть видна нажавшему, кнопка —
    /// доступна ему; цели — только токены, которые он видит на своей сцене.
    fn chat_button(&self, actor: &str, entry: u32, button: &str, tokens: &[String]) -> R {
        let inner = self.lock();
        let e = inner
            .chat
            .iter()
            .find(|e| e.id == entry)
            .and_then(|e| rustforge_system_api::view_entry(e, actor).map(|_| e.clone()))
            .ok_or("Эта запись уже далеко в летописи.")?;
        let b = e
            .buttons
            .iter()
            .find(|b| b.id == button)
            .ok_or("Эта кнопка больше не работает.")?;
        let allowed = actor == MASTER_ID
            || match b.who {
                ButtonWho::Master => false,
                ButtonWho::Author => e.author.id == actor,
                ButtonWho::Everyone => true,
            };
        if !allowed {
            return Err("Эту кнопку нажимает мастер.".into());
        }
        let targets: Vec<String> = tokens
            .iter()
            .filter(|id| {
                inner.token(id).is_some()
                    && (actor == MASTER_ID
                        || (inner.token_scene(id).as_deref() == Some(inner.scene_id_for(actor))
                            && inner.player_sees(id)))
            })
            .cloned()
            .collect();
        if b.targets && targets.is_empty() {
            return Err("Выберите цель на карте.".into());
        }
        let system = inner.system.clone();
        drop(inner);
        if button.starts_with(super::zones::BUTTON) {
            return self.zone_button(actor, &e, button);
        }
        system.chat_button(self, actor, &e, button, &targets)
    }
}

impl Inner {
    pub(super) fn token_scene(&self, id: &str) -> Option<String> {
        self.scenes
            .iter()
            .find(|s| s.tokens.iter().any(|t| t.id == id))
            .map(|s| s.scene.id.clone())
    }

    /// Идёт ли бой на одной из сцен, подходящих под `matches`.
    pub(super) fn fight_on(&self, matches: impl Fn(&str) -> bool) -> bool {
        self.combat.as_ref().is_some_and(|c| {
            matches(&c.scene_id)
                || self
                    .scenes
                    .iter()
                    .any(|sd| matches(&sd.scene.id) && sd.tokens.iter().any(|t| c.in_order(&t.id)))
        })
    }

    /// Ресурсы хода токена по правилам системы.
    pub(super) fn turn_resources(&self, token: &str) -> Vec<TurnResource> {
        self.token(token)
            .map(|t| self.system.turn_resources(&self.world, t))
            .unwrap_or_default()
    }

    /// Всем участникам — ресурсы на ход (начало боя, новая инициатива).
    fn reset_all(&self, c: &mut CombatState) {
        for id in c.order.iter().map(|x| x.token.clone()).collect::<Vec<_>>() {
            let resources = self.turn_resources(&id);
            c.reset(&id, resources);
        }
    }

    /// Бросок инициативы токена по формуле системы (плохая формула — к20).
    pub(super) fn roll_initiative(&mut self, token: &str, surprised: bool) -> i32 {
        let formula = self
            .token(token)
            .cloned()
            .map(|mut t| {
                let late = surprised.then_some(true);
                t.system.set(rustforge_system_api::SURPRISED, late.as_ref());
                self.system.initiative_formula(&self.world, &t)
            })
            .unwrap_or_default();
        let formula = rustforge_core::dice::Formula::parse(&formula)
            .or_else(|_| rustforge_core::dice::Formula::parse("1d20"))
            .expect("к20 разбирается");
        formula.roll(&mut self.rng).total
    }

    pub(super) fn save_combat(&self) {
        let json = self
            .combat
            .as_ref()
            .and_then(|c| serde_json::to_string(c).ok())
            .unwrap_or_default();
        self.persist(|s| s.set_meta(META_COMBAT, &json));
    }
}

/// Имя существа без номера: «Гоблин-воин 2» → «Гоблин-воин».
fn kin_name(name: &str) -> String {
    let name = name.trim();
    match name.rsplit_once(' ') {
        Some((base, n)) if !base.is_empty() && n.parse::<u32>().is_ok() => base.to_owned(),
        _ => name.to_owned(),
    }
}

/// По убыванию инициативы; при равенстве — по имени.
fn sort(c: &mut CombatState, inner: &Inner) {
    let name = |id: &str| inner.token(id).map(|t| t.name.clone()).unwrap_or_default();
    c.order.sort_by(|a, b| {
        b.initiative
            .cmp(&a.initiative)
            .then_with(|| name(&a.token).cmp(&name(&b.token)))
    });
}
