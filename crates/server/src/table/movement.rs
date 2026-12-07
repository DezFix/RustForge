//! Серверный бюджет перемещения и кратчайшие маршруты боевого хода.

use std::collections::{HashMap, HashSet, VecDeque};

use rustforge_core::vision::{Seg, blocked};
use rustforge_protocol::{GridKind, MASTER_ID, ServerMsg, Token, combat::MovementView};
use serde::{Deserialize, Serialize};

use super::combat::META_COMBAT;
use super::vision::{View, cell_center, segs};
use super::{Inner, Outbound, SceneData, Table, Visibility};

type Cell = [i32; 2];
const FEET_PER_STEP: u16 = 5;

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub(super) struct TurnMovement {
    used: u16,
    dashed: bool,
}

impl TurnMovement {
    fn limit(self, speed: u16) -> u16 {
        if self.dashed { speed * 2 } else { speed }
    }
}

#[derive(Default)]
pub(super) struct ShownMovement {
    master: Option<MovementView>,
    owner: Option<(String, MovementView)>,
}

impl Table {
    pub(super) fn save_walk(
        &self,
        inner: &mut Inner,
        si: usize,
        ti: usize,
        moved: &Token,
        traps: &[usize],
        combat: Option<&str>,
    ) -> Result<(), String> {
        let sd = &mut inner.scenes[si];
        let notes: Vec<_> = traps
            .iter()
            .map(|&i| {
                let mut note = sd.notes[i].clone();
                note.mechanism = Some(rustforge_protocol::NoteMechanism::Trap { armed: false });
                (i, note)
            })
            .collect();
        inner
            .store
            .transaction(|store| {
                store.save_token(&sd.scene.id, moved)?;
                if let Some(state) = combat {
                    store.set_meta(META_COMBAT, state)?;
                }
                for (_, note) in &notes {
                    store.save_note(&sd.scene.id, note)?;
                }
                Ok(())
            })
            .map_err(|e| format!("Не удалось сохранить перемещение: {e}"))?;
        sd.tokens[ti] = moved.clone();
        if !notes.is_empty() {
            let message = ServerMsg::TrapTriggered {
                token: moved.name.clone(),
            };
            self.send(Outbound::to(Visibility::Master, message.clone()));
            if let Some(owner) = &moved.owner
                && !moved.hidden
                && sd.scene.id == inner.active
                && owner != MASTER_ID
            {
                self.send(Outbound::to(Visibility::Only(vec![owner.clone()]), message));
            }
        }
        for (i, note) in notes {
            sd.notes[i] = note.clone();
            self.send(Outbound::to(
                Visibility::Master,
                ServerMsg::NoteUpsert {
                    scene_id: sd.scene.id.clone(),
                    note,
                },
            ));
        }
        Ok(())
    }

    pub(super) fn dash(&self, actor: &str, id: &str) -> Result<(), String> {
        let mut inner = self.lock();
        if inner
            .turn_token(actor)
            .is_none_or(|(_, token)| token.id != id)
        {
            return Err("Рывок доступен только в свой ход.".into());
        }
        let mut combat = inner.combat.clone().expect("есть текущий ход");
        if combat.movement.dashed {
            return Err("Рывок уже использован в этом ходу.".into());
        }
        combat.movement.dashed = true;
        let state = serde_json::to_string(&combat).map_err(|e| e.to_string())?;
        inner.store.set_meta(META_COMBAT, &state).map_err(|e| {
            tracing::error!("не удалось сохранить рывок: {e:#}");
            "Не удалось сохранить рывок.".to_owned()
        })?;
        inner.combat = Some(combat);
        Ok(())
    }

    pub(super) fn walk_in_combat(
        &self,
        inner: &mut Inner,
        actor: &str,
        scene_index: usize,
        token_index: usize,
        dest: Cell,
    ) -> Result<(), String> {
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
        let limit = combat.movement.limit(inner.walking_speed(token));
        let plan = MovementPlan::new(
            inner,
            sd,
            token,
            Some(limit.saturating_sub(combat.movement.used)),
            actor,
            Some(dest),
        );
        let mut path = plan
            .path_to(dest)
            .ok_or("Эта клетка вне доступного маршрута.")?;
        let traps = sd.stop_at_trap(token, &mut path);
        combat.movement.used += (path.len() - 1) as u16 * FEET_PER_STEP;

        let mut moved = token.clone();
        [moved.col, moved.row] = *path.last().expect("маршрут содержит начало");
        let scene_id = sd.scene.id.clone();
        // Группа получает маршрут только там, где уже видела клетки до перемещения.
        let view = View::new(sd, inner);
        let public_path = if sd.scene.id == inner.active
            && !token.hidden
            && path.iter().copied().all(|cell| view.sees_cell(cell))
        {
            path.clone()
        } else {
            Vec::new()
        };

        let state = serde_json::to_string(&combat).map_err(|e| e.to_string())?;
        self.save_walk(
            inner,
            scene_index,
            token_index,
            &moved,
            &traps,
            Some(&state),
        )?;
        inner.combat = Some(combat);
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::TokenWalk {
                scene_id,
                token: moved.clone(),
                path,
            },
        ));
        self.sync_players_locked(inner, Some((&moved.id, &public_path)));
        Ok(())
    }
}

