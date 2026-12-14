//! Геометрия сетки и стен, общая для ядра и систем (зеркало web/src/lib/table/grid.ts).

use rustforge_core::vision::{Pt, Seg};
use rustforge_protocol::Grid;
use rustforge_protocol::GridKind;
use rustforge_protocol::combat::PlacedArea;
use rustforge_protocol::vision::{Door, Wall, WallBlocks};
use rustforge_protocol::wiki::AreaShape;

const SQRT3: f32 = 1.732_050_8;

/// Отрезки стен, которые сейчас задерживают то, что выбирает `what`.
///
/// Открытая дверь не задерживает ничего сама и вырезает свой участок из стен,
/// лежащих поверх неё (дверь часто ставят прямо на уже нарисованную стену).
pub fn segs(walls: &[Wall], what: impl Fn(&WallBlocks) -> bool) -> Vec<Seg> {
    let open: Vec<(Pt, Pt)> = walls
        .iter()
        .filter(|w| matches!(w.door, Some(Door { open: true, .. })))
        .map(|w| ((w.x1, w.y1), (w.x2, w.y2)))
        .collect();
    let mut out = Vec::new();
    for w in walls {
        let Some(b) = w.active() else { continue };
        if !what(&b) {
            continue;
        }
        let mut parts = vec![((w.x1, w.y1), (w.x2, w.y2))];
        for d in &open {
            parts = parts.into_iter().flat_map(|p| cut_span(p, *d)).collect();
        }
        out.extend(parts.into_iter().map(|(a, b)| Seg { a, b }));
    }
    out
}

/// Убрать из отрезка `part` участок, перекрытый открытой дверью `door`.
fn cut_span(part: (Pt, Pt), door: (Pt, Pt)) -> Vec<(Pt, Pt)> {
    let (dx, dy) = (door.1.0 - door.0.0, door.1.1 - door.0.1);
    let len = dx.hypot(dy);
    if len < 0.5 {
        return vec![part];
    }
    let u = (dx / len, dy / len);
    let off = |p: Pt| ((p.0 - door.0.0) * u.1 - (p.1 - door.0.1) * u.0).abs();
    if off(part.0) > 1.0 || off(part.1) > 1.0 {
        return vec![part];
    }
    let t = |p: Pt| (p.0 - door.0.0) * u.0 + (p.1 - door.0.1) * u.1;
    let (ta, tb) = (t(part.0), t(part.1));
    let (t0, t1) = (ta.min(tb), ta.max(tb));
    let (a, b) = (t0.max(0.0), t1.min(len));
    if b - a < 0.5 {
        return vec![part];
    }
    let at = |k: f32| (door.0.0 + u.0 * k, door.0.1 + u.1 * k);
    let mut out = Vec::new();
    if t0 < a {
        out.push((at(t0), at(a)));
    }
    if b < t1 {
        out.push((at(b), at(t1)));
    }
    out
}

/// Центр клетки; у больших токенов на квадрате — центр квадрата size×size.
pub fn cell_center(g: &Grid, col: i32, row: i32, size: u8) -> Pt {
    let s = g.size as f32;
    let (c, r) = (col as f32, row as f32);
    match g.kind {
        GridKind::HexRows => (
            g.offset_x + s / 2.0 + c * s + if row & 1 == 1 { s / 2.0 } else { 0.0 },
            g.offset_y + s / SQRT3 + r * (s * SQRT3 / 2.0),
        ),
        GridKind::HexCols => (
            g.offset_x + s / SQRT3 + c * (s * SQRT3 / 2.0),
            g.offset_y + s / 2.0 + r * s + if col & 1 == 1 { s / 2.0 } else { 0.0 },
        ),
        GridKind::Square | GridKind::None => {
            let k = f32::from(size) / 2.0;
            (g.offset_x + (c + k) * s, g.offset_y + (r + k) * s)
        }
    }
}

/// Клетка под точкой.
pub fn cell_at(g: &Grid, p: Pt) -> (i32, i32) {
    let s = g.size as f32;
    match g.kind {
        GridKind::Square | GridKind::None => (
            ((p.0 - g.offset_x) / s).floor() as i32,
            ((p.1 - g.offset_y) / s).floor() as i32,
        ),
        _ => {
            let step = s * SQRT3 / 2.0;
            let (c0, r0) = if g.kind == GridKind::HexRows {
                (
                    ((p.0 - g.offset_x - s / 2.0) / s).round() as i32,
                    ((p.1 - g.offset_y - s / SQRT3) / step).round() as i32,
                )
            } else {
                (
                    ((p.0 - g.offset_x - s / SQRT3) / step).round() as i32,
                    ((p.1 - g.offset_y - s / 2.0) / s).round() as i32,
                )
            };
            let mut best = (c0, r0);
            let mut best_d = f32::INFINITY;
            for dc in -1..=1 {
                for dr in -1..=1 {
                    let c = cell_center(g, c0 + dc, r0 + dr, 1);
                    let d = (c.0 - p.0).powi(2) + (c.1 - p.1).powi(2);
                    if d < best_d {
                        best_d = d;
                        best = (c0 + dc, r0 + dr);
                    }
                }
            }
            best
        }
    }
}

/// Размер поля сетки в пикселях.
pub fn extent(g: &Grid) -> (f32, f32) {
    let s = g.size as f32;
    let (cols, rows) = (g.cols as f32, g.rows as f32);
    match g.kind {
        GridKind::HexRows => (
            g.offset_x + cols * s + s / 2.0,
            g.offset_y + (rows - 1.0) * (s * SQRT3 / 2.0) + 2.0 * s / SQRT3,
        ),
        GridKind::HexCols => (
            g.offset_x + (cols - 1.0) * (s * SQRT3 / 2.0) + 2.0 * s / SQRT3,
            g.offset_y + rows * s + s / 2.0,
        ),
        GridKind::Square | GridKind::None => (g.offset_x + cols * s, g.offset_y + rows * s),
    }
}

/// Лежит ли точка (пиксели сцены) внутри шаблона области; `px` — пикселей на фут.
pub fn area_contains(a: &PlacedArea, px: f32, point: Pt) -> bool {
    one_contains(a, px, point)
        || a.more.iter().flatten().any(|&[x, y]| {
            let (dx, dy) = (x - a.x, y - a.y);
            let moved = PlacedArea {
                x,
                y,
                tx: a.tx + dx,
                ty: a.ty + dy,
                more: None,
                ..a.clone()
            };
            one_contains(&moved, px, point)
        })
}

fn one_contains(a: &PlacedArea, px: f32, point: Pt) -> bool {
    let (x, y) = (point.0 - a.x, point.1 - a.y);
    let len = px * f32::from(a.feet);
    match a.shape {
        AreaShape::Sphere | AreaShape::Cylinder => x.hypot(y) <= len,
        // Стена-кольцо толщиной в клетку.
        AreaShape::Ring => (x.hypot(y) - len).abs() <= 2.5 * px,
        AreaShape::Cube => x.abs().max(y.abs()) <= len / 2.0,
        AreaShape::Cone | AreaShape::Line => {
            let (dx, dy) = (a.tx - a.x, a.ty - a.y);
            let n = dx.hypot(dy);
            let (dx, dy) = if n > 0.001 {
                (dx / n, dy / n)
            } else {
                (1.0, 0.0)
            };
            let along = x * dx + y * dy;
            let across = (y * dx - x * dy).abs();
            (0.0..=len).contains(&along)
                && across
                    <= if a.shape == AreaShape::Cone {
                        along / 2.0
                    } else {
                        2.5 * px
                    }
        }
    }
}
