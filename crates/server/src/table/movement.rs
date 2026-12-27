//! Серверный бюджет перемещения и кратчайшие маршруты боевого хода.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

use rustforge_core::vision::{Seg, blocked};
use rustforge_protocol::{GridKind, MASTER_ID, ServerMsg, Token, combat::MovementView};
use rustforge_system_api::grid::area_contains;

use super::combat::META_COMBAT;
use super::vision::{View, cell_center, segs};
use super::zones::ZoneScene;
use super::{Inner, Outbound, SceneData, Table, Visibility};

type Cell = [i32; 2];
const FEET_PER_STEP: u16 = 5;

/// Сработавшие ловушки, о которых объявят, когда токен дойдёт.
struct SprungTraps {
    scene_id: String,
    token: String,
    name: String,
    /// Владелец, которому показать «ловушка остановила движение».
    owner: Option<String>,
    notes: Vec<String>,
}

#[derive(Default)]
pub(super) struct ShownMovement {
    master: Option<MovementView>,
    owner: Option<(String, MovementView)>,
}

impl Table {
    /// Сохранить шаг токена по маршруту `path`. Система может остановить токен
    /// раньше (герой заметил ловушку): тогда `path` и `moved` обрезаются по
    /// месту, где он встал; возвращается, на сколько шагов короче вышло.
    /// Ловушка на конце маршрута срабатывает, только если токен до неё дошёл.
    pub(super) fn save_walk(
        &self,
        state: &mut Inner,
        (si, ti): (usize, usize),
        moved: &mut Token,
        path: &mut Vec<Cell>,
        traps: &[usize],
        combat: Option<&str>,
    ) -> Result<usize, String> {
        {
            let inner = &mut state.world;
            let sd = &mut inner.scenes[si];
            inner
                .store
                .transaction(|store| {
                    store.save_token(&sd.scene.id, moved)?;
                    if let Some(state) = combat {
                        store.set_meta(META_COMBAT, state)?;
                    }
                    Ok(())
                })
                .map_err(|e| format!("Не удалось сохранить перемещение: {e}"))?;
            sd.tokens[ti] = moved.clone();
        }
        let scene_id = state.world.scenes[si].scene.id.clone();
        // Правила — у системы. Шаг уже сохранён, поэтому её ошибка его не
        // отменяет, а уходит мастеру.
        let system = state.system.clone();
        if let Err(reason) = system.token_moved(self, &mut state.world, &scene_id, &moved.id, path)
        {
            self.send(Outbound::to(
                Visibility::Master,
                ServerMsg::Denied { reason },
            ));
        }
        // Система остановила токен на маршруте — путь до этой клетки.
        let full = path.len();
        if let Some(now) = state
            .world
            .find_token(&moved.id)
            .map(|(s, t)| state.world.scenes[s].tokens[t].clone())
            && let Some(k) = path.iter().position(|&c| c == [now.col, now.row])
        {
            path.truncate(k + 1);
            *moved = now;
        }
        let cut = full - path.len();
        if cut == 0 && !traps.is_empty() {
            self.spring_traps(state, si, moved, traps, path.len().saturating_sub(1));
        }
        Ok(cut)
    }

    /// Ловушки сработали на `moved`: разрядить, показать и отдать системе
    /// (спасбросок, урон). Итог приходит, когда токен дошёл на экране.
    pub(super) fn spring_traps(
        &self,
        state: &mut Inner,
        si: usize,
        moved: &Token,
        traps: &[usize],
        steps: usize,
    ) {
        let inner = &mut state.world;
        let sd = &mut inner.scenes[si];
        let scene_id = sd.scene.id.clone();
        let notes: Vec<_> = traps
            .iter()
            .map(|&i| {
                let mut note = sd.notes[i].clone();
                // Сработавшую ловушку видели: метка уходит игрокам.
                note.mechanism = Some(rustforge_protocol::NoteMechanism::Trap {
                    armed: false,
                    found: Some(true),
                });
                (i, note)
            })
            .collect();
        if let Err(e) = inner.store.transaction(|store| {
            for (_, note) in &notes {
                store.save_note(&scene_id, note)?;
            }
            Ok(())
        }) {
            self.send(Outbound::to(
                Visibility::Master,
                ServerMsg::Denied {
                    reason: format!("Не удалось разрядить ловушку: {e}"),
                },
            ));
            return;
        }
        let mut sprung = Vec::new();
        for (i, note) in notes {
            sd.notes[i] = note.clone();
            sprung.push(note.id.clone());
        }
        let owner = moved
            .owner
            .clone()
            .filter(|o| !moved.hidden && inner.scene_id_for(o) == scene_id && o != MASTER_ID);
        let job = SprungTraps {
            scene_id,
            token: moved.id.clone(),
            name: moved.name.clone(),
            owner,
            notes: sprung,
        };
        let delay =
            std::time::Duration::from_millis(super::mechanisms::WALK_STEP_MS * steps as u64);
        match tokio::runtime::Handle::try_current() {
            Ok(rt) if steps > 0 => {
                let me = self.me.clone();
                rt.spawn(async move {
                    tokio::time::sleep(delay).await;
                    if let Some(table) = me.upgrade() {
                        let mut inner = table.lock();
                        let token = job.token.clone();
                        table.undoable_arrival(&mut inner, &token, |table, inner| {
                            table.announce_traps(inner, job);
                        });
                        table.sync_players_locked(&mut inner, None);
                    }
                });
            }
            _ => self.announce_traps(state, job),
        }
    }

