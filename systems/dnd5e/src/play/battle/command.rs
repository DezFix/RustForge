//! «Приказ» (SRD 5.2.1): провалившая спасбросок цель исполняет команду в
//! свой следующий ход. Вне боя — сразу.
use super::*;
use std::collections::{HashMap, VecDeque};

const PREFIX: &str = "command:";
/// Цель исполняет приказ: до конца хода действовать она не может.
pub(super) const OBEYS: &str = "commanded";

/// Путь по клеткам до `steps` шагов: в ту, которую `score` ценит меньше
/// всего, при равенстве — ближайшую.
fn route(
    w: &World,
    pos: (usize, usize),
    steps: u16,
    score: impl Fn(i32, i32) -> i32,
) -> Vec<[i32; 2]> {
    let sd = &w.scenes[pos.0];
    let grid = &sd.scene.grid;
    let t = &sd.tokens[pos.1];
    let start = [t.col, t.row];
    if !matches!(grid.kind, rustforge_protocol::GridKind::Square) {
        return vec![start];
    }
    let size = i32::from(t.size.max(1));
    let walls = segs(&sd.walls, |b| b.movement);
    let free = |[col, row]: [i32; 2]| {
        col >= 0
            && row >= 0
            && col + size <= grid.cols as i32
            && row + size <= grid.rows as i32
            && !sd.tokens.iter().any(|o| {
                let other = i32::from(o.size.max(1));
                o.id != t.id
                    && o.col < col + size
                    && col < o.col + other
                    && o.row < row + size
                    && row < o.row + other
            })
    };
    let mut came: HashMap<[i32; 2], ([i32; 2], u16)> = HashMap::from([(start, (start, 0))]);
    let mut queue = VecDeque::from([start]);
    let mut best = (score(start[0], start[1]), start);
    while let Some(cell) = queue.pop_front() {
        let walked = came[&cell].1;
        let value = score(cell[0], cell[1]);
        if value < best.0 {
            best = (value, cell);
        }
        if walked == steps {
            continue;
        }
        // Сначала прямые шаги: так путь выходит прямее.
        for (dx, dy) in [
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (1, -1),
            (-1, 1),
            (-1, -1),
        ] {
            let next = [cell[0] + dx, cell[1] + dy];
            if came.contains_key(&next)
                || !free(next)
                || geo::blocked(
                    cell_center(grid, cell[0], cell[1], t.size),
                    cell_center(grid, next[0], next[1], t.size),
                    &walls,
                )
            {
                continue;
            }
            came.insert(next, (cell, walked + 1));
            queue.push_back(next);
        }
    }
    let mut path = vec![best.1];
    while path[path.len() - 1] != start {
        path.push(came[&path[path.len() - 1]].0);
    }
    path.reverse();
    path
}

/// Кто под «Смятением» (SRD 5.2.1).
pub(super) const CONFUSED: &str = "confused";