impl SceneData {
    pub(super) fn stop_at_trap(&self, token: &Token, path: &mut Vec<Cell>) -> Vec<usize> {
        let width = footprint_width(self.scene.grid.kind, token);
        let mut first = path.len();
        let mut triggered = Vec::new();
        for (i, note) in self.notes.iter().enumerate() {
            if !matches!(
                note.mechanism,
                Some(rustforge_protocol::NoteMechanism::Trap { armed: true })
            ) {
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
    fn turn_token(&self, viewer: &str) -> Option<(&SceneData, &Token)> {
        let combat = self.combat.as_ref()?;
        let sd = self.scene(&combat.scene_id)?;
        let id = &combat.order.get(combat.turn)?.token;
        let token = sd.tokens.iter().find(|token| &token.id == id)?;
        (viewer == MASTER_ID
            || (sd.scene.id == self.active && !token.hidden && self.controls_token(viewer, token)))
        .then_some((sd, token))
    }

    fn walking_speed(&self, token: &Token) -> u16 {
        let base = if let Some(hero) = token
            .character
            .as_ref()
            .and_then(|id| self.characters.iter().find(|hero| &hero.id == id))
        {
            u16::from(hero.derived.speed)
        } else {
            // В бестиарии первой указана обычная скорость, затем плавание, полёт и т. п.
            token
                .stat
                .as_ref()
                .and_then(|id| self.wiki.get(&format!("monster/{id}")))
                .and_then(|article| article.facts.iter().find(|fact| fact.label == "Скорость"))
                .and_then(|fact| fact.value.split_whitespace().next())
                .and_then(|speed| speed.parse::<u8>().ok())
                .map_or(30, u16::from)
        };
        use super::battle::{has, has_any};
        if has_any(
            token,
            &[
                "grappled",
                "restrained",
                "paralyzed",
                "stunned",
                "unconscious",
                "petrified",
            ],
        ) {
            return 0;
        }
        let adjusted = base.saturating_sub(if has(token, "exhaustion") { 5 } else { 0 });
        if has(token, "prone") {
            adjusted / 2
        } else {
            adjusted
        }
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
        let movement = self.combat.as_ref()?.movement;
        let limit = movement.limit(self.walking_speed(token));
        let remaining = limit.saturating_sub(movement.used);
        let plan = MovementPlan::new(self, sd, token, Some(remaining), viewer, None);
        Some(MovementView {
            scene_id: sd.scene.id.clone(),
            token: token.id.clone(),
            origin: plan.origin,
            cells: plan.cells,
            remaining,
            limit,
            dashed: movement.dashed,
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
    parents: HashMap<Cell, Cell>,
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
            .filter(|other| other.id != token.id)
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
                        && view.as_ref().is_none_or(|view| view.sees_cell(cell))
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
        let mut queue = VecDeque::from([(origin, 0)]);
        while let Some((from, distance)) = queue.pop_front() {
            if Some(distance) == steps {
                continue;
            }
            for &offset in neighbors(grid.kind, from) {
                let to = [from[0] + offset[0], from[1] + offset[1]];
                if to == origin || plan.parents.contains_key(&to) || !clear_step(from, to) {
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
                plan.parents.insert(to, from);
                plan.cells.push(to);
                if destination == Some(to) {
                    return plan;
                }
                queue.push_back((to, distance + 1));
            }
        }
        plan
    }

    fn path_to(&self, mut cell: Cell) -> Option<Vec<Cell>> {
        let mut path = vec![cell];
        while cell != self.origin {
            cell = *self.parents.get(&cell)?;
            path.push(cell);
        }
        path.reverse();
        Some(path)
    }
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
