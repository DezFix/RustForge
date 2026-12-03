//! Туман войны, стены и двери, свет, зрение токенов.
//!
//! Мастер правит стены, свет и туман; игрокам сервер сам считает, что они
//! видят, и присылает только это. После каждого намерения [`Table::sync_players`]
//! сравнивает новый вид активной сцены с тем, что игроки уже получили, и
//! рассылает разницу: токены появляются и исчезают, туман и свет обновляются.
//!
//! Зрение у группы общее: игрок видит то, что видит любой токен игроков.

use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};

use rustforge_core::vision::{self as geo, Bounds, Pt, Seg};
use rustforge_protocol::vision::{
    Eye, Light, LightDraft, Lighting, LitArea, VisionView, Wall, WallBlocks, WallDraft,
};
use rustforge_protocol::{ClientMsg, Grid, GridKind, SceneContent, SceneObject, ServerMsg, Token};

use super::{Inner, Outbound, SceneData, Table, Visibility, combat};

type R = Result<(), String>;

const SQRT3: f32 = 1.732_050_8;
/// Сколько клеток тумана можно прислать за раз.
const MAX_FOG_CELLS: usize = 100_000;
/// Самый дальний свет и тёмное зрение, футы.
const MAX_RANGE_FT: u16 = 1000;
/// Префикс имени картинки карты под туманом (для игроков).
pub const FOG_MAP_PREFIX: &str = "fog.";

impl Table {
    pub(super) fn vision_act(&self, msg: ClientMsg) -> R {
        match msg {
            ClientMsg::CreateWall { scene_id, id, wall } => {
                let w = wall_from(String::new(), wall)?;
                let mut inner = self.lock();
                let id = inner.fresh_id(id)?;
                let w = Wall { id, ..w };
                let sd = inner.scene_mut(&scene_id).ok_or("Такой сцены нет.")?;
                sd.walls.push(w.clone());
                inner.persist(|s| s.save_wall(&scene_id, &w));
                drop(inner);
                self.to_master(ServerMsg::WallUpsert { scene_id, wall: w });
                Ok(())
            }
            ClientMsg::UpdateWall { id, wall } => {
                let w = wall_from(id.clone(), wall)?;
                let mut inner = self.lock();
                let sd = inner
                    .scenes
                    .iter_mut()
                    .find(|s| s.walls.iter().any(|x| x.id == id))
                    .ok_or("Такой стены нет.")?;
                *sd.walls.iter_mut().find(|x| x.id == id).unwrap() = w.clone();
                let scene_id = sd.scene.id.clone();
                inner.persist(|s| s.save_wall(&scene_id, &w));
                drop(inner);
                self.to_master(ServerMsg::WallUpsert { scene_id, wall: w });
                Ok(())
            }
            ClientMsg::DeleteWall { id } => {
                let mut inner = self.lock();
                let sd = inner
                    .scenes
                    .iter_mut()
                    .find(|s| s.walls.iter().any(|x| x.id == id))
                    .ok_or("Такой стены нет.")?;
                sd.walls.retain(|x| x.id != id);
                let scene_id = sd.scene.id.clone();
                inner.persist(|s| s.delete_wall(&id));
                drop(inner);
                self.to_master(ServerMsg::WallRemove { scene_id, id });
                Ok(())
            }
            ClientMsg::CreateLight {
                scene_id,
                id,
                light,
            } => {
                let l = light_from(String::new(), light)?;
                let mut inner = self.lock();
                let id = inner.fresh_id(id)?;
                let l = Light { id, ..l };
                let sd = inner.scene_mut(&scene_id).ok_or("Такой сцены нет.")?;
                sd.lights.push(l.clone());
                inner.persist(|s| s.save_light(&scene_id, &l));
                drop(inner);
                self.to_master(ServerMsg::LightUpsert { scene_id, light: l });
                Ok(())
            }
            ClientMsg::UpdateLight { id, light } => {
                let l = light_from(id.clone(), light)?;
                let mut inner = self.lock();
                let sd = inner
                    .scenes
                    .iter_mut()
                    .find(|s| s.lights.iter().any(|x| x.id == id))
                    .ok_or("Такого света нет.")?;
                *sd.lights.iter_mut().find(|x| x.id == id).unwrap() = l.clone();
                let scene_id = sd.scene.id.clone();
                inner.persist(|s| s.save_light(&scene_id, &l));
                drop(inner);
                self.to_master(ServerMsg::LightUpsert { scene_id, light: l });
                Ok(())
            }
            ClientMsg::DeleteLight { id } => {
                let mut inner = self.lock();
                let sd = inner
                    .scenes
                    .iter_mut()
                    .find(|s| s.lights.iter().any(|x| x.id == id))
                    .ok_or("Такого света нет.")?;
                sd.lights.retain(|x| x.id != id);
                let scene_id = sd.scene.id.clone();
                inner.persist(|s| s.delete_light(&id));
                drop(inner);
                self.to_master(ServerMsg::LightRemove { scene_id, id });
                Ok(())
            }
            ClientMsg::SetLighting { scene_id, lighting } => {
                if !lighting.darkness.is_finite() {
                    return Err("Неверная тьма сцены.".into());
                }
                let lighting = Lighting {
                    darkness: lighting.darkness.clamp(0.0, 1.0),
                    ..lighting
                };
                self.edit_scene(&scene_id, |s| {
                    s.lighting = lighting;
                    Ok(())
                })
            }
            ClientMsg::Fog {
                scene_id,
                cells,
                reveal,
            } => {
                if cells.len() > MAX_FOG_CELLS {
                    return Err("Слишком много клеток за раз.".into());
                }
                self.edit_fog(&scene_id, |sd| {
                    let (cols, rows) = (sd.scene.grid.cols as i32, sd.scene.grid.rows as i32);
                    for c in cells {
                        if !(0..cols).contains(&c[0]) || !(0..rows).contains(&c[1]) {
                            continue;
                        }
                        if reveal {
                            sd.revealed.insert(c);
                        } else {
                            sd.revealed.remove(&c);
                        }
                    }
                })
            }
            ClientMsg::FogAll { scene_id, reveal } => self.edit_fog(&scene_id, |sd| {
                sd.revealed.clear();
                if reveal {
                    for col in 0..sd.scene.grid.cols as i32 {
                        for row in 0..sd.scene.grid.rows as i32 {
                            sd.revealed.insert([col, row]);
                        }
                    }
                }
            }),
            _ => Ok(()),
        }
    }

