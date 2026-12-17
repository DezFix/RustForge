//! Импорт карт Universal VTT (`.dd2vtt`, `.uvtt`, `.df2vtt`): Dungeondraft,
//! Dungeon Alchemist и другие редакторы кладут в один JSON картинку, сетку,
//! стены, двери и источники света. Координаты в файле — в клетках.

use base64::Engine;
use rustforge_protocol::vision::{Door, Light, LightDraft, Wall, WallBlocks, WallDraft};
use rustforge_protocol::{GridKind, MapImage, ServerMsg};
use serde::Deserialize;

use super::vision::{light_from, wall_from};
use super::{Outbound, Table, Visibility};

/// Больше стен и светильников из одного файла не берём.
const MAX_WALLS: usize = 5000;
const MAX_LIGHTS: usize = 500;
/// Свет без цвета в файле.
const WARM: &str = "#ffd9a0";

#[derive(Deserialize)]
struct Uvtt {
    resolution: Resolution,
    #[serde(default)]
    line_of_sight: Vec<Vec<P>>,
    #[serde(default)]
    objects_line_of_sight: Vec<Vec<P>>,
    #[serde(default)]
    portals: Vec<Portal>,
    #[serde(default)]
    lights: Vec<UvttLight>,
    image: String,
}

#[derive(Deserialize)]
struct Resolution {
    #[serde(default)]
    map_origin: P,
    map_size: P,
    pixels_per_grid: f32,
}

#[derive(Deserialize, Default, Clone, Copy)]
struct P {
    x: f32,
    y: f32,
}

#[derive(Deserialize)]
struct Portal {
    bounds: Vec<P>,
    #[serde(default = "yes")]
    closed: bool,
}

#[derive(Deserialize)]
struct UvttLight {
    position: P,
    range: f32,
    #[serde(default)]
    color: String,
}

fn yes() -> bool {
    true
}

/// Что попало на сцену из файла.
#[derive(Debug, PartialEq, Eq)]
pub struct UvttImport {
    pub walls: usize,
    pub doors: usize,
    pub lights: usize,
}

impl UvttImport {
    pub fn summary(&self) -> String {
        format!(
            "Карта импортирована: стен {}, дверей {}, источников света {}.",
            self.walls, self.doors, self.lights
        )
    }
}

