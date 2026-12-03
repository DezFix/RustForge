//! Намерения мастера: содержимое сцен, сцены, кампании, библиотека токенов.

use rustforge_protocol::{
    Campaign, ClientMsg, Grid, GridKind, MASTER_ID, MapImage, Note, NoteDraft, ObjectDraft,
    SceneObject, ServerMsg, TemplateDraft, Token, TokenDraft, TokenTemplate,
};

use super::{
    Inner, META_ACTIVE, META_NAME, Outbound, SceneData, Table, Visibility, new_id, new_scene,
};

const MAX_TOKEN_NAME: usize = 40;
const MAX_TITLE: usize = 60;
const MAX_NOTE: usize = 4000;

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
            ClientMsg::SaveTemplate { id, template } => self.save_template(id, template),
            ClientMsg::DeleteTemplate { id } => self.delete_template(&id),
            // Общие намерения разбираются в `act`.
            _ => Ok(()),
        }
    }

    // ------------------------------------------------------------------
    // Токены
    // ------------------------------------------------------------------

    pub(super) fn move_token(&self, actor: &str, id: &str, col: i32, row: i32) -> R {
        let mut inner = self.lock();
        let active = inner.active.clone();
        let Some((si, ti)) = inner.find_token(id) else {
            return Err("Такого токена нет.".into());
        };
        let sd = &mut inner.scenes[si];
        let t = &mut sd.tokens[ti];
        let is_master = actor == MASTER_ID;
        let can =
            is_master || (sd.scene.id == active && !t.hidden && t.owner.as_deref() == Some(actor));
        let (c, r) = clamp_cell(&sd.scene.grid, t.size, col, row);
        let real = t.clone();
        if !can {
            drop(inner);
            self.bounce(actor, &real);
            return Err("Это не ваш токен.".into());
        }
        if !is_master {
            drop(inner);
            // Стены и закрытые двери игрок не проходит.
            if self.wall_in_way(&real, c, r) {
                self.bounce(actor, &real);
                return Err("Там стена.".into());
            }
            inner = self.lock();
        }
        let Some((si, ti)) = inner.find_token(id) else {
            return Err("Такого токена нет.".into());
        };
        let sd = &mut inner.scenes[si];
        let t = &mut sd.tokens[ti];
        t.col = c;
        t.row = r;
        let token = t.clone();
        let scene_id = sd.scene.id.clone();
        inner.save_token(&scene_id, &token);
        let to = Visibility::Master;
        drop(inner);
        self.send(Outbound::to(to, ServerMsg::TokenUpsert { scene_id, token }));
        Ok(())
    }

    /// Вернуть токен на место у того, кто пытался его сдвинуть (если он его видит).
    fn bounce(&self, actor: &str, real: &Token) {
        let shown = self
            .lock()
            .shown
            .tokens
            .iter()
            .find(|t| t.id == real.id)
            .cloned();
        if let Some(token) = shown {
            let scene_id = self.lock().shown.scene.id.clone();
            self.send(Outbound::to(
                Visibility::Only(vec![actor.to_owned()]),
                ServerMsg::TokenUpsert { scene_id, token },
            ));
        }
    }

    fn create_token(&self, scene_id: &str, id: Option<String>, draft: TokenDraft) -> R {
        let mut inner = self.lock();
        let id = inner.fresh_id(id)?;
        let grid = inner
            .scene(scene_id)
            .ok_or("Такой сцены нет.")?
            .scene
            .grid
            .clone();
        let token = inner.make_token(id, draft, &grid)?;
        inner
            .scene_mut(scene_id)
            .unwrap()
            .tokens
            .push(token.clone());
        inner.save_token(scene_id, &token);
        let to = Visibility::Master;
        drop(inner);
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
        let token = inner.make_token(id.to_owned(), draft, &grid)?;
        inner.scenes[si].tokens[ti] = token.clone();
        let scene_id = inner.scenes[si].scene.id.clone();
        inner.save_token(&scene_id, &token);
        let to = Visibility::Master;
        drop(inner);
        // Игрокам (если токен им виден) — через `sync_players`.
        self.send(Outbound::to(to, ServerMsg::TokenUpsert { scene_id, token }));
        Ok(())
    }

    fn delete_token(&self, id: &str) -> R {
        let mut inner = self.lock();
        let (si, ti) = inner.find_token(id).ok_or("Такого токена нет.")?;
        let token = inner.scenes[si].tokens.remove(ti);
        let scene_id = inner.scenes[si].scene.id.clone();
        if let Err(e) = inner.store.delete_token(id) {
            tracing::error!("не удалось удалить токен: {e:#}");
        }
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
        inner.check_object(&d)?;
        let o = object(id.to_owned(), d);
        let sd = inner
            .scenes
            .iter_mut()
            .find(|s| s.objects.iter().any(|x| x.id == id))
            .ok_or("Такого объекта нет.")?;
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
        let n = note(id.to_owned(), d)?;
        let sd = inner
            .scenes
            .iter_mut()
            .find(|s| s.notes.iter().any(|x| x.id == id))
            .ok_or("Такой заметки нет.")?;
        *sd.notes.iter_mut().find(|x| x.id == id).unwrap() = n.clone();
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
        self.edit_scene(scene_id, |s| {
            s.map = Some(map);
            fit_cells(&mut s.grid, s.map.as_ref());
            Ok(())
        })?;
        self.sync_players();
        Ok(())
    }

    fn set_grid(&self, scene_id: &str, mut grid: Grid) -> R {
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
        if inner.scene(scene_id).is_none() {
            return Err("Такой сцены нет.".into());
        }
        if inner.scenes.len() == 1 {
            return Err("Это последняя сцена мира — её нельзя удалить.".into());
        }
        let was_active = inner.active == scene_id;
        inner.scenes.retain(|s| s.scene.id != scene_id);
        inner.persist(|s| s.delete_scene(scene_id));
        drop(inner);
        if was_active {
            let next = self.lock().scenes[0].scene.id.clone();
            self.set_active(&next)?;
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
        inner.scene(scene_id).ok_or("Такой сцены нет.")?;
        inner.active = scene_id.to_owned();
        inner.persist(|s| s.set_meta(META_ACTIVE, scene_id));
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
        let campaign = Campaign { id: new_id(), name };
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

    fn save_template(&self, id: Option<String>, d: TemplateDraft) -> R {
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
        let id = match id {
            Some(id) if inner.templates.iter().any(|t| t.id == id) => id,
            other => inner.fresh_id(other)?,
        };
        let t = TokenTemplate {
            id,
            name,
            size: d.size,
            color: d.color,
            note: d.note.trim().chars().take(60).collect(),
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

    fn send_library(&self) {
        let library = self.lock().library();
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::Library { library },
        ));
    }
}

impl Inner {
    pub(super) fn find_token(&self, id: &str) -> Option<(usize, usize)> {
        self.scenes
            .iter()
            .enumerate()
            .find_map(|(si, s)| s.tokens.iter().position(|t| t.id == id).map(|ti| (si, ti)))
    }

    /// id от клиента (для отмены/повтора) или новый.
    pub(super) fn fresh_id(&self, id: Option<String>) -> Result<String, String> {
        let Some(id) = id else {
            return Ok(new_id());
        };
        let ok = !id.is_empty()
            && id.len() <= 64
            && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        if !ok {
            return Err("Некорректный id.".into());
        }
        let taken = self.scenes.iter().any(|s| {
            s.scene.id == id
                || s.tokens.iter().any(|t| t.id == id)
                || s.objects.iter().any(|o| o.id == id)
                || s.notes.iter().any(|n| n.id == id)
                || s.walls.iter().any(|w| w.id == id)
                || s.lights.iter().any(|l| l.id == id)
        }) || self.templates.iter().any(|t| t.id == id)
            || self.characters.iter().any(|c| c.id == id);
        if taken {
            return Err("Такой id уже занят.".into());
        }
        Ok(id)
    }

    fn make_token(&self, id: String, d: TokenDraft, grid: &Grid) -> Result<Token, String> {
        let name: String = d.name.trim().chars().take(MAX_TOKEN_NAME).collect();
        if name.is_empty() {
            return Err("У токена должно быть имя.".into());
        }
        check_size_color(d.size, &d.color)?;
        if let Some(owner) = &d.owner
            && !self.players.iter().any(|p| &p.stored.id == owner)
        {
            return Err("Нет такого игрока.".into());
        }
        // Токен героя принадлежит тому, кто играет героем; хиты — из листа героя.
        let (owner, hp) = match &d.character {
            Some(hero) => {
                let c = self
                    .characters
                    .iter()
                    .find(|c| &c.id == hero)
                    .ok_or("Такого героя нет.")?;
                (
                    c.owner.clone(),
                    Some(rustforge_protocol::combat::TokenHp {
                        current: c.derived.hp,
                        max: c.derived.hp_max,
                        temp: c.sheet.hp.temp,
                    }),
                )
            }
            None => (d.owner, d.hp),
        };
        let conditions: Vec<String> = d
            .conditions
            .into_iter()
            .filter(|c| rustforge_wiki::condition_ids().any(|x| x == c))
            .collect();
        let (col, row) = clamp_cell(grid, d.size, d.col, d.row);
        Ok(Token {
            id,
            name,
            col,
            row,
            size: d.size,
            color: d.color,
            owner,
            hidden: d.hidden,
            character: d.character,
            hp,
            conditions,
            stat: d.stat,
            health: None,
            vision: d.vision.map(|v| rustforge_protocol::vision::TokenVision {
                darkvision: v.darkvision.min(1000),
                bright: v.bright.min(1000),
                dim: v.dim.min(1000),
            }),
        })
    }

    fn check_object(&self, d: &ObjectDraft) -> R {
        let finite = [d.x, d.y, d.w, d.h].iter().all(|v| v.is_finite());
        if !finite || d.w < 1.0 || d.h < 1.0 || d.w > 20_000.0 || d.h > 20_000.0 {
            return Err("Неверный размер объекта.".into());
        }
        if self.store.asset_path(&d.asset).is_none() {
            return Err("Картинка объекта не найдена.".into());
        }
        Ok(())
    }

    pub(super) fn save_token(&self, scene_id: &str, token: &Token) {
        self.persist(|s| s.save_token(scene_id, token));
    }

    /// Записать изменение; ошибку диска — в журнал (состояние в памяти уже верное).
    pub(super) fn persist(&self, f: impl FnOnce(&rustforge_storage::Store) -> anyhow::Result<()>) {
        if let Err(e) = f(&self.store) {
            tracing::error!("не удалось сохранить мир: {e:#}");
        }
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
    }
}

fn note(id: String, d: NoteDraft) -> Result<Note, String> {
    if !(d.x.is_finite() && d.y.is_finite()) {
        return Err("Неверное место заметки.".into());
    }
    let title: String = d.title.trim().chars().take(MAX_TITLE).collect();
    Ok(Note {
        id,
        x: d.x,
        y: d.y,
        title: if title.is_empty() {
            "Заметка".into()
        } else {
            title
        },
        text: d.text.chars().take(MAX_NOTE).collect(),
    })
}

fn title(name: &str) -> Result<String, String> {
    let name: String = name.trim().chars().take(MAX_TITLE).collect();
    if name.is_empty() {
        return Err("Название не может быть пустым.".into());
    }
    Ok(name)
}

fn check_size_color(size: u8, color: &str) -> R {
    if !(1..=4).contains(&size) {
        return Err("Размер токена — от 1 до 4 клеток.".into());
    }
    let hex = color.len() == 7
        && color.starts_with('#')
        && color[1..].chars().all(|c| c.is_ascii_hexdigit());
    if !hex {
        return Err("Цвет должен быть в виде #rrggbb.".into());
    }
    Ok(())
}

fn clamp_cell(grid: &Grid, size: u8, col: i32, row: i32) -> (i32, i32) {
    let max_col = (grid.cols as i32 - i32::from(size)).max(0);
    let max_row = (grid.rows as i32 - i32::from(size)).max(0);
    (col.clamp(0, max_col), row.clamp(0, max_row))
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
