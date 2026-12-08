//! Плагин «Генератор подземелий»: мастер выбирает число комнат и код карты,
//! плагин рисует план и возвращает ядру новую сцену со стенами и дверями.
//! Одинаковый код и число комнат дают одну и ту же карту.

pub mod layout;

use std::collections::BTreeSet;
use std::io::Cursor;

use image::{ImageFormat, Rgb, RgbImage};
use layout::{Dungeon, Edge, MAX_ROOMS, MIN_ROOMS};
use rustforge_plugin_sdk::{
    Ctx, Effect, NewImage, NewLight, NewMap, NewObject, NewScene, NewWall, Plugin, Preview,
    PreviewSpot, Value, export_plugin, json, serde_json,
};

/// Размер клетки на доске.
const CELL: u32 = 40;
/// Размер клетки на предпросмотре.
const PREVIEW_CELL: u32 = 12;
const TORCH_ART: &[u8] = include_bytes!("../art/torch.webp");
const CHEST_ART: &[u8] = include_bytes!("../art/chest-closed.webp");

pub struct DungeonGenerator;

export_plugin!(DungeonGenerator);

/// Что выбрал мастер в форме.
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub rooms: u8,
    pub seed: u32,
    pub torches: bool,
    pub chests: bool,
    /// Одна-две тайные комнаты за тайными дверями.
    pub secrets: bool,
    /// Номер комнаты входа.
    pub entrance: usize,
}

impl Options {
    fn from_args(ctx: &Ctx, args: &Value) -> Self {
        Self {
            rooms: args["rooms"].as_u64().unwrap_or(6).min(255) as u8,
            seed: args["seed"].as_u64().map(|s| s as u32).unwrap_or(ctx.seed),
            torches: args["torches"].as_bool().unwrap_or(true),
            chests: args["chests"].as_bool().unwrap_or(true),
            secrets: args["secrets"].as_bool().unwrap_or(false),
            entrance: args["entrance"].as_u64().unwrap_or(0) as usize,
        }
    }
}

impl Plugin for DungeonGenerator {
    fn command(&self, ctx: &Ctx, command: &str, args: &Value) -> Result<Vec<Effect>, String> {
        let options = Options::from_args(ctx, args);
        match command {
            "preview" => Ok(vec![Effect::Preview(preview(&options)?)]),
            "generate" => {
                let name = args["name"].as_str().unwrap_or("").trim();
                let name = if name.is_empty() {
                    "Подземелье"
                } else {
                    name
                };
                let campaign = args["campaign"]
                    .as_str()
                    .filter(|id| ctx.campaigns.iter().any(|c| c.id == *id))
                    .or_else(|| ctx.campaigns.first().map(|c| c.id.as_str()))
                    .ok_or("В мире нет кампаний.")?;
                Ok(vec![Effect::CreateScene(scene(
                    campaign,
                    name,
                    &options,
                    &ctx.system,
                )?)])
            }
            _ => Err(format!("Неизвестная команда «{command}».")),
        }
    }
}

/// План и расстановка: факелы у стен, сундуки в углах, вход.
pub struct Plan {
    pub layout: Dungeon,
    pub entrance: usize,
    /// Клетка факела и сторона: `true` — у верхней стены, `false` — у нижней.
    pub torches: Vec<(usize, usize, bool)>,
    pub chests: Vec<(usize, usize)>,
}

