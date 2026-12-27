//! Укрытие по карте (SRD 5.2.1): стены и существа между источником и целью.
//!
//! Стены — по углам: от самого удобного угла нападающего к четырём углам цели.
//! Закрыты один-два — половина, три-четыре — три четверти. Если закрыта и
//! середина, укрытие полное, и такую атаку раньше отклоняет сама атака.
//! Существо на пути даёт половину. Отметка мастера важнее расчёта.
use super::*;

/// Углы считаются чуть внутри клетки: стена вдоль её края ничего не заслоняет.
const INSET: f32 = 0.4;

/// Откуда исходит атака или эффект.
#[derive(Clone, Copy)]
pub(super) enum From<'a> {
    Creature(&'a Token),
    /// Центр области.
    Point(geo::Pt),
}

fn corners(grid: &rustforge_protocol::Grid, t: &Token) -> [geo::Pt; 4] {
    let (x, y) = center(grid, t);
    let r = grid.size as f32 * f32::from(t.size.max(1)) * INSET;
    [
        (x - r, y - r),
        (x + r, y - r),
        (x - r, y + r),
        (x + r, y + r),
    ]
}

/// Стоит ли `other` на пути: живой, видимый игрокам, на той же высоте.
fn shields(grid: &rustforge_protocol::Grid, from: From, t: &Token, other: &Token) -> bool {
    let fallen = other.hp().is_some_and(|hp| hp.max > 0 && hp.current == 0);
    if other.id == t.id || other.hidden || fallen || flight::height_gap(grid, other, t) > 0.0 {
        return false;
    }
    let start = match from {
        From::Creature(c) => {
            if c.id == other.id || flight::height_gap(grid, other, c) > 0.0 {
                return false;
            }
            center(grid, c)
        }
        From::Point(p) => p,
    };
    let at = center(grid, other);
    let radius = grid.size as f32 * f32::from(other.size.max(1)) * INSET;
    // Область с центром в самом существе не прячется за ним.
    geo::dist(start, at) > radius && ray_token(start, center(grid, t), at, radius).is_some()
}

/// Укрытие цели: пусто, половина или три четверти.
fn degree(w: &World, si: usize, from: From, t: &Token) -> Option<&'static str> {
    let sd = &w.scenes[si];
    let grid = &sd.scene.grid;
    let walls = segs(&sd.walls, |b| b.sight || b.movement);
    let goal = corners(grid, t);
    let closed = |o: geo::Pt| goal.iter().filter(|c| geo::blocked(o, **c, &walls)).count();
    let closed = match from {
        From::Creature(c) => corners(grid, c).into_iter().map(closed).min().unwrap_or(0),
        From::Point(p) => closed(p),
    };
    if closed >= 3 {
        Some("three-quarters-cover")
    } else if closed > 0 || sd.tokens.iter().any(|o| shields(grid, from, t, o)) {
        Some("half-cover")
    } else {
        None
    }
}

/// Цель такой, какой её видит эта атака: с укрытием по карте, если мастер не
/// отметил укрытие сам. На сцену эта отметка не попадает.
pub(super) fn sheltered(w: &World, si: usize, from: From, t: &Token) -> Token {
    let mut t = t.clone();
    if matches!(from, From::Creature(c) if c.id == t.id) || cover(&t) > 0 {
        return t;
    }
    if let Some(kind) = degree(w, si, from, &t) {
        t.conditions.push(kind.into());
    }
    t
}