impl Table {
    /// Поставить карту из файла Universal VTT на сцену: картинка, сетка, стены,
    /// двери и свет. Прежние стены и свет сцены убираются — они от другой карты.
    pub fn import_uvtt(&self, scene_id: &str, bytes: &[u8]) -> Result<UvttImport, String> {
        if self.lock().scene(scene_id).is_none() {
            return Err("Такой сцены нет.".into());
        }
        let file: Uvtt = serde_json::from_slice(bytes)
            .map_err(|_| "Это не файл Universal VTT (.dd2vtt, .uvtt).".to_owned())?;
        let r = &file.resolution;
        let ppg = r.pixels_per_grid;
        let cols = r.map_size.x.round();
        let rows = r.map_size.y.round();
        let sane = ppg.is_finite()
            && (10.0..=500.0).contains(&ppg)
            && (1.0..=300.0).contains(&cols)
            && (1.0..=300.0).contains(&rows);
        if !sane {
            return Err("В файле неверная сетка: клетка 10–500 px, до 300 клеток.".into());
        }
        let data = file.image.rsplit(',').next().unwrap_or_default();
        let picture = base64::engine::general_purpose::STANDARD
            .decode(data.trim())
            .map_err(|_| "В файле нет картинки карты.".to_owned())?;
        let unreadable = || "Не удалось прочитать картинку карты.".to_owned();
        let format = image::guess_format(&picture).map_err(|_| unreadable())?;
        let ext = match format {
            image::ImageFormat::Jpeg => "jpg",
            image::ImageFormat::WebP => "webp",
            image::ImageFormat::Png => "png",
            _ => return Err(unreadable()),
        };
        let (width, height) =
            image::ImageReader::with_format(std::io::Cursor::new(&picture), format)
                .into_dimensions()
                .map_err(|_| unreadable())?;
        let asset = self
            .put_asset(&picture, ext)
            .map_err(|e| format!("Не удалось сохранить картинку: {e}"))?;
        self.set_map(
            scene_id,
            MapImage {
                asset,
                width,
                height,
                still: None,
            },
        )?;
        let mut grid = self
            .lock()
            .scene(scene_id)
            .ok_or("Такой сцены нет.")?
            .scene
            .grid
            .clone();
        grid.kind = GridKind::Square;
        grid.size = ppg.round() as u32;
        grid.offset_x = 0.0;
        grid.offset_y = 0.0;
        grid.cols = cols as u32;
        grid.rows = rows as u32;
        let feet = grid.feet as f32;
        self.set_grid(scene_id, grid)?;

        // Из клеток файла — в пиксели картинки.
        let o = r.map_origin;
        let px = |p: P| ((p.x - o.x) * ppg, (p.y - o.y) * ppg);
        let mut walls: Vec<WallDraft> = Vec::new();
        for line in file.line_of_sight.iter().chain(&file.objects_line_of_sight) {
            for pair in line.windows(2) {
                let ((x1, y1), (x2, y2)) = (px(pair[0]), px(pair[1]));
                walls.push(WallDraft {
                    x1,
                    y1,
                    x2,
                    y2,
                    blocks: WallBlocks::default(),
                    door: None,
                });
            }
        }
        let plain = walls.len();
        for portal in &file.portals {
            let [a, b] = portal.bounds[..] else {
                continue;
            };
            let ((x1, y1), (x2, y2)) = (px(a), px(b));
            walls.push(WallDraft {
                x1,
                y1,
                x2,
                y2,
                blocks: WallBlocks::default(),
                door: Some(Door {
                    open: !portal.closed,
                    locked: false,
                    secret: false,
                }),
            });
        }
        let lights: Vec<LightDraft> = file
            .lights
            .iter()
            .take(MAX_LIGHTS)
            .map(|l| {
                let (x, y) = px(l.position);
                let dim = (l.range.max(0.0) * feet).round().min(1000.0) as u16;
                LightDraft {
                    x,
                    y,
                    bright: dim / 2,
                    dim,
                    color: light_color(&l.color),
                    flame: false,
                    disabled: false,
                    hidden: false,
                    name: None,
                }
            })
            .collect();

        let mut inner = self.lock();
        let mut out = Vec::new();
        let sd = inner.scene_mut(scene_id).ok_or("Такой сцены нет.")?;
        let old_walls: Vec<String> = sd.walls.drain(..).map(|w| w.id).collect();
        let old_lights: Vec<String> = sd.lights.drain(..).map(|l| l.id).collect();
        for id in old_walls {
            inner.persist(|s| s.delete_wall(&id));
            out.push(ServerMsg::WallRemove {
                scene_id: scene_id.into(),
                id,
            });
        }
        for id in old_lights {
            inner.persist(|s| s.delete_light(&id));
            out.push(ServerMsg::LightRemove {
                scene_id: scene_id.into(),
                id,
            });
        }
        let mut done = UvttImport {
            walls: 0,
            doors: 0,
            lights: 0,
        };
        for (i, draft) in walls.into_iter().take(MAX_WALLS).enumerate() {
            // Точки, слипшиеся в одну, и прочий мусор просто пропускаем.
            let Ok(w) = wall_from(String::new(), draft) else {
                continue;
            };
            let w = Wall {
                id: inner.fresh_id(None)?,
                ..w
            };
            if i < plain {
                done.walls += 1;
            } else {
                done.doors += 1;
            }
            inner.persist(|s| s.save_wall(scene_id, &w));
            inner
                .scene_mut(scene_id)
                .ok_or("Такой сцены нет.")?
                .walls
                .push(w.clone());
            out.push(ServerMsg::WallUpsert {
                scene_id: scene_id.into(),
                wall: w,
            });
        }
        for draft in lights {
            let Ok(l) = light_from(String::new(), draft) else {
                continue;
            };
            let l = Light {
                id: inner.fresh_id(None)?,
                ..l
            };
            done.lights += 1;
            inner.persist(|s| s.save_light(scene_id, &l));
            inner
                .scene_mut(scene_id)
                .ok_or("Такой сцены нет.")?
                .lights
                .push(l.clone());
            out.push(ServerMsg::LightUpsert {
                scene_id: scene_id.into(),
                light: l,
            });
        }
        for msg in out {
            self.send(Outbound::to(Visibility::Master, msg));
        }
        self.sync_players_locked(&mut inner, None);
        Ok(done)
    }
}