pub fn plan(o: &Options) -> Result<Plan, String> {
    let mut layout = Dungeon::generate(o.rooms, o.seed)
        .ok_or_else(|| format!("Выберите от {MIN_ROOMS} до {MAX_ROOMS} комнат."))?;
    if o.secrets {
        layout.add_secrets(1 + o.seed as usize % 2, o.seed);
    }
    let entrance = o.entrance.min(layout.rooms.len() - 1);
    let mut torches = Vec::new();
    if o.torches {
        for room in &layout.rooms {
            let [x0, y0, x1, y1] = room.rects[0];
            let (cx, _) = room.center;
            let mut sides = vec![(y0, true)];
            if y1 - y0 >= 4 || x1 - x0 >= 6 {
                sides.push((y1, false));
            }
            for (row, top) in sides {
                let outside = if top {
                    row.checked_sub(1)
                } else {
                    Some(row + 1)
                };
                let spot = [
                    cx,
                    cx.saturating_sub(1),
                    cx + 1,
                    cx.saturating_sub(2),
                    cx + 2,
                ]
                .into_iter()
                .filter(|&x| (x0..=x1).contains(&x))
                .find(|&x| outside.is_none_or(|r| !layout.is_floor(x, r)));
                if let Some(x) = spot {
                    torches.push((x, row, top));
                }
            }
        }
    }
    let mut chests = Vec::new();
    if o.chests {
        let mut rng = fastrand::Rng::with_seed(u64::from(o.seed) ^ 0xC4E5_7000);
        let lit: BTreeSet<_> = torches.iter().map(|&(x, y, _)| (x, y)).collect();
        let others: Vec<_> = (0..layout.rooms.len()).filter(|&i| i != entrance).collect();
        for (n, &i) in others.iter().enumerate() {
            let last = n + 1 == others.len();
            if !(rng.bool() || (last && chests.is_empty())) {
                continue;
            }
            let [x0, y0, x1, y1] = layout.rooms[i].rects[0];
            let corner = [(x1, y1), (x0, y1), (x1, y0), (x0, y0)]
                .into_iter()
                .find(|&(x, y)| {
                    !lit.contains(&(x, y))
                        && [
                            (x.wrapping_sub(1), y),
                            (x + 1, y),
                            (x, y.wrapping_sub(1)),
                            (x, y + 1),
                        ]
                        .into_iter()
                        .filter(|&(a, b)| layout.is_floor(a, b))
                        .count()
                            == 2
                });
            if let Some(c) = corner {
                chests.push(c);
            }
        }
    }
    if o.chests {
        // В тайной комнате всегда сундук — награда за находку.
        chests.extend(layout.secret_rooms.iter().map(|r| r.center));
    }
    Ok(Plan {
        layout,
        entrance,
        torches,
        chests,
    })
}

/// Картинка плана: камень, лестница входа; на предпросмотре ещё факелы и сундуки.
fn picture(plan: &Plan, seed: u32, cell: u32, marks: bool) -> Result<String, String> {
    let layout = &plan.layout;
    let (cx, cy) = layout.rooms[plan.entrance].center;
    let lit: BTreeSet<_> = plan
        .torches
        .iter()
        .map(|&(x, y, _)| (x as u32, y as u32))
        .collect();
    let chests: BTreeSet<_> = plan
        .chests
        .iter()
        .map(|&(x, y)| (x as u32, y as u32))
        .collect();
    let secret: BTreeSet<_> = layout
        .secret_rooms
        .iter()
        .flat_map(|r| r.cells())
        .chain(layout.secret_doors.iter().map(|e| (e.offset, e.line)))
        .map(|(x, y)| (x as u32, y as u32))
        .collect();
    let image = RgbImage::from_fn(
        layout.cols as u32 * cell,
        layout.rows as u32 * cell,
        |x, y| {
            let (col, row) = (x / cell, y / cell);
            let (dx, dy) = (x % cell, y % cell);
            // Лестница входа: светлые ступени поперёк клетки.
            if (col, row) == (cx as u32, cy as u32) {
                let step = dy * 5 / cell;
                let edge = dy * 5 % cell < cell / 5;
                let v = 120 + step as u8 * 18;
                return if edge {
                    Rgb([40, 34, 28])
                } else {
                    Rgb([v, v - 8, v - 22])
                };
            }
            if marks {
                let (mx, my) = (dx as i32 - cell as i32 / 2, dy as i32 - cell as i32 / 2);
                let r = cell as i32 / 3;
                if lit.contains(&(col, row)) && mx * mx + my * my <= r * r {
                    return Rgb([255, 168, 60]);
                }
                if chests.contains(&(col, row)) && mx.abs() <= r && my.abs() <= r * 3 / 4 {
                    return if my.abs() <= 1 {
                        Rgb([232, 197, 116])
                    } else {
                        Rgb([120, 72, 40])
                    };
                }
            }
            let Rgb([r, g, b]) = stone(layout, x, y, seed, cell);
            // На предпросмотре тайное — лиловым: его видит только мастер.
            if marks && secret.contains(&(col, row)) {
                return Rgb([r / 2 + 70, g / 2 + 30, b / 2 + 100]);
            }
            Rgb([r, g, b])
        },
    );
    let mut png = Cursor::new(Vec::new());
    image
        .write_to(&mut png, ImageFormat::Png)
        .map_err(|e| format!("Не удалось нарисовать карту: {e}"))?;
    Ok(base64(png.get_ref()))
}

