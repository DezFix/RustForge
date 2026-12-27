//! Намерения мастера: содержимое сцен, сцены, кампании, библиотека токенов.

use rustforge_protocol::{
    Campaign, Catalog, ClientMsg, Grid, GridKind, MASTER_ID, MapImage, Note, NoteDraft,
    ObjectDraft, SceneObject, ServerMsg, Surface, TemplateDraft, Token, TokenDraft, TokenTemplate,
};

use super::movement::TrapScene;
use super::zones::ZoneScene;
use super::{
    Inner, META_ACTIVE, META_NAME, META_SPLIT, Outbound, SceneData, Table, Visibility, new_id,
    new_scene,
};

use rustforge_system_api::character_vis;
use rustforge_system_api::tokens::{MAX_TOKEN_NAME, check_size_color, clamp_cell, make_token};
const MAX_TITLE: usize = 60;
const MAX_NOTE: usize = 4000;
const MAX_FOLDER: usize = 40;
const MAX_SURFACE_CELLS: usize = 20_000;

type R = Result<(), String>;

impl Table {
    pub(super) fn master_act(&self, msg: ClientMsg) -> R {
        match msg {
            ClientMsg::CreateToken {
                scene_id,
                id,
                token,
            } => self.create_token(&scene_id, id, token),
            ClientMsg::UpdateToken { id, token } => self.update_token(&id, token),
            ClientMsg::DeleteToken { id } => self.delete_token(&id),
            ClientMsg::CreateObject {
                scene_id,
                id,
                object,
            } => self.create_object(&scene_id, id, object),
            ClientMsg::UpdateObject { id, object } => self.update_object(&id, object),
            ClientMsg::DeleteObject { id } => self.delete_object(&id),
            ClientMsg::CreateNote { scene_id, id, note } => self.create_note(&scene_id, id, note),
            ClientMsg::UpdateNote { id, note } => self.update_note(&id, note),
            ClientMsg::DeleteNote { id } => self.delete_note(&id),
            ClientMsg::SetGrid { scene_id, grid } => self.set_grid(&scene_id, grid),
            ClientMsg::SetLayers { scene_id, layers } => self.edit_scene(&scene_id, |s| {
                s.layers = layers;
                Ok(())
            }),
            ClientMsg::RenameScene { scene_id, name } => {
                let name = title(&name)?;
                self.edit_scene(&scene_id, |s| {
                    s.name = name;
                    Ok(())
                })
            }
            ClientMsg::SetSurface {
                scene_id,
                cells,
                kind,
            } => {
                if cells.len() > MAX_SURFACE_CELLS {
                    return Err("Слишком много клеток поверхности.".into());
                }
                self.edit_scene(&scene_id, |s| {
                    let cells: std::collections::HashSet<_> = cells
                        .into_iter()
                        .filter(|[col, row]| {
                            (0..s.grid.cols as i32).contains(col)
                                && (0..s.grid.rows as i32).contains(row)
                        })
                        .collect();
                    if kind.is_some()
                        && s.surfaces
                            .iter()
                            .filter(|x| !cells.contains(&[x.col, x.row]))
                            .count()
                            + cells.len()
                            > MAX_SURFACE_CELLS
                    {
                        return Err("Достигнут предел клеток поверхности на сцене.".into());
                    }
                    s.surfaces.retain(|x| !cells.contains(&[x.col, x.row]));
                    if let Some(kind) = kind {
                        s.surfaces
                            .extend(
                                cells
                                    .into_iter()
                                    .map(|[col, row]| Surface { col, row, kind }),
                            );
                    }
                    Ok(())
                })
            }
            ClientMsg::EditSceneFolder {
                campaign_id,
                previous,
                name,
            } => self.edit_scene_folder(&campaign_id, previous, name),
            ClientMsg::SetSceneFolder { scene_id, folder } => {
                let folder = folder
                    .map(|f| f.trim().chars().take(MAX_FOLDER).collect::<String>())
                    .filter(|f| !f.is_empty());
                self.edit_scene(&scene_id, |s| {
                    s.folder = folder;
                    Ok(())
                })
            }
            ClientMsg::MoveScene {
                scene_id,
                before,
                folder,
            } => self.move_scene(&scene_id, before.as_deref(), folder),
            ClientMsg::CreateScene {
                campaign_id,
                id,
                name,
            } => self.create_scene(&campaign_id, id, &name),
            ClientMsg::DeleteScene { scene_id } => self.delete_scene(&scene_id),
            ClientMsg::SetActiveScene { scene_id } => self.set_active(&scene_id),
            ClientMsg::CreateCampaign { name } => self.create_campaign(&name),
            ClientMsg::RenameCampaign { id, name } => self.rename_campaign(&id, &name),
            ClientMsg::DeleteCampaign { id } => self.delete_campaign(&id),
            ClientMsg::RenameWorld { name } => self.rename_world(&name),
            ClientMsg::SetWorldPicture { asset } => self.set_world_picture(asset),
            ClientMsg::SaveTemplate { id, template } => self.save_template(id, template),
            ClientMsg::DeleteTemplate { id } => self.delete_template(&id),
            ClientMsg::SetFolder {
                catalog,
                id,
                folder,
            } => self.set_folder(catalog, &id, folder),
            // Общие намерения разбираются в `act`.
            _ => Ok(()),
        }
    }

    // ------------------------------------------------------------------
    // Токены
    // ------------------------------------------------------------------