    fn announce_traps(&self, state: &mut Inner, job: SprungTraps) {
        let message = ServerMsg::TrapTriggered { token: job.name };
        self.send(Outbound::to(Visibility::Master, message.clone()));
        if let Some(owner) = job.owner {
            self.send(Outbound::to(Visibility::Only(vec![owner]), message));
        }
        let Some(si) = state
            .world
            .scenes
            .iter()
            .position(|s| s.scene.id == job.scene_id)
        else {
            return;
        };
        for id in &job.notes {
            if let Some(note) = state.world.scenes[si].notes.iter().find(|n| &n.id == id) {
                self.send(Outbound::to(
                    Visibility::Master,
                    ServerMsg::NoteUpsert {
                        scene_id: job.scene_id.clone(),
                        note: note.clone(),
                    },
                ));
            }
        }
        let system = state.system.clone();
        for note in &job.notes {
            if let Err(reason) =
                system.trap_sprung(self, &mut state.world, &job.scene_id, note, &job.token)
            {
                self.send(Outbound::to(
                    Visibility::Master,
                    ServerMsg::Denied { reason },
                ));
            }
        }
    }

    /// Маршрут для предпросмотра при перетаскивании — тот же, по которому
    /// пойдёт `MoveToken` (ловушки не учитываются: о них игрок не знает).
    pub(super) fn preview_path(
        &self,
        actor: &str,
        id: &str,
        col: i32,
        row: i32,
    ) -> Result<(), String> {
        let inner = self.lock();
        let Some((si, ti)) = inner.find_token(id) else {
            return Ok(());
        };
        let sd = &inner.scenes[si];
        let t = &sd.tokens[ti];
        let is_master = actor == MASTER_ID;
        if sd.scene.map_kind == rustforge_protocol::travel::MapKind::World
            || (!is_master
                && (sd.scene.id != inner.scene_id_for(actor)
                    || t.hidden
                    || !inner.controls_token(actor, t)))
        {
            return Ok(());
        }
        let (c, r) = rustforge_system_api::tokens::clamp_cell(&sd.scene.grid, t.size, col, row);
        let dest = [c, r];
        let in_combat = inner.fight_here(&sd.scene.id);
        let plan = if !in_combat {
            Some(MovementPlan::new(
                &inner,
                sd,
                t,
                (inner.walking_speed(t) == 0).then_some(0),
                // Игроку — без скрытых от него токенов (не выдавать их путём).
                actor,
                Some(dest),
            ))
        } else if inner
            .turn_token(actor)
            .is_some_and(|(_, current)| current.id == t.id)
        {
            let remaining = inner
                .combat
                .as_ref()
                .and_then(|c| c.movement(&t.id))
                .map(|m| m.left);
            Some(MovementPlan::new(
                &inner,
                sd,
                t,
                remaining,
                // Игроку — без скрытых от него токенов (не выдавать их путём).
                actor,
                Some(dest),
            ))
        } else {
            None
        };
        let path = plan.as_ref().and_then(|plan| plan.path_to(dest));
        let msg = ServerMsg::PathPreview {
            token: t.id.clone(),
            to: dest,
            feet: plan.as_ref().map_or(0, |p| p.feet_to(dest)),
            reachable: path.is_some(),
            path: path.unwrap_or_default(),
        };
        drop(inner);
        self.send(Outbound::to(Visibility::Only(vec![actor.to_owned()]), msg));
        Ok(())
    }