/// Цвет света из файла: `rrggbb` или `aarrggbb` без решётки.
fn light_color(raw: &str) -> String {
    let hex = raw.trim_start_matches('#');
    let rgb = if hex.len() == 8 { &hex[2..] } else { hex };
    if rgb.len() == 6 && rgb.chars().all(|c| c.is_ascii_hexdigit()) {
        format!("#{}", rgb.to_ascii_lowercase())
    } else {
        WARM.into()
    }
}

#[cfg(test)]
mod tests {
    use base64::Engine;
    use rustforge_protocol::{ClientMsg, MASTER_ID};
    use rustforge_storage::Store;
    use serde_json::json;

    use super::super::Table;

    fn png(w: u32, h: u32) -> String {
        let mut bytes = Vec::new();
        image::RgbImage::new(w, h)
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .unwrap();
        base64::engine::general_purpose::STANDARD.encode(bytes)
    }

    #[test]
    fn uvtt_file_brings_map_grid_walls_doors_and_lights() {
        let dir = tempfile::tempdir().unwrap();
        let t = Table::open(
            Store::open(dir.path()).unwrap(),
            rustforge_systems::dev::dnd5e(),
        )
        .unwrap();
        let scene = t.snapshot(MASTER_ID, None).content.scene.id;
        // Старая стена от прошлой карты уйдёт.
        t.act(
            MASTER_ID,
            ClientMsg::CreateWall {
                scene_id: scene.clone(),
                id: Some("old".into()),
                wall: rustforge_protocol::vision::WallDraft {
                    x1: 0.0,
                    y1: 0.0,
                    x2: 50.0,
                    y2: 0.0,
                    blocks: Default::default(),
                    door: None,
                },
            },
        );
        let file = json!({
            "format": 0.3,
            "resolution": {
                "map_origin": { "x": 0, "y": 0 },
                "map_size": { "x": 4, "y": 3 },
                "pixels_per_grid": 50
            },
            "line_of_sight": [[{ "x": 2, "y": 0 }, { "x": 2, "y": 1 }, { "x": 2, "y": 1 }]],
            "objects_line_of_sight": [],
            "portals": [{
                "position": { "x": 2, "y": 1.5 },
                "bounds": [{ "x": 2, "y": 1 }, { "x": 2, "y": 2 }],
                "rotation": 0, "closed": true, "freestanding": false
            }],
            "environment": { "baked_lighting": true, "ambient_light": "ffffffff" },
            "lights": [{ "position": { "x": 1, "y": 1 }, "range": 4, "intensity": 1,
                         "color": "ffff8800", "shadows": true }],
            "image": format!("data:image/png;base64,{}", png(200, 150)),
        });
        let done = t
            .import_uvtt(&scene, &serde_json::to_vec(&file).unwrap())
            .unwrap();
        // Слипшийся отрезок (2,1)–(2,1) пропущен.
        assert_eq!((done.walls, done.doors, done.lights), (1, 1, 1));

        let v = t.snapshot(MASTER_ID, None).content;
        let map = v.scene.map.unwrap();
        assert_eq!((map.width, map.height), (200, 150));
        let g = v.scene.grid;
        assert_eq!((g.size, g.cols, g.rows), (50, 4, 3));
        assert!(v.walls.iter().all(|w| w.id != "old"));
        let door = v.walls.iter().find(|w| w.door.is_some()).unwrap();
        assert_eq!(
            (door.x1, door.y1, door.x2, door.y2),
            (100.0, 50.0, 100.0, 100.0)
        );
        assert!(!door.door.unwrap().open);
        let light = &v.lights[0];
        assert_eq!(
            (light.x, light.y, light.dim, light.bright),
            (50.0, 50.0, 20, 10)
        );
        assert_eq!(light.color, "#ff8800");

        assert!(t.import_uvtt(&scene, b"{}").is_err());
        assert!(
            t.import_uvtt("nope", &serde_json::to_vec(&file).unwrap())
                .is_err()
        );
    }
}
