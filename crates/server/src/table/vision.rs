//! Туман войны, стены и двери, свет, зрение токенов.
//!
//! Мастер правит стены, свет и туман; игрокам сервер сам считает, что они
//! видят, и присылает только это. После каждого намерения [`Table::sync_players`]
//! сравнивает новый вид активной сцены с тем, что игроки уже получили, и
//! рассылает разницу: токены появляются и исчезают, туман и свет обновляются.
//!
//! Зрение у группы общее: игрок видит то, что видит любой токен игроков.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

use rustforge_core::vision::{self as geo, Bounds, Pt, Seg};
use rustforge_protocol::combat::CombatView;
use rustforge_protocol::vision::{
    Door, Eye, Light, LightDraft, Lighting, LitArea, VisionView, Wall, WallDraft,
};
use rustforge_protocol::{
    ClientMsg, Grid, GridKind, MASTER_ID, SceneContent, SceneObject, ServerMsg, Token,
};

use super::{Inner, Outbound, SceneData, Table, Visibility, combat};
use rustforge_system_api::World;
pub(super) use rustforge_system_api::grid::{cell_at, cell_center, extent, segs};

type R = Result<(), String>;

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
                if actor != MASTER_ID && sd.scene.id != inner.scene_id_for(actor) {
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
        // Открытый проход уже не тайна.
        door.secret &= !door.open;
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
                let old = sd.walls.iter_mut().find(|x| x.id == id).unwrap();
                // Данные системы мастер не правит: они остаются прежними.
                let w = Wall {
                    system: std::mem::take(&mut old.system),
                    ..w
                };
                *old = w.clone();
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
            ClientMsg::ResetExplored { scene_id } => {
                let mut inner = self.lock();
                let sd = inner.scene_mut(&scene_id).ok_or("Такой сцены нет.")?;
                sd.explored.clear();
                sd.explored_key = None;
                sd.vision_key = None;
                inner.persist(|s| s.save_explored(&scene_id, &[]));
                self.sync_players_locked(&mut inner, None);
                Ok(())
            }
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

    pub(super) fn to_master(&self, msg: ServerMsg) {
        self.send(Outbound::to(Visibility::Master, msg));
    }

    /// Разослать игрокам разницу между тем, что они видят, и тем, что уже получили;
    /// мастеру — изменившийся туман и зрение на сценах.
    pub(super) fn sync_players(&self) {
        self.sync_players_locked(&mut self.lock(), None);
    }

    pub(super) fn sync_players_locked(&self, inner: &mut Inner, walk: Option<(&str, &[[i32; 2]])>) {
        let mut out = Vec::new();
        // Нажимные плиты отзываются на любое перемещение токенов.
        for (si, traps) in inner.update_plates(&mut out) {
            self.spring_linked_traps(inner, si, traps);
        }
        remember_seen(inner);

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

        // Вселившемуся мастеру: активная сцена глазами героя.
        let eyes = inner.possessed_view();
        if eyes != inner.shown_eyes {
            inner.shown_eyes = eyes.clone();
            out.push(Outbound::to(
                Visibility::Master,
                ServerMsg::Eyes {
                    content: eyes.map(Box::new),
                },
            ));
        }

        sync_scenes(inner, walk, &mut out);
        inner.sync_movement(&mut out);
        inner.sync_sound(&mut out);
        for o in out {
            self.send(o);
        }
    }

    /// Карта под туманом для игроков: закрытые клетки залиты чёрным.
    /// `name` — имя из [`fog_asset`]; `None`, если оно устарело.
    pub fn fog_map(&self, name: &str) -> Option<Vec<u8>> {
        let rest = name.strip_prefix(FOG_MAP_PREFIX)?;
        let (scene_id, _) = rest.split_once('.')?;
        let inner = self.lock();
        let sd = inner.scene(scene_id)?;
        if !inner.watched(&sd.scene.id) || fog_asset(sd).as_deref() != Some(name) {
            return None;
        }
        if let Some((n, bytes)) = &*sd.fog_cache.lock().unwrap_or_else(|e| e.into_inner())
            && n == name
        {
            return Some(bytes.clone());
        }
        let path = inner.store.asset_path(sd.scene.map.as_ref()?.picture())?;
        let grid = sd.scene.grid.clone();
        let revealed = sd.effective_fog();
        let cache = sd.fog_cache.clone();
        drop(inner);
        let bytes = render_fog_map(&path, &grid, &revealed)?;
        *cache.lock().unwrap_or_else(|e| e.into_inner()) = Some((name.to_owned(), bytes.clone()));
        Some(bytes)
    }
}