    fn edit_fog(&self, scene_id: &str, f: impl FnOnce(&mut SceneData)) -> R {
        let mut inner = self.lock();
        let sd = inner.scene_mut(scene_id).ok_or("Такой сцены нет.")?;
        f(sd);
        let cells = sd.fog_cells();
        inner.persist(|s| s.save_fog(scene_id, &cells));
        // Мастеру туман уходит вместе с видом сцены (см. `sync_players`).
        Ok(())
    }

    fn to_master(&self, msg: ServerMsg) {
        self.send(Outbound::to(Visibility::Master, msg));
    }

    /// Разослать игрокам разницу между тем, что они видят, и тем, что уже получили;
    /// мастеру — изменившийся туман и зрение на сценах.
    pub(super) fn sync_players(&self) {
        let mut inner = self.lock();
        let mut out = Vec::new();

        // Мастеру: вид каждой сцены, если что-то в нём поменялось.
        for si in 0..inner.scenes.len() {
            let sd = &inner.scenes[si];
            let key = vision_key(sd, &inner);
            if inner.scenes[si].vision_key == Some(key) {
                continue;
            }
            let vision = inner.vision(&inner.scenes[si], true);
            let sd = &mut inner.scenes[si];
            sd.vision_key = Some(key);
            out.push(Outbound::to(
                Visibility::Master,
                ServerMsg::Vision {
                    scene_id: sd.scene.id.clone(),
                    vision,
                },
            ));
        }

        // Игрокам: активная сцена и бой на ней.
        let now = inner.content_for(inner.active_scene(), false);
        let before = std::mem::replace(&mut inner.shown, now.clone());
        let combat = inner.combat_view(false);
        if combat != inner.shown_combat {
            inner.shown_combat = combat.clone();
            out.push(Outbound::to(
                Visibility::Players,
                ServerMsg::Combat { combat },
            ));
        }
        drop(inner);
        let scene_id = now.scene.id.clone();
        if before.scene.id != scene_id {
            out.push(Outbound::to(
                Visibility::Players,
                ServerMsg::SceneSwitch {
                    content: Box::new(now),
                },
            ));
        } else {
            if before.scene != now.scene {
                out.push(Outbound::to(
                    Visibility::Players,
                    ServerMsg::Scene {
                        scene: now.scene.clone(),
                    },
                ));
            }
            diff(
                &before.tokens,
                &now.tokens,
                |t| &t.id,
                |token| ServerMsg::TokenUpsert {
                    scene_id: scene_id.clone(),
                    token,
                },
                |id| ServerMsg::TokenRemove {
                    scene_id: scene_id.clone(),
                    id,
                },
                &mut out,
            );
            diff(
                &before.objects,
                &now.objects,
                |o| &o.id,
                |object| ServerMsg::ObjectUpsert {
                    scene_id: scene_id.clone(),
                    object,
                },
                |id| ServerMsg::ObjectRemove {
                    scene_id: scene_id.clone(),
                    id,
                },
                &mut out,
            );
            if before.vision != now.vision {
                out.push(Outbound::to(
                    Visibility::Players,
                    ServerMsg::Vision {
                        scene_id: scene_id.clone(),
                        vision: now.vision,
                    },
                ));
            }
        }
        for o in out {
            self.send(o);
        }
    }