    /// `by` — кто ведёт токен: ему покажут карточку перехода; `None` — зоны
    /// молчат.
    pub(super) fn walk_in_combat(
        &self,
        inner: &mut Inner,
        actor: &str,
        scene_index: usize,
        token_index: usize,
        dest: Cell,
        by: Option<&str>,
    ) -> Result<(), String> {
        if let Some(wait) = inner.awaiting() {
            return Err(wait.reason.clone());
        }
        let sd = &inner.scenes[scene_index];
        let token = &sd.tokens[token_index];
        if inner
            .turn_token(actor)
            .is_none_or(|(_, current)| current.id != token.id)
        {
            return Err("Сейчас ход другого токена.".into());
        }
        if dest == [token.col, token.row] {
            return Ok(());
        }
        let mut combat = inner.combat.clone().expect("есть текущий ход");
        // Без ресурса движения система ход по карте не ограничивает.
        let remaining = combat.movement(&token.id).map(|m| m.left);
        let plan = MovementPlan::new(inner, sd, token, remaining, MASTER_ID, Some(dest));
        let mut path = plan
            .path_to(dest)
            .ok_or("Эта клетка вне доступного маршрута.")?;
        if by.is_some() {
            sd.stop_at_zone(token, &mut path);
        }
        let traps = sd.stop_at_trap(token, &mut path, &|n, t| inner.system.trap_fires(n, t));
        let walked = plan.feet_to(*path.last().expect("начало пути")) as u16;
        if let Some(m) = combat
            .budgets
            .get_mut(&token.id)
            .and_then(|list| list.iter_mut().find(|r| r.movement))
        {
            m.left = m.left.saturating_sub(walked);
        }

        let mut moved = token.clone();
        [moved.col, moved.row] = *path.last().expect("маршрут содержит начало");
        let scene_id = sd.scene.id.clone();
        // Группа получает маршрут только там, где уже видела клетки до перемещения.
        let view = View::new(sd, inner);
        let public_path = if inner.watched(&sd.scene.id)
            && !token.hidden
            && path.iter().copied().all(|cell| view.knows_cell(cell))
        {
            path.clone()
        } else {
            Vec::new()
        };
        let owner = token.owner.clone().or_else(|| {
            token
                .character
                .as_deref()
                .and_then(|id| inner.characters.iter().find(|c| c.id == id))
                .and_then(|hero| hero.owner.clone())
        });

        let mut public_path = public_path;
        let state = serde_json::to_string(&combat).map_err(|e| e.to_string())?;
        // Система во время шага видит уже потраченное движение и может
        // поставить бой на ожидание реакции — её правки боя не теряются.
        let before = inner.combat.replace(combat);
        let saved = self.save_walk(
            inner,
            (scene_index, token_index),
            &mut moved,
            &mut path,
            &traps,
            Some(&state),
        );
        let cut = match saved {
            Ok(cut) => cut,
            Err(e) => {
                inner.combat = before;
                return Err(e);
            }
        };
        if cut > 0
            && let Some(mut combat) = inner.combat.clone()
        {
            // Остановился раньше — несделанные шаги остаются в запасе хода.
            if let Some(m) = combat
                .budgets
                .get_mut(&moved.id)
                .and_then(|list| list.iter_mut().find(|r| r.movement))
            {
                m.left = m
                    .left
                    .saturating_add(walked - plan.feet_to([moved.col, moved.row]) as u16);
            }
            let state = serde_json::to_string(&combat).map_err(|e| e.to_string())?;
            inner
                .world
                .store
                .set_meta(META_COMBAT, &state)
                .map_err(|e| format!("Не удалось сохранить ход: {e}"))?;
            public_path.truncate(path.len());
            inner.combat = Some(combat);
        }
        // Движение реакцией пройдено целиком — ход снова у того, чья очередь.
        if let Some(mut combat) = inner.combat.clone()
            && combat.loose.as_deref() == Some(moved.id.as_str())
            && combat.movement(&moved.id).is_none_or(|m| m.left == 0)
        {
            combat.loose = None;
            inner.combat = Some(combat);
            inner.save_combat();
        }
        self.hold_plates(inner, &moved.id, path.len().saturating_sub(1));
        if let Some(by) = by {
            // Путь прервала реакция — запомнить, чей он.
            if let Some(walk) = inner.combat.as_mut().and_then(|c| c.walk.as_mut())
                && walk.token == moved.id
                && walk.by.is_none()
            {
                walk.by = Some(by.to_owned());
                inner.save_combat();
            }
            self.walk_zones(inner, by, &scene_id, &moved, &path);
        }
        // Мастеру — сразу новый остаток хода: строка «осталось» в бою
        // уменьшается вместе с подсветкой зоны.
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::Combat {
                combat: inner.combat_view(true),
            },
        ));
        let owner_path = (public_path != path && !moved.hidden).then(|| path.clone());
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::TokenWalk {
                scene_id: scene_id.clone(),
                token: moved.clone(),
                path,
            },
        ));
        // Владельцу — полный маршрут, и раньше общей рассылки: в ней путь через
        // неразведанное скрыт, и токен сначала прыгнул бы в конец.
        if let (Some(owner), Some(path)) = (owner, owner_path) {
            self.send(Outbound::to(
                Visibility::Only(vec![owner]),
                ServerMsg::TokenWalk {
                    scene_id,
                    token: moved.clone(),
                    path,
                },
            ));
        }
        self.sync_players_locked(inner, Some((&moved.id, &public_path)));
        Ok(())
    }
}