    pub(super) fn move_token(&self, actor: &str, id: &str, col: i32, row: i32, quiet: bool) -> R {
        let mut inner = self.lock();
        let Some((si, ti)) = inner.find_token(id) else {
            return Err("Такого токена нет.".into());
        };
        let sd = &inner.scenes[si];
        let t = &sd.tokens[ti];
        if sd.scene.map_kind == rustforge_protocol::travel::MapKind::World {
            return Err("На карте мира группа движется по маршрутам.".into());
        }
        let is_master = actor == MASTER_ID;
        if !is_master
            && (sd.scene.id != inner.scene_id_for(actor)
                || t.hidden
                || !inner.controls_token(actor, t))
        {
            let real = t.clone();
            drop(inner);
            self.bounce(actor, &real);
            return Err("Это не ваш токен.".into());
        }
        if inner.fight_here(&sd.scene.id) {
            let by = (!quiet).then_some(actor);
            return self.walk_in_combat(&mut inner, actor, si, ti, [col, row], by);
        }
        if !is_master && inner.system.is_down(t) {
            let real = t.clone();
            drop(inner);
            self.bounce(actor, &real);
            return Err("Выбитый из боя токен не может идти.".into());
        }
        let (c, r) = clamp_cell(&sd.scene.grid, t.size, col, row);
        if [c, r] == [t.col, t.row] {
            return Ok(());
        }
        let Some(mut path) = inner.free_path(sd, t, [c, r]) else {
            let real = t.clone();
            drop(inner);
            self.bounce(actor, &real);
            return Err("До этой клетки нет свободного маршрута.".into());
        };
        if !quiet {
            sd.stop_at_zone(t, &mut path);
        }
        let traps = sd.stop_at_trap(t, &mut path, &|n, t| inner.system.trap_fires(n, t));
        let view = super::vision::View::new(sd, &inner);
        let mut public_path = if !t.hidden && path.iter().copied().all(|cell| view.knows_cell(cell))
        {
            path.clone()
        } else {
            Vec::new()
        };
        let owner = t.owner.clone().or_else(|| {
            t.character
                .as_deref()
                .and_then(|hid| inner.characters.iter().find(|c| c.id == hid))
                .and_then(|hero| hero.owner.clone())
        });
        let scene_id = sd.scene.id.clone();
        let mut token = t.clone();
        [token.col, token.row] = *path.last().expect("маршрут содержит начало");
        if self.save_walk(&mut inner, (si, ti), &mut token, &mut path, &traps, None)? > 0 {
            public_path.truncate(path.len());
        }
        self.hold_plates(&mut inner, id, path.len().saturating_sub(1));
        if !quiet {
            self.walk_zones(&mut inner, actor, &scene_id, &token, &path);
        }
        let owner_path = (public_path != path && !token.hidden).then(|| path.clone());
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::TokenWalk {
                scene_id: scene_id.clone(),
                token: token.clone(),
                path,
            },
        ));
        // Владельцу — полный маршрут, и раньше общей рассылки: в ней путь через
        // неразведанное скрыт, и токен сначала прыгнул бы в конец.
        if let (Some(owner), Some(path)) = (owner, owner_path) {
            self.send(Outbound::to(
                Visibility::Only(vec![owner]),
                ServerMsg::TokenWalk {
                    scene_id,
                    token: token.clone(),
                    path,
                },
            ));
        }
        self.sync_players_locked(&mut inner, Some((id, &public_path)));
        Ok(())
    }

    /// Токен, которым участник управляет на своей сцене.
    fn own_token(
        &self,
        inner: &super::Inner,
        actor: &str,
        id: &str,
    ) -> Result<(usize, usize), String> {
        let (si, ti) = inner.find_token(id).ok_or("Такого токена нет.")?;
        let sd = &inner.scenes[si];
        let t = &sd.tokens[ti];
        if actor != MASTER_ID
            && (sd.scene.id != inner.scene_id_for(actor)
                || t.hidden
                || !inner.controls_token(actor, t))
        {
            return Err("Это не ваш токен.".into());
        }
        Ok((si, ti))
    }

    /// Высота токена: права проверяет ядро, остальное — правила системы.
    pub(super) fn set_elevation(&self, actor: &str, id: &str, feet: u16, flying: bool) -> R {
        let mut inner = self.lock();
        self.own_token(&inner, actor, id)?;
        if let Some(wait) = inner.awaiting() {
            return Err(wait.reason.clone());
        }
        let feet = feet.min(rustforge_protocol::MAX_ELEVATION);
        let system = inner.system.clone();
        system.elevate(self, &mut inner.world, actor, id, feet, flying && feet > 0)
    }

    /// Поворот токена: только вид, на правила не влияет.
    pub(super) fn turn_token(&self, actor: &str, id: &str, facing: u16) -> R {
        let mut inner = self.lock();
        let (si, ti) = self.own_token(&inner, actor, id)?;
        let token = &mut inner.scenes[si].tokens[ti];
        if token.facing.is_none() {
            return Err("Направление взгляда включает мастер в настройках токена.".into());
        }
        token.facing = Some(facing % 360);
        let token = token.clone();
        let scene_id = inner.scenes[si].scene.id.clone();
        inner.save_token(&scene_id, &token);
        drop(inner);
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::TokenUpsert { scene_id, token },
        ));
        Ok(())
    }

    /// Вернуть токен на место у того, кто пытался его сдвинуть (если он его видит).
    fn bounce(&self, actor: &str, real: &Token) {
        let shown = {
            let inner = self.lock();
            let scene_id = inner.scene_id_for(actor).to_owned();
            let content = inner.shown.get(&scene_id);
            content
                .and_then(|s| s.tokens.iter().find(|t| t.id == real.id))
                .map(|t| (scene_id, t.clone()))
        };
        if let Some((scene_id, token)) = shown {
            self.send(Outbound::to(
                Visibility::Only(vec![actor.to_owned()]),
                ServerMsg::TokenUpsert { scene_id, token },
            ));
        }
    }

    pub(super) fn create_token(&self, scene_id: &str, id: Option<String>, draft: TokenDraft) -> R {
        let mut inner = self.lock();
        let id = inner.fresh_id(id)?;
        let grid = inner
            .scene(scene_id)
            .ok_or("Такой сцены нет.")?
            .scene
            .grid
            .clone();
        let mut token = make_token(&inner, &*self.system, id, draft, &grid)?;
        // Одинаковые существа нумеруются: «Гоблин-воин 1», «Гоблин-воин 2» —
        // на карте, в инициативе и в хронике.
        let renamed = if token.character.is_none() {
            number_twins(inner.scene_mut(scene_id).unwrap(), &mut token)
        } else {
            None
        };
        if let Some(first) = &renamed {
            inner.save_token(scene_id, first);
        }
        inner
            .scene_mut(scene_id)
            .unwrap()
            .tokens
            .push(token.clone());
        inner.save_token(scene_id, &token);
        let to = Visibility::Master;
        drop(inner);
        if let Some(first) = renamed {
            self.send(Outbound::to(
                Visibility::Master,
                ServerMsg::TokenUpsert {
                    scene_id: scene_id.to_owned(),
                    token: first,
                },
            ));
        }
        self.send(Outbound::to(
            to,
            ServerMsg::TokenUpsert {
                scene_id: scene_id.to_owned(),
                token,
            },
        ));
        self.send_library();
        Ok(())
    }

    fn update_token(&self, id: &str, draft: TokenDraft) -> R {
        let mut inner = self.lock();
        let (si, ti) = inner.find_token(id).ok_or("Такого токена нет.")?;
        let grid = inner.scenes[si].scene.grid.clone();
        // Полоса по умолчанию — только новому токену: при правке мастер может снять все.
        let no_bars = draft.bars.is_empty();
        let mut token = make_token(&inner, &*self.system, id.to_owned(), draft, &grid)?;
        if no_bars {
            token.bars.clear();
        }
        token.system = inner.scenes[si].tokens[ti].system.clone();
        token.effects = inner.scenes[si].tokens[ti].effects.clone();
        token.concentration = inner.scenes[si].tokens[ti].concentration.clone();
        token.elevation = inner.scenes[si].tokens[ti].elevation;
        token.flying = inner.scenes[si].tokens[ti].flying;
        self.system.check_token(&token)?;
        let before = std::mem::replace(&mut inner.scenes[si].tokens[ti], token.clone());
        let scene_id = inner.scenes[si].scene.id.clone();
        inner.save_token(&scene_id, &token);
        // Игрокам (если токен им виден) — через `sync_players`.
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::TokenUpsert { scene_id, token },
        ));
        let system = inner.system.clone();
        system.token_edited(self, &mut inner.world, &before)
    }

    fn delete_token(&self, id: &str) -> R {
        let mut inner = self.lock();
        let (si, ti) = inner.find_token(id).ok_or("Такого токена нет.")?;
        let token = &inner.scenes[si].tokens[ti];
        let scene_id = inner.scenes[si].scene.id.clone();
        let changed_combat = inner.combat.as_ref().and_then(|combat| {
            if !combat.in_order(id) {
                return None;
            }
            let foe = inner.system.defeated_foe(combat, token)?;
            let mut updated = combat.clone();
            updated.archived_foes.insert(id.to_owned(), foe);
            Some(updated)
        });
        inner
            .store
            .transaction(|store| {
                store.delete_token(id)?;
                if let Some(combat) = &changed_combat {
                    store.set_meta(super::combat::META_COMBAT, &serde_json::to_string(combat)?)?;
                }
                Ok(())
            })
            .map_err(|e| {
                tracing::error!("не удалось удалить токен: {e:#}");
                "Не удалось удалить токен.".to_owned()
            })?;
        if let Some(combat) = changed_combat {
            inner.combat = Some(combat);
        }
        let token = inner.scenes[si].tokens.remove(ti);
        let to = Visibility::Master;
        drop(inner);
        self.send(Outbound::to(
            to,
            ServerMsg::TokenRemove {
                scene_id,
                id: token.id,
            },
        ));
        self.send_library();
        self.send_combat();
        Ok(())
    }

    // ------------------------------------------------------------------
    // Объекты и заметки
    // ------------------------------------------------------------------

    fn create_object(&self, scene_id: &str, id: Option<String>, d: ObjectDraft) -> R {
        let mut inner = self.lock();
        let id = inner.fresh_id(id)?;
        inner.check_object(&d)?;
        let o = object(id, d);
        inner
            .scene_mut(scene_id)
            .ok_or("Такой сцены нет.")?
            .objects
            .push(o.clone());
        inner.persist(|s| s.save_object(scene_id, &o));
        let to = Visibility::Master;
        drop(inner);
        self.send(Outbound::to(
            to,
            ServerMsg::ObjectUpsert {
                scene_id: scene_id.to_owned(),
                object: o,
            },
        ));
        Ok(())
    }

    fn update_object(&self, id: &str, d: ObjectDraft) -> R {
        let mut inner = self.lock();
        let si = inner
            .scenes
            .iter()
            .position(|s| s.objects.iter().any(|x| x.id == id))
            .ok_or("Такого объекта нет.")?;
        let slot = inner.scenes[si]
            .objects
            .iter()
            .find(|x| x.id == id)
            .unwrap();
        inner.check_object_position(&d)?;
        let mut o = object(id.to_owned(), d);
        // Данные системы (сундук D&D) остаются; объект без картинки рисует система.
        o.system = slot.system.clone();
        if !o.system.is_empty() && slot.asset.is_empty() {
            o.asset.clear();
        } else if inner.store.asset_path(&o.asset).is_none() {
            return Err("Картинка объекта не найдена.".into());
        }
        let sd = &mut inner.scenes[si];
        let slot = sd.objects.iter_mut().find(|x| x.id == id).unwrap();
        *slot = o.clone();
        let scene_id = sd.scene.id.clone();
        inner.persist(|s| s.save_object(&scene_id, &o));
        let to = Visibility::Master;
        drop(inner);
        self.send(Outbound::to(
            to,
            ServerMsg::ObjectUpsert {
                scene_id,
                object: o,
            },
        ));
        Ok(())
    }

    fn delete_object(&self, id: &str) -> R {
        let mut inner = self.lock();
        let sd = inner
            .scenes
            .iter_mut()
            .find(|s| s.objects.iter().any(|x| x.id == id))
            .ok_or("Такого объекта нет.")?;
        sd.objects.retain(|x| x.id != id);
        let scene_id = sd.scene.id.clone();
        inner.persist(|s| s.delete_object(id));
        let to = Visibility::Master;
        drop(inner);
        self.send(Outbound::to(
            to,
            ServerMsg::ObjectRemove {
                scene_id,
                id: id.to_owned(),
            },
        ));
        Ok(())
    }

    fn create_note(&self, scene_id: &str, id: Option<String>, d: NoteDraft) -> R {
        let mut inner = self.lock();
        let id = inner.fresh_id(id)?;
        let n = note(id, d)?;
        inner
            .scene_mut(scene_id)
            .ok_or("Такой сцены нет.")?
            .notes
            .push(n.clone());
        inner.persist(|s| s.save_note(scene_id, &n));
        drop(inner);
        // Заметки — только мастеру, всегда.
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::NoteUpsert {
                scene_id: scene_id.to_owned(),
                note: n,
            },
        ));
        Ok(())
    }

    fn update_note(&self, id: &str, d: NoteDraft) -> R {
        let mut inner = self.lock();
        let mut n = note(id.to_owned(), d)?;
        let sd = inner
            .scenes
            .iter_mut()
            .find(|s| s.notes.iter().any(|x| x.id == id))
            .ok_or("Такой заметки нет.")?;
        let old = sd.notes.iter_mut().find(|x| x.id == id).unwrap();
        // Данные системы (правила ловушки) правкой заметки не теряются.
        n.system = std::mem::take(&mut old.system);
        *old = n.clone();
        let scene_id = sd.scene.id.clone();
        inner.persist(|s| s.save_note(&scene_id, &n));
        drop(inner);
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::NoteUpsert { scene_id, note: n },
        ));
        Ok(())
    }

    fn delete_note(&self, id: &str) -> R {
        let mut inner = self.lock();
        let sd = inner
            .scenes
            .iter_mut()
            .find(|s| s.notes.iter().any(|x| x.id == id))
            .ok_or("Такой заметки нет.")?;
        sd.notes.retain(|x| x.id != id);
        let scene_id = sd.scene.id.clone();
        inner.persist(|s| s.delete_note(id));
        drop(inner);
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::NoteRemove {
                scene_id,
                id: id.to_owned(),
            },
        ));
        Ok(())
    }

    // ------------------------------------------------------------------
    // Сцены
    // ------------------------------------------------------------------

    /// Новая картинка карты (из окна мастера). Число клеток пересчитывается.
    pub fn set_map(&self, scene_id: &str, map: MapImage) -> R {
        if let Some(reason) = self.read_only() {
            return Err(reason.to_owned());
        }
        self.edit_scene(scene_id, |s| {
            s.map = Some(map);
            fit_cells(&mut s.grid, s.map.as_ref());
            Ok(())
        })?;
        self.sync_players();
        Ok(())
    }

    pub(super) fn set_grid(&self, scene_id: &str, mut grid: Grid) -> R {
        let ok = (10..=500).contains(&grid.size)
            && (1..=100).contains(&grid.feet)
            && (1..=300).contains(&grid.cols)
            && (1..=300).contains(&grid.rows)
            && grid.offset_x.is_finite()
            && grid.offset_y.is_finite()
            && grid.offset_x.abs() < 10_000.0
            && grid.offset_y.abs() < 10_000.0;
        if !ok {
            return Err("Неверные параметры сетки.".into());
        }
        self.edit_scene(scene_id, move |s| {
            fit_cells(&mut grid, s.map.as_ref());
            s.grid = grid;
            Ok(())
        })?;
        self.clamp_tokens(scene_id);
        Ok(())
    }

    /// После смены сетки вернуть токены, оказавшиеся за краем поля.
    fn clamp_tokens(&self, scene_id: &str) {
        let mut inner = self.lock();
        let Some(sd) = inner.scene_mut(scene_id) else {
            return;
        };
        let grid = sd.scene.grid.clone();
        let mut moved = Vec::new();
        for t in &mut sd.tokens {
            let (c, r) = clamp_cell(&grid, t.size, t.col, t.row);
            if (c, r) != (t.col, t.row) {
                t.col = c;
                t.row = r;
                moved.push(t.clone());
            }
        }
        let out: Vec<_> = moved
            .into_iter()
            .map(|t| {
                inner.save_token(scene_id, &t);
                (Visibility::Master, t)
            })
            .collect();
        drop(inner);
        for (to, token) in out {
            self.send(Outbound::to(
                to,
                ServerMsg::TokenUpsert {
                    scene_id: scene_id.to_owned(),
                    token,
                },
            ));
        }
    }

    /// Изменить поля сцены и разослать её (игрокам — только активную).
    pub(super) fn edit_scene(
        &self,
        scene_id: &str,
        f: impl FnOnce(&mut rustforge_protocol::Scene) -> R,
    ) -> R {
        let mut inner = self.lock();
        let sd = inner.scene_mut(scene_id).ok_or("Такой сцены нет.")?;
        f(&mut sd.scene)?;
        let scene = sd.scene.clone();
        inner.persist(|s| s.save_scene(&scene));
        let to = Visibility::Master;
        drop(inner);
        self.send(Outbound::to(to, ServerMsg::Scene { scene }));
        self.send_library();
        Ok(())
    }

    /// Перетаскивание сцены в списке: новое место и папка.
    fn move_scene(&self, id: &str, before: Option<&str>, folder: Option<String>) -> R {
        let folder = folder
            .map(|f| f.trim().chars().take(MAX_FOLDER).collect::<String>())
            .filter(|f| !f.is_empty());
        let mut inner = self.lock();
        let campaign_id = inner
            .scenes
            .iter()
            .find(|s| s.scene.id == id)
            .map(|s| s.scene.campaign_id.clone())
            .ok_or("Такой сцены нет.")?;
        let mut order: Vec<String> = inner
            .ordered_scenes()
            .into_iter()
            .filter(|s| s.scene.campaign_id == campaign_id && s.scene.id != id)
            .map(|s| s.scene.id.clone())
            .collect();
        let at = before
            .and_then(|b| order.iter().position(|x| x == b))
            .unwrap_or(order.len());
        order.insert(at, id.to_owned());
        let c = inner
            .campaigns
            .iter()
            .position(|c| c.id == campaign_id)
            .ok_or("Такой кампании нет.")?;
        let mut campaign = inner.campaigns[c].clone();
        campaign.scene_order = order;
        let s = inner
            .scenes
            .iter()
            .position(|s| s.scene.id == id)
            .expect("сцена найдена выше");
        let mut scene = inner.scenes[s].scene.clone();
        scene.folder = folder;
        inner
            .store
            .transaction(|store| {
                store.save_campaign(&campaign)?;
                store.save_scene(&scene)
            })
            .map_err(|e| e.to_string())?;
        inner.campaigns[c] = campaign;
        inner.scenes[s].scene = scene.clone();
        self.send(Outbound::to(Visibility::Master, ServerMsg::Scene { scene }));
        drop(inner);
        self.send_library();
        Ok(())
    }

    fn edit_scene_folder(&self, id: &str, previous: Option<String>, name: Option<String>) -> R {
        let mut inner = self.lock();
        let i = inner
            .campaigns
            .iter()
            .position(|c| c.id == id)
            .ok_or("Такой кампании нет.")?;
        let mut campaign = inner.campaigns[i].clone();
        // У старых миров папка записана только на принадлежащих ей сценах.
        let mut folders: std::collections::BTreeSet<_> =
            campaign.scene_folders.into_iter().collect();
        folders.extend(
            inner
                .scenes
                .iter()
                .filter(|s| s.scene.campaign_id == id)
                .filter_map(|s| s.scene.folder.clone()),
        );
        if let Some(old) = &previous
            && !folders.remove(old)
        {
            return Err("Такой папки нет.".into());
        }
        if let Some(new) = &name
            && (new.trim().is_empty()
                || new.chars().count() > MAX_FOLDER
                || !folders.insert(new.clone()))
        {
            return Err("Введите уникальное название папки до 40 символов.".into());
        }
        let changes: Vec<_> = inner
            .scenes
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                previous.is_some() && s.scene.campaign_id == id && s.scene.folder == previous
            })
            .map(|(i, s)| {
                let mut scene = s.scene.clone();
                scene.folder = name.clone();
                (i, scene)
            })
            .collect();
        if name.is_none() && !changes.is_empty() {
            return Err("Переместите сцены из папки перед удалением.".into());
        }
        campaign.scene_folders = folders.into_iter().collect();
        inner
            .store
            .transaction(|store| {
                store.save_campaign(&campaign)?;
                for (_, scene) in &changes {
                    store.save_scene(scene)?;
                }
                Ok(())
            })
            .map_err(|e| e.to_string())?;
        inner.campaigns[i] = campaign;
        for (i, scene) in changes {
            inner.scenes[i].scene = scene.clone();
            self.send(Outbound::to(Visibility::Master, ServerMsg::Scene { scene }));
        }
        drop(inner);
        self.send_library();
        Ok(())
    }

    fn create_scene(&self, campaign_id: &str, id: Option<String>, name: &str) -> R {
        let name = title(name)?;
        let mut inner = self.lock();
        if !inner.campaigns.iter().any(|c| c.id == campaign_id) {
            return Err("Такой кампании нет.".into());
        }
        let id = inner.fresh_id(id)?;
        let scene = new_scene(campaign_id, Some(id), &name);
        inner.persist(|s| s.save_scene(&scene));
        inner.scenes.push(SceneData::new(scene));
        drop(inner);
        self.send_library();
        Ok(())
    }

    fn delete_scene(&self, scene_id: &str) -> R {
        let mut inner = self.lock();
        let campaign_id = &inner
            .scene(scene_id)
            .ok_or("Такой сцены нет.")?
            .scene
            .campaign_id;
        if inner.scenes.len() == 1 {
            return Err("Это последняя сцена мира — её нельзя удалить.".into());
        }
        if inner.fight_on(|id| id == scene_id) {
            return Err("Завершите бой, прежде чем удалить его сцену.".into());
        }
        let was_active = inner.active == scene_id;
        let (campaign_index, mut campaign) = inner.campaign_clock(campaign_id)?;
        let detour = campaign
            .detour
            .take_if(|d| d.world == scene_id || d.tactical == scene_id);
        let next = was_active.then(|| {
            detour
                .as_ref()
                .filter(|d| d.tactical == scene_id)
                .and_then(|d| inner.scene(&d.world))
                .or_else(|| inner.scenes.iter().find(|s| s.scene.id != scene_id))
                .expect("останется хотя бы одна сцена")
                .scene
                .id
                .clone()
        });
        let mut updated_maps = Vec::new();
        for (index, data) in inner.scenes.iter().enumerate() {
            if data.scene.id == scene_id || data.scene.campaign_id != campaign.id {
                continue;
            }
            if let Some(original) = &data.scene.world_map {
                let mut map = original.clone();
                map.remove_tactical_link(scene_id);
                if &map != original {
                    let mut scene = data.scene.clone();
                    scene.world_map = Some(map);
                    updated_maps.push((index, scene));
                }
            }
        }
        inner
            .store
            .delete_scene_and_update(scene_id, |store| {
                if detour.is_some() {
                    store.save_campaign(&campaign)?;
                }
                if let Some(next) = &next {
                    store.set_meta(META_ACTIVE, next)?;
                    store.set_meta(META_SPLIT, "")?;
                }
                for (_, scene) in &updated_maps {
                    store.save_scene(scene)?;
                }
                Ok(())
            })
            .map_err(|e| {
                tracing::error!("не удалось удалить сцену: {e:#}");
                "Не удалось удалить сцену.".to_owned()
            })?;
        if detour.is_some() {
            inner.campaigns[campaign_index] = campaign;
        }
        for (index, scene) in updated_maps {
            inner.scenes[index].scene = scene.clone();
            self.send(Outbound::to(Visibility::Master, ServerMsg::Scene { scene }));
        }
        inner.scenes.retain(|s| s.scene.id != scene_id);
        let stranded = inner.split.values().any(|id| id == scene_id);
        if let Some(next) = next {
            inner.active = next;
            inner.split.clear();
        } else if stranded {
            // Кто был на удалённой сцене, возвращается к остальным.
            inner.split.retain(|_, id| id != scene_id);
            inner.save_split();
        }
        drop(inner);
        if was_active || stranded {
            self.sync_players();
            self.send_combat();
        }
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::SceneRemove {
                scene_id: scene_id.to_owned(),
            },
        ));
        self.send_library();
        Ok(())
    }

    /// «Сцена для всех».
    pub(super) fn set_active(&self, scene_id: &str) -> R {
        let mut inner = self.lock();
        let campaign_id = inner
            .scene(scene_id)
            .ok_or("Такой сцены нет.")?
            .scene
            .campaign_id
            .clone();
        let (index, mut campaign) = inner.campaign_clock(&campaign_id)?;
        let returning = campaign
            .detour
            .as_ref()
            .is_some_and(|d| d.world == scene_id);
        if returning && inner.combat.is_some() {
            return Err("Завершите бой, прежде чем вернуться к маршруту.".into());
        }
        if returning {
            campaign.detour = None;
        }
        inner
            .store
            .transaction(|store| {
                store.set_meta(META_ACTIVE, scene_id)?;
                store.set_meta(META_SPLIT, "")?;
                if returning {
                    store.save_campaign(&campaign)?;
                }
                Ok(())
            })
            .map_err(|e| {
                tracing::error!("не удалось включить сцену: {e:#}");
                "Не удалось переключить сцену.".to_owned()
            })?;
        inner.active = scene_id.to_owned();
        inner.split.clear();
        if returning {
            inner.campaigns[index] = campaign;
        }
        drop(inner);
        // Новая сцена уходит игрокам целиком (`SceneSwitch`).
        self.sync_players();
        self.send_library();
        self.send_combat();
        Ok(())
    }

    // ------------------------------------------------------------------
    // Кампании и мир
    // ------------------------------------------------------------------

    fn create_campaign(&self, name: &str) -> R {
        let name = title(name)?;
        let mut inner = self.lock();
        let campaign = Campaign {
            id: new_id(),
            name,
            calendar: Default::default(),
            detour: None,
            scene_folders: Vec::new(),
            scene_order: Vec::new(),
            long_rests: Default::default(),
        };
        inner.persist(|s| s.save_campaign(&campaign));
        // В новой кампании сразу одна пустая сцена.
        let scene = new_scene(&campaign.id, None, "Новая сцена");
        inner.persist(|s| s.save_scene(&scene));
        inner.campaigns.push(campaign);
        inner.scenes.push(SceneData::new(scene));
        drop(inner);
        self.send_library();
        Ok(())
    }

    fn rename_campaign(&self, id: &str, name: &str) -> R {
        let name = title(name)?;
        let mut inner = self.lock();
        let c = inner
            .campaigns
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or("Такой кампании нет.")?;
        c.name = name;
        let c = c.clone();
        inner.persist(|s| s.save_campaign(&c));
        drop(inner);
        self.send_library();
        Ok(())
    }

    fn delete_campaign(&self, id: &str) -> R {
        let mut inner = self.lock();
        if !inner.campaigns.iter().any(|c| c.id == id) {
            return Err("Такой кампании нет.".into());
        }
        if inner.campaigns.len() == 1 {
            return Err("Это последняя кампания мира — её нельзя удалить.".into());
        }
        let doomed: Vec<String> = inner
            .scenes
            .iter()
            .filter(|s| s.scene.campaign_id == id)
            .map(|s| s.scene.id.clone())
            .collect();
        if inner.fight_on(|id| doomed.iter().any(|d| d == id)) {
            return Err("Завершите бой, прежде чем удалить его кампанию.".into());
        }
        let active_doomed = doomed.contains(&inner.active);
        inner.campaigns.retain(|c| c.id != id);
        inner.scenes.retain(|s| s.scene.campaign_id != id);
        if inner.scenes.is_empty() {
            let cid = inner.campaigns[0].id.clone();
            let scene = new_scene(&cid, None, "Новая сцена");
            inner.persist(|s| s.save_scene(&scene));
            inner.scenes.push(SceneData::new(scene));
        }
        for sid in &doomed {
            inner.persist(|s| s.delete_scene(sid));
        }
        inner.persist(|s| s.delete_campaign(id));
        drop(inner);
        if active_doomed {
            let next = self.lock().scenes[0].scene.id.clone();
            self.set_active(&next)?;
        }
        for scene_id in doomed {
            self.send(Outbound::to(
                Visibility::Master,
                ServerMsg::SceneRemove { scene_id },
            ));
        }
        self.send_library();
        Ok(())
    }

    fn set_world_picture(&self, asset: Option<String>) -> R {
        let asset = asset.filter(|a| !a.is_empty());
        let inner = self.lock();
        if let Some(a) = &asset
            && inner.store.asset_path(a).is_none()
        {
            return Err("Такой картинки в мире нет.".into());
        }
        inner.persist(|s| s.set_meta(super::META_PICTURE, asset.as_deref().unwrap_or("")));
        drop(inner);
        self.send_library();
        Ok(())
    }

    fn rename_world(&self, name: &str) -> R {
        let name = title(name)?;
        let mut inner = self.lock();
        inner.persist(|s| s.set_meta(META_NAME, &name));
        inner.world_name = name;
        drop(inner);
        self.send_library();
        Ok(())
    }

    // ------------------------------------------------------------------
    // Библиотека токенов
    // ------------------------------------------------------------------

    pub(super) fn save_template(&self, id: Option<String>, d: TemplateDraft) -> R {
        let mut inner = self.lock();
        let name = d
            .name
            .trim()
            .chars()
            .take(MAX_TOKEN_NAME)
            .collect::<String>();
        if name.is_empty() {
            return Err("У заготовки должно быть имя.".into());
        }
        check_size_color(d.size, &d.color)?;
        if d.img
            .as_ref()
            .is_some_and(|asset| inner.store.asset_path(asset).is_none())
        {
            return Err("Картинка портрета не найдена.".into());
        }
        let npc = npc_sheet(&*inner.system, d.npc)?;
        let id = match id {
            Some(id) if inner.templates.iter().any(|t| t.id == id) => id,
            other => inner.fresh_id(other)?,
        };
        let folder = inner
            .templates
            .iter()
            .find(|x| x.id == id)
            .and_then(|x| x.folder.clone());
        let t = TokenTemplate {
            id,
            kind: rustforge_protocol::NPC_KIND.into(),
            name,
            system: rustforge_protocol::TemplateData {
                size: d.size,
                color: d.color,
                note: d.note.trim().chars().take(60).collect(),
                npc,
            },
            img: d.img,
            // Правка заготовки не выкладывает её из папки.
            folder,
            ..Default::default()
        };
        inner.persist(|s| s.save_template(&t));
        match inner.templates.iter_mut().find(|x| x.id == t.id) {
            Some(slot) => *slot = t,
            None => inner.templates.push(t),
        }
        let templates = inner.templates.clone();
        drop(inner);
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::Templates { templates },
        ));
        Ok(())
    }

    fn delete_template(&self, id: &str) -> R {
        let mut inner = self.lock();
        inner.templates.retain(|t| t.id != id);
        inner.persist(|s| s.delete_template(id));
        let templates = inner.templates.clone();
        drop(inner);
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::Templates { templates },
        ));
        Ok(())
    }

    // ------------------------------------------------------------------
    // Папки каталогов
    // ------------------------------------------------------------------

    fn set_folder(&self, catalog: Catalog, id: &str, folder: Option<String>) -> R {
        let folder = folder
            .map(|f| f.trim().chars().take(MAX_FOLDER).collect::<String>())
            .filter(|f| !f.is_empty());
        let mut inner = self.lock();
        match catalog {
            Catalog::Actors => {
                let Some(c) = inner.characters.iter_mut().find(|c| c.id == id) else {
                    return Err("Такого персонажа нет.".into());
                };
                c.folder = folder;
                let c = c.clone();
                inner.persist(|s| s.save_character(&c.id, &c));
                let heroes = inner.heroes();
                drop(inner);
                self.send(Outbound::to(
                    character_vis(&c),
                    ServerMsg::CharacterUpsert {
                        character: Box::new(c),
                    },
                ));
                self.send(Outbound::to(Visibility::All, ServerMsg::Heroes { heroes }));
            }
            Catalog::Templates => {
                let Some(t) = inner.templates.iter_mut().find(|t| t.id == id) else {
                    return Err("Такой заготовки нет.".into());
                };
                t.folder = folder;
                let t = t.clone();
                inner.persist(|s| s.save_template(&t));
                let templates = inner.templates.clone();
                drop(inner);
                self.send(Outbound::to(
                    Visibility::Master,
                    ServerMsg::Templates { templates },
                ));
            }
            Catalog::RollTables => {
                let Some(t) = inner.roll_tables.iter_mut().find(|t| t.id == id) else {
                    return Err("Такой таблицы нет.".into());
                };
                t.folder = folder;
                let t = t.clone();
                inner.persist(|s| s.save_roll_table(&t));
                drop(inner);
                self.send_roll_tables();
            }
            Catalog::Items => {
                let Some(item) = inner.items.iter_mut().find(|i| i.id == id) else {
                    return Err("Такого предмета мира нет.".into());
                };
                item.folder = folder.clone();
                let item = item.clone();
                inner.persist(|s| s.save_item(&item));
                let Some(article) = inner.wiki.get(id).cloned() else {
                    return Ok(());
                };
                let mut article = article;
                article.meta.folder = folder;
                inner.wiki.put_world(article.clone());
                drop(inner);
                let meta = article.meta;
                if meta.visible {
                    self.send(Outbound::to(
                        Visibility::Players,
                        ServerMsg::WikiChanged { meta: meta.clone() },
                    ));
                }
                self.send(Outbound::to(
                    Visibility::Master,
                    ServerMsg::WikiChanged { meta },
                ));
            }
        }
        Ok(())
    }

    pub(super) fn send_library(&self) {
        let library = self.lock().library();
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::Library { library },
        ));
    }
}

