//! Герои: создание, правка листа, владельцы, портреты, броски с листа.
//!
//! Права: игрок правит только своих героев, мастер — всех. Лист целиком видят
//! владелец и мастер; краткую сводку ([`HeroSummary`]) — все (выбор героя при
//! входе, занятые портреты галереи).

use rustforge_core::dice::Formula;
use rustforge_core::hero::{
    self, average_hp, derive, level_up, random_sheet, roll_abilities, sanitize,
};
use rustforge_core::rules;
use rustforge_protocol::character::AbilityMethod;
use rustforge_protocol::combat::{RollEffect, TokenHp};
use rustforge_protocol::{
    Audience, Character, CharacterStart, ChatBody, ClientMsg, HeroSummary, MASTER_ID, Portrait,
    ServerMsg, Sheet, SheetRoll,
};

use super::{Inner, Outbound, Table, Visibility};

type R = Result<(), String>;

/// Сколько героев может завести один игрок.
const MAX_HEROES_PER_PLAYER: usize = 10;

impl Table {
    pub(super) fn place_library_hero(
        &self,
        scene_id: &str,
        id: String,
        sheet: Sheet,
        mut draft: rustforge_protocol::TokenDraft,
    ) -> R {
        let mut inner = self.lock();
        let id = inner.fresh_id(Some(id))?;
        let hero_id = inner.fresh_id(None)?;
        let scene = inner.scene(scene_id).ok_or("Такой сцены нет.")?;
        let base = import_base(&sheet);
        let mut sheet = sanitize(sheet, &base);
        sheet.portrait = inner.check_portrait(None, sheet.portrait.take())?;
        inner.clean_imported_items(&mut sheet.inventory);
        for item in &mut sheet.inventory {
            item.id = super::new_id();
        }
        let derived = derive(&sheet);
        if !derived.issues.is_empty() {
            return Err("Сохранить на сцене можно только готового героя.".into());
        }
        let hero = Character {
            id: hero_id.clone(),
            owner: None,
            master_controlled: false,
            draft: false,
            sheet,
            derived,
        };
        draft.character = None;
        draft.owner = None;
        draft.name = hero.sheet.name.clone();
        draft.color = hero.sheet.color.clone();
        draft.hp = Some(TokenHp {
            current: hero.derived.hp,
            max: hero.derived.hp_max,
            temp: hero.sheet.hp.temp,
        });
        let mut token = inner.make_token(id, draft, &scene.scene.grid)?;
        token.character = Some(hero_id);
        token.health = hero.sheet.hp.life_status().map(str::to_owned);
        inner
            .store
            .transaction(|s| {
                s.save_character(&hero)?;
                s.save_token(scene_id, &token)
            })
            .map_err(|e| e.to_string())?;
        inner.characters.push(hero.clone());
        inner
            .scene_mut(scene_id)
            .unwrap()
            .tokens
            .push(token.clone());
        drop(inner);
        self.character_changed(&hero);
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::TokenUpsert {
                scene_id: scene_id.into(),
                token,
            },
        ));
        self.send_library();
        Ok(())
    }

    pub(super) fn hero_act(&self, actor: &str, msg: ClientMsg) -> R {
        match msg {
            ClientMsg::CreateCharacter { id, start } => self.create_character(actor, id, start),
            ClientMsg::UpdateCharacter { id, sheet } => self.update_character(actor, &id, *sheet),
            ClientMsg::RerollCharacter { id } => self.reroll_character(actor, &id),
            ClientMsg::RollAbilities { id } => self.roll_character_abilities(actor, &id),
            ClientMsg::FinishCharacter { id } => self.finish_character(actor, &id),
            ClientMsg::DeleteCharacter { id } => self.delete_character(actor, &id),
            ClientMsg::ClaimCharacter { id } => self.set_owner(actor, &id, Some(actor.to_owned())),
            ClientMsg::ReleaseCharacter { id } => self.set_owner(actor, &id, None),
            ClientMsg::AssignCharacter { id, owner } => {
                if actor != MASTER_ID {
                    return Err("Это может только мастер.".into());
                }
                self.set_owner(actor, &id, owner)
            }
            ClientMsg::SetCharacterControl {
                id,
                master_controlled,
            } => self.set_character_control(actor, &id, master_controlled),
            ClientMsg::LevelUp { id, roll_hp } => self.level_up_character(actor, &id, roll_hp),
            ClientMsg::SheetRoll { id, roll, audience } => {
                self.sheet_roll(actor, &id, roll, audience)
            }
            _ => Ok(()),
        }
    }

    fn create_character(&self, actor: &str, id: Option<String>, start: CharacterStart) -> R {
        let mut inner = self.lock();
        let id = inner.fresh_id(id)?;
        let is_master = actor == MASTER_ID;
        if !is_master && inner.economy_active && matches!(&start, CharacterStart::Import { .. }) {
            return Err("В мире с экономикой героев из файла импортирует мастер.".into());
        }
        if !is_master
            && inner
                .characters
                .iter()
                .filter(|c| c.owner.as_deref() == Some(actor))
                .count()
                >= MAX_HEROES_PER_PLAYER
        {
            return Err(format!(
                "Не больше {MAX_HEROES_PER_PLAYER} героев на игрока."
            ));
        }
        let (sheet, draft) = match start {
            CharacterStart::Blank => {
                let color = inner.author(actor).color;
                (
                    Sheet {
                        color,
                        ..Sheet::default()
                    },
                    true,
                )
            }
            CharacterStart::Random => {
                let taken = inner.taken_gallery(None);
                (random_sheet(&mut inner.rng, &taken), true)
            }
            CharacterStart::Import { sheet } => {
                let base = import_base(&sheet);
                let mut s = sanitize(*sheet, &base);
                s.portrait = inner.check_portrait(None, s.portrait.take()).ok().flatten();
                inner.clean_imported_items(&mut s.inventory);
                let draft = !derive(&s).issues.is_empty();
                (s, draft)
            }
        };
        let mut c = Character {
            id,
            owner: (!is_master).then(|| actor.to_owned()),
            master_controlled: false,
            draft,
            derived: derive(&sheet),
            sheet,
        };
        // Портрет случайного героя выбран из свободных, но проверим ещё раз.
        c.sheet.portrait = inner
            .check_portrait(None, c.sheet.portrait.take())
            .ok()
            .flatten();
        inner.characters.push(c.clone());
        inner.persist(|s| s.save_character(&c));
        drop(inner);
        self.character_changed(&c);
        Ok(())
    }

    fn update_character(&self, actor: &str, id: &str, mut sheet: Sheet) -> R {
        let mut inner = self.lock();
        let i = inner.editable(actor, id)?;
        let old = inner.characters[i].sheet.clone();
        // Изменения листа не должны возвращать уже переданные или израсходованные предметы.
        sheet.inventory.clone_from(&old.inventory);
        let mut new = sanitize(sheet, &old);
        new.hp.death_successes = old.hp.death_successes;
        new.hp.death_failures = old.hp.death_failures;
        if old.hp.life_status() == Some("Мёртв") && actor != MASTER_ID {
            new.hp.current = Some(0);
        }
        if new.hp.current != Some(0) {
            new.hp.death_successes = 0;
            new.hp.death_failures = 0;
        }
        new.resources_spent = old.resources_spent;
        if actor != MASTER_ID {
            new.xp = old.xp;
        }
        if inner.economy_active
            && actor != MASTER_ID
            && (!inner.characters[i].draft
                || (new.class_kit == old.class_kit
                    && new.background_kit == old.background_kit
                    && new.class == old.class
                    && new.background == old.background))
        {
            new.coins = old.coins;
        }
        if !inner.characters[i].draft {
            new.inventory.clone_from(&old.inventory);
        } else if new.class_kit != old.class_kit
            || new.background_kit != old.background_kit
            || new.class != old.class
            || new.background != old.background
        {
            // Предметы с UUID выданы отдельно и переживают смену стартового набора.
            let mut acquired: Vec<_> = old
                .inventory
                .iter()
                .filter(|it| !it.id.starts_with('i'))
                .cloned()
                .collect();
            new.inventory
                .truncate(hero::MAX_INVENTORY_ITEMS.saturating_sub(acquired.len()));
            new.inventory.append(&mut acquired);
        }
        let mut denied = None;
        match inner.check_portrait(Some(id), new.portrait.take()) {
            Ok(p) => new.portrait = p,
            Err(e) => {
                new.portrait = old.portrait.clone();
                denied = Some(e);
            }
        }
        let c = &mut inner.characters[i];
        c.derived = derive(&new);
        c.sheet = new;
        let c = c.clone();
        inner.persist(|s| s.save_character(&c));
        drop(inner);
        self.character_changed(&c);
        denied.map_or(Ok(()), Err)
    }

    fn reroll_character(&self, actor: &str, id: &str) -> R {
        let mut inner = self.lock();
        let i = inner.editable(actor, id)?;
        if !inner.characters[i].draft {
            return Err("Готового героя нельзя перегенерировать.".into());
        }
        let taken = inner.taken_gallery(Some(id));
        let sheet = random_sheet(&mut inner.rng, &taken);
        let c = &mut inner.characters[i];
        c.derived = derive(&sheet);
        c.sheet = sheet;
        let c = c.clone();
        inner.persist(|s| s.save_character(&c));
        drop(inner);
        self.character_changed(&c);
        Ok(())
    }

    /// Броски 4d6 ×6 делает сервер — и показывает их в летописи.
    fn roll_character_abilities(&self, actor: &str, id: &str) -> R {
        let mut inner = self.lock();
        let i = inner.editable(actor, id)?;
        if !inner.characters[i].draft {
            return Err("Характеристики бросают только при создании героя.".into());
        }
        let rolled = roll_abilities(&mut inner.rng);
        let c = &mut inner.characters[i];
        c.sheet.rolled = rolled.clone();
        c.sheet.base = [0; 6];
        c.sheet.method = AbilityMethod::Roll;
        c.derived = derive(&c.sheet);
        let c = c.clone();
        inner.persist(|s| s.save_character(&c));
        drop(inner);
        self.character_changed(&c);
        let list = rolled
            .iter()
            .map(u8::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        let name = hero_name(&c);
        self.post(
            actor,
            Audience::Public,
            ChatBody::Text {
                text: format!("{name}: характеристики 4d6 — {list}"),
            },
        )
    }

    fn finish_character(&self, actor: &str, id: &str) -> R {
        let mut inner = self.lock();
        let i = inner.editable(actor, id)?;
        let c = &mut inner.characters[i];
        if let Some(issue) = c.derived.issues.first() {
            return Err(format!("Герой ещё не готов: {}", issue.text));
        }
        c.draft = false;
        let c = c.clone();
        inner.persist(|s| s.save_character(&c));
        drop(inner);
        self.character_changed(&c);
        Ok(())
    }

    fn delete_character(&self, actor: &str, id: &str) -> R {
        let mut inner = self.lock();
        let i = inner.editable(actor, id)?;
        let c = inner.characters.remove(i);
        inner.persist(|s| s.delete_character(id));
        let tokens = inner.rebind_tokens(id, None, true);
        let heroes = inner.heroes();
        drop(inner);
        self.send_tokens(tokens);
        self.send(Outbound::to(
            character_vis(&c),
            ServerMsg::CharacterRemove { id: c.id.clone() },
        ));
        self.send(Outbound::to(Visibility::All, ServerMsg::Heroes { heroes }));
        Ok(())
    }

    /// Сменить владельца: игрок берёт свободного или отказывается от своего,
    /// мастер назначает любого.
    fn set_owner(&self, actor: &str, id: &str, owner: Option<String>) -> R {
        let mut inner = self.lock();
        let i = inner
            .characters
            .iter()
            .position(|c| c.id == id)
            .ok_or("Такого героя нет.")?;
        let current = inner.characters[i].owner.clone();
        if actor != MASTER_ID {
            if inner.characters[i].master_controlled {
                return Err("Героем управляет мастер.".into());
            }
            if owner.is_some() && current.is_some() && current.as_deref() != Some(actor) {
                return Err("Этим героем уже играет другой игрок.".into());
            }
            if owner.is_none() && current.as_deref() != Some(actor) {
                return Err("Это не ваш герой.".into());
            }
        }
        if let Some(o) = &owner
            && !inner.players.iter().any(|p| &p.stored.id == o)
        {
            return Err("Нет такого игрока.".into());
        }
        if current == owner {
            return Ok(());
        }
        let old = inner.characters[i].clone();
        inner.characters[i].owner = owner.clone();
        inner.characters[i].master_controlled = false;
        let c = inner.characters[i].clone();
        inner.persist(|s| s.save_character(&c));
        let tokens = inner.rebind_tokens(id, owner, false);
        drop(inner);
        self.send_tokens(tokens);
        // Прежний владелец лист больше не видит.
        if let Some(prev) = old.owner {
            self.send(Outbound::to(
                Visibility::Only(vec![prev]),
                ServerMsg::CharacterRemove { id: id.to_owned() },
            ));
        }
        self.character_changed(&c);
        Ok(())
    }

    fn set_character_control(&self, actor: &str, id: &str, master_controlled: bool) -> R {
        if actor != MASTER_ID {
            return Err("Это может только мастер.".into());
        }
        let mut inner = self.lock();
        let i = inner.editable(actor, id)?;
        let mut c = inner.characters[i].clone();
        if c.owner.is_none() || c.draft {
            return Err("Передать управление можно только готовому герою игрока.".into());
        }
        if c.master_controlled == master_controlled {
            return Ok(());
        }
        c.master_controlled = master_controlled;
        inner.store.save_character(&c).map_err(|e| {
            tracing::error!("не удалось передать управление героем: {e:#}");
            "Не удалось сохранить управление героем.".to_owned()
        })?;
        let to = character_vis(&c);
        inner.characters[i] = c.clone();
        self.send(Outbound::to(
            to,
            ServerMsg::CharacterUpsert {
                character: Box::new(c),
            },
        ));
        Ok(())
    }

    fn level_up_character(&self, actor: &str, id: &str, roll_hp: bool) -> R {
        let mut inner = self.lock();
        let i = inner.editable(actor, id)?;
        if inner.characters[i].draft {
            return Err("Сначала завершите создание героя.".into());
        }
        let sheet = &inner.characters[i].sheet;
        if actor != MASTER_ID && hero::next_level_xp(sheet.level).is_none_or(|xp| sheet.xp < xp) {
            return Err("У героя пока недостаточно опыта для повышения уровня.".into());
        }
        let die = inner.characters[i].derived.hit_die;
        let roll = roll_hp.then(|| {
            let f = Formula::parse(&format!("1d{die}")).expect("кость хитов");
            f.roll(&mut inner.rng)
        });
        let gain = roll
            .as_ref()
            .map_or(average_hp(die), |r| r.total.clamp(1, i32::from(die)) as u8);
        let c = &mut inner.characters[i];
        level_up(&mut c.sheet, gain)?;
        c.derived = derive(&c.sheet);
        let c = c.clone();
        inner.persist(|s| s.save_character(&c));
        drop(inner);
        self.character_changed(&c);
        let name = hero_name(&c);
        if let Some(roll) = roll {
            self.post(
                actor,
                Audience::Public,
                ChatBody::Roll {
                    label: Some(format!("{name}: хиты за {} уровень", c.sheet.level)),
                    roll,
                    effect: None,
                },
            )?;
        }
        self.post(
            actor,
            Audience::Public,
            ChatBody::Text {
                text: format!("{name} достигает {} уровня!", c.sheet.level),
            },
        )
    }

    fn sheet_roll(&self, actor: &str, id: &str, roll: SheetRoll, audience: Audience) -> R {
        let mut inner = self.lock();
        let i = inner.editable(actor, id)?;
        let c = &inner.characters[i];
        if roll == SheetRoll::DeathSave {
            return self.death_save(&mut inner, actor, i, audience);
        }
        if c.derived.hp == 0 {
            return Err("Герой не может действовать при нуле хитов.".into());
        }
        if roll == SheetRoll::HitDie {
            if c.sheet.hp.dice_used >= c.sheet.level {
                return Err("Кости хитов закончились — нужен долгий отдых.".into());
            }
            if c.derived.hp == 0 || inner.hero_in_combat(id) {
                return Err("Тратить кости хитов можно вне боя при наличии хитов.".into());
            }
        }
        let (mut formula, mut label) = hero::sheet_formula(&c.sheet, &c.derived, &roll)?;
        let scene = inner.active_scene();
        if let Some(token) = scene
            .tokens
            .iter()
            .find(|t| t.character.as_deref() == Some(id))
            && let Some((adjusted, reason)) = super::battle::sheet_modifier(token, &roll, &formula)
        {
            formula = adjusted;
            label.push_str(&format!(" · {reason}"));
        }
        // Урон и лечение можно «Применить» к токенам прямо из летописи.
        let effect = match &roll {
            SheetRoll::Damage { .. } => Some(RollEffect::Damage),
            SheetRoll::SpellEffect { spell } => Some(
                if rules::spell(spell).is_some_and(|s| s.summary.contains("восстанавлива"))
                {
                    RollEffect::Healing
                } else {
                    RollEffect::Damage
                },
            ),
            _ => None,
        };
        let result = Formula::parse(&formula)?.roll(&mut inner.rng);
        // Кость хитов сразу лечит.
        let healed = if roll == SheetRoll::HitDie {
            let c = &mut inner.characters[i];
            c.sheet.hp.dice_used += 1;
            let max = i32::from(c.derived.hp_max);
            let now = i32::from(c.derived.hp);
            c.sheet.hp.current = Some((now + result.total.max(1)).min(max) as u16);
            c.derived = derive(&c.sheet);
            let c = c.clone();
            inner.persist(|s| s.save_character(&c));
            Some(c)
        } else {
            None
        };
        drop(inner);
        if let Some(c) = healed {
            self.character_changed(&c);
        }
        self.post(
            actor,
            audience,
            ChatBody::Roll {
                label: Some(label),
                roll: result,
                effect,
            },
        )
    }

    // ------------------------------------------------------------------

    /// Разослать изменения героя: лист — владельцу и мастеру, сводку — всем.
    fn character_changed(&self, c: &Character) {
        // Токены героя показывают его хиты.
        let mut inner = self.lock();
        let Some(c) = inner
            .characters
            .iter()
            .find(|current| current.id == c.id)
            .cloned()
        else {
            return;
        };
        let hp = TokenHp {
            current: c.derived.hp,
            max: c.derived.hp_max,
            temp: c.sheet.hp.temp,
        };
        let mut synced = Vec::new();
        for si in 0..inner.scenes.len() {
            for ti in 0..inner.scenes[si].tokens.len() {
                let t = &mut inner.scenes[si].tokens[ti];
                let status = c.sheet.hp.life_status().map(str::to_owned);
                if t.character.as_deref() == Some(c.id.as_str())
                    && (t.hp != Some(hp) || t.health != status)
                {
                    t.health = status;
                    t.hp = Some(hp);
                    let t = t.clone();
                    let scene_id = inner.scenes[si].scene.id.clone();
                    inner.save_token(&scene_id, &t);
                    let to = Visibility::Master;
                    synced.push((scene_id, t, to));
                }
            }
        }
        self.send_tokens(synced);
        let heroes = inner.heroes();
        self.send(Outbound::to(
            character_vis(&c),
            ServerMsg::CharacterUpsert {
                character: Box::new(c),
            },
        ));
        self.send(Outbound::to(Visibility::All, ServerMsg::Heroes { heroes }));
    }

    fn send_tokens(&self, tokens: Vec<(String, rustforge_protocol::Token, Visibility)>) {
        for (scene_id, token, to) in tokens {
            self.send(Outbound::to(to, ServerMsg::TokenUpsert { scene_id, token }));
        }
    }
}