/// Предпросмотр: уменьшенный план, точки комнат для выбора входа.
pub fn preview(o: &Options) -> Result<Preview, String> {
    let plan = plan(o)?;
    let (cols, rows) = (plan.layout.cols as f32, plan.layout.rows as f32);
    let spots = plan
        .layout
        .rooms
        .iter()
        .enumerate()
        .map(|(i, room)| PreviewSpot {
            field: "entrance".into(),
            value: Value::from(i),
            x: (room.center.0 as f32 + 0.5) / cols,
            y: (room.center.1 as f32 + 0.5) / rows,
            label: format!("Комната {}", i + 1),
        })
        .collect();
    Ok(Preview {
        png: picture(&plan, o.seed, PREVIEW_CELL, true)?,
        width: plan.layout.cols as u32 * PREVIEW_CELL,
        height: plan.layout.rows as u32 * PREVIEW_CELL,
        spots,
        note: format!(
            "Код карты {} · комнат {}{} · факелов {} · сундуков {} · вход — комната {}",
            o.seed,
            plan.layout.rooms.len(),
            match plan.layout.secret_rooms.len() {
                0 => String::new(),
                n => format!(" (+{n} тайн.)"),
            },
            plan.torches.len(),
            plan.chests.len(),
            plan.entrance + 1
        ),
    })
}

/// Сцена подземелья: план, стены, двери, картинка, факелы, сундуки и вход.
/// `system` — id системы мира: у D&D сундук получает добычу системы.
pub fn scene(campaign: &str, name: &str, o: &Options, system: &str) -> Result<NewScene, String> {
    let plan = plan(o)?;
    let layout = &plan.layout;
    let width = layout.cols as u32 * CELL;
    let height = layout.rows as u32 * CELL;
    let walls = layout
        .walls()
        .into_iter()
        .map(|(edge, length)| wall(edge, length, false))
        .chain(layout.doors.iter().map(|&edge| wall(edge, 1, true)))
        .chain(layout.secret_doors.iter().map(|&edge| NewWall {
            secret: true,
            ..wall(edge, 1, true)
        }))
        .collect();
    let px = |v: f32| v * CELL as f32;
    let mut images = Vec::new();
    let mut objects = Vec::new();
    let mut lights = Vec::new();
    if !plan.torches.is_empty() {
        images.push(NewImage {
            key: "torch".into(),
            data: base64(TORCH_ART),
            ext: "webp".into(),
        });
    }
    for &(x, y, top) in &plan.torches {
        let side = px(0.6);
        let edge = if top {
            px(y as f32)
        } else {
            px(y as f32 + 1.0) - side
        };
        objects.push(NewObject {
            x: px(x as f32 + 0.5) - side / 2.0,
            y: edge,
            w: side,
            h: side,
            image: "torch".into(),
            system: Default::default(),
        });
        lights.push(NewLight {
            x: px(x as f32 + 0.5),
            y: px(y as f32 + 0.5),
            bright: 20,
            dim: 40,
            color: "#ffb35c".into(),
            flame: true,
        });
    }
    let dnd = system == "dnd5e";
    if !plan.chests.is_empty() && !dnd {
        images.push(NewImage {
            key: "chest".into(),
            data: base64(CHEST_ART),
            ext: "webp".into(),
        });
    }
    for &(x, y) in &plan.chests {
        let side = px(0.8);
        let mut data = serde_json::Map::new();
        if dnd {
            // Сундук D&D 5e: добычу задаёт мастер в окне сундука.
            data.insert(
                "chest".into(),
                json!({ "name": "Сундук", "hidden": false, "locked": false, "opened": false, "loot": [] }),
            );
        }
        objects.push(NewObject {
            x: px(x as f32 + 0.5) - side / 2.0,
            y: px(y as f32 + 0.5) - side / 2.0,
            w: side,
            h: side,
            image: if dnd { String::new() } else { "chest".into() },
            system: data,
        });
    }
    let reveal = layout.rooms[plan.entrance]
        .cells()
        .into_iter()
        .map(|(x, y)| [x as u32, y as u32])
        .collect();
    Ok(NewScene {
        campaign_id: campaign.to_owned(),
        name: name.to_owned(),
        cell: CELL,
        cols: layout.cols as u32,
        rows: layout.rows as u32,
        vision: true,
        walls,
        map: Some(NewMap {
            png: picture(&plan, o.seed, CELL, false)?,
            width,
            height,
        }),
        lights,
        images,
        objects,
        reveal,
    })
}

fn wall(edge: Edge, length: usize, door: bool) -> NewWall {
    let [(x1, y1), (x2, y2)] = edge.endpoints(length);
    let px = |cell| cell as f32 * CELL as f32;
    NewWall {
        x1: px(x1),
        y1: px(y1),
        x2: px(x2),
        y2: px(y2),
        door,
        secret: false,
    }
}