    /// Мешают ли стены игроку провести токен из клетки в клетку.
    pub(super) fn wall_in_way(&self, token: &Token, col: i32, row: i32) -> bool {
        let inner = self.lock();
        let Some(si) = inner
            .scenes
            .iter()
            .position(|s| s.tokens.iter().any(|t| t.id == token.id))
        else {
            return false;
        };
        let sd = &inner.scenes[si];
        let g = &sd.scene.grid;
        let a = cell_center(g, token.col, token.row, token.size);
        let b = cell_center(g, col, row, token.size);
        let walls = segs(&sd.walls, |b| b.movement);
        geo::blocked(a, b, &walls)
    }

    /// Карта под туманом для игроков: закрытые клетки залиты чёрным.
    /// `name` — имя из [`fog_asset`]; `None`, если оно устарело.
    pub fn fog_map(&self, name: &str) -> Option<Vec<u8>> {
        let rest = name.strip_prefix(FOG_MAP_PREFIX)?;
        let (scene_id, _) = rest.split_once('.')?;
        let inner = self.lock();
        let sd = inner.scene(scene_id)?;
        if sd.scene.id != inner.active || fog_asset(sd).as_deref() != Some(name) {
            return None;
        }
        if let Some((n, bytes)) = &*sd.fog_cache.lock().unwrap_or_else(|e| e.into_inner())
            && n == name
        {
            return Some(bytes.clone());
        }
        let path = inner.store.asset_path(&sd.scene.map.as_ref()?.asset)?;
        let grid = sd.scene.grid.clone();
        let revealed = sd.revealed.clone();
        let cache = sd.fog_cache.clone();
        drop(inner);
        let bytes = render_fog_map(&path, &grid, &revealed)?;
        *cache.lock().unwrap_or_else(|e| e.into_inner()) = Some((name.to_owned(), bytes.clone()));
        Some(bytes)
    }
}

/// Разница списков: новые и изменившиеся — `upsert`, пропавшие — `remove` (игрокам).
fn diff<T: PartialEq + Clone>(
    before: &[T],
    now: &[T],
    id: impl Fn(&T) -> &String,
    upsert: impl Fn(T) -> ServerMsg,
    remove: impl Fn(String) -> ServerMsg,
    out: &mut Vec<Outbound>,
) {
    for x in now {
        if !before.iter().any(|b| b == x) {
            out.push(Outbound::to(Visibility::Players, upsert(x.clone())));
        }
    }
    for b in before {
        if !now.iter().any(|x| id(x) == id(b)) {
            out.push(Outbound::to(Visibility::Players, remove(id(b).clone())));
        }
    }
}