impl Inner {
    fn check_object(&self, d: &ObjectDraft) -> R {
        self.check_object_position(d)?;
        if self.store.asset_path(&d.asset).is_none() {
            return Err("Картинка объекта не найдена.".into());
        }
        Ok(())
    }

    fn check_object_position(&self, d: &ObjectDraft) -> R {
        let finite = [d.x, d.y, d.w, d.h].iter().all(|v| v.is_finite());
        if !finite || d.w < 1.0 || d.h < 1.0 || d.w > 20_000.0 || d.h > 20_000.0 {
            return Err("Неверный размер объекта.".into());
        }
        Ok(())
    }
}

fn object(id: String, d: ObjectDraft) -> SceneObject {
    SceneObject {
        id,
        asset: d.asset,
        x: d.x,
        y: d.y,
        w: d.w,
        h: d.h,
        rotation: d.rotation % 360,
        hidden: d.hidden,
        roof: d.roof,
        order: d.order.clamp(-10_000, 10_000),
        system: Default::default(),
    }
}

fn note(id: String, d: NoteDraft) -> Result<Note, String> {
    if !(d.x.is_finite() && d.y.is_finite()) {
        return Err("Неверное место заметки.".into());
    }
    let title: String = d.title.trim().chars().take(MAX_TITLE).collect();
    Ok(Note {
        mechanism: d.mechanism,
        id,
        x: d.x,
        y: d.y,
        title: if title.is_empty() {
            "Заметка".into()
        } else {
            title
        },
        text: d.text.chars().take(MAX_NOTE).collect(),
        system: Default::default(),
    })
}