fn stone(layout: &Dungeon, x: u32, y: u32, seed: u32, cell: u32) -> Rgb<u8> {
    let (col, row) = ((x / cell) as usize, (y / cell) as usize);
    let (dx, dy) = (x % cell, y % cell);
    let grain = ((x.wrapping_mul(17) ^ y.wrapping_mul(19) ^ seed) % 7) as u8;
    if !layout.is_floor(col, row) {
        return Rgb([22 + grain, 24 + grain, 27 + grain]);
    }
    let rim_w = (cell / 10).max(1);
    let open = |n| layout.opens_to((col, row), n);
    let rim = (dx < rim_w && !open((col.wrapping_sub(1), row)))
        || (dx >= cell - rim_w && !open((col + 1, row)))
        || (dy < rim_w && !open((col, row.wrapping_sub(1))))
        || (dy >= cell - rim_w && !open((col, row + 1)));
    if rim {
        return Rgb([77 + grain, 71 + grain, 62 + grain]);
    }
    let tone = (((col as u32 * 23) ^ (row as u32 * 37) ^ seed) % 24) as u8;
    let mortar = u8::from(dx == 0 || dy == 0) * 14;
    let shade = tone + grain;
    Rgb([
        143 + shade - mortar,
        131 + shade - mortar,
        111 + shade - mortar,
    ])
}

/// Base64 без внешних зависимостей (стандартный алфавит, с `=`).
pub fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(seed: u32) -> Options {
        Options {
            rooms: 6,
            seed,
            torches: true,
            chests: true,
            secrets: false,
            entrance: 2,
        }
    }

    #[test]
    fn same_code_same_scene() {
        let a = scene("c", "П", &options(42), "dnd5e").unwrap();
        let b = scene("c", "П", &options(42), "dnd5e").unwrap();
        assert_eq!(a, b);
        assert!(a.walls.iter().any(|w| w.door));
        assert!(a.map.as_ref().is_some_and(|m| m.png.starts_with("iVBOR")));
        let bad = Options {
            rooms: 2,
            ..options(1)
        };
        assert!(scene("c", "П", &bad, "dnd5e").is_err());
    }

    #[test]
    fn torches_chests_and_entrance_follow_the_options() {
        let o = options(7);
        let plan = plan(&o).unwrap();
        let s = scene("c", "П", &o, "dnd5e").unwrap();
        // Каждый факел — свет и картинка; сундуки D&D — данные системы без картинки.
        assert!(!plan.torches.is_empty() && !plan.chests.is_empty());
        assert_eq!(s.lights.len(), plan.torches.len());
        assert!(s.lights.iter().all(|l| l.flame));
        let chests: Vec<_> = s
            .objects
            .iter()
            .filter(|o| o.system.contains_key("chest"))
            .collect();
        assert_eq!(chests.len(), plan.chests.len());
        assert!(chests.iter().all(|c| c.image.is_empty()));
        // Сундуков нет в комнате входа; вход открыт от тумана.
        let entrance = plan.layout.rooms[2].cells();
        assert!(plan.chests.iter().all(|c| !entrance.contains(c)));
        assert_eq!(s.reveal.len(), entrance.len());
        // Без факелов и сундуков — только план; в другой системе сундук — картинка.
        let bare = scene(
            "c",
            "П",
            &Options {
                torches: false,
                chests: false,
                ..o.clone()
            },
            "dnd5e",
        )
        .unwrap();
        assert!(bare.lights.is_empty() && bare.objects.is_empty() && bare.images.is_empty());
        let d6 = scene("c", "П", &o, "simple-d6").unwrap();
        assert!(
            d6.objects
                .iter()
                .any(|o| o.image == "chest" && o.system.is_empty())
        );
        // Предпросмотр: точка на каждую комнату, поле «entrance».
        let p = preview(&o).unwrap();
        assert_eq!(p.spots.len(), 6);
        assert!(
            p.spots
                .iter()
                .all(|s| s.field == "entrance" && (0.0..=1.0).contains(&s.x))
        );
        assert!(p.png.starts_with("iVBOR") && p.width < 500);
        // Другой код — другой вариант.
        assert_ne!(preview(&options(8)).unwrap().png, p.png);
    }

    #[test]
    fn secret_rooms_get_secret_doors_and_chests() {
        let o = Options {
            secrets: true,
            ..options(5)
        };
        let plan = plan(&o).unwrap();
        let s = scene("c", "П", &o, "dnd5e").unwrap();
        let secret = plan.layout.secret_rooms.len();
        assert!((1..=2).contains(&secret));
        assert_eq!(s.walls.iter().filter(|w| w.secret).count(), secret);
        assert!(s.walls.iter().filter(|w| w.secret).all(|w| w.door));
        for room in &plan.layout.secret_rooms {
            assert!(plan.chests.contains(&room.center));
        }
        // Вход выбирают только среди обычных комнат.
        assert_eq!(preview(&o).unwrap().spots.len(), 6);
    }

    #[test]
    fn base64_matches_reference() {
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
    }
}