impl Inner {
    pub(super) fn heroes(&self) -> Vec<HeroSummary> {
        self.characters.iter().map(summary).collect()
    }

    /// Герои, которых видит `viewer` целиком.
    pub(super) fn characters_for(&self, viewer: &str) -> Vec<Character> {
        self.characters
            .iter()
            .filter(|c| viewer == MASTER_ID || c.owner.as_deref() == Some(viewer))
            .cloned()
            .collect()
    }

    /// Индекс героя, если `actor` может его менять.
    pub(super) fn editable(&self, actor: &str, id: &str) -> Result<usize, String> {
        let i = self
            .characters
            .iter()
            .position(|c| c.id == id)
            .ok_or("Такого героя нет.")?;
        if actor != MASTER_ID {
            let hero = &self.characters[i];
            if hero.owner.as_deref() != Some(actor) {
                return Err("Это не ваш герой.".into());
            }
            if hero.master_controlled {
                return Err("Героем управляет мастер.".into());
            }
        }
        Ok(i)
    }

    pub(super) fn controls_token(&self, actor: &str, token: &rustforge_protocol::Token) -> bool {
        actor == MASTER_ID
            || (token.owner.as_deref() == Some(actor)
                && self
                    .hero_at(token)
                    .is_none_or(|hero| !hero.master_controlled))
    }

