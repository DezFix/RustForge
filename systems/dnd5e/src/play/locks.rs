//! Замки сундуков и дверей (SRD 5.2.1): вскрыть воровскими инструментами,
//! выбить силой, найти и обезвредить отравленную иглу. Игроки видят только
//! итог: сложность знает мастер.

use rustforge_core::dice::Formula;
use rustforge_protocol::vision::Wall;
use rustforge_protocol::{Audience, ChatBody, MASTER_ID, SceneObject, Token, combat::HpChange};

use super::battle::{Deed, adjust_damage, beast_form, save, tool_check};
use super::economy::beside;
use super::*;
use crate::economy::{Lock, LockTarget, LockTry};
use crate::sheet::Character;
use crate::srd::{Ability, Skill};

/// Замок двери — данные системы на стене.
const LOCK: &str = "lock";
const TOOLS: &str = "thieves-tools";
/// Отравленная игла: заметить, обезвредить, устоять.
const NEEDLE_DC: i32 = 15;
const NEEDLE_SAVE: u8 = 11;
/// Провал, который считают сильным домашние правила.
const BADLY: i32 = 5;

/// Найденный запертый сундук или дверь.
enum Found {
    Chest(SceneObject),
    Door((usize, usize), Wall),
}

impl Found {
    fn lock(&self) -> Lock {
        match self {
            Found::Chest(o) => chest_of(o).and_then(|c| c.lock),
            Found::Door(_, w) => w.system.get(LOCK),
        }
        .unwrap_or_default()
    }

    fn locked(&self) -> bool {
        match self {
            Found::Chest(o) => chest_of(o).is_some_and(|c| c.locked),
            Found::Door(_, w) => w.door.is_some_and(|d| d.locked),
        }
    }

    /// Имя для летописи: сундук со своим названием или дверь.
    fn name(&self) -> String {
        match self {
            Found::Chest(o) => chest_of(o).map_or_else(String::new, |c| c.name),
            Found::Door(..) => "Дверь".into(),
        }
    }

    fn set(&mut self, lock: Lock, open: bool) {
        match self {
            Found::Chest(o) => {
                let Some(mut chest) = chest_of(o) else { return };
                chest.lock = Some(lock);
                chest.locked &= !open;
                set_chest(o, Some(&chest));
            }
            Found::Door(_, w) => {
                w.system.set(LOCK, Some(&lock));
                let known = lock.found.then(|| lock.for_players());
                w.system
                    .set(rustforge_protocol::vision::KNOWN, known.as_ref());
                if let Some(d) = w.door.as_mut() {
                    d.locked &= !open;
                }
            }
        }
    }

    fn stage(self, si: usize, edits: &mut Changes) {
        match self {
            Found::Chest(o) => edits.objects.push((si, o)),
            Found::Door(at, w) => {
                edits.walls.insert(at, w);
            }
        }
    }
}

