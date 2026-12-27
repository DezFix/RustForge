//! Механизмы на карте: рычаг, кнопка, нажимная плита.
//!
//! Механизм стоит в клетке и связан с дверями и светом своей сцены. Мастер
//! ставит его, задаёт, что делает каждая связь при включении и выключении,
//! и проверяет связи до игры. Герой рядом тянет рычаг или жмёт кнопку;
//! плита включена, пока на ней стоит любой токен. Связи игрокам не уходят.

use rustforge_protocol::mechanism::{
    LinkAction, LinkTarget, MAX_LINKS, Mechanism, MechanismCheck, MechanismDraft, MechanismKind,
    MechanismLink,
};
use rustforge_protocol::{Audience, ChatBody, ClientMsg, MASTER_ID, NoteMechanism, ServerMsg};

use super::vision::{View, cell_center};
use super::{Inner, Outbound, Table, Visibility};
use rustforge_system_api::SceneData;

type R = Result<(), String>;

const MAX_LABEL: usize = 60;

/// Шаг анимации хода на клиенте (`Board.svelte`), мс.
pub(super) const WALK_STEP_MS: u64 = 150;

impl Table {
    /// Токен пошёл по маршруту из `steps` шагов: плиты почувствуют его, когда
    /// он дойдёт на экране, а не в миг, когда сервер принял ход. Без рантайма
    /// tokio (тесты) плиты срабатывают сразу.
    pub(super) fn hold_plates(&self, inner: &mut Inner, token: &str, steps: usize) {
        let Ok(rt) = tokio::runtime::Handle::try_current() else {
            return;
        };
        if steps == 0 {
            return;
        }
        let delay = std::time::Duration::from_millis(WALK_STEP_MS * steps as u64 + 50);
        inner
            .walking
            .insert(token.to_owned(), std::time::Instant::now() + delay);
        let me = self.me.clone();
        rt.spawn(async move {
            tokio::time::sleep(delay).await;
            if let Some(table) = me.upgrade() {
                table.sync_players();
            }
        });
    }