fn title(name: &str) -> Result<String, String> {
    let name: String = name.trim().chars().take(MAX_TITLE).collect();
    if name.is_empty() {
        return Err("Название не может быть пустым.".into());
    }
    Ok(name)
}

/// Число клеток по размеру карты (для гексов шаг по одной оси — size·√3/2).
pub(super) fn fit_cells(grid: &mut Grid, map: Option<&MapImage>) {
    let Some(map) = map else {
        return;
    };
    let size = f64::from(grid.size.max(1));
    let step = size * 3f64.sqrt() / 2.0;
    let (dx, dy) = match grid.kind {
        GridKind::HexRows => (size, step),
        GridKind::HexCols => (step, size),
        GridKind::Square | GridKind::None => (size, size),
    };
    let w = (f64::from(map.width) - f64::from(grid.offset_x)).max(1.0);
    let h = (f64::from(map.height) - f64::from(grid.offset_y)).max(1.0);
    grid.cols = ((w / dx).ceil() as u32).clamp(1, 300);
    grid.rows = ((h / dy).ceil() as u32).clamp(1, 300);
}

/// Наибольший неполный лист НПЦ (данные системы) в байтах JSON.
const MAX_NPC_SHEET: usize = 16 * 1024;

/// Неполный лист НПЦ: ресурсы — только известные системе, числа в пределах,
/// заметки и данные системы — не длиннее предела.
fn npc_sheet(
    system: &dyn rustforge_system_api::GameSystem,
    mut npc: rustforge_protocol::TemplateNpc,
) -> Result<rustforge_protocol::TemplateNpc, String> {
    let defs = system.resources();
    npc.resources
        .retain(|id, _| defs.iter().any(|r| &r.id == id));
    for v in npc.resources.values_mut() {
        v.max = v.max.min(9999);
        v.current = v.current.min(v.max);
        v.temp = v.temp.min(9999);
    }
    npc.bars.retain(|b| npc.resources.contains_key(b));
    npc.bars.dedup();
    npc.bars.truncate(rustforge_protocol::combat::MAX_BARS);
    npc.stat = npc
        .stat
        .map(|s| s.trim().chars().take(64).collect::<String>())
        .filter(|s| !s.is_empty());
    npc.notes = npc.notes.trim().chars().take(4000).collect();
    let size = serde_json::to_vec(&npc.data).map_or(usize::MAX, |v| v.len());
    if size > MAX_NPC_SHEET {
        return Err("Лист НПЦ слишком большой.".into());
    }
    Ok(npc)
}