impl Inner {
    /// Содержимое сцены глазами мастера (всё) или игроков (что видно).
    pub(super) fn content_for(&self, sd: &SceneData, is_master: bool) -> SceneContent {
        if is_master {
            return SceneContent {
                scene: sd.scene.clone(),
                tokens: sd.tokens.clone(),
                objects: sd.objects.clone(),
                walls: sd.walls.clone(),
                lights: sd.lights.clone(),
                vision: self.vision(sd, true),
            };
        }
        let view = View::new(sd, self);
        let mut scene = sd.scene.clone();
        if let (Some(map), Some(name)) = (scene.map.as_mut(), fog_asset(sd)) {
            map.asset = name;
        }
        SceneContent {
            scene,
            tokens: sd
                .tokens
                .iter()
                .filter(|t| view.sees_token(t))
                .cloned()
                .map(combat::mask_token)
                .collect(),
            objects: sd
                .objects
                .iter()
                .filter(|o| view.sees_object(o))
                .cloned()
                .collect(),
            walls: Vec::new(),
            lights: Vec::new(),
            vision: view.vision(false),
        }
    }

    /// Видят ли игроки токен (он на активной сцене, не скрыт, не под туманом, в зрении).
    pub(super) fn player_sees(&self, id: &str) -> bool {
        let sd = self.active_scene();
        sd.tokens
            .iter()
            .find(|t| t.id == id)
            .is_some_and(|t| View::new(sd, self).sees_token(t))
    }

    fn vision(&self, sd: &SceneData, is_master: bool) -> VisionView {
        View::new(sd, self).vision(is_master)
    }

    /// Тёмное зрение токена, футы: своё или героя.
    fn darkvision(&self, t: &Token) -> u16 {
        let own = t.vision.map_or(0, |v| v.darkvision);
        let hero = t
            .character
            .as_ref()
            .and_then(|h| self.characters.iter().find(|c| &c.id == h))
            .map_or(0, |c| c.derived.darkvision);
        own.max(hero)
    }
}

impl SceneData {
    /// Открытые клетки по порядку (для хранения и отправки).
    pub(super) fn fog_cells(&self) -> Vec<[i32; 2]> {
        let mut cells: Vec<_> = self.revealed.iter().copied().collect();
        cells.sort_unstable();
        cells
    }
}

/// Имя картинки карты под туманом; меняется вместе с открытыми клетками.
fn fog_asset(sd: &SceneData) -> Option<String> {
    let map = sd.scene.map.as_ref()?;
    if !sd.scene.lighting.fog {
        return None;
    }
    let mut h = DefaultHasher::new();
    map.asset.hash(&mut h);
    serde_json::to_string(&sd.scene.grid)
        .unwrap_or_default()
        .hash(&mut h);
    sd.fog_cells().hash(&mut h);
    Some(format!(
        "{FOG_MAP_PREFIX}{}.{:016x}.jpg",
        sd.scene.id,
        h.finish()
    ))
}

/// Отпечаток всего, от чего зависит вид сцены у мастера.
fn vision_key(sd: &SceneData, inner: &Inner) -> u64 {
    let mut h = DefaultHasher::new();
    let eyes: Vec<_> = sd
        .tokens
        .iter()
        .map(|t| {
            (
                &t.id,
                t.col,
                t.row,
                t.size,
                &t.owner,
                t.hidden,
                t.vision,
                inner.darkvision(t),
            )
        })
        .collect();
    let json = serde_json::to_string(&(
        &sd.scene.grid,
        &sd.scene.lighting,
        &sd.scene.map,
        &sd.walls,
        &sd.lights,
        eyes,
    ))
    .unwrap_or_default();
    json.hash(&mut h);
    sd.fog_cells().hash(&mut h);
    h.finish()
}

/// Всё, что нужно, чтобы решить, что видят игроки на сцене.
struct View<'a> {
    sd: &'a SceneData,
    lighting: Lighting,
    sight_walls: Vec<Seg>,
    light_walls: Vec<Seg>,
    bounds: Bounds,
    /// Глаза: точка и тёмное зрение в пикселях.
    eyes: Vec<(Pt, f32)>,
    /// Свет: точка, яркий и внешний радиус в пикселях, цвет.
    lights: Vec<(Pt, f32, f32, String)>,
}

