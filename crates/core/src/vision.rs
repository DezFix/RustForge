//! Геометрия зрения: заслоняют ли стены отрезок и что видно из точки.
//!
//! Всё в пикселях сцены. Многоугольник видимости строится лучами: к каждому
//! концу стены (и чуть мимо него), а при ограниченном радиусе — ещё по кругу.

use std::f32::consts::TAU;

/// Точка на сцене.
pub type Pt = (f32, f32);

/// Отрезок стены.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seg {
    pub a: Pt,
    pub b: Pt,
}

impl Seg {
    pub fn new(x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        Self {
            a: (x1, y1),
            b: (x2, y2),
        }
    }
}

/// Прямоугольник сцены: левый верхний и правый нижний угол.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

const EPS: f32 = 1e-4;
/// Сдвиг лучей мимо конца стены, радианы: чтобы заглянуть за угол.
const NUDGE: f32 = 1e-4;
/// Сколько лучей по кругу при ограниченном радиусе.
const CIRCLE_RAYS: usize = 72;

fn cross(a: Pt, b: Pt) -> f32 {
    a.0 * b.1 - a.1 * b.0
}

fn sub(a: Pt, b: Pt) -> Pt {
    (a.0 - b.0, a.1 - b.1)
}

/// Пересекает ли путь `p → q` стену. Касание в самой точке `q` не считается
/// (токен может стоять вплотную к стене), стык двух стен — считается.
pub fn crosses(p: Pt, q: Pt, w: &Seg) -> bool {
    let r = sub(q, p);
    let s = sub(w.b, w.a);
    let den = cross(r, s);
    if den.abs() < 1e-9 {
        // Параллельны: идущий вдоль стены путь её не пересекает.
        return false;
    }
    let ap = sub(w.a, p);
    let t = cross(ap, s) / den;
    let u = cross(ap, r) / den;
    t > EPS && t < 1.0 - EPS && (-EPS..=1.0 + EPS).contains(&u)
}

/// Заслоняет ли хоть одна стена путь `p → q`.
pub fn blocked(p: Pt, q: Pt, walls: &[Seg]) -> bool {
    walls.iter().any(|w| crosses(p, q, w))
}

/// Положение первого пересечения на отрезке от 0 (начало) до 1 (конец).
pub fn first_obstruction(p: Pt, q: Pt, walls: &[Seg]) -> Option<f32> {
    let delta = sub(q, p);
    walls
        .iter()
        .filter_map(|wall| ray_hit(p, delta, wall))
        .filter(|t| *t > EPS && *t < 1.0 - EPS)
        .min_by(f32::total_cmp)
}

/// Расстояние вдоль луча `o + t·d` до стены (`d` — единичный), если луч в неё упирается.
fn ray_hit(o: Pt, d: Pt, w: &Seg) -> Option<f32> {
    let s = sub(w.b, w.a);
    let den = cross(d, s);
    if den.abs() < 1e-9 {
        return None;
    }
    let ao = sub(w.a, o);
    let t = cross(ao, s) / den;
    let u = cross(ao, d) / den;
    (t > 0.0 && (-EPS..=1.0 + EPS).contains(&u)).then_some(t)
}

/// Многоугольник видимости из `origin`: плоский список x1, y1, x2, y2…
///
/// Ограничен краями сцены и, если задан, радиусом `radius`.
pub fn visibility_polygon(
    origin: Pt,
    walls: &[Seg],
    bounds: Bounds,
    radius: Option<f32>,
) -> Vec<f32> {
    let o = (
        origin.0.clamp(bounds.x0, bounds.x1),
        origin.1.clamp(bounds.y0, bounds.y1),
    );
    let corners = [
        (bounds.x0, bounds.y0),
        (bounds.x1, bounds.y0),
        (bounds.x1, bounds.y1),
        (bounds.x0, bounds.y1),
    ];
    // Стены дальше радиуса не мешают — отбрасываем заранее.
    let near = |w: &&Seg| match radius {
        None => true,
        Some(r) => {
            let minx = w.a.0.min(w.b.0) - r;
            let maxx = w.a.0.max(w.b.0) + r;
            let miny = w.a.1.min(w.b.1) - r;
            let maxy = w.a.1.max(w.b.1) + r;
            (minx..=maxx).contains(&o.0) && (miny..=maxy).contains(&o.1)
        }
    };
    let mut segs: Vec<Seg> = walls.iter().filter(near).copied().collect();
    for i in 0..4 {
        segs.push(Seg {
            a: corners[i],
            b: corners[(i + 1) % 4],
        });
    }

    let mut angles: Vec<f32> = Vec::with_capacity(segs.len() * 6 + CIRCLE_RAYS + 4);
    for w in &segs {
        for e in [w.a, w.b] {
            let a = (e.1 - o.1).atan2(e.0 - o.0);
            angles.extend([a - NUDGE, a, a + NUDGE]);
        }
    }
    if radius.is_some() {
        angles.extend((0..CIRCLE_RAYS).map(|i| i as f32 * TAU / CIRCLE_RAYS as f32));
    }
    for a in &mut angles {
        *a = a.rem_euclid(TAU);
    }
    angles.sort_by(f32::total_cmp);
    angles.dedup_by(|a, b| (*a - *b).abs() < NUDGE * 0.1);

    let mut poly = Vec::with_capacity(angles.len() * 2);
    for a in angles {
        let d = (a.cos(), a.sin());
        let mut t = segs
            .iter()
            .filter_map(|w| ray_hit(o, d, w))
            .fold(f32::INFINITY, f32::min);
        if let Some(r) = radius {
            t = t.min(r);
        }
        if !t.is_finite() {
            continue;
        }
        poly.push(o.0 + d.0 * t);
        poly.push(o.1 + d.1 * t);
    }
    poly
}

