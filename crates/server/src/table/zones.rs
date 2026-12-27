//! Зоны на карте: переходы между местами и события.
//!
//! Переход спрашивает того, кто привёл в него токен: пройти или остаться.
//! Ушедший видит свою сцену, остальные — прежнюю; когда уходят все, общей
//! становится новая. Событие срабатывает на вошедшего, вышедшего или начавшего
//! в зоне ход и делает по порядку всё, что задал мастер. Проверки и урон
//! считает система. Игроки видят только место открытой зоны.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use rustforge_core::vision::blocked;
use rustforge_protocol::mechanism::{LinkAction, LinkTarget};
use rustforge_protocol::travel::MapKind;
use rustforge_protocol::zone::{
    MAX_ACTS, MAX_ZONES, PassageCard, PassageWho, Zone, ZoneAct, ZoneCheck, ZoneDraft, ZoneKind,
    ZoneReader, ZoneSpot, ZoneWhen, ZoneWhom,
};
use rustforge_protocol::{
    Audience, ButtonWho, CardButton, ChatBody, ChatEntry, ClientMsg, Disposition, MASTER_ID,
    ServerMsg, Token,
};
use rustforge_system_api::{META_ACTIVE, META_SPLIT, SceneData};

use super::mechanisms::{WALK_STEP_MS, switch};
use super::vision::{cell_center, segs};
use super::{Inner, Outbound, Table, Visibility};

type R = Result<(), String>;
type Cell = [i32; 2];

const MAX_NAME: usize = 60;
const MAX_TEXT: usize = 1000;
/// Сколько целей у одного действия «Свет» или «Дверь».
const MAX_TARGETS: usize = 24;
/// Сколько времени браузер может забирать файл разового звука.
const CUE_LIFE: Duration = Duration::from_secs(120);
/// Кнопки ядра на карточках летописи начинаются так.
pub(super) const BUTTON: &str = "zone:";

/// Разовый звук: игроки, которым сейчас можно забрать его файл.
pub(super) struct Cue {
    asset: String,
    to: Vec<String>,
    until: Instant,
}

/// Токен задел зоны на шаге маршрута.
pub(super) struct Tripped {
    zone: String,
    step: usize,
}