    /// Портреты галереи, занятые другими героями.
    fn taken_gallery(&self, except: Option<&str>) -> Vec<String> {
        self.characters
            .iter()
            .filter(|c| Some(c.id.as_str()) != except)
            .filter_map(|c| match &c.sheet.portrait {
                Some(Portrait::Gallery { id }) => Some(id.clone()),
                _ => None,
            })
            .collect()
    }

    /// Портрет допустим: картинка галереи свободна или загруженный файл есть.
    fn check_portrait(
        &self,
        hero: Option<&str>,
        p: Option<Portrait>,
    ) -> Result<Option<Portrait>, String> {
        match p {
            None => Ok(None),
            Some(Portrait::Gallery { id }) => {
                if !rules::gallery().iter().any(|g| g.id == id) {
                    return Err("Такого портрета нет в галерее.".into());
                }
                if let Some(other) = self.characters.iter().find(|c| {
                    Some(c.id.as_str()) != hero
                        && matches!(&c.sheet.portrait, Some(Portrait::Gallery { id: g }) if *g == id)
                }) {
                    return Err(format!("Этот портрет уже у героя «{}».", hero_name(other)));
                }
                Ok(Some(Portrait::Gallery { id }))
            }
            Some(Portrait::Upload { asset }) => {
                if self.store.asset_path(&asset).is_none() {
                    return Err("Картинка портрета не найдена.".into());
                }
                Ok(Some(Portrait::Upload { asset }))
            }
        }
    }

