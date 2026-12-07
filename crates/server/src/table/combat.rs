//! Бой: инициатива, хиты и состояния токенов, урон и лечение из летописи,
//! шаблоны областей заклинаний.
//!
//! Для казуальной игры всё считает сервер: инициатива бросается сама
//! (с бонусами героев и монстров), «Применить» сам вычитает хиты, временные
//! хиты снимаются первыми. Точные хиты врагов игрокам не уходят — только словом.

use rustforge_protocol::combat::{
    ApplyMode, CombatView, Combatant, HpChange, RollEffect, TokenHp, health_word,
};
use rustforge_protocol::{Audience, ChatBody, ClientMsg, MASTER_ID, ServerMsg, Token};
use serde::{Deserialize, Serialize};

use super::{Inner, Outbound, Table, Visibility};

type R = Result<(), String>;

pub(super) const META_COMBAT: &str = "combat";

/// Бой, как он хранится на сервере.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct CombatState {
    #[serde(default = "super::new_id")]
    pub id: String,
    pub scene_id: String,
    pub round: u32,
    /// Индекс в `order`, чей сейчас ход.
    pub turn: usize,
    pub order: Vec<Combatant>,
    #[serde(default)]
    pub movement: super::movement::TurnMovement,
    #[serde(default)]
    pub starting_defeated: Vec<String>,
    #[serde(default)]
    pub death_saves: std::collections::HashSet<String>,
    #[serde(default)]
    pub archived_foes:
        std::collections::BTreeMap<String, rustforge_protocol::progress::DefeatedFoe>,
}

/// Токен глазами игрока: точные хиты — только у героев и токенов игроков,
/// у остальных — словом.
pub(super) fn mask_token(mut t: Token) -> Token {
    if let Some(shop) = &mut t.shop {
        for offer in &mut shop.offers {
            offer.stock.quantity = offer
                .used
                .drain(..)
                .fold(offer.stock.quantity, |stock, item| {
                    stock.saturating_add(item.qty)
                });
        }
    }
    if t.owner.is_none()
        && t.character.is_none()
        && let Some(hp) = t.hp.take()
    {
        t.health = Some(health_word(&hp).to_owned());
    }
    t
}

/// Применить изменение к хитам.
pub(super) fn change(hp: &mut TokenHp, c: HpChange) {
    match c {
        HpChange::Damage(n) => {
            let from_temp = n.min(hp.temp);
            hp.temp -= from_temp;
            hp.current = hp.current.saturating_sub(n - from_temp);
        }
        HpChange::Heal(n) => hp.current = hp.current.saturating_add(n).min(hp.max),
        HpChange::SetTemp(n) => hp.temp = n,
        HpChange::SetMax(n) => {
            if hp.max == 0 {
                hp.current = n.max(1);
            }
            hp.max = n.max(1);
            hp.current = hp.current.min(hp.max);
        }
    }
}