impl Table {
    /// Правка зон мастером.
    pub(super) fn zone_act(&self, msg: ClientMsg) -> R {
        match msg {
            ClientMsg::CreateZone { scene_id, id, zone } => {
                let mut inner = self.lock();
                let id = inner.fresh_id(id)?;
                let sd = inner.scene(&scene_id).ok_or("Такой сцены нет.")?;
                if sd.scene.map_kind == MapKind::World {
                    return Err("На карте мира зон нет — там путевые точки.".into());
                }
                if sd.zones.len() >= MAX_ZONES {
                    return Err(format!("На сцене не больше {MAX_ZONES} зон."));
                }
                self.put_zone(&mut inner, &scene_id, id, None, zone)
            }
            ClientMsg::UpdateZone { id, zone } => {
                let mut inner = self.lock();
                let (si, zi) = find(&inner, &id).ok_or("Такой зоны нет.")?;
                let old = inner.scenes[si].zones[zi].clone();
                let scene_id = inner.scenes[si].scene.id.clone();
                self.put_zone(&mut inner, &scene_id, id, Some(old), zone)
            }
            ClientMsg::DeleteZone { id } => {
                let mut inner = self.lock();
                let (si, zi) = find(&inner, &id).ok_or("Такой зоны нет.")?;
                let pair = inner.scenes[si].zones[zi].pair.clone();
                self.drop_zone(&mut inner, &id);
                // Второй конец остаётся односторонним переходом.
                if let Some((si, zi)) = pair.and_then(|id| find(&inner, &id)) {
                    let mut other = inner.scenes[si].zones[zi].clone();
                    other.pair = None;
                    self.save_zone(&mut inner, si, other);
                }
                Ok(())
            }
            ClientMsg::CheckZone { id } => {
                let inner = self.lock();
                let (si, zi) = find(&inner, &id).ok_or("Такой зоны нет.")?;
                let check = check(&inner, si, &inner.scenes[si].zones[zi]);
                drop(inner);
                self.to_master(ServerMsg::ZoneCheck { check });
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Записать зону и её обратный переход на другом конце.
    fn put_zone(
        &self,
        inner: &mut Inner,
        scene_id: &str,
        id: String,
        old: Option<Zone>,
        draft: ZoneDraft,
    ) -> R {
        let back = draft.back;
        let mut zone = zone_from(inner, scene_id, id, draft)?;
        let to = match &zone.what {
            ZoneKind::Passage { to, .. } => to.clone(),
            ZoneKind::Event { .. } => None,
        };
        let was = old.as_ref().map(|z| return_name(&z.name));
        let old_pair = old
            .and_then(|z| z.pair)
            .and_then(|id| find(inner, &id).map(|(si, zi)| inner.scenes[si].zones[zi].clone()));
        match (back, to) {
            (true, Some(to)) => {
                let here = ZoneSpot {
                    scene_id: scene_id.to_owned(),
                    col: zone.col + (zone.w - 1) / 2,
                    row: zone.row + (zone.h - 1) / 2,
                };
                let target = inner
                    .scenes
                    .iter()
                    .position(|s| s.scene.id == to.scene_id)
                    .ok_or("Сцены, куда ведёт переход, больше нет.")?;
                let grid = &inner.scenes[target].scene.grid;
                let (w, h) = (
                    zone.w.min(grid.cols as i32 - to.col),
                    zone.h.min(grid.rows as i32 - to.row),
                );
                // Место парного перехода мастер мог подвинуть: сбрасываем его,
                // только если сменилась цель.
                let kept = old_pair.as_ref().filter(|p| {
                    inner.scenes[target].zones.iter().any(|z| z.id == p.id)
                        && p.touches([to.col, to.row], 1)
                });
                let place = kept.map_or((to.col, to.row, w, h), |p| (p.col, p.row, p.w, p.h));
                let pair = Zone {
                    id: old_pair
                        .as_ref()
                        .map_or_else(super::new_id, |p| p.id.clone()),
                    // Имя, которое мастер дал обратному переходу сам, остаётся.
                    name: kept
                        .filter(|p| Some(&p.name) != was.as_ref())
                        .map_or_else(|| return_name(&zone.name), |p| p.name.clone()),
                    col: place.0,
                    row: place.1,
                    w: place.2,
                    h: place.3,
                    hidden: kept.map_or(zone.hidden, |p| p.hidden),
                    off: kept.map_or(zone.off, |p| p.off),
                    spent: false,
                    pair: Some(zone.id.clone()),
                    what: ZoneKind::Passage {
                        to: Some(here),
                        who: match (&zone.what, kept.map(|p| &p.what)) {
                            (_, Some(ZoneKind::Passage { who, .. }))
                            | (ZoneKind::Passage { who, .. }, _) => *who,
                            _ => PassageWho::One,
                        },
                    },
                };
                zone.pair = Some(pair.id.clone());
                // Парный переход переехал на другую сцену.
                if let Some((si, _)) = find(inner, &pair.id)
                    && si != target
                {
                    self.drop_zone(inner, &pair.id);
                }
                self.save_zone(inner, target, pair);
            }
            _ => {
                if let Some(pair) = old_pair {
                    self.drop_zone(inner, &pair.id);
                }
            }
        }
        let si = inner
            .scenes
            .iter()
            .position(|s| s.scene.id == scene_id)
            .ok_or("Такой сцены нет.")?;
        self.save_zone(inner, si, zone);
        Ok(())
    }

    fn save_zone(&self, inner: &mut Inner, si: usize, zone: Zone) {
        let sd = &mut inner.scenes[si];
        let scene_id = sd.scene.id.clone();
        match sd.zones.iter_mut().find(|z| z.id == zone.id) {
            Some(slot) => *slot = zone.clone(),
            None => sd.zones.push(zone.clone()),
        }
        inner.persist(|s| s.save_zone(&scene_id, &zone));
        self.to_master(ServerMsg::ZoneUpsert { scene_id, zone });
    }

    fn drop_zone(&self, inner: &mut Inner, id: &str) {
        let Some((si, zi)) = find(inner, id) else {
            return;
        };
        inner.scenes[si].zones.remove(zi);
        let scene_id = inner.scenes[si].scene.id.clone();
        inner.persist(|s| s.delete_zone(id));
        self.to_master(ServerMsg::ZoneRemove {
            scene_id,
            id: id.to_owned(),
        });
    }

    // ------------------------------------------------------------------
    // События
    // ------------------------------------------------------------------

    /// Токен прошёл `path`: сработавшие события и, если он дошёл до перехода,
    /// карточка тому, кто его вёл (`actor`). Итог приходит, когда токен дошёл
    /// на экране.
    pub(super) fn walk_zones(
        &self,
        inner: &mut Inner,
        actor: &str,
        scene_id: &str,
        token: &Token,
        path: &[Cell],
    ) {
        let Some(sd) = inner.scene(scene_id) else {
            return;
        };
        let tripped = sd.tripped(token, path);
        let steps = path.len().saturating_sub(1);
        // Прерванный реакцией путь ещё не кончился.
        let halted = inner
            .combat
            .as_ref()
            .and_then(|c| c.walk.as_ref())
            .is_some_and(|w| w.token == token.id);
        let size = i32::from(token.size.max(1));
        let arrived = (!halted)
            .then(|| {
                sd.zones.iter().find(|z| {
                    matches!(z.what, ZoneKind::Passage { to: Some(_), .. })
                        && !z.off
                        && path.last().is_some_and(|&c| z.touches(c, size))
                        && path.first().is_some_and(|&c| !z.touches(c, size))
                })
            })
            .flatten()
            .map(|z| z.id.clone());
        for t in tripped {
            self.trip(inner, scene_id, &t.zone, &token.id, t.step);
        }
        if let Some(zone) = arrived {
            let (actor, id) = (actor.to_owned(), token.id.clone());
            self.when_arrived(inner, &token.id, steps, move |table, inner| {
                // Игрок не знает о скрытом переходе: спросить мастера.
                let _ = table.offer(inner, &actor, &zone, &id);
            });
        }
    }

    /// Начало хода токена: события «Начал ход».
    pub(super) fn turn_zones(&self, inner: &mut Inner, token: &str) {
        let Some((si, ti)) = inner.find_token(token) else {
            return;
        };
        let sd = &inner.scenes[si];
        let t = &sd.tokens[ti];
        let size = i32::from(t.size.max(1));
        let scene_id = sd.scene.id.clone();
        let zones: Vec<String> = sd
            .zones
            .iter()
            .filter(|z| fires(z, ZoneWhen::Turn, t) && z.touches([t.col, t.row], size))
            .map(|z| z.id.clone())
            .collect();
        for zone in zones {
            self.trip(inner, &scene_id, &zone, token, 0);
        }
    }

    /// Запустить событие через `steps` шагов. «Один раз» расходуется сразу.
    fn trip(&self, inner: &mut Inner, scene_id: &str, zone: &str, token: &str, steps: usize) {
        let Some((si, zi)) = find(inner, zone) else {
            return;
        };
        let mut z = inner.scenes[si].zones[zi].clone();
        if matches!(z.what, ZoneKind::Event { once: true, .. }) {
            z.spent = true;
            self.save_zone(inner, si, z.clone());
        }
        let (scene_id, token) = (scene_id.to_owned(), token.to_owned());
        let walker = token.clone();
        self.when_arrived(inner, &walker, steps, move |table, inner| {
            // Пока токен шёл, мастер мог поправить, выключить или убрать зону.
            let now = find(inner, &z.id).map(|(si, zi)| inner.scenes[si].zones[zi].clone());
            if let Some(z) = now.filter(|z| !z.off) {
                table.run_zone(inner, &scene_id, &z, &token);
            }
        });
    }

    /// Сделать `then`, когда токен пройдёт `steps` шагов на экране. Без
    /// рантайма tokio (тесты) — сразу.
    fn when_arrived(
        &self,
        inner: &mut Inner,
        token: &str,
        steps: usize,
        then: impl FnOnce(&Table, &mut Inner) + Send + 'static,
    ) {
        match tokio::runtime::Handle::try_current() {
            Ok(rt) if steps > 0 => {
                let me = self.me.clone();
                let token = token.to_owned();
                rt.spawn(async move {
                    tokio::time::sleep(Duration::from_millis(WALK_STEP_MS * steps as u64)).await;
                    if let Some(table) = me.upgrade() {
                        {
                            let mut inner = table.lock();
                            table.undoable_arrival(&mut inner, &token, then);
                        }
                        // Проверка или урон могли задать вопрос участнику боя.
                        table.settle_prompt();
                        table.sync_players();
                    }
                });
            }
            _ => then(self, inner),
        }
    }

    /// Выполнить действия события по порядку.
    fn run_zone(&self, inner: &mut Inner, scene_id: &str, zone: &Zone, token: &str) {
        let ZoneKind::Event { acts, .. } = &zone.what else {
            return;
        };
        let Some(t) = inner.token(token).cloned() else {
            return;
        };
        let mut failed = Vec::new();
        for act in acts {
            let Some(si) = inner.scenes.iter().position(|s| s.scene.id == scene_id) else {
                return;
            };
            match act {
                ZoneAct::Text { text, to } => {
                    let audience = match to {
                        ZoneReader::Everyone => Audience::Public,
                        ZoneReader::Master => Audience::Master,
                        ZoneReader::Walker => match player_of(inner, &t) {
                            Some(player) => Audience::Whisper { to: vec![player] },
                            None => Audience::Master,
                        },
                    };
                    let body = ChatBody::Text { text: text.clone() };
                    self.post_in(inner, MASTER_ID, audience, body, Vec::new());
                }
                ZoneAct::Sound { asset, volume, .. } => {
                    let now = Instant::now();
                    inner.cues.retain(|c| c.until > now);
                    let to = inner.players_on(scene_id);
                    inner.cues.push(Cue {
                        asset: asset.clone(),
                        to,
                        until: now + CUE_LIFE,
                    });
                    self.send(Outbound::to(
                        inner.vis(scene_id),
                        ServerMsg::SoundCue {
                            asset: asset.clone(),
                            volume: *volume,
                        },
                    ));
                }
                ZoneAct::Light { ids, set } | ZoneAct::Door { ids, set } => {
                    let door = matches!(act, ZoneAct::Door { .. });
                    let mut out = Vec::new();
                    for id in ids {
                        let id = id.clone();
                        let target = if door {
                            LinkTarget::Door { id }
                        } else {
                            LinkTarget::Light { id }
                        };
                        switch(inner, si, &target, *set, &mut out);
                    }
                    for o in out {
                        self.send(o);
                    }
                }
                ZoneAct::Rule { rule } => {
                    let system = inner.system.clone();
                    let title = zone.title();
                    if let Err(e) =
                        system.zone_fires(self, &mut inner.world, scene_id, token, &title, rule)
                    {
                        failed.push(e);
                    }
                }
            }
        }
        let mut text = format!("Зона «{}» сработала: {}.", zone.title(), t.name);
        for e in failed {
            text.push_str(&format!(" Не вышло: {e}"));
        }
        let buttons = vec![CardButton {
            id: format!("{BUTTON}off:{}", zone.id),
            label: "Выключить зону".into(),
            who: ButtonWho::Master,
            targets: false,
        }];
        self.post_in(
            inner,
            MASTER_ID,
            Audience::Master,
            ChatBody::Text { text },
            buttons,
        );
    }

    // ------------------------------------------------------------------
    // Переходы
    // ------------------------------------------------------------------

    /// Показать карточку перехода, на котором стоит токен.
    pub(super) fn ask_passage(&self, actor: &str, zone: &str, token: &str) -> R {
        self.offer(&mut self.lock(), actor, zone, token)
    }

    fn offer(&self, inner: &mut Inner, actor: &str, zone: &str, token: &str) -> R {
        let (si, zi, ti) = standing(inner, zone, token)?;
        let sd = &inner.scenes[si];
        let (z, t) = (&sd.zones[zi], &sd.tokens[ti]);
        let ZoneKind::Passage { to: Some(to), who } = &z.what else {
            return Err("Мастер ещё не выбрал, куда ведёт переход.".into());
        };
        let master = actor == MASTER_ID;
        if !master && (t.hidden || !inner.controls_token(actor, t)) {
            return Err("Это не ваш токен.".into());
        }
        let to = if to.scene_id == sd.scene.id {
            "другое место этой сцены".to_owned()
        } else {
            match inner.scene(&to.scene_id) {
                Some(sd) => sd.scene.name.clone(),
                None => return Err("Сцены, куда ведёт переход, больше нет.".into()),
            }
        };
        let card = PassageCard {
            zone: z.id.clone(),
            token: t.id.clone(),
            who: t.name.clone(),
            title: z.title(),
            to,
            mode: match who {
                PassageWho::Party if inner.fighting(&t.id) => PassageWho::One,
                who => *who,
            },
        };
        // О скрытом переходе игрок не знает: решает мастер.
        let reader = if z.hidden { MASTER_ID } else { actor };
        self.send(Outbound::to(
            Visibility::Only(vec![reader.to_owned()]),
            ServerMsg::Passage { card },
        ));
        Ok(())
    }

    /// «Спуститься»: провести токен (или группу) через переход.
    pub(super) fn use_passage(
        &self,
        actor: &str,
        zone: &str,
        token: &str,
        party: Option<bool>,
    ) -> R {
        let mut inner = self.lock();
        let inner = &mut *inner;
        let (si, zi, ti) = standing(inner, zone, token)?;
        let sd = &inner.scenes[si];
        let (z, t) = (&sd.zones[zi], &sd.tokens[ti]);
        let ZoneKind::Passage { who, .. } = z.what else {
            return Err("Это не переход.".into());
        };
        let master = actor == MASTER_ID;
        let fighting = inner.fighting(token);
        if !master {
            if z.hidden || t.hidden || !inner.controls_token(actor, t) {
                return Err("Переход недоступен.".into());
            }
            if inner.system.is_down(t) {
                return Err("Выбитый из боя токен не может идти.".into());
            }
            if fighting {
                if let Some(wait) = inner.awaiting() {
                    return Err(wait.reason.clone());
                }
                if inner.combat.as_ref().and_then(|c| c.mover()) != Some(token) {
                    return Err("В бою переходят в свой ход.".into());
                }
            }
            if who == PassageWho::Ask {
                return self.ask_master(inner, actor, si, zi, ti);
            }
        }
        let party = !fighting && party.filter(|_| master).unwrap_or(who == PassageWho::Party);
        self.pass(inner, zone, token, party)
    }

    /// «Спросить мастера»: карточка в его летописи.
    fn ask_master(&self, inner: &mut Inner, actor: &str, si: usize, zi: usize, ti: usize) -> R {
        let sd = &inner.scenes[si];
        let (z, t) = (sd.zones[zi].clone(), sd.tokens[ti].clone());
        let id = |what: &str| format!("{BUTTON}{what}:{}:{}", z.id, t.id);
        let one = id("one");
        if inner
            .chat
            .iter()
            .any(|e| e.buttons.iter().any(|b| b.id == one))
        {
            return Err("Мастер уже решает.".into());
        }
        let button = |id: String, label: &str| CardButton {
            id,
            label: label.into(),
            who: ButtonWho::Master,
            targets: false,
        };
        let mut buttons = vec![button(one, "Пустить одного")];
        if !inner.fighting(&t.id) {
            buttons.push(button(id("all"), "Всю группу"));
        }
        buttons.push(button(id("no"), "Отказать"));
        let body = ChatBody::Text {
            text: format!("{} просится в переход «{}».", t.name, z.title()),
        };
        self.post_in(inner, actor, Audience::Master, body, buttons);
        Ok(())
    }

    /// Кнопки ядра на карточках: выключить зону, решить о переходе.
    pub(super) fn zone_button(&self, actor: &str, entry: &ChatEntry, button: &str) -> R {
        if actor != MASTER_ID {
            return Err("Эту кнопку нажимает мастер.".into());
        }
        let mut parts = button.trim_start_matches(BUTTON).split(':');
        let (what, zone, token) = (
            parts.next().unwrap_or_default(),
            parts.next().unwrap_or_default(),
            parts.next().unwrap_or_default(),
        );
        let mut inner = self.lock();
        let inner = &mut *inner;
        // Решение принято — у записи больше нет кнопок, даже если пройти уже нельзя.
        self.retire(inner, entry.id);
        match what {
            "off" => {
                let (si, zi) = find(inner, zone).ok_or("Этой зоны больше нет.")?;
                let mut z = inner.scenes[si].zones[zi].clone();
                z.off = true;
                self.save_zone(inner, si, z);
                Ok(())
            }
            "one" | "all" => {
                standing(inner, zone, token)?;
                let party = what == "all" && !inner.fighting(token);
                self.pass(inner, zone, token, party)
            }
            _ => {
                let to = inner.token(token).and_then(|t| player_of(inner, t));
                if let Some(to) = to {
                    let body = ChatBody::Text {
                        text: "Пока туда не пройти.".into(),
                    };
                    let audience = Audience::Whisper { to: vec![to] };
                    self.post_in(inner, MASTER_ID, audience, body, Vec::new());
                }
                Ok(())
            }
        }
    }

    /// Убрать кнопки записи летописи.
    fn retire(&self, inner: &mut Inner, id: u32) {
        let Some(entry) = inner.chat.iter_mut().find(|e| e.id == id) else {
            return;
        };
        entry.buttons.clear();
        let entry = entry.clone();
        inner.persist(|s| s.update_chat(&entry));
        self.send(Outbound::Chat(entry));
    }

    /// Уйти со сцены: в бою враги рядом могут ответить на уход — тогда переход
    /// продолжится, когда все решат.
    pub(super) fn pass(&self, inner: &mut Inner, zone: &str, token: &str, party: bool) -> R {
        let (si, zi, _) = standing(inner, zone, token)?;
        let z = inner.scenes[si].zones[zi].clone();
        let ZoneKind::Passage { to: Some(to), .. } = &z.what else {
            return Err("Мастер ещё не выбрал, куда ведёт переход.".into());
        };
        let goal = inner
            .scene(&to.scene_id)
            .ok_or("Сцены, куда ведёт переход, больше нет.")?;
        if goal.scene.map_kind == MapKind::World {
            return Err(
                "Переход ведёт на карту мира — туда группа возвращается из путешествия.".into(),
            );
        }
        if inner.fighting(token) {
            let system = inner.system.clone();
            if system.leaving(self, &mut inner.world, token)? {
                if let Some(walk) = inner.combat.as_mut().and_then(|c| c.walk.as_mut())
                    && walk.token == token
                {
                    walk.passage = Some(z.id.clone());
                }
                inner.save_combat();
                self.to_master(ServerMsg::Combat {
                    combat: inner.combat_view(true),
                });
                return Ok(());
            }
        }
        let who: Vec<String> = if party {
            inner.scenes[si]
                .tokens
                .iter()
                .filter(|t| t.id == token || in_party(inner, t))
                .map(|t| t.id.clone())
                .collect()
        } else {
            vec![token.to_owned()]
        };
        self.transfer(inner, si, &who, to, &z, party)
    }

    /// Перенести токены на другой конец перехода.
    fn transfer(
        &self,
        inner: &mut Inner,
        from: usize,
        who: &[String],
        to: &ZoneSpot,
        zone: &Zone,
        party: bool,
    ) -> R {
        let dest = inner
            .scenes
            .iter()
            .position(|s| s.scene.id == to.scene_id)
            .ok_or("Сцены, куда ведёт переход, больше нет.")?;
        let source = inner.scenes[from].scene.id.clone();
        let mut taken: HashSet<Cell> = inner.scenes[dest]
            .tokens
            .iter()
            .filter(|t| !who.contains(&t.id))
            .flat_map(cells_of)
            .collect();
        let mut moved: Vec<(Cell, Token)> = Vec::new();
        for id in who {
            let Some(t) = inner.scenes[from].tokens.iter().find(|t| &t.id == id) else {
                continue;
            };
            let old = [t.col, t.row];
            let mut t = t.clone();
            [t.col, t.row] = free_cell(&inner.scenes[dest], &t, [to.col, to.row], &taken);
            taken.extend(cells_of(&t));
            moved.push((old, t));
        }
        let (active, split) = inner.regroup(from, dest, &moved, party);
        inner
            .store
            .transaction(|store| {
                for (_, t) in &moved {
                    store.save_token(&to.scene_id, t)?;
                }
                store.set_meta(META_ACTIVE, &active)?;
                store.set_meta(META_SPLIT, &serde_json::to_string(&split)?)?;
                Ok(())
            })
            .map_err(|e| {
                tracing::error!("не удалось сохранить переход: {e:#}");
                "Не удалось сохранить переход.".to_owned()
            })?;
        inner.active = active;
        inner.split = split;
        for (_, t) in &moved {
            inner.scenes[from].tokens.retain(|x| x.id != t.id);
            inner.walking.remove(&t.id);
        }
        for (_, t) in &moved {
            inner.scenes[dest].tokens.push(t.clone());
            if from != dest {
                self.to_master(ServerMsg::TokenRemove {
                    scene_id: source.clone(),
                    id: t.id.clone(),
                });
            }
            self.to_master(ServerMsg::TokenUpsert {
                scene_id: to.scene_id.clone(),
                token: t.clone(),
            });
        }
        let system = inner.system.clone();
        for (old, t) in &moved {
            if let Err(reason) = system.arrived(self, &mut inner.world, &t.id, *old, from != dest) {
                self.to_master(ServerMsg::Denied { reason });
            }
        }
        let names: Vec<&str> = moved.iter().map(|(_, t)| t.name.as_str()).collect();
        let place = if from == dest {
            String::new()
        } else {
            format!(" → {}", inner.scenes[dest].scene.name)
        };
        let audience = if moved
            .iter()
            .all(|(_, t)| t.hidden || player_of(inner, t).is_none())
        {
            Audience::Master
        } else {
            Audience::Public
        };
        let body = ChatBody::Text {
            text: format!("{}: {}{place}.", names.join(", "), zone.title()),
        };
        self.post_in(inner, MASTER_ID, audience, body, Vec::new());
        // Прибывших встречают события другого конца; парный переход молчит.
        for (_, t) in &moved {
            let outside = [i32::MIN / 2, i32::MIN / 2];
            let tripped = inner.scenes[dest].tripped(t, &[outside, [t.col, t.row]]);
            for x in tripped {
                self.trip(inner, &to.scene_id, &x.zone, &t.id, 0);
            }
        }
        self.sync_players_locked(inner, None);
        self.to_master(ServerMsg::Combat {
            combat: inner.combat_view(true),
        });
        let library = inner.library();
        self.to_master(ServerMsg::Library { library });
        Ok(())
    }

    /// Запись летописи, пока мир под замком.
    pub(super) fn post_in(
        &self,
        inner: &mut Inner,
        actor: &str,
        audience: Audience,
        body: ChatBody,
        buttons: Vec<CardButton>,
    ) {
        self.post_entry(inner, actor, audience, body, buttons, false);
    }

    /// Запись в чат; `said` — текст набрал человек, а не стол.
    pub(super) fn post_entry(
        &self,
        inner: &mut Inner,
        actor: &str,
        audience: Audience,
        body: ChatBody,
        buttons: Vec<CardButton>,
        said: bool,
    ) {
        let entry = ChatEntry {
            id: inner.next_chat,
            at: super::now_ms(),
            author: inner.author(actor),
            audience,
            buttons,
            body,
            said,
        };
        if let Err(e) = inner.store.append_chat(&entry) {
            tracing::error!("не удалось сохранить запись летописи: {e:#}");
        }
        inner.remember_chat(&entry);
        self.send(Outbound::Chat(entry));
    }
}

impl Inner {
    /// Участвует ли токен в бою.
    fn fighting(&self, token: &str) -> bool {
        self.combat.as_ref().is_some_and(|c| c.in_order(token))
    }

    /// Может ли игрок забрать файл разового звука.
    pub(super) fn cue_for(&self, viewer: &str, asset: &str) -> bool {
        let now = Instant::now();
        self.cues
            .iter()
            .any(|c| c.asset == asset && c.until > now && c.to.iter().any(|p| p == viewer))
    }

    pub(super) fn save_split(&self) {
        let json = serde_json::to_string(&self.split).unwrap_or_default();
        self.persist(|s| s.set_meta(META_SPLIT, &json));
    }

    /// Кто какую сцену видит после перехода: общая сцена и ушедшие с неё.
    fn regroup(
        &self,
        from: usize,
        dest: usize,
        moved: &[(Cell, Token)],
        party: bool,
    ) -> (String, std::collections::BTreeMap<String, String>) {
        let (source, goal) = (&self.scenes[from], &self.scenes[dest]);
        let mut active = self.active.clone();
        let mut split = self.split.clone();
        if from == dest {
            return (active, split);
        }
        let left = |t: &&Token| !moved.iter().any(|(_, m)| m.id == t.id);
        for p in &self.players {
            let id = &p.stored.id;
            if self.scene_id_for(id) != source.scene.id {
                continue;
            }
            let own = |t: &Token| player_of(self, t).as_ref() == Some(id);
            // Спутник ушёл один — игрок остаётся смотреть глазами героя.
            let goes = moved.iter().any(|(_, t)| own(t) && t.character.is_some())
                || moved.iter().any(|(_, t)| own(t))
                    && !source
                        .tokens
                        .iter()
                        .filter(left)
                        .any(|t| own(t) && t.character.is_some());
            if party || goes {
                split.insert(id.clone(), goal.scene.id.clone());
            }
        }
        // На общей сцене не осталось ни одного героя — общей становится новая.
        let deserted = source.scene.id == active
            && moved.iter().any(|(_, t)| player_of(self, t).is_some())
            && !source
                .tokens
                .iter()
                .filter(left)
                .any(|t| player_of(self, t).is_some());
        if deserted {
            active = goal.scene.id.clone();
        }
        split.retain(|_, scene| *scene != active);
        (active, split)
    }
}

/// Игрок, чей это токен: владелец токена или его героя.
pub(super) fn player_of(inner: &Inner, t: &Token) -> Option<String> {
    t.owner
        .clone()
        .or_else(|| inner.hero_at(t).and_then(|h| h.owner.clone()))
        .filter(|id| id != MASTER_ID)
}

/// Идёт ли токен со всей группой: герои игроков и герои, которых пока ведёт
/// мастер (игрок не пришёл). Скрытые и враждебные остаются.
fn in_party(inner: &Inner, t: &Token) -> bool {
    let ours = matches!(t.disposition, None | Some(Disposition::Friendly));
    player_of(inner, t).is_some() || (t.character.is_some() && !t.hidden && ours)
}

/// Срабатывает ли событие зоны на токен в этот момент.
fn fires(z: &Zone, moment: ZoneWhen, t: &Token) -> bool {
    let ZoneKind::Event {
        when, whom, once, ..
    } = &z.what
    else {
        return false;
    };
    let hero = t.owner.is_some() || t.character.is_some();
    *when == moment
        && !z.off
        && !(*once && z.spent)
        && match whom {
            ZoneWhom::Any => true,
            ZoneWhom::Heroes => hero,
            ZoneWhom::Foes => !hero,
        }
}

pub(super) trait ZoneScene {
    /// Обрезать маршрут на краю первой зоны с проверкой или уроном.
    fn stop_at_zone(&self, token: &Token, path: &mut Vec<Cell>);
    /// События, которые токен задел на маршруте, по порядку.
    fn tripped(&self, token: &Token, path: &[Cell]) -> Vec<Tripped>;
}

impl ZoneScene for SceneData {
    fn stop_at_zone(&self, token: &Token, path: &mut Vec<Cell>) {
        let size = i32::from(token.size.max(1));
        let stop = self
            .zones
            .iter()
            .filter(|z| {
                fires(z, ZoneWhen::Enter, token)
                    && matches!(&z.what, ZoneKind::Event { acts, .. }
                        if acts.iter().any(|a| matches!(a, ZoneAct::Rule { .. })))
            })
            .filter_map(|z| {
                path.windows(2)
                    .position(|p| !z.touches(p[0], size) && z.touches(p[1], size))
            })
            .min();
        if let Some(step) = stop {
            path.truncate(step + 2);
        }
    }

    fn tripped(&self, token: &Token, path: &[Cell]) -> Vec<Tripped> {
        let size = i32::from(token.size.max(1));
        let mut out: Vec<Tripped> = Vec::new();
        for z in &self.zones {
            let enter = fires(z, ZoneWhen::Enter, token);
            if !enter && !fires(z, ZoneWhen::Leave, token) {
                continue;
            }
            let ZoneKind::Event { once, .. } = z.what else {
                continue;
            };
            let crossed = path.windows(2).enumerate().filter(|(_, p)| {
                let (was, is) = (z.touches(p[0], size), z.touches(p[1], size));
                if enter { !was && is } else { was && !is }
            });
            let limit = if once { 1 } else { usize::MAX };
            out.extend(crossed.take(limit).map(|(i, _)| Tripped {
                zone: z.id.clone(),
                step: i + 1,
            }));
        }
        out.sort_by_key(|t| t.step);
        out
    }
}

fn find(inner: &Inner, id: &str) -> Option<(usize, usize)> {
    inner
        .scenes
        .iter()
        .enumerate()
        .find_map(|(si, sd)| Some((si, sd.zones.iter().position(|z| z.id == id)?)))
}

/// Включённый переход и стоящий на нём токен: сцена, зона, токен.
fn standing(inner: &Inner, zone: &str, token: &str) -> Result<(usize, usize, usize), String> {
    let (si, zi) = find(inner, zone).ok_or("Этого перехода больше нет.")?;
    let sd = &inner.scenes[si];
    let z = &sd.zones[zi];
    if z.off || !matches!(z.what, ZoneKind::Passage { .. }) {
        return Err("Переход закрыт.".into());
    }
    let ti = sd
        .tokens
        .iter()
        .position(|t| t.id == token && z.touches([t.col, t.row], i32::from(t.size.max(1))))
        .ok_or("Сначала встаньте на переход.")?;
    Ok((si, zi, ti))
}

fn cells_of(t: &Token) -> impl Iterator<Item = Cell> + use<> {
    let (col, row, size) = (t.col, t.row, i32::from(t.size.max(1)));
    (col..col + size).flat_map(move |c| (row..row + size).map(move |r| [c, r]))
}

/// Ближайшая к точке свободная клетка, до которой от неё не мешает стена.
fn free_cell(sd: &SceneData, t: &Token, spot: Cell, taken: &HashSet<Cell>) -> Cell {
    let g = &sd.scene.grid;
    let size = i32::from(t.size.max(1));
    let (cols, rows) = (g.cols as i32, g.rows as i32);
    let clamp = |[c, r]: Cell| {
        [
            c.clamp(0, (cols - size).max(0)),
            r.clamp(0, (rows - size).max(0)),
        ]
    };
    let spot = clamp(spot);
    let walls = segs(&sd.walls, |b| b.movement);
    let from = cell_center(g, spot[0], spot[1], 1);
    let mut near: Vec<Cell> = (0..=(cols - size).max(0))
        .flat_map(|c| (0..=(rows - size).max(0)).map(move |r| [c, r]))
        .filter(|[c, r]| (c - spot[0]).abs().max((r - spot[1]).abs()) <= 12)
        .collect();
    near.sort_by_key(|[c, r]| {
        let (dx, dy) = ((c - spot[0]).abs(), (r - spot[1]).abs());
        (dx.max(dy), dx + dy, *r, *c)
    });
    near.into_iter()
        .find(|&[c, r]| {
            (c..c + size).all(|x| {
                (r..r + size).all(|y| {
                    !taken.contains(&[x, y]) && !blocked(from, cell_center(g, x, y, 1), &walls)
                })
            })
        })
        .unwrap_or(spot)
}

/// Зона из черновика мастера.
fn zone_from(inner: &Inner, scene_id: &str, id: String, d: ZoneDraft) -> Result<Zone, String> {
    let sd = inner.scene(scene_id).ok_or("Такой сцены нет.")?;
    let g = &sd.scene.grid;
    let (cols, rows) = (g.cols as i32, g.rows as i32);
    if d.col < 0 || d.row < 0 || d.col >= cols || d.row >= rows || d.w < 1 || d.h < 1 {
        return Err("Зона должна лежать на сцене.".into());
    }
    let what = match d.what {
        ZoneKind::Passage { to, who } => ZoneKind::Passage {
            to: to
                .map(|to| {
                    let goal = inner
                        .scene(&to.scene_id)
                        .filter(|s| s.scene.map_kind != MapKind::World)
                        .ok_or("Переход ведёт на тактическую сцену — выберите её в списке.")?;
                    let g = &goal.scene.grid;
                    Ok::<_, String>(ZoneSpot {
                        col: to.col.clamp(0, (g.cols as i32 - 1).max(0)),
                        row: to.row.clamp(0, (g.rows as i32 - 1).max(0)),
                        scene_id: to.scene_id,
                    })
                })
                .transpose()?,
            who,
        },
        ZoneKind::Event {
            when,
            whom,
            once,
            acts,
        } => {
            if acts.len() > MAX_ACTS {
                return Err(format!("Не больше {MAX_ACTS} действий у зоны."));
            }
            let acts = acts
                .into_iter()
                .map(|act| clean_act(inner, sd, act))
                .collect::<Result<Vec<_>, _>>()?;
            ZoneKind::Event {
                when,
                whom,
                once,
                acts,
            }
        }
    };
    Ok(Zone {
        id,
        name: d.name.trim().chars().take(MAX_NAME).collect(),
        col: d.col,
        row: d.row,
        w: d.w.min(cols - d.col),
        h: d.h.min(rows - d.row),
        hidden: d.hidden,
        off: d.off,
        spent: false,
        pair: None,
        what,
    })
}

/// Действие от мастера: файл, двери и свет существуют, правило понимает система.
fn clean_act(inner: &Inner, sd: &SceneData, act: ZoneAct) -> Result<ZoneAct, String> {
    let list = |mut ids: Vec<String>, known: &dyn Fn(&str) -> bool| {
        ids.retain(|id| known(id));
        let mut seen = HashSet::new();
        ids.retain(|id| seen.insert(id.clone()));
        ids.truncate(MAX_TARGETS);
        ids
    };
    Ok(match act {
        ZoneAct::Text { text, to } => {
            let text: String = text.trim().chars().take(MAX_TEXT).collect();
            if text.is_empty() {
                return Err("Напишите текст.".into());
            }
            ZoneAct::Text { text, to }
        }
        ZoneAct::Sound {
            asset,
            name,
            volume,
        } => {
            if !super::atmosphere::is_ambient(&asset)
                && (!rustforge_storage::is_sound_asset(&asset)
                    || inner.store.asset_path(&asset).is_none())
            {
                return Err("Выберите звук из медиатеки.".into());
            }
            ZoneAct::Sound {
                asset,
                name: name.trim().chars().take(80).collect(),
                volume: volume.min(100),
            }
        }
        ZoneAct::Light { ids, set } => ZoneAct::Light {
            ids: list(ids, &|id| sd.lights.iter().any(|l| l.id == id)),
            set,
        },
        ZoneAct::Door { ids, set } => ZoneAct::Door {
            ids: list(ids, &|id| {
                sd.walls.iter().any(|w| w.id == id && w.door.is_some())
            }),
            set,
        },
        ZoneAct::Rule { rule } => ZoneAct::Rule {
            rule: inner.system.zone_rule(&rule)?.0,
        },
    })
}

/// Название той же лестницы с другого конца: «Лестница вниз» → «Лестница вверх».
/// У «Спуск в склеп» обратной стороны одним словом нет — «Обратно».
fn return_name(name: &str) -> String {
    const SIDES: [(&str, &str); 4] = [
        ("вниз", "вверх"),
        ("Вниз", "Вверх"),
        ("спуск", "подъём"),
        ("Спуск", "Подъём"),
    ];
    for (down, up) in SIDES {
        for (this, other) in [(down, up), (up, down)] {
            if let Some(start) = name.strip_suffix(this) {
                return format!("{start}{other}");
            }
            if name.contains(this) {
                return "Обратно".into();
            }
        }
    }
    name.to_owned()
}

/// Что сделает зона — по строке на действие — и чего ей не хватает.
fn check(inner: &Inner, si: usize, z: &Zone) -> ZoneCheck {
    let sd = &inner.scenes[si];
    let mut lines = Vec::new();
    let mut broken = Vec::new();
    match &z.what {
        ZoneKind::Passage { to, who } => {
            match to {
                None => broken.push("Не выбрано, куда ведёт переход.".into()),
                Some(to) => match inner.scene(&to.scene_id) {
                    None => broken.push("Сцены, куда ведёт переход, больше нет.".into()),
                    Some(goal) => lines.push(format!(
                        "Ведёт: {}, клетка {}:{}.",
                        goal.scene.name,
                        to.col + 1,
                        to.row + 1
                    )),
                },
            }
            lines.push(
                match who {
                    PassageWho::One => "Проходит тот, кто встал в зону.",
                    PassageWho::Party => "Проходят все герои; в бою — каждый сам.",
                    PassageWho::Ask => "Каждый раз решает мастер.",
                }
                .into(),
            );
            if z.pair.as_ref().is_some_and(|id| find(inner, id).is_none()) {
                broken.push("Обратного перехода больше нет.".into());
            }
        }
        ZoneKind::Event {
            when,
            whom,
            once,
            acts,
        } => {
            let whom = match whom {
                ZoneWhom::Heroes => "герой игрока",
                ZoneWhom::Any => "любой токен",
                ZoneWhom::Foes => "токен мастера",
            };
            let when = match when {
                ZoneWhen::Enter => "входит",
                ZoneWhen::Leave => "выходит",
                ZoneWhen::Turn => "начинает ход",
            };
            let times = if *once {
                "один раз"
            } else {
                "каждый раз"
            };
            lines.push(format!("Когда {whom} {when} — {times}:"));
            for act in acts {
                match act {
                    ZoneAct::Text { text, to } => lines.push(format!(
                        "текст {}: «{text}»",
                        match to {
                            ZoneReader::Walker => "вошедшему",
                            ZoneReader::Everyone => "всем",
                            ZoneReader::Master => "мастеру",
                        }
                    )),
                    ZoneAct::Sound { asset, name, .. } => {
                        if !super::atmosphere::is_ambient(asset)
                            && inner.store.asset_path(asset).is_none()
                        {
                            broken.push(format!("Звука «{name}» больше нет в медиатеке."));
                        } else {
                            lines.push(format!("звук «{name}», один раз"));
                        }
                    }
                    ZoneAct::Light { ids, set } | ZoneAct::Door { ids, set } => {
                        let door = matches!(act, ZoneAct::Door { .. });
                        let alive = ids
                            .iter()
                            .filter(|id| {
                                if door {
                                    sd.walls.iter().any(|w| w.id == **id && w.door.is_some())
                                } else {
                                    sd.lights.iter().any(|l| l.id == **id)
                                }
                            })
                            .count();
                        let what = if door { "Дверь" } else { "Свет" };
                        if ids.is_empty() {
                            broken.push(format!("{what}: цель не выбрана."));
                            continue;
                        }
                        if alive < ids.len() {
                            broken
                                .push(format!("{what}: не найдено целей — {}.", ids.len() - alive));
                        }
                        if alive > 0 {
                            let verb = match (door, set) {
                                (_, LinkAction::Nothing) => "ничего не делать",
                                (true, LinkAction::On) => "открыть двери",
                                (true, LinkAction::Off) => "закрыть двери",
                                (true, LinkAction::Toggle) => "переключить двери",
                                (false, LinkAction::On) => "зажечь свет",
                                (false, LinkAction::Off) => "погасить свет",
                                (false, LinkAction::Toggle) => "переключить свет",
                            };
                            lines.push(format!("{verb} ({alive})"));
                        }
                    }
                    ZoneAct::Rule { rule } => match inner.system.zone_rule(rule) {
                        Ok((_, words)) => lines.push(words),
                        Err(e) => broken.push(e),
                    },
                }
            }
            if acts.is_empty() {
                broken.push("У зоны нет действий.".into());
            }
        }
    }
    if z.off {
        broken.push("Зона выключена.".into());
    }
    ZoneCheck {
        id: z.id.clone(),
        lines,
        broken,
    }
}
