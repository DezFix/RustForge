//! Плагин «Генератор подземелий»: мастер выбирает число комнат и код карты,
//! плагин рисует план и возвращает ядру новую сцену со стенами и дверями.
//! Одинаковый код и число комнат дают одну и ту же карту.

pub mod layout;

use std::io::Cursor;

use image::{ImageFormat, Rgb, RgbImage};
use layout::{Dungeon, Edge, MAX_ROOMS, MIN_ROOMS};
use rustforge_plugin_sdk::{Ctx, Effect, NewMap, NewScene, NewWall, Plugin, Value, export_plugin};

/// Размер клетки на доске.
const CELL: u32 = 40;

pub struct DungeonGenerator;

export_plugin!(DungeonGenerator);

impl Plugin for DungeonGenerator {
    fn command(&self, ctx: &Ctx, command: &str, args: &Value) -> Result<Vec<Effect>, String> {
        if command != "generate" {
            return Err(format!("Неизвестная команда «{command}»."));
        }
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
        let rooms = args["rooms"].as_u64().unwrap_or(6).min(255) as u8;
        let seed = args["seed"].as_u64().map(|s| s as u32).unwrap_or(ctx.seed);
        Ok(vec![Effect::CreateScene(scene(
            campaign, name, rooms, seed,
        )?)])
    }
}

/// Сцена подземелья: план, стены, двери и картинка.
pub fn scene(campaign: &str, name: &str, rooms: u8, seed: u32) -> Result<NewScene, String> {
    let layout = Dungeon::generate(rooms, seed)
        .ok_or_else(|| format!("Выберите от {MIN_ROOMS} до {MAX_ROOMS} комнат."))?;
    let width = layout.cols as u32 * CELL;
    let height = layout.rows as u32 * CELL;
    let image = RgbImage::from_fn(width, height, |x, y| stone(&layout, x, y, seed));
    let mut png = Cursor::new(Vec::new());
    image
        .write_to(&mut png, ImageFormat::Png)
        .map_err(|e| format!("Не удалось нарисовать карту: {e}"))?;
    let walls = layout
        .walls()
        .into_iter()
        .map(|(edge, length)| wall(edge, length, false))
        .chain(layout.doors.iter().map(|&edge| wall(edge, 1, true)))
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
            png: base64(png.get_ref()),
            width,
            height,
        }),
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
    }
}

fn stone(layout: &Dungeon, x: u32, y: u32, seed: u32) -> Rgb<u8> {
    let (col, row) = ((x / CELL) as usize, (y / CELL) as usize);
    let (dx, dy) = (x % CELL, y % CELL);
    let grain = ((x.wrapping_mul(17) ^ y.wrapping_mul(19) ^ seed) % 7) as u8;
    if !layout.is_floor(col, row) {
        return Rgb([22 + grain, 24 + grain, 27 + grain]);
    }
    let rim = (dx < 4 && !layout.is_floor(col.saturating_sub(1), row))
        || (dx >= CELL - 4 && !layout.is_floor(col + 1, row))
        || (dy < 4 && !layout.is_floor(col, row.saturating_sub(1)))
        || (dy >= CELL - 4 && !layout.is_floor(col, row + 1));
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

    #[test]
    fn same_code_same_scene() {
        let a = scene("c", "П", 6, 42).unwrap();
        let b = scene("c", "П", 6, 42).unwrap();
        assert_eq!(a, b);
        assert!(a.walls.iter().any(|w| w.door));
        assert!(a.map.as_ref().is_some_and(|m| m.png.starts_with("iVBOR")));
        assert!(scene("c", "П", 2, 1).is_err());
    }

    #[test]
    fn base64_matches_reference() {
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
    }
}