/// Игрокам: каждая открытая им сцена и бой на ней. Кто уже был на сцене,
/// получает разницу; кто пришёл — сцену целиком.
fn sync_scenes(inner: &mut Inner, walk: Option<(&str, &[[i32; 2]])>, out: &mut Vec<Outbound>) {
    let ids: Vec<String> = inner
        .watched_scenes()
        .map(|sd| sd.scene.id.clone())
        .collect();
    let now: HashMap<String, SceneContent> = ids
        .iter()
        .filter_map(|id| Some((id.clone(), inner.content_for(inner.scene(id)?, false, None))))
        .collect();
    let fights: HashMap<String, Option<CombatView>> = ids
        .iter()
        .map(|id| (id.clone(), inner.combat_on(Some(id))))
        .collect();
    let where_now = Whereabouts::of(inner);
    let before = std::mem::replace(&mut inner.shown, now);
    let fought = std::mem::replace(&mut inner.shown_combat, fights);
    let was = std::mem::replace(&mut inner.shown_where, where_now);
    let united = inner.split.is_empty() && was.split.is_empty();
    for id in &ids {
        let (Some(now), Some(combat)) = (inner.shown.get(id), inner.shown_combat.get(id)) else {
            continue;
        };
        // Пока группа вместе, рассылка общая — и тем, кто ещё не вошёл.
        let (stayed, came) = if united {
            let all = Some(Visibility::Players);
            if &was.active == id {
                (all, None)
            } else {
                (None, all)
            }
        } else {
            let (stayed, came): (Vec<_>, Vec<_>) = inner
                .players_on(id)
                .into_iter()
                .partition(|player| was.scene_of(player) == id);
            let only = |ids: Vec<String>| (!ids.is_empty()).then_some(Visibility::Only(ids));
            (only(stayed), only(came))
        };
        if let Some(to) = came {
            if !united || fought.get(&was.active) != Some(combat) {
                out.push(Outbound::to(
                    to.clone(),
                    ServerMsg::Combat {
                        combat: combat.clone(),
                    },
                ));
            }
            out.push(Outbound::to(
                to,
                ServerMsg::SceneSwitch {
                    content: Box::new(now.clone()),
                },
            ));
        }
        if let Some(to) = stayed {
            if fought.get(id) != Some(combat) {
                out.push(Outbound::to(
                    to.clone(),
                    ServerMsg::Combat {
                        combat: combat.clone(),
                    },
                ));
            }
            if let Some(before) = before.get(id) {
                scene_diff(before, now, walk, &to, out);
            }
        }
    }
    // Каждому игроку: то, что видно только вблизи.
    let online: Vec<String> = inner
        .players
        .iter()
        .filter(|p| p.conn.is_some())
        .map(|p| p.stored.id.clone())
        .collect();
    inner.shown_close.retain(|id, _| online.contains(id));
    for player in online {
        let close = inner.close_objects(&player);
        let old = inner
            .shown_close
            .insert(player.clone(), close.clone())
            .unwrap_or_default();
        let scene_id = inner.scene_id_for(&player);
        let earlier = before
            .get(scene_id)
            .filter(|_| was.scene_of(&player) == scene_id);
        for object in inner.shown.get(scene_id).iter().flat_map(|s| &s.objects) {
            // Общий вид объекта только что ушёл всем и затёр вид вблизи.
            let resent = earlier.is_none_or(|e| !e.objects.contains(object));
            let view = match (close.get(&object.id), old.get(&object.id)) {
                (Some(now), was) if resent || was != Some(now) => now,
                (None, Some(_)) if !resent => object,
                _ => continue,
            };
            out.push(Outbound::to(
                Visibility::Only(vec![player.clone()]),
                ServerMsg::ObjectUpsert {
                    scene_id: scene_id.to_owned(),
                    object: view.clone(),
                },
            ));
        }
    }
}