pub(super) trait TrapScene {
    /// Обрезать маршрут на первой взведённой ловушке, которая срабатывает
    /// на токен (`fires` — решение системы); вернуть индексы заметок.
    fn stop_at_trap(&self, token: &Token, path: &mut Vec<Cell>, fires: TrapFilter) -> Vec<usize>;
}

/// Срабатывает ли ловушка-заметка на токен.
pub(super) type TrapFilter<'a> = &'a dyn Fn(&rustforge_protocol::Note, &Token) -> bool;

impl TrapScene for SceneData {
    fn stop_at_trap(&self, token: &Token, path: &mut Vec<Cell>, fires: TrapFilter) -> Vec<usize> {
        let width = footprint_width(self.scene.grid.kind, token);
        let mut first = path.len();
        let mut triggered = Vec::new();
        for (i, note) in self.notes.iter().enumerate() {
            if !matches!(
                note.mechanism,
                Some(rustforge_protocol::NoteMechanism::Trap { armed: true, .. })
            ) || !fires(note, token)
            {
                continue;
            }
            let (x, y) = super::vision::cell_at(&self.scene.grid, (note.x, note.y));
            let covers = |[col, row]: Cell| {
                (col..col + width).contains(&x) && (row..row + width).contains(&y)
            };
            if let Some(step) = path
                .windows(2)
                .position(|pair| !covers(pair[0]) && covers(pair[1]))
            {
                let index = step + 1;
                if index < first {
                    first = index;
                    triggered.clear();
                }
                if index == first {
                    triggered.push(i);
                }
            }
        }
        path.truncate(first + 1);
        triggered
    }
}

impl Inner {
    /// Скорость токена по правилам системы.
    fn walking_speed(&self, token: &Token) -> u16 {
        self.system.speed(&self.world, token)
    }

    fn turn_token(&self, viewer: &str) -> Option<(&SceneData, &Token)> {
        let combat = self.combat.as_ref()?;
        // Участник мог уйти со сцены боя — ходит он там, где стоит.
        let (si, ti) = self.find_token(combat.mover()?)?;
        let sd = &self.scenes[si];
        let token = &sd.tokens[ti];
        (viewer == MASTER_ID
            || (sd.scene.id == self.scene_id_for(viewer)
                && !token.hidden
                && self.controls_token(viewer, token)))
        .then_some((sd, token))
    }

    pub(super) fn free_path(&self, sd: &SceneData, token: &Token, dest: Cell) -> Option<Vec<Cell>> {
        // Без инициативы нет бюджета хода, но все шаги всё равно проверяются.
        MovementPlan::new(
            self,
            sd,
            token,
            (self.walking_speed(token) == 0).then_some(0),
            MASTER_ID,
            Some(dest),
        )
        .path_to(dest)
    }

    pub(super) fn movement_for(&self, viewer: &str) -> Option<MovementView> {
        let (sd, token) = self.turn_token(viewer)?;
        let movement = self.combat.as_ref()?.movement(&token.id)?.clone();
        let (remaining, limit) = (movement.left, movement.max);
        let plan = MovementPlan::new(self, sd, token, Some(remaining), viewer, None);
        Some(MovementView {
            scene_id: sd.scene.id.clone(),
            token: token.id.clone(),
            origin: plan.origin,
            cells: plan.cells,
            remaining,
            limit,
        })
    }