impl Ctx<'_> {
    /// «Смятение»: что делает цель в этот ход, решает 1к10. Бонусных действий
    /// и реакций у неё нет.
    pub(super) fn waver(&self, w: &mut World, id: &str) -> R {
        let Some(pos) = w.find_token(id) else {
            return Ok(());
        };
        let t = w.scenes[pos.0].tokens[pos.1].clone();
        if !has(&t, CONFUSED) {
            return Ok(());
        }
        let roll = Formula::parse("1d10")?.roll(&mut w.rng).total;
        let grid = w.scenes[pos.0].scene.grid.clone();
        let near: Vec<String> = w.scenes[pos.0]
            .tokens
            .iter()
            .filter(|o| o.id != t.id && within(&grid, &t, o, 5))
            .filter(|o| o.hp().is_none_or(|hp| hp.max == 0 || hp.current > 0))
            .map(|o| o.name.clone())
            .collect();
        // Что остаётся от хода: движение и действие.
        let (moves, acts, text) = match roll {
            1 => {
                let side = ["на север", "на восток", "на юг", "на запад"][w.rng.usize(0..4)];
                (
                    true,
                    false,
                    format!("идёт {side} на всю скорость, без действий"),
                )
            }
            2..=6 => (false, false, "не двигается и не действует".to_owned()),
            7 | 8 if near.is_empty() => (false, false, "бить некого: ход пропадает".into()),
            7 | 8 => {
                let who = &near[w.rng.usize(0..near.len())];
                (
                    false,
                    true,
                    format!("не двигается и один раз бьёт рядом стоящего: {who}"),
                )
            }
            _ => (true, true, "действует как хочет".into()),
        };
        let mut edits = Changes::default();
        if let Some(mut combat) = w.combat.clone() {
            for r in combat.budgets.get_mut(id).into_iter().flatten() {
                let keep = if r.movement {
                    moves
                } else {
                    acts && r.id == crate::casting::ACTION
                };
                if !keep {
                    r.left = 0;
                }
            }
            edits.combat = Some(combat);
        }
        let audience = if w.player_sees(id) {
            Audience::Public
        } else {
            Audience::Master
        };
        let text = format!("«Смятение» · {} · 1к10: {roll} · {text}.", t.name);
        let record = entry(w, MASTER_ID, audience, ChatBody::Text { text }, 0);
        self.commit_battle(w, edits, &[record], None)
    }

    /// Исполнить приказ, который ждёт этого существа.
    pub(super) fn obey(&self, w: &mut World, id: &str) -> R {
        let Some(pos) = w.find_token(id) else {
            return Ok(());
        };
        let t = w.scenes[pos.0].tokens[pos.1].clone();
        let Some((word, source)) = t.effects.iter().find_map(|e| {
            let word = e.condition.strip_prefix(PREFIX)?;
            Some((word.to_owned(), e.source.clone()))
        }) else {
            return Ok(());
        };
        let caster = source
            .and_then(|s| w.scenes[pos.0].tokens.iter().find(|c| c.id == s))
            .cloned();
        let grid = w.scenes[pos.0].scene.grid.clone();
        let mut path = vec![[t.col, t.row]];
        // «Подойди» заканчивает ход, только если цель дошла до заклинателя.
        let mut ends = true;
        if let Some(c) = caster.filter(|_| matches!(word.as_str(), "approach" | "flee")) {
            let gap = |col: i32, row: i32| {
                let span = |a: i32, b: i32| {
                    (b - (a + i32::from(t.size.max(1)) - 1))
                        .max(a - (b + i32::from(c.size.max(1)) - 1))
                        .max(0)
                };
                span(col, c.col).max(span(row, c.row))
            };
            let steps = walking_speed(w, &t) / (grid.feet.max(1) as u16);
            if word == "approach" {
                path = route(w, pos, steps, |x, y| gap(x, y).max(1));
                let last = path[path.len() - 1];
                ends = gap(last[0], last[1]) <= 1;
            } else {
                // Бежит изо всех сил: движение и «Рывок».
                path = route(w, pos, steps * 2, |x, y| -gap(x, y));
            }
        }
        let mine = w.combat.as_ref().is_some_and(|c| c.current() == Some(id));
        let round = w.combat.as_ref().map_or(1, |c| c.round);
        let mut edits = Changes::default();
        let token = edits.token(w, pos);
        token.effects.retain(|e| !e.condition.starts_with(PREFIX));
        [token.col, token.row] = path[path.len() - 1];
        if word == "grovel" && !token.conditions.iter().any(|c| c == "prone") {
            token.conditions.push("prone".into());
        }
        if mine && ends {
            token.effects.push(TimedEffect {
                condition: OBEYS.into(),
                until_round: round + 2,
                source: None,
                drops_temp_hp: false,
                spell: None,
                circle: 0,
            });
        }
        if mine && let Some(mut combat) = w.combat.clone() {
            for r in combat.budgets.get_mut(id).into_iter().flatten() {
                if r.movement || (ends && r.id != crate::casting::REACTION) {
                    r.left = 0;
                }
            }
            edits.combat = Some(combat);
        }
        let walked = (path.len() - 1) * grid.feet as usize;
        let what = match word.as_str() {
            "approach" if ends => format!("подходит ({walked} фт) и заканчивает ход"),
            "approach" => format!("подходит ({walked} фт), но не дошёл до заклинателя"),
            "flee" => format!("убегает ({walked} фт)"),
            "drop" => "роняет всё, что держит, и заканчивает ход".into(),
            "grovel" => "падает и заканчивает ход".into(),
            _ => "стоит: ни движения, ни действий".into(),
        };
        let audience = if w.player_sees(id) {
            Audience::Public
        } else {
            Audience::Master
        };
        let text = format!("«Приказ» · {} {what}.", t.name);
        let record = entry(w, MASTER_ID, audience, ChatBody::Text { text }, 0);
        self.commit_battle(w, edits, &[record], None)?;
        if path.len() > 1 {
            // Клетки по пути могут быть опасны: паутина, шипы, зоны.
            self.walk_fields(w, id, &path)?;
        }
        Ok(())
    }
}