/// Кто на какой сцене был при прошлой рассылке.
#[derive(Default)]
pub(super) struct Whereabouts {
    active: String,
    split: BTreeMap<String, String>,
}

impl Whereabouts {
    pub(super) fn of(w: &World) -> Self {
        Self {
            active: w.active.clone(),
            split: w.split.clone(),
        }
    }

    fn scene_of(&self, player: &str) -> &String {
        self.split.get(player).unwrap_or(&self.active)
    }
}

/// Что изменилось на сцене у тех, кто с неё не уходил.
fn scene_diff(
    before: &SceneContent,
    now: &SceneContent,
    walk: Option<(&str, &[[i32; 2]])>,
    to: &Visibility,
    out: &mut Vec<Outbound>,
) {
    let scene_id = now.scene.id.clone();
    if before.calendar != now.calendar {
        out.push(Outbound::to(
            to.clone(),
            ServerMsg::Calendar {
                campaign_id: now.scene.campaign_id.clone(),
                calendar: now.calendar.clone(),
            },
        ));
    }
    if before.scene != now.scene {
        out.push(Outbound::to(
            to.clone(),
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
        to,
        out,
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
        to,
        out,
    );
    diff(
        &before.mechanisms,
        &now.mechanisms,
        |m| &m.id,
        |mechanism| ServerMsg::MechanismUpsert {
            scene_id: scene_id.clone(),
            mechanism,
        },
        |id| ServerMsg::MechanismRemove {
            scene_id: scene_id.clone(),
            id,
        },
        to,
        out,
    );
    diff(
        &before.zones,
        &now.zones,
        |z| &z.id,
        |zone| ServerMsg::ZoneUpsert {
            scene_id: scene_id.clone(),
            zone,
        },
        |id| ServerMsg::ZoneRemove {
            scene_id: scene_id.clone(),
            id,
        },
        to,
        out,
    );
    if before.traps != now.traps {
        out.push(Outbound::to(
            to.clone(),
            ServerMsg::TrapMarks {
                scene_id: scene_id.clone(),
                traps: now.traps.clone(),
            },
        ));
    }
    if before.vision != now.vision {
        out.push(Outbound::to(
            to.clone(),
            ServerMsg::Vision {
                scene_id,
                vision: now.vision.clone(),
            },
        ));
    }
}

/// Подменить объекты тем, как их видно вблизи.
pub(super) fn look_closer(objects: &mut [SceneObject], mut close: HashMap<String, SceneObject>) {
    for object in objects {
        if let Some(near) = close.remove(&object.id) {
            *object = near;
        }
    }
}

/// Разница списков: новые и изменившиеся — `upsert`, пропавшие — `remove`.
#[allow(clippy::too_many_arguments)]
fn diff<T: PartialEq + Clone>(
    before: &[T],
    now: &[T],
    id: impl Fn(&T) -> &String,
    upsert: impl Fn(T) -> ServerMsg,
    remove: impl Fn(String) -> ServerMsg,
    to: &Visibility,
    out: &mut Vec<Outbound>,
) {
    for x in now {
        if !before.iter().any(|b| b == x) {
            out.push(Outbound::to(to.clone(), upsert(x.clone())));
        }
    }
    for b in before {
        if !now.iter().any(|x| id(x) == id(b)) {
            out.push(Outbound::to(to.clone(), remove(id(b).clone())));
        }
    }
}

impl Inner {
    /// Токен героя, в которого вселился мастер (если он взял управление).
    fn possessed_token(&self, sd: &SceneData) -> Option<String> {
        self.peek
            .as_ref()
            .and_then(|id| self.characters.iter().find(|c| &c.id == id))
            .or_else(|| {
                self.characters
                    .iter()
                    .find(|c| c.master_controlled && c.owner.is_some())
            })
            .and_then(|c| {
                sd.tokens
                    .iter()
                    .filter(|t| t.character.as_deref() == Some(c.id.as_str()))
                    .min_by_key(|t| t.hidden)
                    .map(|t| t.id.clone())
            })
    }

    /// Сцена глазами героя, в которого вселился мастер; `None`, если мастер ни
    /// в кого не вселился или токена героя нет ни на общей сцене, ни там, куда
    /// ушла часть группы.
    pub(super) fn possessed_view(&self) -> Option<SceneContent> {
        let (sd, eye) = std::iter::once(self.active_scene())
            .chain(self.watched_scenes())
            .find_map(|sd| Some((sd, self.possessed_token(sd)?)))?;
        let mut content = self.content_for(sd, false, Some(&eye));
        let tokens: Vec<Token> = sd.tokens.iter().filter(|t| t.id == eye).cloned().collect();
        let close = self.seen_up_close(sd, &content.objects, &tokens);
        look_closer(&mut content.objects, close);
        Some(content)
    }

    /// Объекты сцены игрока, в которых он вблизи видит больше остальных.
    pub(super) fn close_objects(&self, player: &str) -> HashMap<String, SceneObject> {
        let sd = self.scene_for(player);
        let Some(shown) = self.shown.get(&sd.scene.id) else {
            return HashMap::new();
        };
        let tokens: Vec<Token> = sd
            .tokens
            .iter()
            .filter(|t| !t.hidden && self.controls_token(player, t))
            .cloned()
            .collect();
        self.seen_up_close(sd, &shown.objects, &tokens)
    }

    fn seen_up_close(
        &self,
        sd: &SceneData,
        shown: &[SceneObject],
        tokens: &[Token],
    ) -> HashMap<String, SceneObject> {
        if tokens.is_empty() {
            return HashMap::new();
        }
        sd.objects
            .iter()
            .filter(|o| shown.iter().any(|s| s.id == o.id))
            .filter_map(|o| self.system.object_up_close(o, tokens, &sd.scene.grid))
            .map(|o| (o.id.clone(), o))
            .collect()
    }

    /// Содержимое сцены глазами мастера (всё) или игроков (что видно).
    /// `eye` — мастер смотрит глазами одного токена (вселился в героя).
    pub(super) fn content_for(
        &self,
        sd: &SceneData,
        is_master: bool,
        eye: Option<&str>,
    ) -> SceneContent {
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
                drawings: sd.drawings.clone(),
                mechanisms: sd.mechanisms.clone(),
                zones: sd.zones.clone(),
                traps: sd.notes.iter().filter_map(|n| n.trap_mark()).collect(),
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
                drawings: Vec::new(),
                mechanisms: Vec::new(),
                zones: Vec::new(),
                traps: Vec::new(),
            };
        }
        scene.world_map = None;
        let view = View::new_eyes(sd, self, eye);
        scene.surfaces.retain(|s| view.knows_cell([s.col, s.row]));
        if let (Some(map), Some(name)) = (scene.map.as_mut(), fog_asset(sd)) {
            map.asset = name;
            map.still = None;
        }
        SceneContent {
            scene,
            calendar,
            tokens: sd
                .tokens
                .iter()
                .filter(|t| view.sees_token(t))
                .cloned()
                .map(|t| combat::mask_token(t, &*self.system))
                .collect(),
            objects: sd
                .objects
                .iter()
                .filter(|o| view.sees_object(o))
                .cloned()
                .filter_map(|mut object| self.system.mask_object(&mut object).then_some(object))
                .collect(),
            walls: Vec::new(),
            lights: Vec::new(),
            vision: view.vision(false),
            drawings: sd.drawings.clone(),
            mechanisms: sd
                .mechanisms
                .iter()
                .filter(|m| !m.hidden && view.sees_cell([m.col, m.row]))
                .map(|m| m.public())
                .collect(),
            zones: sd
                .zones
                .iter()
                .filter(|z| !z.hidden && !z.off && z.cells().any(|c| view.sees_cell(c)))
                .map(|z| z.public())
                .collect(),
            traps: sd.notes.iter().filter_map(|n| n.trap_mark()).collect(),
        }
    }

    /// Что видно на сцене: мастеру — всё, игрокам — глазами их токенов.
    fn vision(&self, sd: &SceneData, is_master: bool) -> VisionView {
        View::new(sd, self).vision(is_master)
    }
}

