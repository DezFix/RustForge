//! Генератор подземелий: мастер заполняет форму во вкладке «Сцены», сервер
//! рисует план (`rustforge-dungeon`) и создаёт сцену со стенами, дверями,
//! факелами и сундуками. Сундук получает данные игровой системы.

use std::collections::HashMap;

use base64::Engine as _;
use rustforge_dungeon::{NewScene, Options};
use rustforge_protocol::settings::{DungeonArgs, DungeonPreview, RoomSpot};
use rustforge_protocol::vision::{Door, Light, Wall};
use rustforge_protocol::{MapImage, SceneObject, ServerMsg, SystemData};

use super::{Outbound, SceneData, Table, Visibility, new_id, new_scene};

type R = Result<(), String>;

fn options(args: &DungeonArgs) -> Options {
    Options {
        rooms: args.rooms,
        seed: args.seed.unwrap_or_else(|| fastrand::u32(..)),
        torches: args.torches,
        chests: args.chests,
        secrets: args.secrets,
        entrance: args.entrance as usize,
    }
}

impl Table {
    pub(super) fn dungeon(&self, args: DungeonArgs, preview: bool) -> R {
        let o = options(&args);
        if preview {
            let p = rustforge_dungeon::preview(&o)?;
            let preview = DungeonPreview {
                png: base64::engine::general_purpose::STANDARD.encode(&p.png),
                width: p.width,
                height: p.height,
                rooms: p
                    .rooms
                    .into_iter()
                    .map(|(index, x, y)| RoomSpot {
                        index: index as u32,
                        x,
                        y,
                    })
                    .collect(),
                note: p.note,
            };
            self.send(Outbound::to(
                Visibility::Master,
                ServerMsg::DungeonPreview { preview },
            ));
            return Ok(());
        }
        let name: String = args.name.trim().chars().take(60).collect();
        let name = if name.is_empty() {
            "Подземелье".to_owned()
        } else {
            name
        };
        let (campaign, container) = {
            let inner = self.lock();
            let campaign = args
                .campaign
                .clone()
                .filter(|id| inner.campaigns.iter().any(|c| &c.id == id))
                .or_else(|| inner.campaigns.first().map(|c| c.id.clone()))
                .ok_or("В мире нет кампаний.")?;
            (campaign, inner.system.empty_container())
        };
        let scene = rustforge_dungeon::scene(&name, &o, container.as_ref())?;
        self.create_dungeon(&campaign, scene)
    }

    fn create_dungeon(&self, campaign: &str, s: NewScene) -> R {
        let mut inner = self.lock();
        let mut scene = new_scene(campaign, Some(new_id()), &s.name);
        scene.grid.size = s.cell;
        scene.grid.cols = s.cols;
        scene.grid.rows = s.rows;
        scene.lighting.vision = true;
        // Открытые клетки имеют смысл только при тумане: остальное скрыто.
        scene.lighting.fog = !s.reveal.is_empty();
        let reveal: Vec<[i32; 2]> = s
            .reveal
            .iter()
            .map(|&[c, r]| [c as i32, r as i32])
            .collect();
        let walls: Vec<Wall> = s
            .walls
            .iter()
            .map(|w| Wall {
                id: new_id(),
                x1: w.x1,
                y1: w.y1,
                x2: w.x2,
                y2: w.y2,
                blocks: Default::default(),
                door: w.door.then_some(Door {
                    secret: w.secret,
                    ..Door::default()
                }),
                system: Default::default(),
            })
            .collect();
        let lights: Vec<Light> = s
            .lights
            .iter()
            .map(|l| Light {
                id: new_id(),
                x: l.x,
                y: l.y,
                bright: l.bright,
                dim: l.dim,
                color: l.color.into(),
                flame: l.flame,
                disabled: false,
                hidden: false,
                name: None,
            })
            .collect();
        let mut objects = Vec::new();
        inner
            .store
            .transaction(|store| {
                let (png, width, height) = &s.map;
                scene.map = Some(MapImage {
                    asset: store.put_asset(png, "png")?,
                    width: *width,
                    height: *height,
                    still: None,
                });
                store.save_scene(&scene)?;
                for wall in &walls {
                    store.save_wall(&scene.id, wall)?;
                }
                let mut assets = HashMap::new();
                for (key, bytes, ext) in &s.images {
                    assets.insert(*key, store.put_asset(bytes, ext)?);
                }
                for o in &s.objects {
                    let object = SceneObject {
                        id: new_id(),
                        asset: assets.get(o.image).cloned().unwrap_or_default(),
                        x: o.x,
                        y: o.y,
                        w: o.w,
                        h: o.h,
                        rotation: 0,
                        hidden: false,
                        roof: false,
                        order: 0,
                        system: SystemData(o.system.clone()),
                    };
                    store.save_object(&scene.id, &object)?;
                    objects.push(object);
                }
                for light in &lights {
                    store.save_light(&scene.id, light)?;
                }
                if !reveal.is_empty() {
                    store.save_fog(&scene.id, &reveal)?;
                }
                Ok(())
            })
            .map_err(|e| {
                tracing::error!("не удалось сохранить подземелье: {e:#}");
                "Не удалось сохранить сцену.".to_owned()
            })?;
        inner.scenes.push(SceneData {
            walls,
            lights,
            objects,
            revealed: reveal.into_iter().collect(),
            ..SceneData::new(scene)
        });
        drop(inner);
        self.send_library();
        Ok(())
    }
}