impl Table {
    pub(super) fn combat_act(&self, actor: &str, msg: ClientMsg) -> R {
        let is_master = actor == MASTER_ID;
        match msg {
            ClientMsg::NextTurn => self.next_turn(actor),
            ClientMsg::Dash { token } => self.dash(actor, &token),
            ClientMsg::ChangeHp { id, change } => self.change_hp(actor, &id, change),
            ClientMsg::SetCondition { id, condition, on } => {
                self.set_condition(actor, &id, &condition, on)
            }
            ClientMsg::ApplyRoll {
                entry,
                tokens,
                mode,
            } => self.apply_roll(actor, entry, &tokens, mode),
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
            ClientMsg::StartCombat { scene_id } => self.start_combat(&scene_id),
            ClientMsg::RollInitiative => self.roll_all_initiative(),
            ClientMsg::EndCombat => self.finish_combat(None),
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
                let bonus = self.lock().initiative_bonus(&token);
                let roll = self.d20(bonus);
                self.edit_combat(|c| {
                    if !c.order.iter().any(|x| x.token == token) {
                        c.order.push(Combatant {
                            token: token.clone(),
                            initiative: roll,
                        });
                    }
                    Ok(())
                })
            }
            ClientMsg::LeaveCombat { token } => self.edit_combat(|c| {
                c.order.retain(|x| x.token != token);
                Ok(())
            }),
            _ => Ok(()),
        }
    }

    fn d20(&self, bonus: i32) -> i32 {
        let roll = self.lock().rng.i32(1..=20);
        roll + bonus
    }

    fn start_combat(&self, scene_id: &str) -> R {
        let mut inner = self.lock();
        let sd = inner.scene(scene_id).ok_or("Такой сцены нет.")?;
        if sd.scene.map_kind == rustforge_protocol::travel::MapKind::World {
            return Err("Для боя откройте тактическую карту.".into());
        }
        let starting_defeated = sd
            .tokens
            .iter()
            .filter(|t| t.hp.is_some_and(|hp| hp.current == 0))
            .map(|t| t.id.clone())
            .collect();
        let ids: Vec<String> = sd.tokens.iter().map(|t| t.id.clone()).collect();
        if ids.is_empty() {
            return Err("На сцене нет токенов для боя.".into());
        }
        self.finish_combat_locked(&mut inner, None)?;
        let order = ids
            .into_iter()
            .map(|id| {
                let bonus = inner.initiative_bonus(&id);
                let initiative = inner.rng.i32(1..=20) + bonus;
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
            movement: Default::default(),
            starting_defeated,
            death_saves: Default::default(),
            archived_foes: Default::default(),
        };
        sort(&mut c, &inner);
        c.turn = c
            .order
            .iter()
            .position(|x| inner.token(&x.token).is_some_and(can_take_turn))
            .unwrap_or(0);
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
        for x in &mut c.order {
            let bonus = inner.initiative_bonus(&x.token);
            x.initiative = inner.rng.i32(1..=20) + bonus;
        }
        sort(&mut c, &inner);
        c.turn = c
            .order
            .iter()
            .position(|x| inner.token(&x.token).is_some_and(can_take_turn))
            .unwrap_or(0);
        c.movement = Default::default();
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
                    (hidden_too || inner.player_sees(&t.id))
                        .then(|| format!("{} {}", t.name, x.initiative))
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
        let result = f(&mut c);
        sort(&mut c, &inner);
        // Ход остаётся у того же токена.
        let next = current
            .as_ref()
            .and_then(|id| c.order.iter().position(|x| &x.token == id));
        c.turn = next.unwrap_or(0);
        if next.is_none() {
            c.movement = Default::default();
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
        if actor != MASTER_ID {
            let current = c.order.get(c.turn).and_then(|x| inner.token(&x.token));
            if current.is_none_or(|t| !inner.controls_token(actor, t)) {
                return Err("Сейчас не ваш ход.".into());
            }
        }
        let mut c = inner.combat.take().expect("бой есть");
        let mut new_round = false;
        // Пропускаем токены, которых уже нет на сцене.
        for _ in 0..c.order.len().max(1) {
            c.turn += 1;
            if c.turn >= c.order.len() {
                c.turn = c
                    .order
                    .iter()
                    .position(|x| inner.token(&x.token).is_some_and(can_take_turn))
                    .unwrap_or(0);
                c.round += 1;
                c.death_saves.clear();
                new_round = true;
            }
            if c.order
                .get(c.turn)
                .is_some_and(|x| inner.token(&x.token).is_some_and(can_take_turn))
            {
                break;
            }
        }
        let round = c.round;
        let scene = c.scene_id.clone();
        c.movement = Default::default();
        inner.combat = Some(c);
        inner.save_combat();
        if new_round {
            self.expire_battle_effects(&mut inner, &scene, Some(round))?;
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

    fn change_hp(&self, actor: &str, id: &str, c: HpChange) -> R {
        let mut inner = self.lock();
        let t = inner.token(id).ok_or("Такого токена нет.")?;
        if !inner.controls_token(actor, t) {
            return Err("Это не ваш токен.".into());
        }
        self.resolve_hp_locked(&mut inner, id, c)
    }

    fn set_condition(&self, actor: &str, id: &str, condition: &str, on: bool) -> R {
        if !rustforge_wiki::condition_ids().any(|c| c == condition) {
            return Err("Нет такого состояния.".into());
        }
        let mut inner = self.lock();
        let (si, ti) = inner.find_token(id).ok_or("Такого токена нет.")?;
        if !inner.controls_token(actor, &inner.scenes[si].tokens[ti]) {
            return Err("Это не ваш токен.".into());
        }
        let tok = &mut inner.scenes[si].tokens[ti];
        tok.conditions.retain(|c| c != condition);
        if on {
            tok.conditions.push(condition.to_owned());
        }
        let token = tok.clone();
        let scene_id = inner.scenes[si].scene.id.clone();
        inner.save_token(&scene_id, &token);
        let to = Visibility::Master;
        drop(inner);
        self.send(Outbound::to(to, ServerMsg::TokenUpsert { scene_id, token }));
        Ok(())
    }

    /// «Применить» бросок из летописи: сумму берёт сервер из самого броска.
    fn apply_roll(&self, actor: &str, entry: u32, tokens: &[String], mode: ApplyMode) -> R {
        let inner = self.lock();
        let e = inner
            .chat
            .iter()
            .find(|e| e.id == entry)
            .ok_or("Этот бросок уже далеко в летописи.")?;
        if actor != MASTER_ID && e.author.id != actor {
            return Err("Применить может мастер или тот, кто бросал.".into());
        }
        let ChatBody::Roll {
            roll,
            effect: Some(effect),
            label,
        } = &e.body
        else {
            return Err("Этот бросок не урон и не лечение.".into());
        };
        let base = roll.total.max(0) as u32;
        let amount = match mode {
            ApplyMode::Full => base,
            ApplyMode::Half => base / 2,
            ApplyMode::Double => base * 2,
        }
        .min(u32::from(u16::MAX)) as u16;
        let effect = *effect;
        // Подпись тайного броска (скрытый монстр) в открытую запись не попадает.
        let what = if e.audience == Audience::Public {
            label.clone().unwrap_or_default()
        } else {
            String::new()
        };
        let targets: Vec<Token> = tokens
            .iter()
            .filter_map(|id| inner.token(id).cloned())
            .filter(|t| {
                actor == MASTER_ID
                    || (inner.token_scene(&t.id) == Some(inner.active.clone())
                        && inner.player_sees(&t.id))
            })
            .collect();
        drop(inner);
        if targets.is_empty() {
            return Err("Выберите цель на карте.".into());
        }
        for t in &targets {
            let c = match effect {
                RollEffect::Damage => HpChange::Damage(amount),
                RollEffect::Healing => HpChange::Heal(amount),
            };
            self.resolve_hp(&t.id, c)?;
            let verb = match effect {
                RollEffect::Damage => format!("−{amount} хитов"),
                RollEffect::Healing => format!("+{amount} хитов"),
            };
            let text = if what.is_empty() {
                format!("{}: {verb}", t.name)
            } else {
                format!("{}: {verb} ({what})", t.name)
            };
            // Точные хиты врагов знает только мастер; игроки видят слово на токене.
            let audience = if t.owner.is_none() && t.character.is_none() || t.hidden {
                Audience::Master
            } else {
                Audience::Public
            };
            self.post(actor, audience, ChatBody::Text { text })?;
        }
        Ok(())
    }
}

impl Inner {
    pub(super) fn token(&self, id: &str) -> Option<&Token> {
        self.scenes
            .iter()
            .flat_map(|s| s.tokens.iter())
            .find(|t| t.id == id)
    }

    pub(super) fn token_scene(&self, id: &str) -> Option<String> {
        self.scenes
            .iter()
            .find(|s| s.tokens.iter().any(|t| t.id == id))
            .map(|s| s.scene.id.clone())
    }

    /// Бонус инициативы: у героя — из листа, у монстра — Ловкость из бестиария.
    pub(super) fn initiative_bonus(&self, token: &str) -> i32 {
        let Some(t) = self.token(token) else {
            return 0;
        };
        if let Some(c) = t
            .character
            .as_ref()
            .and_then(|h| self.characters.iter().find(|c| &c.id == h))
        {
            return i32::from(c.derived.initiative);
        }
        t.stat
            .as_ref()
            .and_then(|s| self.wiki.get(&format!("monster/{s}")))
            .and_then(|a| a.usage.token.as_ref())
            .map_or(0, |m| i32::from(m.initiative))
    }

    pub(super) fn combat_view(&self, master: bool) -> Option<CombatView> {
        let c = self.combat.as_ref()?;
        // Игрокам — только бой на активной сцене и без скрытых токенов.
        if !master && c.scene_id != self.active {
            return None;
        }
        let visible = |id: &str| master || self.player_sees(id);
        let current = c.order.get(c.turn).map(|x| x.token.clone());
        Some(CombatView {
            id: c.id.clone(),
            scene_id: c.scene_id.clone(),
            round: c.round,
            death_save_available: current
                .as_ref()
                .filter(|id| visible(id))
                .and_then(|id| self.token(id))
                .and_then(|t| t.character.as_ref())
                .is_some_and(|id| {
                    !c.death_saves.contains(id)
                        && self.characters.iter().any(|h| {
                            h.id == *id && h.sheet.hp.life_status() == Some("Без сознания")
                        })
                }),
            turn: current.filter(|id| visible(id)),
            order: c
                .order
                .iter()
                .filter(|x| visible(&x.token))
                .cloned()
                .collect(),
        })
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

fn can_take_turn(token: &Token) -> bool {
    token.hp.is_none_or(|hp| hp.max == 0 || hp.current > 0)
        || (token.character.is_some()
            && !matches!(token.health.as_deref(), Some("Мёртв" | "Стабилен")))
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