impl Ctx<'_> {
    /// Мастер задаёт замок.
    pub(crate) fn set_lock(&self, actor: &str, target: LockTarget, lock: Lock) -> R {
        if actor != MASTER_ID {
            return Err("Это может только мастер.".into());
        }
        if !(1..=30).contains(&lock.dc) {
            return Err("Сложность замка — от 1 до 30.".into());
        }
        let mut inner = self.lock();
        let (si, mut found) = find(&inner, actor, &target)?;
        found.set(lock, false);
        let mut edits = Changes::default();
        found.stage(si, &mut edits);
        self.commit_changes(&mut inner, edits, &[], None, false)
    }

    /// Герой возится с замком. В бою это стоит действия.
    pub(crate) fn try_lock(
        &self,
        actor: &str,
        target: LockTarget,
        hero: &str,
        attempt: LockTry,
    ) -> R {
        let token = {
            let inner = self.lock();
            let index = inner.editable(actor, hero)?;
            let hero = inner.hero(index);
            let (si, found) = find(&inner, actor, &target)?;
            if !found.locked() {
                return Err("Здесь не заперто.".into());
            }
            let sd = &inner.scenes[si];
            if sd.scene.id != inner.scene_id_for(actor) {
                return Err("Это на другой сцене.".into());
            }
            let near = |t: &&Token| t.character.as_deref() == Some(&hero.id);
            let token = sd
                .tokens
                .iter()
                .filter(near)
                .find(|t| reaches(&sd.scene.grid, t, &found))
                .ok_or("Подойдите к замку вплотную.")?;
            if hero.derived.hp == 0 || !inner.system.can_act(token) {
                return Err("Герой сейчас не может действовать.".into());
            }
            if attempt != LockTry::Break && beast_form(token).is_some() {
                return Err("В облике зверя с замком не справиться.".into());
            }
            if attempt == LockTry::Pick && !carries(&hero, TOOLS) {
                return Err("Нужны воровские инструменты.".into());
            }
            if attempt == LockTry::Disarm && !found.lock().found {
                return Err("Сначала найдите ловушку.".into());
            }
            token.id.clone()
        };
        self.with_cost(actor, Some(&token), crate::casting::ACTION, || {
            self.work_lock(actor, &target, &token, attempt)
        })
    }

    fn work_lock(&self, actor: &str, target: &LockTarget, token: &str, attempt: LockTry) -> R {
        let mut inner = self.lock();
        let (si, mut found) = find(&inner, actor, target)?;
        let pos = inner.find_token(token).ok_or("Такого токена нет.")?;
        let t = inner.scenes[pos.0].tokens[pos.1].clone();
        let hero = inner.hero_on(&t).ok_or("Нужен герой.")?;
        let mut lock = found.lock();
        let dc = match attempt {
            LockTry::Pick | LockTry::Break => i32::from(lock.dc),
            LockTry::Look | LockTry::Disarm => NEEDLE_DC,
        };
        let (total, edge) = match attempt {
            LockTry::Look => tool_check(&mut inner, &t, Skill::Perception, None, false)?,
            LockTry::Break => {
                let lever = carries(&hero, "crowbar");
                tool_check(&mut inner, &t, Skill::Athletics, None, lever)?
            }
            LockTry::Pick | LockTry::Disarm => {
                let tools = carries(&hero, TOOLS) && trained(&hero);
                let own = tools.then(|| {
                    i32::from(hero.derived.mods[Ability::Dex.index()])
                        + i32::from(hero.derived.prof)
                });
                // Владение и инструментом, и навыком — преимущество (SRD 5.2.1).
                let both = tools
                    && hero.derived.skills.iter().any(|s| {
                        s.skill == Skill::SleightOfHand && s.prof != crate::sheet::Proficiency::None
                    });
                tool_check(&mut inner, &t, Skill::SleightOfHand, own, both)?
            }
        };
        let success = total >= dc;
        let house = inner.dnd().house;
        let badly = attempt == LockTry::Pick && total <= dc - BADLY;
        let what = found.name();
        let mut springs = false;
        let mut broken = false;
        let line = match (attempt, success) {
            (LockTry::Pick, true) => {
                // Игла бьёт того, кто открыл замок не ключом.
                springs = lock.needle;
                found.set(lock, true);
                format!("вскрывает замок · {what}")
            }
            (LockTry::Pick, false) => {
                springs = lock.needle && badly && house.fail_springs;
                broken = badly && house.pick_breaks;
                format!("не справляется с замком · {what}")
            }
            (LockTry::Break, true) => {
                found.set(lock, true);
                format!("выбивает замок · {what}")
            }
            (LockTry::Break, false) => format!("не может выбить замок · {what}"),
            (LockTry::Look, seen) => {
                let seen = seen && lock.needle;
                if seen {
                    lock.found = true;
                    found.set(lock, false);
                    format!("замечает в замке отравленную иглу · {what}")
                } else {
                    format!("не находит в замке ничего подозрительного · {what}")
                }
            }
            (LockTry::Disarm, true) => {
                lock.needle = false;
                lock.found = false;
                found.set(lock, false);
                format!("обезвреживает отравленную иглу · {what}")
            }
            (LockTry::Disarm, false) => {
                springs = true;
                format!("не справляется с отравленной иглой · {what}")
            }
        };
        let mut edits = Changes::default();
        found.stage(si, &mut edits);
        let mut text = format!("{} {line}: {total}{edge}.", t.name);
        if broken && let Some(index) = inner.hero_index(&hero.id) {
            let mut hero = hero;
            let id = hero.sheet.inventory.iter().find(|i| i.item == TOOLS);
            if let Some(id) = id.map(|i| i.id.clone()) {
                super::inventory::take(&mut hero.sheet.inventory, &id, 1)?;
                hero.derived = crate::hero::derive(&hero.sheet);
                edits.stage_hero(&inner, index, hero, false);
                text.push_str(" Воровские инструменты сломаны.");
            }
        }
        let audience = if t.hidden {
            Audience::Master
        } else {
            Audience::Public
        };
        let records = [
            entry(&inner, actor, audience, ChatBody::Text { text }, 0),
            entry(
                &inner,
                MASTER_ID,
                Audience::Master,
                ChatBody::Text {
                    text: format!("Проверка против СЛ {dc}: {total}."),
                },
                1,
            ),
        ];
        self.commit_changes(&mut inner, edits, &records, None, false)?;
        if springs {
            let deed = Deed::Needle {
                token: token.to_owned(),
            };
            self.judge_in(&mut inner, deed)?;
        }
        Ok(())
    }

    /// Отравленная игла: 1к10 яда и отравление на час; успех — половина урона.
    pub(crate) fn sting(&self, inner: &mut World, token: &str) -> R {
        let pos = inner.find_token(token).ok_or("Такого токена нет.")?;
        let t = inner.scenes[pos.0].tokens[pos.1].clone();
        let (pass, roll) = save(inner, &t, Ability::Con, NEEDLE_SAVE)?;
        let base = Formula::parse("1d10")?.roll(&mut inner.rng).total as u16;
        let dealt = if pass { base / 2 } else { base };
        let damage = adjust_damage(inner, &t, dealt, "яд");
        let mut edits = Changes::default();
        let mut reports = Vec::new();
        if damage > 0 && t.hp().is_some() {
            let hit = HpChange::Damage(damage);
            edits.apply_hp(inner, pos, hit, false, &mut reports)?;
        }
        let poisoned = !pass && super::battle::poison(inner, &mut edits, pos);
        let text = format!(
            "Из замка бьёт отравленная игла: {} — спасбросок Тел {}, {} · {damage} урона (яд){}.",
            t.name,
            roll.map_or_else(|| "автопровал".into(), |r| r.to_string()),
            if pass { "успех" } else { "провал" },
            if poisoned {
                ", «Отравленный» на час"
            } else {
                ""
            }
        );
        let audience = if t.hidden {
            Audience::Master
        } else {
            Audience::Public
        };
        let mut records = vec![entry(
            inner,
            MASTER_ID,
            audience,
            ChatBody::Text { text },
            0,
        )];
        for mut report in reports {
            report.id = inner.next_chat.saturating_add(records.len() as u32);
            records.push(report);
        }
        self.commit_battle(inner, edits, &records, None)
    }
}