/// Имя без номера на конце: «Гоблин-воин 2» → («Гоблин-воин», Some(2)).
fn split_number(name: &str) -> (&str, Option<u32>) {
    match name.rsplit_once(' ') {
        Some((base, n)) if !base.is_empty() => match n.parse::<u32>() {
            Ok(n) => (base, Some(n)),
            Err(_) => (name, None),
        },
        _ => (name, None),
    }
}

/// Дать новому токену номер, если на сцене уже есть такие же существа.
/// Первый, ещё без номера, становится «… 1» — его и возвращаем для сохранения.
fn number_twins(
    sd: &mut rustforge_system_api::SceneData,
    token: &mut rustforge_protocol::Token,
) -> Option<rustforge_protocol::Token> {
    let base = split_number(token.name.trim()).0.to_owned();
    if base.is_empty() {
        return None;
    }
    let mut max = 0;
    let mut plain = None;
    for (i, t) in sd.tokens.iter().enumerate() {
        if t.character.is_some() {
            continue;
        }
        match split_number(t.name.trim()) {
            (b, Some(n)) if b == base => max = max.max(n),
            _ if t.name.trim() == base => plain = Some(i),
            _ => {}
        }
    }
    if max == 0 && plain.is_none() {
        return None;
    }
    let renamed = plain.map(|i| {
        max = max.max(1);
        let first = &mut sd.tokens[i];
        first.name = format!("{base} 1");
        first.clone()
    });
    token.name = format!("{base} {}", max + 1);
    renamed
}
