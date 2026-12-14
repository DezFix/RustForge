//! Стены заклинаний (SRD 5.2.1): «Стена огня», «Стена силы», «Каменная
//! стена», «Клинковый барьер»… Пока держится концентрация, на сцене стоят
//! настоящие стены: они задерживают движение и обзор, как стены мастера.
//! Урон при появлении и входе — зона заклинания ([`super::zones`]).
use super::*;
use rustforge_protocol::vision::{Wall, WallBlocks};

/// Ключ в данных стены: чья она и от какого заклинания.
const KEY: &str = "spellWall";

#[derive(serde::Serialize, serde::Deserialize)]
struct Owner {
    caster: String,
    spell: String,
}

/// Поставить стены по области заклинания: линия — отрезок, кольцо и
/// сфера — многоугольник, куб — квадрат. Прежние стены заклинателя уходят.
pub(super) fn raise(
    w: &World,
    edits: &mut Changes,
    si: usize,
    caster: &Token,
    spell: &str,
    area: &PlacedArea,
    stop: crate::magic::WallStop,
) {
    remove_own(w, edits, si, &caster.id);
    let grid = &w.scenes[si].scene.grid;
    let px = grid.size as f32 / grid.feet.max(1) as f32;
    let len = f32::from(area.feet) * px;
    let mut centers = vec![(area.x, area.y)];
    centers.extend(area.more.iter().flatten().map(|&[x, y]| (x, y)));
    let mut lines = Vec::new();
    for (cx, cy) in centers {
        match area.shape {
            AreaShape::Line => {
                let (vx, vy) = (area.tx - area.x, area.ty - area.y);
                let n = vx.hypot(vy).max(0.001);
                lines.push((cx, cy, cx + vx / n * len, cy + vy / n * len));
            }
            AreaShape::Cube => {
                let h = len / 2.0;
                let p = [(-h, -h), (h, -h), (h, h), (-h, h)];
                for i in 0..4 {
                    let (a, b) = (p[i], p[(i + 1) % 4]);
                    lines.push((cx + a.0, cy + a.1, cx + b.0, cy + b.1));
                }
            }
            AreaShape::Cone => {}
            _ => {
                const SIDES: usize = 16;
                let at = |i: usize| {
                    let t = i as f32 / SIDES as f32 * std::f32::consts::TAU;
                    (cx + len * t.cos(), cy + len * t.sin())
                };
                for i in 0..SIDES {
                    let (a, b) = (at(i), at(i + 1));
                    lines.push((a.0, a.1, b.0, b.1));
                }
            }
        }
    }
    let owner = Owner {
        caster: caster.id.clone(),
        spell: spell.to_owned(),
    };
    for (i, (x1, y1, x2, y2)) in lines.into_iter().enumerate() {
        let mut wall = Wall {
            id: format!("spell-wall-{}-{i}", caster.id),
            x1,
            y1,
            x2,
            y2,
            blocks: WallBlocks {
                movement: stop.movement,
                sight: stop.sight,
                light: stop.sight,
                sound: false,
            },
            door: None,
            system: Default::default(),
        };
        wall.system.set(KEY, Some(&owner));
        edits.added_walls.push((si, wall));
    }
}

fn remove_own(w: &World, edits: &mut Changes, si: usize, caster: &str) {
    for wall in &w.scenes[si].walls {
        if wall
            .system
            .get::<Owner>(KEY)
            .is_some_and(|o| o.caster == caster)
            && !edits.removed_walls.iter().any(|(_, id)| *id == wall.id)
        {
            edits.removed_walls.push((si, wall.id.clone()));
        }
    }
}

/// Концентрация кончилась — стены исчезают.
pub(super) fn sweep(w: &World, edits: &mut Changes) {
    for si in 0..w.scenes.len() {
        let gone: Vec<String> = w.scenes[si]
            .walls
            .iter()
            .filter_map(|wall| {
                let o: Owner = wall.system.get(KEY)?;
                let ti = w.scenes[si].tokens.iter().position(|t| t.id == o.caster);
                let alive = ti.is_some_and(|ti| {
                    edits
                        .tokens
                        .get(&(si, ti))
                        .unwrap_or(&w.scenes[si].tokens[ti])
                        .concentration
                        .as_ref()
                        .is_some_and(|c| c.spell == o.spell)
                });
                let fresh = edits.added_walls.iter().any(|(_, x)| x.id == wall.id);
                (!alive && !fresh).then(|| wall.id.clone())
            })
            .collect();
        for id in gone {
            if !edits.removed_walls.iter().any(|(_, x)| *x == id) {
                edits.removed_walls.push((si, id));
            }
        }
    }
}