fn carries(hero: &Character, id: &str) -> bool {
    hero.sheet
        .inventory
        .iter()
        .any(|i| i.item == id && i.qty > 0)
}

fn trained(hero: &Character) -> bool {
    let name = crate::rules::item(TOOLS).map_or_else(String::new, |i| i.name.to_lowercase());
    hero.derived.tool_prof.to_lowercase().contains(&name)
}

fn find(w: &World, actor: &str, target: &LockTarget) -> R<(usize, Found)> {
    match target {
        LockTarget::Chest(id) => w
            .chest_at(actor, id)
            .map(|(si, _, o)| (si, Found::Chest(o))),
        LockTarget::Door(id) => w
            .scenes
            .iter()
            .enumerate()
            .find_map(|(si, sd)| {
                let wi = sd
                    .walls
                    .iter()
                    .position(|w| w.id == *id && w.door.is_some() && !w.hidden_door())?;
                Some((si, Found::Door((si, wi), sd.walls[wi].clone())))
            })
            .ok_or_else(|| "Дверь недоступна.".into()),
    }
}

/// Стоит ли токен вплотную к замку.
fn reaches(grid: &rustforge_protocol::Grid, t: &Token, found: &Found) -> bool {
    match found {
        Found::Chest(o) => beside(grid, t, o),
        Found::Door(_, w) => {
            let at = cell_center(grid, t.col, t.row, t.size);
            let (dx, dy) = (w.x2 - w.x1, w.y2 - w.y1);
            let along = ((at.0 - w.x1) * dx + (at.1 - w.y1) * dy) / (dx * dx + dy * dy).max(1.0);
            let k = along.clamp(0.0, 1.0);
            let far = (w.x1 + dx * k - at.0).hypot(w.y1 + dy * k - at.1);
            far <= grid.size as f32 * (f32::from(t.size.max(1)) / 2.0 + 0.6)
        }
    }
}