    pub(super) fn sync_movement(&mut self, out: &mut Vec<Outbound>) {
        let master = self.movement_for(MASTER_ID);
        let owner = self
            .turn_token(MASTER_ID)
            .and_then(|(_, token)| token.owner.as_ref())
            .and_then(|id| self.movement_for(id).map(|view| (id.clone(), view)));
        if self.shown_movement.master != master {
            out.push(Outbound::to(
                Visibility::Master,
                ServerMsg::Movement {
                    movement: master.clone(),
                },
            ));
            self.shown_movement.master = master;
        }
        if self.shown_movement.owner != owner {
            if let Some((previous, _)) = &self.shown_movement.owner
                && owner
                    .as_ref()
                    .is_none_or(|(current, _)| current != previous)
            {
                out.push(Outbound::to(
                    Visibility::Only(vec![previous.clone()]),
                    ServerMsg::Movement { movement: None },
                ));
            }
            if let Some((id, view)) = &owner {
                out.push(Outbound::to(
                    Visibility::Only(vec![id.clone()]),
                    ServerMsg::Movement {
                        movement: Some(view.clone()),
                    },
                ));
            }
            self.shown_movement.owner = owner;
        }
    }
}

struct MovementPlan {
    origin: Cell,
    cells: Vec<Cell>,
    parents: HashMap<Cell, (Cell, u32)>,
}

impl MovementPlan {
    fn new(
        inner: &Inner,
        sd: &SceneData,
        token: &Token,
        remaining: Option<u16>,
        viewer: &str,
        destination: Option<Cell>,
    ) -> Self {
        let grid = &sd.scene.grid;
        let origin = [token.col, token.row];
        let mut plan = Self {
            origin,
            cells: Vec::new(),
            parents: HashMap::new(),
        };
        let steps = remaining.map(|feet| u32::from(feet / FEET_PER_STEP));
        if steps == Some(0) || destination == Some(origin) {
            return plan;
        }
        let width = footprint_width(grid.kind, token);
        let walls = segs(&sd.walls, |blocks| blocks.movement);
        let occupied: HashSet<Cell> = sd
            .tokens
            .iter()
            // Над чужой головой (или под ногами) пройти можно.
            .filter(|other| other.id != token.id && same_height(grid, token, other))
            // Игроку зона хода считается без тех, кого он не видит: иначе
            // «дыры» в подсветке выдают спрятавшихся врагов.
            .filter(|other| viewer == MASTER_ID || inner.player_sees(&other.id))
            .flat_map(|other| footprint([other.col, other.row], footprint_width(grid.kind, other)))
            .collect();
        let view = (viewer != MASTER_ID).then(|| View::new(sd, inner));
        let fits = |[col, row]: Cell| {
            col >= 0
                && row >= 0
                && col + width <= grid.cols as i32
                && row + width <= grid.rows as i32
                && footprint([col, row], width).all(|cell| {
                    !occupied.contains(&cell)
                        && view
                            .as_ref()
                            .is_none_or(|view| view.knows_cell(cell) || view.sees_cell(cell))
                })
        };
        let clear_step = |from: Cell, to: Cell| {
            let [dx, dy] = [to[0] - from[0], to[1] - from[1]];
            fits(to)
                && footprint(from, width).all(|[c, r]| {
                    let a = cell_center(grid, c, r, 1);
                    let b = cell_center(grid, c + dx, r + dy, 1);
                    !blocked_step(a, b, &walls)
                })
        };
        let sure = inner
            .hero_at(token)
            .is_some_and(|h| inner.system.hero_card(h).sure_footed);
        let fields: Vec<_> = sd
            .tokens
            .iter()
            .filter(|_| !sure)
            .filter_map(|t| t.concentration.as_ref())
            .filter(|c| c.traits.difficult)
            .filter_map(|c| c.area.as_ref())
            .collect();
        let px = grid.size as f32 / grid.feet.max(1) as f32;
        let slow: HashSet<Cell> = sd
            .scene
            .surfaces
            .iter()
            .filter(|_| !token.flying && !sure)
            // Лёд — тоже труднопроходимая местность.
            .filter(|s| {
                matches!(
                    s.kind,
                    rustforge_protocol::SurfaceKind::Slow | rustforge_protocol::SurfaceKind::Ice
                )
            })
            .map(|s| [s.col, s.row])
            .collect();
        // При равной длине выбираем маршрут с меньшим числом диагоналей:
        // иначе герой «рисует» зигзаг из равнозначных путей.
        let mut best = HashMap::from([(origin, (0u32, 0u32))]);
        let mut queue = BinaryHeap::from([Reverse((0u32, 0u32, origin))]);
        while let Some(Reverse((distance, diagonals, from))) = queue.pop() {
            if best.get(&from).copied() != Some((distance, diagonals)) {
                continue;
            }
            if destination == Some(from) {
                return plan;
            }
            if Some(distance) == steps {
                continue;
            }
            for &offset in neighbors(grid.kind, from) {
                let to = [from[0] + offset[0], from[1] + offset[1]];
                if to == origin || !clear_step(from, to) {
                    continue;
                }
                if matches!(grid.kind, GridKind::Square | GridKind::None)
                    && offset[0] != 0
                    && offset[1] != 0
                    && !clear_step(from, [to[0], from[1]])
                    && !clear_step(from, [from[0], to[1]])
                {
                    continue;
                }
                let cost = if footprint(to, width).any(|cell| {
                    slow.contains(&cell)
                        || fields
                            .iter()
                            .any(|a| area_contains(a, px, cell_center(grid, cell[0], cell[1], 1)))
                }) {
                    2
                } else {
                    1
                };
                let next = distance + cost;
                let next_diag = diagonals + u32::from(offset[0] != 0 && offset[1] != 0);
                if steps.is_some_and(|s| next > s)
                    || best
                        .get(&to)
                        .is_some_and(|&(d, diag)| d < next || (d == next && diag <= next_diag))
                {
                    continue;
                }
                best.insert(to, (next, next_diag));
                if plan.parents.insert(to, (from, next)).is_none() {
                    plan.cells.push(to);
                }
                queue.push(Reverse((next, next_diag, to)));
            }
        }
        plan
    }