/// Лежит ли точка внутри многоугольника (плоский список вершин).
pub fn inside(poly: &[f32], p: Pt) -> bool {
    let n = poly.len() / 2;
    let mut ins = false;
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (xi, yi) = (poly[2 * i], poly[2 * i + 1]);
        let (xj, yj) = (poly[2 * j], poly[2 * j + 1]);
        if (yi > p.1) != (yj > p.1) && p.0 < (xj - xi) * (p.1 - yi) / (yj - yi) + xi {
            ins = !ins;
        }
        j = i;
    }
    ins
}

pub fn dist(a: Pt, b: Pt) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const B: Bounds = Bounds {
        x0: 0.0,
        y0: 0.0,
        x1: 1000.0,
        y1: 1000.0,
    };

    #[test]
    fn wall_blocks_path() {
        let wall = [Seg::new(500.0, 0.0, 500.0, 600.0)];
        assert!(blocked((100.0, 300.0), (900.0, 300.0), &wall));
        // Обход ниже конца стены свободен.
        assert!(!blocked((100.0, 800.0), (900.0, 800.0), &wall));
        // Вплотную к стене — не сквозь неё.
        assert!(!blocked((100.0, 300.0), (500.0, 300.0), &wall));
    }

    #[test]
    fn joint_of_two_walls_blocks() {
        // Угол из двух стен: луч точно в стык не проходит.
        let walls = [
            Seg::new(400.0, 400.0, 600.0, 400.0),
            Seg::new(400.0, 400.0, 400.0, 600.0),
        ];
        assert!(blocked((300.0, 300.0), (500.0, 500.0), &walls));
    }

    #[test]
    fn polygon_without_walls_is_scene() {
        let poly = visibility_polygon((500.0, 500.0), &[], B, None);
        assert!(inside(&poly, (10.0, 10.0)));
        assert!(inside(&poly, (990.0, 990.0)));
    }

    #[test]
    fn polygon_stops_at_wall() {
        let wall = [Seg::new(600.0, 100.0, 600.0, 900.0)];
        let poly = visibility_polygon((300.0, 500.0), &wall, B, None);
        assert!(inside(&poly, (500.0, 500.0)));
        assert!(!inside(&poly, (800.0, 500.0)));
        // За концом стены снова видно.
        assert!(inside(&poly, (650.0, 990.0)));
    }

    #[test]
    fn polygon_with_radius_is_round() {
        let poly = visibility_polygon((500.0, 500.0), &[], B, Some(100.0));
        assert!(inside(&poly, (560.0, 560.0)));
        assert!(!inside(&poly, (590.0, 590.0)));
        assert!(!inside(&poly, (700.0, 500.0)));
    }

    #[test]
    fn closed_room_hides_outside() {
        let room = [
            Seg::new(200.0, 200.0, 400.0, 200.0),
            Seg::new(400.0, 200.0, 400.0, 400.0),
            Seg::new(400.0, 400.0, 200.0, 400.0),
            Seg::new(200.0, 400.0, 200.0, 200.0),
        ];
        let poly = visibility_polygon((300.0, 300.0), &room, B, None);
        assert!(inside(&poly, (390.0, 390.0)));
        assert!(!inside(&poly, (450.0, 300.0)));
        assert!(!inside(&poly, (800.0, 800.0)));
    }
}