    /// Обновить токены, привязанные к герою: владелец — как у героя
    /// (`unbind` — герой удалён, привязка снимается).
    fn rebind_tokens(
        &mut self,
        hero: &str,
        owner: Option<String>,
        unbind: bool,
    ) -> Vec<(String, rustforge_protocol::Token, Visibility)> {
        let mut changed = Vec::new();
        for si in 0..self.scenes.len() {
            for ti in 0..self.scenes[si].tokens.len() {
                let t = &mut self.scenes[si].tokens[ti];
                if t.character.as_deref() != Some(hero) {
                    continue;
                }
                t.owner = owner.clone();
                if unbind {
                    t.character = None;
                }
                let t = t.clone();
                let scene_id = self.scenes[si].scene.id.clone();
                self.persist(|s| s.save_token(&scene_id, &t));
                let to = Visibility::Master;
                changed.push((scene_id, t, to));
            }
        }
        changed
    }
}

/// Кому виден лист героя: владельцу и мастеру.
pub(super) fn character_vis(c: &Character) -> Visibility {
    let mut ids = vec![MASTER_ID.to_owned()];
    ids.extend(c.owner.clone());
    Visibility::Only(ids)
}

fn summary(c: &Character) -> HeroSummary {
    HeroSummary {
        id: c.id.clone(),
        name: hero_name(c),
        color: c.sheet.color.clone(),
        portrait: c.sheet.portrait.clone(),
        line: c.derived.line.clone(),
        level: c.sheet.level,
        owner: c.owner.clone(),
        draft: c.draft,
    }
}

pub(super) fn hero_name(c: &Character) -> String {
    if c.sheet.name.is_empty() {
        "Безымянный герой".into()
    } else {
        c.sheet.name.clone()
    }
}

/// Поля, которые обычно меняет только сервер, — при импорте берём из файла,
/// но в разумных пределах.
fn import_base(s: &Sheet) -> Sheet {
    let level = s.level.clamp(1, hero::MAX_LEVEL);
    let die = rules::class(&s.class).map_or(12, |c| c.hit_die);
    let mut hp_rolls: Vec<u8> = s.hp_rolls.iter().map(|g| (*g).clamp(1, die)).collect();
    hp_rolls.resize(usize::from(level - 1), average_hp(die));
    let rolled = if s.rolled.len() == 6 && s.rolled.iter().all(|v| (3..=18).contains(v)) {
        s.rolled.clone()
    } else {
        Vec::new()
    };
    // Те же наборы снаряжения — чтобы импорт не пересобрал инвентарь.
    Sheet {
        level,
        hp_rolls,
        rolled,
        class: s.class.clone(),
        background: s.background.clone(),
        class_kit: s.class_kit,
        background_kit: s.background_kit,
        ..Sheet::default()
    }
}