    /// Правка механизмов мастером.
    pub(super) fn mechanism_act(&self, msg: ClientMsg) -> R {
        match msg {
            ClientMsg::CreateMechanism {
                scene_id,
                id,
                mechanism,
            } => {
                let mut inner = self.lock();
                let id = inner.fresh_id(id)?;
                let sd = inner.scene(&scene_id).ok_or("Такой сцены нет.")?;
                let m = mechanism_from(sd, id, mechanism, false)?;
                inner
                    .scene_mut(&scene_id)
                    .expect("сцена есть")
                    .mechanisms
                    .push(m.clone());
                inner.persist(|s| s.save_mechanism(&scene_id, &m));
                drop(inner);
                self.to_master(ServerMsg::MechanismUpsert {
                    scene_id,
                    mechanism: m,
                });
                Ok(())
            }
            ClientMsg::UpdateMechanism { id, mechanism } => {
                let mut inner = self.lock();
                let (si, mi) = find(&inner, &id).ok_or("Такого механизма нет.")?;
                let sd = &inner.scenes[si];
                let on = sd.mechanisms[mi].on;
                let m = mechanism_from(sd, id, mechanism, on)?;
                let scene_id = sd.scene.id.clone();
                inner.scenes[si].mechanisms[mi] = m.clone();
                inner.persist(|s| s.save_mechanism(&scene_id, &m));
                drop(inner);
                self.to_master(ServerMsg::MechanismUpsert {
                    scene_id,
                    mechanism: m,
                });
                Ok(())
            }
            ClientMsg::DeleteMechanism { id } => {
                let mut inner = self.lock();
                let (si, _) = find(&inner, &id).ok_or("Такого механизма нет.")?;
                inner.scenes[si].mechanisms.retain(|m| m.id != id);
                let scene_id = inner.scenes[si].scene.id.clone();
                inner.persist(|s| s.delete_mechanism(&id));
                drop(inner);
                self.to_master(ServerMsg::MechanismRemove { scene_id, id });
                Ok(())
            }
            ClientMsg::CheckMechanism { id } => {
                let inner = self.lock();
                let (si, mi) = find(&inner, &id).ok_or("Такого механизма нет.")?;
                let check = check(&inner.scenes[si], &inner.scenes[si].mechanisms[mi]);
                drop(inner);
                self.to_master(ServerMsg::MechanismCheck { check });
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Потянуть рычаг или нажать кнопку. Игрок действует своим токеном,
    /// который стоит рядом и сейчас может действовать; мастер — без токена.
    pub(super) fn use_mechanism(&self, actor: &str, id: &str, token: Option<&str>) -> R {
        let master = actor == MASTER_ID;
        let mut inner = self.lock();
        let (si, mi) = find(&inner, id)
            .filter(|&(si, _)| master || inner.scenes[si].scene.id == inner.scene_id_for(actor))
            .ok_or("Механизм недоступен.")?;
        let sd = &inner.scenes[si];
        let m = sd.mechanisms[mi].clone();
        if m.kind == MechanismKind::Plate {
            return Err("Нажимную плиту не нажимают — на неё встают.".into());
        }
        let who = match token {
            Some(token) => {
                let t = sd
                    .tokens
                    .iter()
                    .find(|t| t.id == token)
                    .ok_or("Такого токена нет на этой сцене.")?;
                if !inner.controls_token(actor, t) {
                    return Err("Это не ваш токен.".into());
                }
                if !master && (m.hidden || !View::new(sd, &inner).sees_cell([m.col, m.row])) {
                    return Err("Механизм недоступен.".into());
                }
                if !near(sd, t, &m) {
                    return Err("Подойдите к механизму вплотную.".into());
                }
                if !master && inner.system.is_down(t) {
                    return Err("Выбитый из боя токен не может действовать.".into());
                }
                if let Some(c) = &inner.combat
                    && !master
                    && c.in_order(&t.id)
                    && c.current() != Some(t.id.as_str())
                {
                    return Err("Сейчас не ваш ход.".into());
                }
                Some(t.name.clone())
            }
            None if master => None,
            None => return Err("Выберите токен рядом с механизмом.".into()),
        };

        let (on, fire) = match m.kind {
            MechanismKind::Lever => (!m.on, Some(!m.on)),
            MechanismKind::Button => (false, Some(true)),
            MechanismKind::Plate => unreachable!("плиту проверили выше"),
        };
        let mut out = Vec::new();
        let traps = set_state(&mut inner, si, mi, on, fire, token, &mut out);
        self.spring_linked_traps(&mut inner, si, traps);
        let public = !m.hidden;
        drop(inner);
        for o in out {
            self.send(o);
        }

        let verb = match m.kind {
            MechanismKind::Lever => "тянет",
            _ => "нажимает",
        };
        let what = match m.kind {
            MechanismKind::Lever => "рычаг",
            _ => "кнопку",
        };
        let text = match (who, m.label.trim()) {
            (Some(name), "") => format!("{name} {verb} {what}."),
            (Some(name), label) => format!("{name} {verb} {what} «{label}»."),
            (None, _) => format!(
                "{} — {}.",
                m.title(),
                if on {
                    "включён"
                } else {
                    "сработал"
                }
            ),
        };
        let audience = if public && token.is_some() {
            Audience::Public
        } else {
            Audience::Master
        };
        self.post(actor, audience, ChatBody::Text { text })
    }
}

impl Inner {
    /// Нажимные плиты всех сцен: включена та, на которой стоит токен.
    /// Изменения дверей и света — мастеру сразу, игрокам — общей рассылкой.
    pub(super) fn update_plates(&mut self, out: &mut Vec<Outbound>) -> Vec<(usize, LinkedTraps)> {
        let mut sprung = Vec::new();
        let now = std::time::Instant::now();
        self.walking.retain(|_, until| *until > now);
        for si in 0..self.scenes.len() {
            for mi in 0..self.scenes[si].mechanisms.len() {
                let sd = &self.scenes[si];
                let m = &sd.mechanisms[mi];
                if m.kind != MechanismKind::Plate {
                    continue;
                }
                let on_plate = sd
                    .tokens
                    .iter()
                    // Летящий плиту не нажимает.
                    .find(|t| {
                        !t.flying && !self.walking.contains_key(&t.id) && covers(t, m.col, m.row)
                    })
                    .map(|t| t.id.clone());
                let pressed = on_plate.is_some();
                if pressed != m.on {
                    let traps = set_state(
                        self,
                        si,
                        mi,
                        pressed,
                        Some(pressed),
                        on_plate.as_deref(),
                        out,
                    );
                    if !traps.is_empty() {
                        sprung.push((si, traps));
                    }
                }
            }
        }
        sprung
    }
}

/// Ловушки, которые механизм запустил: индексы заметок и токен-жертва.
pub(super) type LinkedTraps = Vec<(usize, String)>;

impl Table {
    /// Запустить ловушки, связанные с механизмом, на задействовавший его токен.
    pub(super) fn spring_linked_traps(&self, inner: &mut Inner, si: usize, traps: LinkedTraps) {
        for (note, token) in traps {
            let Some(t) = inner.scenes[si]
                .tokens
                .iter()
                .find(|t| t.id == token)
                .cloned()
            else {
                continue;
            };
            self.spring_traps(inner, si, &t, &[note], 0);
        }
    }
}

/// Поставить механизму состояние `on` и выполнить связи (`fire`: `true` —
/// действия «вкл», `false` — «выкл», `None` — ничего). Возвращает заряженные
/// ловушки, которые надо запустить на `activator`.
fn set_state(
    inner: &mut Inner,
    si: usize,
    mi: usize,
    on: bool,
    fire: Option<bool>,
    activator: Option<&str>,
    out: &mut Vec<Outbound>,
) -> LinkedTraps {
    let mut traps = LinkedTraps::new();
    let scene_id = inner.scenes[si].scene.id.clone();
    let m = {
        let m = &mut inner.scenes[si].mechanisms[mi];
        m.on = on;
        m.clone()
    };
    inner.persist(|s| s.save_mechanism(&scene_id, &m));
    out.push(Outbound::to(
        Visibility::Master,
        ServerMsg::MechanismUpsert {
            scene_id: scene_id.clone(),
            mechanism: m.clone(),
        },
    ));
    let Some(fire) = fire else { return traps };
    for link in &m.links {
        let action = if fire { link.on } else { link.off };
        match &link.target {
            LinkTarget::Door { .. } | LinkTarget::Light { .. } => {
                switch(inner, si, &link.target, action, out);
            }
            LinkTarget::Trap { id } => {
                // Ловушка только срабатывает: «выкл» и «ничего» её не трогают.
                if !matches!(action, LinkAction::On | LinkAction::Toggle) {
                    continue;
                }
                let Some(token) = activator else { continue };
                let sd = &inner.scenes[si];
                if let Some(i) = sd.notes.iter().position(|n| {
                    &n.id == id
                        && matches!(n.mechanism, Some(NoteMechanism::Trap { armed: true, .. }))
                }) {
                    traps.push((i, token.to_owned()));
                }
            }
        }
    }
    traps
}

/// Открыть, закрыть или переключить дверь; зажечь или погасить свет сцены.
pub(super) fn switch(
    inner: &mut Inner,
    si: usize,
    target: &LinkTarget,
    action: LinkAction,
    out: &mut Vec<Outbound>,
) {
    let scene_id = inner.scenes[si].scene.id.clone();
    let flip = |now: bool| match action {
        LinkAction::Nothing => None,
        LinkAction::On => Some(true),
        LinkAction::Off => Some(false),
        LinkAction::Toggle => Some(!now),
    };
    match target {
        LinkTarget::Door { id } => {
            let sd = &mut inner.scenes[si];
            let Some(wall) = sd.walls.iter_mut().find(|w| &w.id == id) else {
                return;
            };
            let Some(door) = wall.door.as_mut() else {
                return;
            };
            let Some(open) = flip(door.open) else {
                return;
            };
            if door.open == open {
                return;
            }
            door.open = open;
            // Открытый проход уже не тайна.
            door.secret &= !open;
            let wall = wall.clone();
            inner.persist(|s| s.save_wall(&scene_id, &wall));
            out.push(Outbound::to(
                Visibility::Master,
                ServerMsg::WallUpsert {
                    scene_id: scene_id.clone(),
                    wall,
                },
            ));
        }
        LinkTarget::Light { id } => {
            let sd = &mut inner.scenes[si];
            let Some(light) = sd.lights.iter_mut().find(|l| &l.id == id) else {
                return;
            };
            let Some(lit) = flip(!light.disabled) else {
                return;
            };
            if light.disabled == !lit {
                return;
            }
            light.disabled = !lit;
            let light = light.clone();
            inner.persist(|s| s.save_light(&scene_id, &light));
            out.push(Outbound::to(
                Visibility::Master,
                ServerMsg::LightUpsert {
                    scene_id: scene_id.clone(),
                    light,
                },
            ));
        }
        LinkTarget::Trap { .. } => {}
    }
}

fn find(inner: &Inner, id: &str) -> Option<(usize, usize)> {
    inner.scenes.iter().enumerate().find_map(|(si, sd)| {
        sd.mechanisms
            .iter()
            .position(|m| m.id == id)
            .map(|mi| (si, mi))
    })
}

/// Механизм из черновика мастера: клетка на сцене, связи — с её дверями и светом.
fn mechanism_from(
    sd: &SceneData,
    id: String,
    d: MechanismDraft,
    on: bool,
) -> Result<Mechanism, String> {
    let g = &sd.scene.grid;
    if d.col < 0 || d.row < 0 || d.col >= g.cols as i32 || d.row >= g.rows as i32 {
        return Err("Механизм должен стоять на сцене.".into());
    }
    if d.links.len() > MAX_LINKS {
        return Err(format!("Не больше {MAX_LINKS} связей у механизма."));
    }
    let mut links: Vec<MechanismLink> = Vec::new();
    for link in d.links {
        let ok = match &link.target {
            LinkTarget::Door { id } => sd.walls.iter().any(|w| &w.id == id && w.door.is_some()),
            LinkTarget::Light { id } => sd.lights.iter().any(|l| &l.id == id),
            LinkTarget::Trap { id } => sd
                .notes
                .iter()
                .any(|n| &n.id == id && matches!(n.mechanism, Some(NoteMechanism::Trap { .. }))),
        };
        if !ok {
            return Err("Связь ведёт к двери, свету или ловушке не на этой сцене.".into());
        }
        if !links.iter().any(|l| l.target == link.target) {
            links.push(link);
        }
    }
    Ok(Mechanism {
        id,
        kind: d.kind,
        col: d.col,
        row: d.row,
        label: d.label.trim().chars().take(MAX_LABEL).collect(),
        // Новый вид — с чистого состояния: кнопка и плита не «залипают».
        on: on && d.kind == MechanismKind::Lever,
        hidden: d.hidden,
        links,
    })
}

/// Что сделает механизм: по строке на связь и список оборванных связей.
fn check(sd: &SceneData, m: &Mechanism) -> MechanismCheck {
    let g = &sd.scene.grid;
    let place = |x: f32, y: f32| {
        let (col, row) = super::vision::cell_at(g, (x, y));
        format!("клетка {}:{}", col + 1, row + 1)
    };
    let door_word = |a: LinkAction| match a {
        LinkAction::Nothing => "ничего",
        LinkAction::On => "откроется",
        LinkAction::Off => "закроется",
        LinkAction::Toggle => "откроется или закроется",
    };
    let light_word = |a: LinkAction| match a {
        LinkAction::Nothing => "ничего",
        LinkAction::On => "зажжётся",
        LinkAction::Off => "погаснет",
        LinkAction::Toggle => "зажжётся или погаснет",
    };
    let trap_word = |a: LinkAction| match a {
        LinkAction::On | LinkAction::Toggle => "сработает на того, кто задействовал механизм",
        _ => "ничего",
    };
    let (on_word, off_word) = match m.kind {
        MechanismKind::Lever => ("при включении", Some("при выключении")),
        MechanismKind::Button => ("при нажатии", None),
        MechanismKind::Plate => ("когда встают", Some("когда сходят")),
    };
    let mut lines = Vec::new();
    let mut broken = Vec::new();
    for link in &m.links {
        let (name, word): (String, &dyn Fn(LinkAction) -> &'static str) = match &link.target {
            LinkTarget::Door { id } => {
                match sd.walls.iter().find(|w| &w.id == id && w.door.is_some()) {
                    Some(w) => (
                        format!(
                            "Дверь ({})",
                            place((w.x1 + w.x2) * 0.5, (w.y1 + w.y2) * 0.5)
                        ),
                        &door_word,
                    ),
                    None => {
                        broken.push(format!("Дверь {id} не найдена на сцене."));
                        continue;
                    }
                }
            }
            LinkTarget::Light { id } => match sd.lights.iter().find(|l| &l.id == id) {
                Some(l) => (format!("Свет ({})", place(l.x, l.y)), &light_word),
                None => {
                    broken.push(format!("Свет {id} не найден на сцене."));
                    continue;
                }
            },
            LinkTarget::Trap { id } => match sd.notes.iter().find(|n| &n.id == id) {
                Some(n) => (
                    format!("Ловушка «{}» ({})", n.title.trim(), place(n.x, n.y)),
                    &trap_word,
                ),
                None => {
                    broken.push(format!("Ловушка {id} не найдена на сцене."));
                    continue;
                }
            },
        };
        let mut line = format!("{name}: {on_word} — {}", word(link.on));
        if let Some(off) = off_word {
            line.push_str(&format!(", {off} — {}", word(link.off)));
        }
        line.push('.');
        lines.push(line);
    }
    if m.links.is_empty() {
        broken.push("У механизма нет связей.".into());
    }
    MechanismCheck {
        id: m.id.clone(),
        lines,
        broken,
    }
}

/// Стоит ли токен (любого размера) на клетке.
fn covers(t: &rustforge_protocol::Token, col: i32, row: i32) -> bool {
    let size = i32::from(t.size.max(1));
    (t.col..t.col + size).contains(&col) && (t.row..t.row + size).contains(&row)
}

/// Токен рядом с механизмом: одна из его клеток — соседняя или та же.
fn near(sd: &SceneData, t: &rustforge_protocol::Token, m: &Mechanism) -> bool {
    let g = &sd.scene.grid;
    let target = cell_center(g, m.col, m.row, 1);
    let reach = g.size as f32 * 1.5;
    let size = i32::from(t.size.max(1));
    (t.col..t.col + size).any(|col| {
        (t.row..t.row + size).any(|row| {
            let c = cell_center(g, col, row, 1);
            (c.0 - target.0).hypot(c.1 - target.1) <= reach
        })
    })
}
