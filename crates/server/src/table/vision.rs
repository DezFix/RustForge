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
    Door, Eye, Light, LightDraft, Lighting, LitArea, VisionView, Wall, WallBlocks, WallDraft,
};
use rustforge_protocol::{
    ClientMsg, Grid, GridKind, MASTER_ID, SceneContent, SceneObject, ServerMsg, Token,
};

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
    pub(super) fn toggle_door(&self, actor: &str, id: &str) -> R {
        let mut inner = self.lock();
        let (si, wi) = inner
            .scenes
            .iter()
            .enumerate()
            .find_map(|(si, sd)| {
                if actor != MASTER_ID && sd.scene.id != inner.active {
                    return None;
                }
                sd.walls
                    .iter()
                    .position(|wall| wall.id == id && wall.door.is_some())
                    .map(|wi| (si, wi))
            })
            .ok_or("Дверь недоступна.")?;
        let sd = &inner.scenes[si];
        let mut wall = sd.walls[wi].clone();
        if actor != MASTER_ID && !View::new(sd, &inner).sees_door(&wall) {
            return Err("Дверь недоступна.".into());
        }
        let door = wall.door.as_mut().expect("checked door");
        if door.locked && actor != MASTER_ID {
            return Err("Дверь заперта.".into());
        }
        door.open = !door.open;
        let scene_id = sd.scene.id.clone();
        inner
            .store
            .save_wall(&scene_id, &wall)
            .map_err(|e| e.to_string())?;
        inner.scenes[si].walls[wi] = wall.clone();
        self.to_master(ServerMsg::WallUpsert { scene_id, wall });
        Ok(())
    }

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
        self.sync_players_locked(&mut self.lock(), None);
    }

    pub(super) fn sync_players_locked(&self, inner: &mut Inner, walk: Option<(&str, &[[i32; 2]])>) {
        let mut out = Vec::new();

        // Мастеру: вид каждой сцены, если что-то в нём поменялось.
        for si in 0..inner.scenes.len() {
            let sd = &inner.scenes[si];
            let key = vision_key(sd, inner);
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
        let scene_id = now.scene.id.clone();
        if before.scene.id != scene_id {
            out.push(Outbound::to(
                Visibility::Players,
                ServerMsg::SceneSwitch {
                    content: Box::new(now),
                },
            ));
        } else {
            if before.calendar != now.calendar {
                out.push(Outbound::to(
                    Visibility::Players,
                    ServerMsg::Calendar {
                        campaign_id: now.scene.campaign_id.clone(),
                        calendar: now.calendar.clone(),
                    },
                ));
            }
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
                |token| {
                    if let Some((id, path)) = walk
                        && token.id == id
                        && before.tokens.iter().any(|t| t.id == id)
                    {
                        return ServerMsg::TokenWalk {
                            scene_id: scene_id.clone(),
                            token,
                            path: path.to_vec(),
                        };
                    }
                    ServerMsg::TokenUpsert {
                        scene_id: scene_id.clone(),
                        token,
                    }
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
        inner.sync_movement(&mut out);
        inner.sync_sound(&mut out);
        for o in out {
            self.send(o);
        }
    }

    /// Мешают ли стены игроку провести токен из клетки в клетку.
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
        let revealed = sd.effective_fog();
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
        let calendar = self
            .campaigns
            .iter()
            .find(|c| c.id == sd.scene.campaign_id)
            .map(|c| c.calendar.clone())
            .unwrap_or_default();
        if is_master {
            return SceneContent {
                scene: sd.scene.clone(),
                calendar,
                tokens: sd.tokens.clone(),
                objects: sd.objects.clone(),
                walls: sd.walls.clone(),
                lights: sd.lights.clone(),
                vision: self.vision(sd, true),
            };
        }
        let mut scene = sd.scene.clone();
        scene.audio = None;
        if scene.map_kind == rustforge_protocol::travel::MapKind::World {
            scene.world_map = scene.world_map.as_ref().map(|map| Box::new(map.public()));
            return SceneContent {
                scene,
                calendar,
                tokens: Vec::new(),
                objects: Vec::new(),
                walls: Vec::new(),
                lights: Vec::new(),
                vision: Default::default(),
            };
        }
        scene.world_map = None;
        let view = View::new(sd, self);
        if let (Some(map), Some(name)) = (scene.map.as_mut(), fog_asset(sd)) {
            map.asset = name;
        }
        SceneContent {
            scene,
            calendar,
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
                .map(|mut object| {
                    if let Some(chest) = &mut object.chest
                        && (chest.locked || !chest.opened)
                    {
                        chest.loot.clear();
                    }
                    object
                })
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

    pub(super) fn player_sees_object(&self, object: &SceneObject) -> bool {
        View::new(self.active_scene(), self).sees_object(object)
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

    fn effective_fog(&self) -> HashSet<[i32; 2]> {
        let mut open = self.revealed.clone();
        let g = &self.scene.grid;
        let ranges: Vec<_> = self
            .tokens
            .iter()
            .filter(|t| t.owner.is_some() && !t.hidden)
            .filter_map(|t| {
                let range = t.vision?.truesight;
                (range > 0).then(|| {
                    (
                        cell_center(g, t.col, t.row, t.size),
                        f32::from(range) * g.size as f32 / g.feet.max(1) as f32,
                    )
                })
            })
            .collect();
        if !ranges.is_empty() {
            for col in 0..g.cols as i32 {
                for row in 0..g.rows as i32 {
                    let p = cell_center(g, col, row, 1);
                    if ranges
                        .iter()
                        .any(|(from, range)| geo::dist(*from, p) <= *range)
                    {
                        open.insert([col, row]);
                    }
                }
            }
        }
        open
    }
}

/// Имя картинки карты под туманом; меняется вместе с открытыми клетками.
fn fog_asset(sd: &SceneData) -> Option<String> {
    let map = sd.scene.map.as_ref()?;
    if !sd.scene.lighting.fog || sd.scene.map_kind == rustforge_protocol::travel::MapKind::World {
        return None;
    }
    let mut h = DefaultHasher::new();
    map.asset.hash(&mut h);
    serde_json::to_string(&sd.scene.grid)
        .unwrap_or_default()
        .hash(&mut h);
    let mut cells: Vec<_> = sd.effective_fog().into_iter().collect();
    cells.sort_unstable();
    cells.hash(&mut h);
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
pub(super) struct View<'a> {
    sd: &'a SceneData,
    lighting: Lighting,
    sight_walls: Vec<Seg>,
    light_walls: Vec<Seg>,
    bounds: Bounds,
    /// Глаза: точка и тёмное зрение в пикселях.
    eyes: Vec<(Pt, f32, f32)>,
    /// Свет: точка, яркий и внешний радиус в пикселях, цвет.
    lights: Vec<SceneLight>,
    open: HashSet<[i32; 2]>,
}

type SceneLight = (Pt, f32, f32, String, bool, bool);

impl<'a> View<'a> {
    pub(super) fn new(sd: &'a SceneData, inner: &Inner) -> Self {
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
                    f32::from(t.vision.map_or(0, |v| v.truesight)) * px,
                )
            })
            .collect();
        let mut lights: Vec<_> = sd
            .lights
            .iter()
            .filter(|l| !l.disabled && l.bright.max(l.dim) > 0)
            .map(|l| {
                (
                    (l.x, l.y),
                    f32::from(l.bright) * px,
                    f32::from(l.bright.max(l.dim)) * px,
                    l.color.clone(),
                    l.flame,
                    l.hidden,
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
                    v.flame,
                    false,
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
            open: if sd.scene.lighting.fog {
                sd.effective_fog()
            } else {
                HashSet::new()
            },
        }
    }

    fn revealed(&self, col: i32, row: i32) -> bool {
        self.open.contains(&[col, row])
    }

    pub(super) fn sees_cell(&self, [col, row]: [i32; 2]) -> bool {
        (!self.lighting.fog || self.revealed(col, row))
            && self.seen(cell_center(&self.sd.scene.grid, col, row, 1))
    }

    pub(super) fn fog_allows(&self, point: Pt) -> bool {
        let (col, row) = cell_at(&self.sd.scene.grid, point);
        !self.lighting.fog || self.revealed(col, row)
    }

    fn sees_door(&self, wall: &Wall) -> bool {
        let point = ((wall.x1 + wall.x2) * 0.5, (wall.y1 + wall.y2) * 0.5);
        self.fog_allows(point) && self.seen(point)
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
        self.lights.iter().any(|(p, _, r, _, _, hidden)| {
            !hidden
                && self.fog_allows(*p)
                && geo::dist(*p, q) <= *r
                && !geo::blocked(*p, q, &self.light_walls)
        })
    }

    /// Видит ли точку хоть один токен игроков.
    fn seen(&self, q: Pt) -> bool {
        if !self.lighting.vision {
            return true;
        }
        let dark = self.lighting.is_dark();
        let mut lit = None;
        self.eyes.iter().any(|(e, dv, tv)| {
            if *tv > 0.0 && geo::dist(*e, q) <= *tv {
                return true;
            }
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
        if o.chest.as_ref().is_some_and(|chest| chest.hidden) {
            return false;
        }
        if !self.lighting.fog {
            return true;
        }
        let (col, row) = cell_at(&self.sd.scene.grid, (o.x + o.w / 2.0, o.y + o.h / 2.0));
        self.revealed(col, row)
    }

    fn vision(&self, is_master: bool) -> VisionView {
        let fog = self.lighting.fog;
        let lights = self
            .lights
            .iter()
            .filter(|(p, _, _, _, _, hidden)| is_master || (!hidden && self.fog_allows(*p)))
            .map(|(p, bright, outer, color, flame, _)| LitArea {
                x: p.0,
                y: p.1,
                bright: *bright,
                dim: *outer,
                color: color.clone(),
                flame: *flame,
                poly: geo::visibility_polygon(*p, &self.light_walls, self.bounds, Some(*outer)),
            })
            .collect();
        let eyes = if self.lighting.vision {
            self.eyes
                .iter()
                .map(|(p, dv, tv)| Eye {
                    x: p.0,
                    y: p.1,
                    darkvision: *dv,
                    truesight: *tv,
                    poly: geo::visibility_polygon(*p, &self.sight_walls, self.bounds, None),
                })
                .collect()
        } else {
            Vec::new()
        };
        VisionView {
            revealed: if is_master {
                self.sd.fog_cells()
            } else if fog {
                let mut cells: Vec<_> = self.open.iter().copied().collect();
                cells.sort_unstable();
                cells
            } else {
                Vec::new()
            },
            eyes,
            lights,
            doors: if is_master {
                Vec::new()
            } else {
                self.sd
                    .walls
                    .iter()
                    .filter(|w| w.door.is_some() && self.sees_door(w))
                    .cloned()
                    .collect()
            },
        }
    }
}

/// Отрезки стен, которые сейчас задерживают то, что выбирает `what`.
///
/// Открытая дверь не задерживает ничего сама и вырезает свой участок из стен,
/// лежащих поверх неё (дверь часто ставят прямо на уже нарисованную стену).
pub(super) fn segs(walls: &[Wall], what: impl Fn(&WallBlocks) -> bool) -> Vec<Seg> {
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
        flame: d.flame,
        disabled: d.disabled,
        hidden: d.hidden,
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
pub(super) fn extent(g: &Grid) -> (f32, f32) {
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
