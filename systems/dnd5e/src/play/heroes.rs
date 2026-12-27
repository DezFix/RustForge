//! Герои: создание, правка листа, владельцы, портреты, броски с листа.
//!
//! Права: игрок правит только своих героев, мастер — всех. Лист целиком видят
//! владелец и мастер; краткую сводку ([`HeroSummary`]) — все (выбор героя при
//! входе, занятые портреты галереи).

use crate::hero::{self, average_hp, derive, level_up, random_sheet, roll_abilities, sanitize};
use crate::rules;
use crate::sheet::AbilityMethod;
use crate::{sheet::Character, sheet::HeroData, sheet::Sheet};
use rustforge_core::dice::Formula;
use rustforge_protocol::combat::{RollEffect, TokenHp};
use rustforge_protocol::{Audience, ChatBody, MASTER_ID, Portrait, ServerMsg};

use super::own::check_drafts;
use super::*;
use crate::actions::{CharacterStart, SheetRoll};
use crate::msg::Dnd5eMsg;

type R = Result<(), String>;

/// Сколько героев может завести один игрок.
const MAX_HEROES_PER_PLAYER: usize = 1;

impl Ctx<'_> {
    pub(crate) fn place_library_hero(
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
            item.id = new_id();
        }
        let derived = derive(&sheet);
        if derived.issues.iter().any(|i| !i.later) {
            return Err("Сохранить на сцене можно только готового героя.".into());
        }
        let hero = Character {
            id: hero_id.clone(),
            owner: None,
            master_controlled: false,
            system: HeroData {
                draft: false,
                approved: true,
                sheet,
                derived,
            },
            ..Default::default()
        };
        draft.character = None;
        draft.owner = None;
        draft.name = hero.sheet.name.clone();
        draft.color = hero.sheet.color.clone();
        draft.resources.insert(
            super::HP.into(),
            TokenHp {
                current: hero.derived.hp,
                max: hero.derived.hp_max,
                temp: hero.sheet.hp.temp,
            },
        );
        let mut token = self.host.make_token(&inner, id, draft, &scene.scene.grid)?;
        token.character = Some(hero_id);
        token.health = hero.sheet.hp.life_status().map(str::to_owned);
        inner
            .store
            .transaction(|s| {
                s.save_character(&hero.id, &hero)?;
                s.save_token(scene_id, &token)
            })
            .map_err(|e| e.to_string())?;
        inner.add_hero(hero.clone());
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

    pub(crate) fn hero_act(&self, actor: &str, msg: Dnd5eMsg) -> R {
        match msg {
            Dnd5eMsg::CreateCharacter { id, start } => self.create_character(actor, id, start),
            Dnd5eMsg::UpdateCharacter { id, sheet } => self.update_character(actor, &id, *sheet),
            Dnd5eMsg::RerollCharacter { id } => self.reroll_character(actor, &id),
            Dnd5eMsg::RollAbilities { id } => self.roll_character_abilities(actor, &id),
            Dnd5eMsg::FinishCharacter { id } => self.finish_character(actor, &id),
            Dnd5eMsg::ApproveCharacter { id } => {
                if actor != MASTER_ID {
                    return Err("Подтвердить героя может только мастер.".into());
                }
                self.approve_character(&id)
            }
            Dnd5eMsg::DeleteCharacter { id } => self.delete_character(actor, &id),
            Dnd5eMsg::ClaimCharacter { id } => self.set_owner(actor, &id, Some(actor.to_owned())),
            Dnd5eMsg::ReleaseCharacter { id } => self.set_owner(actor, &id, None),
            Dnd5eMsg::AssignCharacter { id, owner } => {
                if actor != MASTER_ID {
                    return Err("Это может только мастер.".into());
                }
                self.set_owner(actor, &id, owner)
            }
            Dnd5eMsg::SetCharacterControl {
                id,
                master_controlled,
            } => self.set_character_control(actor, &id, master_controlled),
            Dnd5eMsg::RollLevelHp { id, class } => self.roll_level_hp(actor, &id, &class),
            Dnd5eMsg::SetStartLevel { id, level } => self.set_start_level(actor, &id, level),
            Dnd5eMsg::LevelUp {
                id,
                roll_hp,
                class,
                subclass,
                cantrips,
                spells,
                base,
                feats,
                expertise,
                skills,
                masteries,
                options,
            } => self.level_up_character(
                actor,
                &id,
                roll_hp,
                &class,
                subclass,
                cantrips,
                spells,
                base,
                feats,
                (expertise, skills),
                masteries,
                options,
            ),
            Dnd5eMsg::ChooseOptions { id, options } => self.choose_options(actor, &id, options),
            Dnd5eMsg::SheetRoll { id, roll, audience } => {
                self.sheet_roll(actor, &id, roll, audience)
            }
            _ => Ok(()),
        }
    }

    fn create_character(&self, actor: &str, id: Option<String>, start: CharacterStart) -> R {
        let mut inner = self.lock();
        let id = inner.fresh_id(id)?;
        let is_master = actor == MASTER_ID;
        if !is_master
            && inner
                .all_heroes()
                .iter()
                .filter(|c| c.owner.as_deref() == Some(actor))
                .count()
                >= MAX_HEROES_PER_PLAYER
        {
            return Err(
                "У игрока может быть только один герой. Удалите прежнего, чтобы создать нового."
                    .into(),
            );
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
                // Случайный герой уже собран по правилам — конструктор не нужен.
                (random_sheet(&mut inner.rng, &taken), false)
            }
            CharacterStart::Import { sheet } => {
                let mut base = import_base(&sheet);
                if !is_master {
                    if sheet.method == AbilityMethod::Manual {
                        return Err("Вручную характеристики задаёт мастер.".into());
                    }
                    base.rolled.clear();
                }
                let mut s = sanitize(*sheet, &base);
                if !is_master {
                    // Импорт сохраняет инвентарь, а стартовые деньги зависят от выбранных наборов.
                    let inventory = std::mem::take(&mut s.inventory);
                    hero::apply_kits(&mut s);
                    s.inventory = inventory;
                    // Формы назначает мастер.
                    s.forms.clear();
                    s.form.clear();
                }
                s.portrait = inner.check_portrait(None, s.portrait.take()).ok().flatten();
                inner.clean_imported_items(&mut s.inventory);
                s.level_ready = false;
                s.level_hp = None;
                s.level_class.clear();
                // Невыбранные варианты умений доберут из листа.
                let draft = derive(&s).issues.iter().any(|i| !i.later);
                (s, draft)
            }
        };
        check_drafts(actor, &Sheet::default(), &sheet)?;
        let derived = derive(&sheet);
        let draft = draft || derived.issues.iter().any(|i| !i.later);
        let mut c = Character {
            id,
            owner: (!is_master).then(|| actor.to_owned()),
            master_controlled: false,
            system: HeroData {
                draft,
                approved: is_master && !draft,
                derived,
                sheet,
            },
            ..Default::default()
        };
        // Портрет случайного героя выбран из свободных, но проверим ещё раз.
        c.sheet.portrait = inner
            .check_portrait(None, c.sheet.portrait.take())
            .ok()
            .flatten();
        inner.add_hero(c.clone());
        inner.persist(|s| s.save_character(&c.id, &c));
        drop(inner);
        self.character_changed(&c);
        Ok(())
    }

    fn update_character(&self, actor: &str, id: &str, mut sheet: Sheet) -> R {
        let mut inner = self.lock();
        let i = inner.editable(actor, id)?;
        let hero = inner.hero(i);
        let old = hero.sheet.clone();
        if actor != MASTER_ID {
            if !hero.draft {
                // Правки описания и портрета не должны откатывать развитие или расход ресурсов.
                sheet = Sheet {
                    name: sheet.name,
                    color: sheet.color,
                    portrait: sheet.portrait,
                    details: sheet.details,
                    ..old.clone()
                };
            } else if sheet.method == AbilityMethod::Manual
                && (old.method != AbilityMethod::Manual || sheet.base != old.base)
            {
                return Err("Вручную характеристики задаёт мастер.".into());
            }
            sheet.coins = old.coins;
            sheet.slots_used = old.slots_used;
            sheet.hp.clone_from(&old.hp);
            sheet.granted.clone_from(&old.granted);
        }
        // Изменения листа не должны возвращать уже переданные или израсходованные предметы.
        sheet.inventory.clone_from(&old.inventory);
        sheet.quiver.clone_from(&old.quiver);
        sheet.spent.clone_from(&old.spent);
        let mut new = sanitize(sheet, &old);
        check_drafts(actor, &old, &new)?;
        // Спасброски от смерти считает сервер; поправить их может мастер.
        if actor == MASTER_ID && !hero.draft {
            new.hp.death_successes = new.hp.death_successes.min(3);
            new.hp.death_failures = new.hp.death_failures.min(3);
        } else {
            new.hp.death_successes = old.hp.death_successes;
            new.hp.death_failures = old.hp.death_failures;
        }
        if new.hp.current != Some(0) {
            new.hp.death_successes = 0;
            new.hp.death_failures = 0;
        }
        // Прибавки заклинаний к максимуму хитов держит бой, не лист.
        new.hp.boosts.clone_from(&old.hp.boosts);
        new.resources_spent = old.resources_spent;
        // Формы меняются только своими намерениями.
        new.forms = old.forms;
        new.form = old.form;
        if actor != MASTER_ID {
            new.xp = old.xp;
            new.inspiration = old.inspiration;
        }
        new.level_ready = old.level_ready
            && old.level == new.level
            && hero::next_level_xp(new.level).is_some_and(|xp| new.xp >= xp);
        if !hero.draft {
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
        let c = inner.edit_hero(i, |c| {
            c.derived = derive(&new);
            c.sheet = new;
        });
        inner.persist(|s| s.save_character(&c.id, &c));
        drop(inner);
        self.character_changed(&c);
        denied.map_or(Ok(()), Err)
    }

    fn reroll_character(&self, actor: &str, id: &str) -> R {
        let mut inner = self.lock();
        let i = inner.editable(actor, id)?;
        if !inner.hero(i).draft {
            return Err("Готового героя нельзя перегенерировать.".into());
        }
        let taken = inner.taken_gallery(Some(id));
        let sheet = random_sheet(&mut inner.rng, &taken);
        let c = inner.edit_hero(i, |c| {
            c.derived = derive(&sheet);
            c.sheet = sheet;
        });
        inner.persist(|s| s.save_character(&c.id, &c));
        drop(inner);
        self.character_changed(&c);
        Ok(())
    }

    /// Броски 4d6 ×6 делает сервер — и показывает их в летописи.
    fn roll_character_abilities(&self, actor: &str, id: &str) -> R {
        let mut inner = self.lock();
        let i = inner.editable(actor, id)?;
        if !inner.hero(i).draft {
            return Err("Характеристики бросают только при создании героя.".into());
        }
        let rolled = roll_abilities(&mut inner.rng);
        let c = inner.edit_hero(i, |c| {
            c.sheet.rolled = rolled.clone();
            c.sheet.base = [0; 6];
            c.sheet.method = AbilityMethod::Roll;
            c.derived = derive(&c.sheet);
        });
        inner.persist(|s| s.save_character(&c.id, &c));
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
        if let Some(issue) = inner.hero(i).derived.issues.first() {
            return Err(format!("Герой ещё не готов: {}", issue.text));
        }
        let master = actor == MASTER_ID;
        let c = inner.edit_hero(i, |c| {
            c.draft = false;
            c.approved = c.approved || master;
        });
        inner.persist(|s| s.save_character(&c.id, &c));
        drop(inner);
        self.character_changed(&c);
        Ok(())
    }

    fn approve_character(&self, id: &str) -> R {
        let mut inner = self.lock();
        let i = inner.hero_index(id).ok_or("Такого героя нет.")?;
        if inner.hero(i).draft {
            return Err("Герой ещё не доделан.".into());
        }
        if inner.hero(i).approved {
            return Ok(());
        }
        let c = inner.edit_hero(i, |c| c.approved = true);
        inner.persist(|s| s.save_character(&c.id, &c));
        drop(inner);
        self.character_changed(&c);
        Ok(())
    }

    fn delete_character(&self, actor: &str, id: &str) -> R {
        let mut inner = self.lock();
        let i = inner.editable(actor, id)?;
        let c = inner.remove_hero(i);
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
        let i = inner.hero_index(id).ok_or("Такого героя нет.")?;
        let old = inner.hero(i);
        let current = old.owner.clone();
        if actor != MASTER_ID {
            if old.master_controlled {
                return Err("Героем управляет мастер.".into());
            }
            if owner.is_some() && current.is_some() && current.as_deref() != Some(actor) {
                return Err("Этим героем уже играет другой игрок.".into());
            }
            if owner.is_none() && current.as_deref() != Some(actor) {
                return Err("Это не ваш герой.".into());
            }
        }
        if actor != MASTER_ID
            && owner.is_some()
            && current.as_deref() != Some(actor)
            && inner
                .all_heroes()
                .iter()
                .any(|c| c.id != id && c.owner.as_deref() == Some(actor))
        {
            return Err(
                "У игрока может быть только один герой. Сначала отпустите прежнего.".into(),
            );
        }
        if let Some(o) = &owner
            && !inner.players.iter().any(|p| &p.stored.id == o)
        {
            return Err("Нет такого игрока.".into());
        }
        if current == owner {
            return Ok(());
        }
        let c = inner.edit_hero(i, |c| {
            c.owner = owner.clone();
            c.master_controlled = false;
        });
        inner.persist(|s| s.save_character(&c.id, &c));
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
        let mut c = inner.hero(i);
        if c.owner.is_none() || c.draft || !c.approved {
            return Err(
                "Передать управление можно только готовому подтверждённому герою игрока.".into(),
            );
        }
        if c.master_controlled == master_controlled {
            return Ok(());
        }
        // Мастер играет за одного героя: прежний возвращается своему игроку.
        let previous = master_controlled
            .then(|| {
                (0..inner.all_heroes().len()).find(|&n| n != i && inner.hero(n).master_controlled)
            })
            .flatten();
        if let Some(n) = previous {
            let mut old = inner.hero(n);
            old.master_controlled = false;
            inner.store.save_character(&old.id, &old).map_err(|e| {
                tracing::error!("не удалось вернуть героя игроку: {e:#}");
                "Не удалось сохранить управление героем.".to_owned()
            })?;
            inner.set_hero(n, old.clone());
            self.send(Outbound::to(
                character_vis(&old),
                ServerMsg::CharacterUpsert {
                    character: Box::new(hero_record(&old)),
                },
            ));
        }
        c.master_controlled = master_controlled;
        inner.store.save_character(&c.id, &c).map_err(|e| {
            tracing::error!("не удалось передать управление героем: {e:#}");
            "Не удалось сохранить управление героем.".to_owned()
        })?;
        let to = character_vis(&c);
        inner.set_hero(i, c.clone());
        self.send(Outbound::to(
            to,
            ServerMsg::CharacterUpsert {
                character: Box::new(hero_record(&c)),
            },
        ));
        Ok(())
    }

    /// Кость хитов следующего уровня до остальных выборов прокачки.
    fn roll_level_hp(&self, actor: &str, id: &str, class: &str) -> R {
        let mut inner = self.lock();
        let i = inner.editable(actor, id)?;
        let mut c = inner.hero(i);
        may_level_up(&inner, actor, &c)?;
        if c.sheet.level_hp.is_some() {
            return Err("Кость хитов этого уровня уже брошена.".into());
        }
        let (class, die) = growing(&inner, &c, class)?;
        let roll = Formula::parse(&format!("1d{die}"))?.roll(&mut inner.rng);
        c.sheet.level_hp = Some(roll.total.clamp(1, i32::from(die)) as u8);
        c.sheet.level_class = class;
        inner.set_hero(i, c.clone());
        inner.persist(|s| s.save_character(&c.id, &c));
        drop(inner);
        self.character_changed(&c);
        self.post_level_hp(actor, &c, c.sheet.level + 1, roll)
    }

    fn post_level_hp(
        &self,
        actor: &str,
        c: &Character,
        level: u8,
        roll: rustforge_protocol::RollResult,
    ) -> R {
        self.post(
            actor,
            Audience::Public,
            ChatBody::Roll {
                label: Some(format!("{}: хиты за {level} уровень", hero_name(c))),
                roll,
                effect: None,
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn set_start_level(&self, actor: &str, id: &str, level: u8) -> R {
        let mut inner = self.lock();
        let i = inner.editable(actor, id)?;
        let mut c = inner.hero(i);
        if !c.draft {
            return Err("Начальный уровень выбирается в конструкторе героя.".into());
        }
        let class = rules::class(&c.sheet.class).ok_or("Сначала выберите класс.")?;
        let level = level.clamp(1, crate::hero::MAX_LEVEL);
        let mut sheet = c.sheet.clone();
        sheet.level = level;
        sheet.multi.clear();
        sheet.hp_rolls = vec![average_hp(class.hit_die); usize::from(level - 1)];
        sheet.level_hp = None;
        sheet.level_ready = false;
        sheet.xp = rules::srd()
            .meta
            .xp
            .get(usize::from(level - 1))
            .copied()
            .unwrap_or(0);
        // Выбор, которого уровень больше не даёт (подкласс, черты), отпадёт.
        c.sheet = sanitize(sheet.clone(), &sheet);
        c.derived = derive(&c.sheet);
        inner.set_hero(i, c.clone());
        inner.persist(|s| s.save_character(&c.id, &c));
        drop(inner);
        self.character_changed(&c);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn level_up_character(
        &self,
        actor: &str,
        id: &str,
        roll_hp: bool,
        class: &str,
        subclass: Option<String>,
        cantrips: Option<Vec<String>>,
        spells: Option<Vec<String>>,
        base: Option<[u8; 6]>,
        feats: Option<Vec<crate::sheet::FeatPick>>,
        (expertise, skills): (
            Option<Vec<crate::srd::Skill>>,
            Option<Vec<crate::srd::Skill>>,
        ),
        masteries: Option<Vec<String>>,
        options: Option<std::collections::BTreeMap<String, Vec<String>>>,
    ) -> R {
        let mut inner = self.lock();
        let i = inner.editable(actor, id)?;
        let current = inner.hero(i);
        may_level_up(&inner, actor, &current)?;
        let (class, die) = growing(&inner, &current, class)?;
        let thrown = current.sheet.level_hp;
        // Брошенную кость не меняют на кость другого класса.
        if thrown.is_some() && class != *rolled_for(&current.sheet) {
            return Err("Кость хитов уже брошена для другого класса.".into());
        }
        let roll = (roll_hp && thrown.is_none()).then(|| {
            let f = Formula::parse(&format!("1d{die}")).expect("кость хитов");
            f.roll(&mut inner.rng)
        });
        let gain = thrown.unwrap_or_else(|| {
            roll.as_ref()
                .map_or(average_hp(die), |r| r.total.clamp(1, i32::from(die)) as u8)
        });
        let mut c = current;
        let old_base = c.sheet.base;
        level_up(&mut c.sheet, &class, gain)?;
        let levelled = c.sheet.clone();
        if let Some(sub) = subclass.filter(|s| !s.is_empty()) {
            let known = rules::class(&class).ok_or("Неизвестный класс.")?;
            if c.sheet.class_level(&class) < 3 {
                return Err("Подкласс выбирается с 3 уровня.".into());
            }
            if !known.subclasses.iter().any(|s| s.id == sub) {
                return Err("У этого класса нет такого подкласса.".into());
            }
            let sheet = &mut c.system.sheet;
            let own = match sheet.multi.iter_mut().find(|m| m.class == class) {
                Some(m) => &mut m.subclass,
                None => &mut sheet.subclass,
            };
            if !own.is_empty() && *own != sub {
                return Err("Подкласс уже выбран.".into());
            }
            *own = sub;
        }
        let sheet = &mut c.system.sheet;
        let (own_cantrips, own_spells) = match sheet.multi.iter_mut().find(|m| m.class == class) {
            Some(m) => (&mut m.cantrips, &mut m.spells),
            None => (&mut sheet.cantrips, &mut sheet.spells),
        };
        if let Some(cantrips) = cantrips {
            *own_cantrips = cantrips;
        }
        if let Some(spells) = spells {
            *own_spells = spells;
        }
        let level = format!("level{}", c.sheet.class_level(&class));
        let source = hero::feat_source(&c.sheet, &class, &level);
        let style = hero::feat_source(&c.sheet, &class, "style");
        if let Some(base) = base {
            // Старые клиенты присылают итоговую базу вместо выбора черты.
            let abilities = std::array::from_fn(|i| base[i].saturating_sub(old_base[i]));
            if feats.is_some()
                || base.iter().zip(old_base).any(|(new, old)| *new < old)
                || abilities.iter().map(|v| u32::from(*v)).sum::<u32>() > 2
            {
                return Err("Выберите одну черту или прибавку характеристик до +2.".into());
            }
            c.sheet.feats.push(crate::sheet::FeatPick {
                source: source.clone(),
                feat: "ability-score-improvement".into(),
                abilities,
                ..Default::default()
            });
        }
        if let Some(feats) = feats {
            // Новых черт — не больше одной за уровень и одного боевого стиля:
            // повтор источника отбросит проверка листа ниже.
            let added = feats.strip_prefix(levelled.feats.as_slice());
            if added.is_none_or(|new| {
                new.is_empty() || new.iter().any(|p| p.source != source && p.source != style)
            }) {
                return Err("Выберите одну черту нового уровня.".into());
            }
            c.sheet.feats = feats;
        }
        if let Some(skills) = skills {
            if !skills.starts_with(&levelled.skills) {
                return Err("Прежние навыки при повышении уровня не меняются.".into());
            }
            c.sheet.skills = skills;
        }
        if let Some(expertise) = expertise {
            if !levelled.expertise.iter().all(|s| expertise.contains(s)) {
                return Err("Прежняя компетентность при повышении уровня не меняется.".into());
            }
            c.sheet.expertise = expertise;
        }
        if let Some(masteries) = masteries {
            c.sheet.masteries = masteries;
        }
        let picked = options.is_some();
        if let Some(options) = options {
            c.sheet.options = options;
        }
        // Выбор проверяется уже по новому уровню, но уровень и хиты остаются
        // теми, что выдал сервер.
        let verified = sanitize(c.sheet.clone(), &levelled);
        if verified.feats != c.sheet.feats
            || verified.multi != c.sheet.multi
            || verified.cantrips != c.sheet.cantrips
            || verified.spells != c.sheet.spells
            || verified.expertise != c.sheet.expertise
            || verified.skills != c.sheet.skills
            || verified.masteries != c.sheet.masteries
            || (picked && verified.options != c.sheet.options)
        {
            return Err("Проверьте выбор черты, заклинаний и навыков для нового уровня.".into());
        }
        crate::options::swaps(&levelled, &verified, true)?;
        check_drafts(actor, &levelled, &verified)?;
        c.sheet = verified;
        c.sheet.level_ready = false;
        c.derived = derive(&c.sheet);
        inner.set_hero(i, c.clone());
        inner.persist(|s| s.save_character(&c.id, &c));
        let event = rustforge_protocol::campaign::SessionEvent::Level {
            hero: hero_name(&c),
            level: c.sheet.level,
        };
        super::progress::log_session(&inner, vec![event]);
        drop(inner);
        self.character_changed(&c);
        let name = hero_name(&c);
        if let Some(roll) = roll {
            self.post_level_hp(actor, &c, c.sheet.level, roll)?;
        }
        self.post(
            actor,
            Audience::Public,
            ChatBody::Text {
                text: format!("{name} достигает {} уровня!", c.sheet.level),
            },
        )
    }

    /// Выбор внутри умений у готового героя.
    fn choose_options(
        &self,
        actor: &str,
        id: &str,
        options: std::collections::BTreeMap<String, Vec<String>>,
    ) -> R {
        let mut inner = self.lock();
        let i = inner.editable(actor, id)?;
        let old = inner.hero(i);
        if inner.combat.is_some() && actor != MASTER_ID {
            return Err("Варианты умений выбирают вне боя.".into());
        }
        let mut sheet = old.sheet.clone();
        sheet.options = options;
        let mut sheet = sanitize(sheet.clone(), &old.sheet);
        if !old.draft && actor != MASTER_ID {
            for group in crate::options::swaps(&old.sheet, &sheet, false)? {
                let key = format!("{}{group}", crate::options::SWAPPED);
                sheet.resources_spent.insert(key, 1);
            }
        }
        let c = inner.edit_hero(i, |c| {
            c.sheet = sheet;
            c.derived = derive(&c.sheet);
        });
        inner.persist(|s| s.save_character(&c.id, &c));
        drop(inner);
        self.character_changed(&c);
        Ok(())
    }

    /// Помощь с этой проверкой потрачена: метки героя на сценах игроков.
    pub(super) fn aid_spent(&self, w: &World, hero: &str, roll: &SheetRoll) -> Changes {
        let mut edits = Changes::default();
        if let SheetRoll::Skill { skill } = roll {
            for t in w.watched_scenes().flat_map(|sd| &sd.tokens) {
                if t.character.as_deref() == Some(hero) {
                    super::battle::spend_aid(w, &mut edits, &t.id, *skill);
                }
            }
        }
        edits
    }

    fn sheet_roll(&self, actor: &str, id: &str, roll: SheetRoll, audience: Audience) -> R {
        let mut inner = self.lock();
        let i = inner.editable(actor, id)?;
        let c = inner.hero(i);
        if !c.approved {
            return Err("Мастер ещё не подтвердил героя.".into());
        }
        if roll == SheetRoll::DeathSave {
            return self.death_save(&mut inner, actor, i, audience);
        }
        // Атаки и заклинания идут через общий список действий: там сервер
        // выбирает цель, тратит ячейку и применяет результат.
        if matches!(
            roll,
            SheetRoll::Attack { .. }
                | SheetRoll::Damage { .. }
                | SheetRoll::SpellAttack
                | SheetRoll::SpellEffect { .. }
        ) {
            return Err("Атаки и заклинания — из списка действий героя.".into());
        }
        if c.derived.hp == 0 {
            return Err("Герой не может действовать при нуле хитов.".into());
        }
        if roll == SheetRoll::HitDie {
            return Err("Выберите кости хитов в окне короткого отдыха.".into());
        }
        let (result, label) = super::battle::class::checks::from_sheet(&mut inner, &c, &roll)?;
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
        let edits = self.aid_spent(&inner, id, &roll);
        if !edits.tokens.is_empty() {
            self.commit_changes(&mut inner, edits, &[], None, false)?;
        }
        drop(inner);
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
    pub(super) fn character_changed(&self, c: &Character) {
        // Токены героя показывают его хиты.
        let mut inner = self.lock();
        let Some(c) = inner.hero_by_id(&c.id) else {
            return;
        };
        let hp = token_hp(&c);
        let mut synced = Vec::new();
        for si in 0..inner.scenes.len() {
            for ti in 0..inner.scenes[si].tokens.len() {
                let t = &mut inner.scenes[si].tokens[ti];
                let status = c.sheet.hp.life_status().map(str::to_owned);
                if t.character.as_deref() == Some(c.id.as_str())
                    && (t.hp() != Some(hp) || t.health != status)
                {
                    t.health = status;
                    t.set_hp(Some(hp));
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
                character: Box::new(hero_record(&c)),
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

/// Может ли `actor` сейчас повысить уровень героя: опыт и правило долгого отдыха.
fn may_level_up(inner: &World, actor: &str, c: &Character) -> R {
    if c.draft {
        return Err("Сначала завершите создание героя.".into());
    }
    if c.sheet.level >= hero::MAX_LEVEL {
        return Err("Уже 20 уровень.".into());
    }
    if actor == MASTER_ID {
        return Ok(());
    }
    if hero::next_level_xp(c.sheet.level).is_none_or(|xp| c.sheet.xp < xp) {
        return Err("У героя пока недостаточно опыта для повышения уровня.".into());
    }
    let rested = |inner: &World| {
        let mut campaigns = inner.campaigns.iter();
        campaigns.any(|campaign| campaign.long_rests.contains_key(&c.id))
    };
    if inner.dnd().level_after_rest && (!c.sheet.level_ready || !rested(inner)) {
        return Err("Повышать уровень можно только после долгого отдыха.".into());
    }
    Ok(())
}

pub(crate) trait HeroWorld {
    fn characters_for(&self, viewer: &str) -> Vec<Character>;
    fn editable(&self, actor: &str, id: &str) -> Result<usize, String>;
    fn taken_gallery(&self, except: Option<&str>) -> Vec<String>;
    fn check_portrait(
        &self,
        hero: Option<&str>,
        p: Option<Portrait>,
    ) -> Result<Option<Portrait>, String>;
    fn rebind_tokens(
        &mut self,
        hero: &str,
        owner: Option<String>,
        unbind: bool,
    ) -> Vec<(String, rustforge_protocol::Token, Visibility)>;
}

impl HeroWorld for World {
    /// Герои, которых видит `viewer` целиком.
    fn characters_for(&self, viewer: &str) -> Vec<Character> {
        self.all_heroes()
            .into_iter()
            .filter(|c| viewer == MASTER_ID || c.owner.as_deref() == Some(viewer))
            .collect()
    }

    /// Индекс героя, если `actor` может его менять.
    fn editable(&self, actor: &str, id: &str) -> Result<usize, String> {
        let i = self.hero_index(id).ok_or("Такого героя нет.")?;
        if actor != MASTER_ID {
            let hero = self.hero(i);
            if hero.owner.as_deref() != Some(actor) {
                return Err("Это не ваш герой.".into());
            }
            if hero.master_controlled {
                return Err("Героем управляет мастер.".into());
            }
        }
        Ok(i)
    }

    /// Портреты галереи, занятые другими героями.
    fn taken_gallery(&self, except: Option<&str>) -> Vec<String> {
        self.all_heroes()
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
                if let Some(other) = self.all_heroes().iter().find(|c| {
                    Some(c.id.as_str()) != hero
                        && matches!(&c.sheet.portrait, Some(Portrait::Gallery { id: g }) if *g == id)
                }) {
                    return Err(format!("Этот портрет уже у героя «{}».", hero_name(other)));
                }
                Ok(Some(Portrait::Gallery { id }))
            }
            Some(Portrait::Art { .. }) => Err("Такой портрет выбрать нельзя.".into()),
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

/// Классы из файла: разные, существующие, и хотя бы уровень первому.
fn import_classes(s: &Sheet, level: u8) -> Vec<crate::sheet::ExtraClass> {
    let mut left = level.saturating_sub(1);
    let mut out: Vec<crate::sheet::ExtraClass> = Vec::new();
    for m in &s.multi {
        let new = m.class != s.class && out.iter().all(|o| o.class != m.class);
        let level = m.level.min(left);
        if new && level > 0 && rules::class(&m.class).is_some() {
            left -= level;
            out.push(crate::sheet::ExtraClass { level, ..m.clone() });
        }
    }
    out
}

/// Для какого класса брошена кость хитов нового уровня.
fn rolled_for(s: &Sheet) -> &String {
    if s.level_class.is_empty() {
        &s.class
    } else {
        &s.level_class
    }
}

/// Какой класс растёт и его кость хитов: хватает ли характеристик и не
/// запрещён ли мультикласс в этом мире.
fn growing(w: &World, c: &Character, class: &str) -> Result<(String, u8), String> {
    let class = if class.is_empty() {
        &c.sheet.class
    } else {
        class
    };
    let known = rules::class(class).ok_or("Неизвестный класс.")?;
    if c.sheet.class_level(class) == 0 {
        if w.dnd().house.single_class {
            return Err("Мультикласс в этом мире запрещён.".into());
        }
        let growth = hero::derive(&c.sheet).growth;
        let why = growth.into_iter().find(|g| g.class == class).map(|g| g.why);
        if let Some(why) = why.filter(|w| !w.is_empty()) {
            return Err(format!("{}: {why}.", known.name));
        }
    }
    Ok((class.to_owned(), known.hit_die))
}

/// Поля, которые обычно меняет только сервер, — при импорте берём из файла,
/// но в разумных пределах.
fn import_base(s: &Sheet) -> Sheet {
    let level = s.level.clamp(1, hero::MAX_LEVEL);
    let dice = s.classes().filter_map(|c| rules::class(c.class));
    let die = dice.map(|c| c.hit_die).max().unwrap_or(12);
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
        multi: import_classes(s, level),
        hp_rolls,
        rolled,
        class: s.class.clone(),
        background: s.background.clone(),
        class_kit: s.class_kit,
        background_kit: s.background_kit,
        ..Sheet::default()
    }
}