impl<'a> View<'a> {
    fn new(sd: &'a SceneData, inner: &Inner) -> Self {
        let g = &sd.scene.grid;
        let px = g.size as f32 / g.feet.max(1) as f32;
        let (w, h) = extent(g);
        let (w, h) = match &sd.scene.map {
            Some(m) => (w.max(m.width as f32), h.max(m.height as f32)),
            None => (w, h),
        };
        let eyes = sd
            .tokens
            .iter()
            .filter(|t| !t.hidden && t.owner.is_some())
            .map(|t| {
                (
                    cell_center(g, t.col, t.row, t.size),
                    f32::from(inner.darkvision(t)) * px,
                )
            })
            .collect();
        let mut lights: Vec<_> = sd
            .lights
            .iter()
            .map(|l| {
                (
                    (l.x, l.y),
                    f32::from(l.bright) * px,
                    f32::from(l.bright.max(l.dim)) * px,
                    l.color.clone(),
                )
            })
            .collect();
        for t in sd.tokens.iter().filter(|t| !t.hidden) {
            if let Some(v) = t.vision.filter(|v| v.bright.max(v.dim) > 0) {
                lights.push((
                    cell_center(g, t.col, t.row, t.size),
                    f32::from(v.bright) * px,
                    f32::from(v.bright.max(v.dim)) * px,
                    "#ffcf7a".into(),
                ));
            }
        }
        Self {
            sd,
            lighting: sd.scene.lighting,
            sight_walls: segs(&sd.walls, |b| b.sight),
            light_walls: segs(&sd.walls, |b| b.light),
            bounds: Bounds {
                x0: 0.0,
                y0: 0.0,
                x1: w,
                y1: h,
            },
            eyes,
            lights,
        }
    }

    fn revealed(&self, col: i32, row: i32) -> bool {
        self.sd.revealed.contains(&[col, row])
    }

    /// Не под туманом ли хоть одна клетка токена.
    fn fog_ok(&self, t: &Token) -> bool {
        if !self.lighting.fog {
            return true;
        }
        let n = match self.sd.scene.grid.kind {
            GridKind::Square | GridKind::None => i32::from(t.size.max(1)),
            _ => 1,
        };
        (0..n).any(|dc| (0..n).any(|dr| self.revealed(t.col + dc, t.row + dr)))
    }

    fn lit(&self, q: Pt) -> bool {
        self.lights
            .iter()
            .any(|(p, _, r, _)| geo::dist(*p, q) <= *r && !geo::blocked(*p, q, &self.light_walls))
    }

    /// Видит ли точку хоть один токен игроков.
    fn seen(&self, q: Pt) -> bool {
        if !self.lighting.vision {
            return true;
        }
        let dark = self.lighting.is_dark();
        let mut lit = None;
        self.eyes.iter().any(|(e, dv)| {
            if geo::blocked(*e, q, &self.sight_walls) {
                return false;
            }
            if !dark || geo::dist(*e, q) <= *dv {
                return true;
            }
            *lit.get_or_insert_with(|| self.lit(q))
        })
    }

    fn sees_token(&self, t: &Token) -> bool {
        if t.hidden {
            return false;
        }
        // Свои токены группа видит всегда.
        if t.owner.is_some() {
            return true;
        }
        if !self.fog_ok(t) {
            return false;
        }
        let g = &self.sd.scene.grid;
        let c = cell_center(g, t.col, t.row, t.size);
        let r = g.size as f32 * f32::from(t.size) * 0.35;
        [(0.0, 0.0), (-r, -r), (r, -r), (-r, r), (r, r)]
            .iter()
            .any(|(dx, dy)| self.seen((c.0 + dx, c.1 + dy)))
    }

    fn sees_object(&self, o: &SceneObject) -> bool {
        if !self.lighting.fog {
            return true;
        }
        let (col, row) = cell_at(&self.sd.scene.grid, (o.x + o.w / 2.0, o.y + o.h / 2.0));
        self.revealed(col, row)
    }

