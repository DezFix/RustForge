//! Создание обычной тактической сцены по сгенерированному плану.

use std::io::Cursor;

use image::{ImageFormat, Rgb, RgbImage};
use rustforge_core::dungeon::{Dungeon, Edge, MAX_ROOMS, MIN_ROOMS};
use rustforge_protocol::{
    MapImage,
    vision::{Door, Wall},
};

use super::{SceneData, Table, new_id, new_scene};

const CELL: u32 = 40;

impl Table {
    pub(super) fn generate_dungeon(
        &self,
        campaign: &str,
        id: String,
        name: &str,
        rooms: u8,
        seed: Option<u32>,
    ) -> Result<(), String> {
        let seed = seed.unwrap_or_else(|| fastrand::u32(..));
        let layout = Dungeon::generate(rooms, seed)
            .ok_or_else(|| format!("Выберите от {MIN_ROOMS} до {MAX_ROOMS} комнат."))?;
        let width = layout.cols as u32 * CELL;
        let height = layout.rows as u32 * CELL;
        let image = RgbImage::from_fn(width, height, |x, y| stone(&layout, x, y, seed));
        let mut bytes = Cursor::new(Vec::new());
        image.write_to(&mut bytes, ImageFormat::Png).map_err(|e| {
            tracing::error!("не удалось нарисовать подземелье: {e:#}");
            "Не удалось нарисовать карту подземелья.".to_owned()
        })?;

        let mut inner = self.lock();
        if !inner.campaigns.iter().any(|c| c.id == campaign) {
            return Err("Такой кампании нет.".into());
        }
        let id = inner.fresh_id(Some(id))?;
        let mut scene = new_scene(campaign, Some(id), name);
        scene.grid.size = CELL;
        scene.grid.cols = layout.cols as u32;
        scene.grid.rows = layout.rows as u32;
        scene.lighting.vision = true;
        let walls = layout
            .walls()
            .into_iter()
            .map(|(edge, length)| wall(edge, length, None))
            .chain(
                layout
                    .doors
                    .iter()
                    .map(|&edge| wall(edge, 1, Some(Door::default()))),
            )
            .collect::<Vec<_>>();
        inner
            .store
            .transaction(|store| {
                let asset = store.put_asset(bytes.get_ref(), "png")?;
                scene.map = Some(MapImage {
                    asset,
                    width,
                    height,
                });
                store.save_scene(&scene)?;
                for wall in &walls {
                    store.save_wall(&scene.id, wall)?;
                }
                Ok(())
            })
            .map_err(|e| {
                tracing::error!("не удалось сохранить подземелье: {e:#}");
                "Не удалось сохранить подземелье.".to_owned()
            })?;
        inner.scenes.push(SceneData {
            walls,
            ..SceneData::new(scene)
        });
        drop(inner);
        self.send_library();
        Ok(())
    }
}

fn wall(edge: Edge, length: usize, door: Option<Door>) -> Wall {
    let [(x1, y1), (x2, y2)] = edge.endpoints(length);
    let px = |cell| cell as f32 * CELL as f32;
    Wall {
        id: new_id(),
        x1: px(x1),
        y1: px(y1),
        x2: px(x2),
        y2: px(y2),
        blocks: Default::default(),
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