    fn feet_to(&self, cell: Cell) -> u32 {
        self.parents
            .get(&cell)
            .map_or(0, |(_, cost)| cost * u32::from(FEET_PER_STEP))
    }

    fn path_to(&self, mut cell: Cell) -> Option<Vec<Cell>> {
        let mut path = vec![cell];
        while cell != self.origin {
            cell = self.parents.get(&cell)?.0;
            path.push(cell);
        }
        path.reverse();
        Some(path)
    }
}

/// Занимают ли токены одну высоту (рост существа равен его ширине).
fn same_height(grid: &rustforge_protocol::Grid, a: &Token, b: &Token) -> bool {
    let top = |t: &Token| u32::from(t.elevation) + u32::from(t.size.max(1)) * grid.feet.max(1);
    u32::from(a.elevation) < top(b) && u32::from(b.elevation) < top(a)
}

fn footprint_width(kind: GridKind, token: &Token) -> i32 {
    match kind {
        GridKind::Square | GridKind::None => i32::from(token.size.max(1)),
        GridKind::HexRows | GridKind::HexCols => 1,
    }
}

fn footprint([c, r]: Cell, width: i32) -> impl Iterator<Item = Cell> {
    (0..width).flat_map(move |dc| (0..width).map(move |dr| [c + dc, r + dr]))
}

fn blocked_step(a: (f32, f32), b: (f32, f32), walls: &[Seg]) -> bool {
    // Учитываем стену, проходящую точно через центр клетки назначения.
    let end = (b.0 + (b.0 - a.0) * 0.001, b.1 + (b.1 - a.1) * 0.001);
    blocked(a, end, walls)
}

fn neighbors(kind: GridKind, [col, row]: Cell) -> &'static [Cell] {
    match kind {
        GridKind::HexRows if row & 1 == 0 => &[[-1, 0], [1, 0], [-1, -1], [0, -1], [-1, 1], [0, 1]],
        GridKind::HexRows => &[[-1, 0], [1, 0], [0, -1], [1, -1], [0, 1], [1, 1]],
        GridKind::HexCols if col & 1 == 0 => &[[0, -1], [0, 1], [-1, -1], [-1, 0], [1, -1], [1, 0]],
        GridKind::HexCols => &[[0, -1], [0, 1], [-1, 0], [-1, 1], [1, 0], [1, 1]],
        GridKind::Square | GridKind::None => &[
            [-1, 0],
            [1, 0],
            [0, -1],
            [0, 1],
            [-1, -1],
            [1, -1],
            [-1, 1],
            [1, 1],
        ],
    }
}