    fn vision(&self, is_master: bool) -> VisionView {
        let fog = self.lighting.fog;
        let g = &self.sd.scene.grid;
        let lights = self
            .lights
            .iter()
            .filter(|(p, ..)| {
                if is_master || !fog {
                    return true;
                }
                let (col, row) = cell_at(g, *p);
                self.revealed(col, row)
            })
            .map(|(p, bright, outer, color)| LitArea {
                x: p.0,
                y: p.1,
                bright: *bright,
                dim: *outer,
                color: color.clone(),
                poly: geo::visibility_polygon(*p, &self.light_walls, self.bounds, Some(*outer)),
            })
            .collect();
        let eyes = if self.lighting.vision {
            self.eyes
                .iter()
                .map(|(p, dv)| Eye {
                    x: p.0,
                    y: p.1,
                    darkvision: *dv,
                    poly: geo::visibility_polygon(*p, &self.sight_walls, self.bounds, None),
                })
                .collect()
        } else {
            Vec::new()
        };
        VisionView {
            revealed: if fog || is_master {
                self.sd.fog_cells()
            } else {
                Vec::new()
            },
            eyes,
            lights,
        }
    }
}

/// Отрезки стен, которые сейчас задерживают то, что выбирает `what`.
fn segs(walls: &[Wall], what: impl Fn(&WallBlocks) -> bool) -> Vec<Seg> {
    walls
        .iter()
        .filter(|w| w.active().is_some_and(|b| what(&b)))
        .map(|w| Seg::new(w.x1, w.y1, w.x2, w.y2))
        .collect()
}

fn wall_from(id: String, d: WallDraft) -> Result<Wall, String> {
    let ok = [d.x1, d.y1, d.x2, d.y2]
        .iter()
        .all(|v| v.is_finite() && v.abs() < 100_000.0);
    if !ok || (d.x1 - d.x2).hypot(d.y1 - d.y2) < 1.0 {
        return Err("Неверная стена.".into());
    }
    Ok(Wall {
        id,
        x1: d.x1,
        y1: d.y1,
        x2: d.x2,
        y2: d.y2,
        blocks: d.blocks,
        door: d.door,
    })
}

fn light_from(id: String, d: LightDraft) -> Result<Light, String> {
    let ok = [d.x, d.y]
        .iter()
        .all(|v| v.is_finite() && v.abs() < 100_000.0);
    if !ok || d.bright > MAX_RANGE_FT || d.dim > MAX_RANGE_FT {
        return Err("Неверный источник света.".into());
    }
    let hex = d.color.len() == 7
        && d.color.starts_with('#')
        && d.color[1..].chars().all(|c| c.is_ascii_hexdigit());
    if !hex {
        return Err("Цвет должен быть в виде #rrggbb.".into());
    }
    Ok(Light {
        id,
        x: d.x,
        y: d.y,
        bright: d.bright,
        dim: d.dim,
        color: d.color,
    })
}

// ---------------------------------------------------------------------------
// Сетка (зеркало web/src/lib/table/grid.ts)
// ---------------------------------------------------------------------------

/// Центр клетки; у больших токенов на квадрате — центр квадрата size×size.
pub(super) fn cell_center(g: &Grid, col: i32, row: i32, size: u8) -> Pt {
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
pub(super) fn cell_at(g: &Grid, p: Pt) -> (i32, i32) {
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
fn extent(g: &Grid) -> (f32, f32) {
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

/// Карта, где всё закрытое туманом залито чёрным (JPEG).
fn render_fog_map(
    path: &std::path::Path,
    grid: &Grid,
    revealed: &HashSet<[i32; 2]>,
) -> Option<Vec<u8>> {
    let mut img = image::open(path).ok()?.into_rgb8();
    let (w, h) = img.dimensions();
    for y in 0..h {
        for x in 0..w {
            let (col, row) = cell_at(grid, (x as f32 + 0.5, y as f32 + 0.5));
            if !revealed.contains(&[col, row]) {
                img.put_pixel(x, y, image::Rgb([0, 0, 0]));
            }
        }
    }
    let mut out = Vec::new();
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85);
    img.write_with_encoder(enc).ok()?;
    Some(out)
}