pub(super) trait FogScene {
    fn fog_cells(&self) -> Vec<[i32; 2]>;
    fn effective_fog(&self) -> HashSet<[i32; 2]>;
}

impl FogScene for SceneData {
    /// Открытые клетки по порядку (для хранения и отправки).
    fn fog_cells(&self) -> Vec<[i32; 2]> {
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

/// Память тумана: добавить к ней клетки сцен, открытых игрокам, которые их токены
/// видят сейчас. При тумане войны те же клетки открываются насовсем —
/// герои сами разведывают карту, просто двигаясь по ней.
fn remember_seen(inner: &mut Inner) {
    let ids: Vec<String> = inner
        .watched_scenes()
        .map(|sd| sd.scene.id.clone())
        .collect();
    for id in ids {
        remember_on(inner, &id);
    }
}

fn remember_on(inner: &mut Inner, scene_id: &str) {
    let w: &World = inner;
    let Some(sd) = w.scene(scene_id) else {
        return;
    };
    let l = sd.scene.lighting;
    let (vision, fog) = (l.vision, l.fog && l.scout);
    if !vision && !fog || sd.scene.map_kind == rustforge_protocol::travel::MapKind::World {
        return;
    }
    let key = vision_key(sd, w);
    if sd.explored_key == Some(key) {
        return;
    }
    let view = View::new(sd, w);
    let g = &sd.scene.grid;
    let cells = || (0..g.cols as i32).flat_map(|col| (0..g.rows as i32).map(move |row| [col, row]));
    let fresh: Vec<[i32; 2]> = if vision {
        cells()
            .filter(|c| !sd.explored.contains(c) && view.sees_cell(*c))
            .collect()
    } else {
        Vec::new()
    };
    let scouted: Vec<[i32; 2]> = if fog {
        cells()
            .filter(|c| !sd.revealed.contains(c) && view.scouts(cell_center(g, c[0], c[1], 1)))
            .collect()
    } else {
        Vec::new()
    };
    let id = sd.scene.id.clone();
    let Some(sd) = inner.scene_mut(&id) else {
        return;
    };
    sd.explored_key = Some(key);
    if !scouted.is_empty() {
        sd.revealed.extend(scouted);
        sd.vision_key = None;
        let cells = sd.fog_cells();
        inner.persist(|s| s.save_fog(&id, &cells));
    }
    let Some(sd) = inner.scene_mut(&id) else {
        return;
    };
    if fresh.is_empty() {
        return;
    }
    sd.explored.extend(fresh);
    sd.vision_key = None;
    let mut cells: Vec<_> = sd.explored.iter().copied().collect();
    cells.sort_unstable();
    inner.persist(|s| s.save_explored(&id, &cells));
}

/// Отпечаток всего, от чего зависит вид сцены у мастера.
fn vision_key(sd: &SceneData, inner: &World) -> u64 {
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
                inner.sight(t),
                &t.concentration,
                &t.effects,
                &t.conditions,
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
    /// Система решает, какие её объекты игрок не видит (тайный сундук).
    system: &'a dyn rustforge_system_api::GameSystem,
    lighting: Lighting,
    sight_walls: Vec<Seg>,
    light_walls: Vec<Seg>,
    bounds: Bounds,
    /// Глаза: точка и тёмное зрение в пикселях.
    /// Где глаз, тёмное и истинное зрение, зрение сквозь магическую тьму.
    eyes: Vec<(Pt, f32, f32, f32)>,
    /// Токены глаз — в том же порядке, что `eyes`.
    eye_tokens: Vec<&'a str>,
    /// Свет: точка, яркий и внешний радиус в пикселях, цвет.
    lights: Vec<SceneLight>,
    open: HashSet<[i32; 2]>,
}

type SceneLight = (Pt, f32, f32, String, bool, bool, Option<String>);

impl<'a> View<'a> {
    pub(super) fn new(sd: &'a SceneData, inner: &'a World) -> Self {
        Self::new_eyes(sd, inner, None)
    }

    /// `eye` — смотреть только глазами этого токена, не всей группы игроков.
    pub(super) fn new_eyes(sd: &'a SceneData, inner: &'a World, eye: Option<&str>) -> Self {
        let g = &sd.scene.grid;
        let px = g.size as f32 / g.feet.max(1) as f32;
        let (w, h) = extent(g);
        let (w, h) = match &sd.scene.map {
            Some(m) => (w.max(m.width as f32), h.max(m.height as f32)),
            None => (w, h),
        };
        let seeing: Vec<_> = sd
            .tokens
            .iter()
            // Глаза игроков: свой токен или токен героя, у которого есть игрок
            // (токен могли поставить до того, как игрок взял героя).
            .filter(|t| {
                !t.hidden
                    && (t.owner.is_some() || inner.hero_at(t).is_some_and(|h| h.owner.is_some()))
                    && eye.is_none_or(|id| t.id == id)
            })
            .collect();
        let eyes = seeing
            .iter()
            .map(|t| {
                let (dark, pierces) = inner.sight(t);
                (
                    cell_center(g, t.col, t.row, t.size),
                    f32::from(dark) * px,
                    f32::from(t.vision.map_or(0, |v| v.truesight)) * px,
                    f32::from(pierces) * px,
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
                    None,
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
                    Some(t.id.clone()),
                ));
            }
        }
        Self {
            sd,
            system: &*inner.system,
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
            eye_tokens: seeing.iter().map(|t| t.id.as_str()).collect(),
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

    /// Клетка уже разведана: по ней можно вести своего героя, даже если
    /// сейчас там темно и герой её не видит.
    pub(super) fn knows_cell(&self, [col, row]: [i32; 2]) -> bool {
        !self.lighting.fog || self.revealed(col, row)
    }

    pub(super) fn fog_allows(&self, point: Pt) -> bool {
        let (col, row) = cell_at(&self.sd.scene.grid, point);
        !self.lighting.fog || self.revealed(col, row)
    }

    fn sees_door(&self, wall: &Wall) -> bool {
        if wall.hidden_door() {
            return false;
        }
        // Дверь лежит на границе клеток: смотрим чуть по обе стороны от неё,
        // иначе закрытая дверь со стороны героя «уходит» в неразведанную
        // клетку за ней, и игрок её не видит.
        let point = ((wall.x1 + wall.x2) * 0.5, (wall.y1 + wall.y2) * 0.5);
        let (dx, dy) = (wall.x2 - wall.x1, wall.y2 - wall.y1);
        let len = dx.hypot(dy).max(f32::EPSILON);
        let step = self.sd.scene.grid.size as f32 * 0.25;
        let (nx, ny) = (-dy / len * step, dx / len * step);
        [
            point,
            (point.0 + nx, point.1 + ny),
            (point.0 - nx, point.1 - ny),
        ]
        .into_iter()
        .any(|p| self.fog_allows(p) && self.seen(p))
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
        self.lights.iter().any(|(p, _, r, _, _, hidden, _)| {
            !hidden
                && self.fog_allows(*p)
                && geo::dist(*p, q) <= *r
                && !geo::blocked(*p, q, &self.light_walls)
        })
    }

    /// Видит ли точку хоть один токен игроков.
    /// Разведка тумана: точку видит хоть один токен игрока. С динамическим
    /// зрением — по его правилам, без него — в пределах 60 футов, сквозь стены не видно.
    fn scouts(&self, q: Pt) -> bool {
        if self.lighting.vision {
            return self.seen(q);
        }
        let g = &self.sd.scene.grid;
        let reach = 60.0 * g.size as f32 / g.feet.max(1) as f32;
        self.eyes
            .iter()
            .any(|(e, ..)| geo::dist(*e, q) <= reach && !geo::blocked(*e, q, &self.sight_walls))
    }

    // Луч зрения проходит через заслоняющую область (сферу). `pierces` —
    // истинное или дьявольское зрение: видит сквозь области с `truesight_pierces`, но не сквозь стены.
    fn obscured(&self, from: Pt, to: Pt, pierces: bool) -> bool {
        let g = &self.sd.scene.grid;
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        self.sd
            .tokens
            .iter()
            .filter_map(|t| t.concentration.as_ref())
            .filter(|c| c.traits.obscures && !(pierces && c.traits.truesight_pierces))
            .filter_map(|c| c.area.as_ref())
            .any(|a| {
                let k = (((a.x - from.0) * dx + (a.y - from.1) * dy)
                    / (dx * dx + dy * dy).max(f32::EPSILON))
                .clamp(0., 1.);
                (a.x - from.0 - k * dx).hypot(a.y - from.1 - k * dy)
                    <= f32::from(a.feet) * g.size as f32 / g.feet.max(1) as f32
            })
    }

    fn seen(&self, q: Pt) -> bool {
        if !self.lighting.vision {
            return true;
        }
        let dark = self.lighting.is_dark();
        let mut lit = None;
        self.eyes.iter().any(|(e, dv, tv, pv)| {
            let true_sight = *tv > 0.0 && geo::dist(*e, q) <= *tv;
            let pierces = true_sight || geo::dist(*e, q) < *pv;
            if self.obscured(*e, q, pierces) {
                return false;
            }
            if true_sight {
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
        // Свои токены группа видит всегда; мастер «из глаз героя» — только
        // того героя, в которого вселился.
        if self.eye_tokens.contains(&t.id.as_str()) {
            return true;
        }
        if !self.fog_ok(t) {
            return false;
        }
        let g = &self.sd.scene.grid;
        let c = cell_center(g, t.col, t.row, t.size);
        let invisible = t.conditions.iter().any(|v| v == "invisible")
            || t.effects.iter().any(|e| e.condition == "invisible");
        if invisible
            || self.sd.tokens.iter().any(|s| {
                s.concentration
                    .as_ref()
                    .is_some_and(|c| c.area.is_some() && c.traits.obscures)
            })
        {
            return self
                .sd
                .tokens
                .iter()
                .filter_map(|s| {
                    let at = self.eye_tokens.iter().position(|id| *id == s.id)?;
                    Some((s, self.eyes[at]))
                })
                .any(|(s, (eye, dark, _, pierces))| {
                    let d = geo::dist(eye, c);
                    let truesight = s.vision.is_some_and(|v| {
                        v.truesight > 0
                            && d <= f32::from(v.truesight) * g.size as f32 / g.feet.max(1) as f32
                    });
                    if invisible
                        && !truesight
                        && !s.effects.iter().any(|e| e.condition == "see-invisibility")
                    {
                        return false;
                    }
                    !geo::blocked(eye, c, &self.sight_walls)
                        && !self.obscured(eye, c, truesight || d < pierces)
                        && (!self.lighting.vision
                            || !self.lighting.is_dark()
                            || truesight
                            || self.lit(c)
                            || d <= dark)
                });
        }
        let r = g.size as f32 * f32::from(t.size) * 0.35;
        [(0.0, 0.0), (-r, -r), (r, -r), (-r, r), (r, r)]
            .iter()
            .any(|(dx, dy)| self.seen((c.0 + dx, c.1 + dy)))
    }

    fn sees_object(&self, o: &SceneObject) -> bool {
        if o.hidden || !self.system.mask_object(&mut o.clone()) {
            return false;
        }
        if !self.lighting.fog {
            return true;
        }
        let centre = (o.x + o.w / 2.0, o.y + o.h / 2.0);
        let open = |p: Pt| {
            let (col, row) = cell_at(&self.sd.scene.grid, p);
            self.revealed(col, row)
        };
        // Середина дома закрыта стенами: крышу видно и по её краю.
        let (sin, cos) = f32::from(o.rotation).to_radians().sin_cos();
        let edge = |fx: f32, fy: f32| {
            let (dx, dy) = (o.w * fx, o.h * fy);
            (
                centre.0 + dx * cos - dy * sin,
                centre.1 + dx * sin + dy * cos,
            )
        };
        const SIDE: [f32; 5] = [-0.5, -0.25, 0.0, 0.25, 0.5];
        open(centre)
            || o.roof
                && SIDE.iter().any(|&s| {
                    open(edge(s, -0.5))
                        || open(edge(s, 0.5))
                        || open(edge(-0.5, s))
                        || open(edge(0.5, s))
                })
    }

    fn vision(&self, is_master: bool) -> VisionView {
        let fog = self.lighting.fog;
        let lights = self
            .lights
            .iter()
            .filter(|(p, _, _, _, _, hidden, _)| is_master || (!hidden && self.fog_allows(*p)))
            .map(|(p, bright, outer, color, flame, _, token)| LitArea {
                x: p.0,
                y: p.1,
                bright: *bright,
                dim: *outer,
                color: color.clone(),
                flame: *flame,
                poly: geo::visibility_polygon(*p, &self.light_walls, self.bounds, Some(*outer)),
                token: token.clone(),
            })
            .collect();
        let eyes = if self.lighting.vision {
            self.eyes
                .iter()
                .zip(&self.eye_tokens)
                .map(|((p, dv, tv, _), token)| Eye {
                    x: p.0,
                    y: p.1,
                    darkvision: *dv,
                    truesight: *tv,
                    poly: geo::visibility_polygon(*p, &self.sight_walls, self.bounds, None),
                    token: Some((*token).to_owned()),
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
            explored: if self.lighting.vision {
                let mut cells: Vec<_> = self.sd.explored.iter().copied().collect();
                cells.sort_unstable();
                cells
            } else {
                Vec::new()
            },
            doors: if is_master {
                Vec::new()
            } else {
                self.sd
                    .walls
                    .iter()
                    .filter(|w| w.door.is_some() && self.sees_door(w))
                    .map(Wall::for_players)
                    .collect()
            },
        }
    }
}

pub(super) fn wall_from(id: String, d: WallDraft) -> Result<Wall, String> {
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
        // Открытый проход уже не тайна.
        door: d.door.map(|door| Door {
            secret: door.secret && !door.open,
            ..door
        }),
        system: Default::default(),
    })
}

pub(super) fn light_from(id: String, d: LightDraft) -> Result<Light, String> {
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
        name: d
            .name
            .map(|n| n.trim().chars().take(60).collect::<String>())
            .filter(|n| !n.is_empty()),
    })
}

// ---------------------------------------------------------------------------
// Сетка (зеркало web/src/lib/table/grid.ts)
// ---------------------------------------------------------------------------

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

/// Видят ли токен игроки, которым открыта его сцена.
pub(super) fn sees_token(w: &World, id: &str) -> bool {
    w.watched_scenes()
        .find_map(|sd| Some((sd, sd.tokens.iter().find(|t| t.id == id)?)))
        .is_some_and(|(sd, t)| View::new(sd, w).sees_token(t))
}

/// Видят ли объект игроки, которым открыта его сцена.
pub(super) fn sees_object(w: &World, object: &SceneObject) -> bool {
    let sd = w
        .watched_scenes()
        .find(|sd| sd.objects.iter().any(|o| o.id == object.id))
        .unwrap_or_else(|| w.active_scene());
    View::new(sd, w).sees_object(object)
}
