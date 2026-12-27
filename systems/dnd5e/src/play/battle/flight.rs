//! Полёт, высота и падение (SRD 5.2.1): «Полёт» и «Падение» из словаря правил.
use super::*;

use crate::hero::progress::{WINGS, has_wings, sorcerer_wings};

/// «Отход»: до конца хода движение не вызывает атак по возможности.
pub(super) const DISENGAGED: &str = "disengaged";

/// Состояния, в которых летящий без парения падает.
const GROUNDING: [&str; 6] = [
    "prone",
    "incapacitated",
    "unconscious",
    "stunned",
    "paralyzed",
    "petrified",
];

/// Скорость «полёт N футов» из блока характеристик.
fn fly_text(speed: &str) -> u16 {
    speed
        .split_once("полёт ")
        .and_then(|(_, rest)| rest.split_whitespace().next())
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}

/// Скорость полёта токена с учётом состояний; 0 — летать не может.
pub(crate) fn fly_speed(world: &World, t: &Token) -> u16 {
    let natural = monster(t).map_or(0, |m| fly_text(&m.speed));
    let spell = if has(t, "fly") { 60 } else { 0 };
    let spell = buffs(t).map(|m| m.fly).fold(spell, u16::max);
    let wings = if has(t, WINGS) && beast_form(t).is_none() {
        world.hero_on(t).map_or(0, |h| {
            if sorcerer_wings(&h.sheet) {
                60
            } else {
                u16::from(h.derived.speed)
            }
        })
    } else {
        0
    };
    let worn = match gear::of(world, t).filter(|g| g.fly_same) {
        Some(_) => world.hero_on(t).map_or(0, |h| u16::from(h.derived.speed)),
        None => 0,
    };
    match natural.max(spell).max(wings).max(worn) {
        0 => 0,
        base => slowed(t, base),
    }
}

/// Парящий не падает от состояний: «Полёт» и существа с пометкой «парение».
fn hovers(t: &Token) -> bool {
    has(t, "fly")
        || ward::aloft(t)
        || buffs(t).any(|m| m.fly > 0)
        || monster(t).is_some_and(|m| m.speed.contains("парение"))
}

/// Скорость, с которой токен движется сейчас: в воздухе — полётом.
pub(crate) fn move_speed(world: &World, t: &Token) -> u16 {
    // Поднятый заклинанием висит на месте.
    if ward::aloft(t) {
        return 0;
    }
    if t.flying {
        match fly_speed(world, t) {
            // Мастер поднял существо без крыльев — считаем обычной скоростью.
            0 if !has_any(t, &GROUNDING) => walking_speed(world, t),
            n => n,
        }
    } else {
        walking_speed(world, t)
    }
}

/// Расстояние по высоте между существами, футы: рост равен ширине, а
/// соседние по высоте — это 5 футов, как и соседние на карте.
pub(super) fn height_gap(grid: &rustforge_protocol::Grid, a: &Token, b: &Token) -> f32 {
    let cell = grid.feet.max(1) as i32;
    let top = |t: &Token| i32::from(t.elevation) + (i32::from(t.size.max(1)) - 1) * cell;
    (i32::from(b.elevation) - top(a))
        .max(i32::from(a.elevation) - top(b))
        .max(0) as f32
}

/// Должен ли `now` упасть, если раньше он был `before`.
fn drops(world: &World, before: &Token, now: &Token) -> bool {
    if !now.flying || now.elevation == 0 {
        return false;
    }
    let lost_wings = fly_speed(world, before) > 0 && fly_speed(world, now) == 0;
    let grounded = has_any(now, &GROUNDING) && !has_any(before, &GROUNDING);
    if ward::aloft(before) && !ward::aloft(now) && fly_speed(world, now) == 0 {
        return true;
    }
    if hovers(now) || gear::of(world, now).is_some_and(|g| g.hover && !lost_wings) {
        return false;
    }
    lost_wings || grounded
}

/// Уронить `pos` на землю: 1к6 дробящего за каждые 10 футов (не больше
/// 20к6); получивший урон падает ничком.
fn fall(
    world: &mut World,
    edits: &mut Changes,
    pos: (usize, usize),
    reports: &mut Vec<ChatEntry>,
) -> R {
    let t = edits.token(world, pos);
    let feet = std::mem::take(&mut t.elevation);
    t.flying = false;
    let t = t.clone();
    // «Кольцо падения пёрышком»: приземление без урона.
    // «Левитация» опускает плавно, «Падение пёрышком» — без урона.
    let soft = gear::of(world, &t).is_some_and(|g| g.soft)
        || has(&world.scenes[pos.0].tokens[pos.1], "levitate")
        || buffs(&t).any(|m| m.soft_fall);
    let dice = if soft { 0 } else { (feet / 10).min(20) };
    let mut dealt = 0;
    if dice > 0 {
        let base = Formula::parse(&format!("{dice}d6"))?
            .roll(&mut world.rng)
            .total
            .max(0) as u16;
        dealt = adjust_damage(world, &t, base, "дробящ");
        dealt = class::save::soften_fall(world, edits, &t, dealt, reports)?;
    }
    let public = world.watched(&world.scenes[pos.0].scene.id) && world.player_sees(&t.id);
    let audience = if public {
        Audience::Public
    } else {
        Audience::Master
    };
    let text = if dealt > 0 {
        format!(
            "{} падает с высоты {feet} фт: {dealt} урона ({dice}к6, дробящий), лежит ничком.",
            t.name
        )
    } else {
        format!("{} падает с высоты {feet} фт без урона.", t.name)
    };
    reports.push(entry(
        world,
        MASTER_ID,
        audience,
        ChatBody::Text { text },
        0,
    ));
    if dealt > 0 {
        let t = edits.token(world, pos);
        if !t.conditions.iter().any(|c| c == "prone") {
            t.conditions.push("prone".into());
        }
        if t.hp().is_some_and(|hp| hp.max > 0) {
            edits.apply_hp(world, pos, HpChange::Damage(dealt), false, reports)?;
        }
    }
    Ok(())
}

/// Перед сохранением: кто в воздухе больше не держится, тот падает. Удар о
/// землю может сорвать чужую концентрацию на «Полёте» — поэтому по кругу.
pub(super) fn settle(world: &mut World, edits: &mut Changes, reports: &mut Vec<ChatEntry>) -> R {
    loop {
        let next = edits
            .tokens
            .iter()
            .filter(|((si, ti), now)| drops(world, &world.scenes[*si].tokens[*ti], now))
            .map(|(pos, _)| *pos)
            .min();
        let Some(pos) = next else { return Ok(()) };
        fall(world, edits, pos, reports)?;
    }
}

impl Ctx<'_> {
    /// Бонусным действием отрастить крылья (черта вида или подкласса).
    pub(super) fn grow_wings(&self, actor: &str, source: &str) -> R {
        let mut world = self.lock();
        let (_, t) = world.battle_source(actor, source)?;
        let pos = world.find_token(source).ok_or(NO_TOKEN)?;
        let index = t
            .character
            .as_deref()
            .and_then(|id| world.hero_index(id))
            .ok_or("Нет героя.")?;
        let mut hero = world.hero(index);
        if !has_wings(&hero.sheet) {
            return Err("У героя нет драконьих крыльев.".into());
        }
        let spent = hero.sheet.resources_spent.entry(WINGS.into()).or_default();
        if *spent > 0 {
            return Err("Крылья уже были: нужен долгий отдых.".into());
        }
        *spent = 1;
        let rounds = if sorcerer_wings(&hero.sheet) {
            600
        } else {
            100
        };
        hero.derived = hero::derive(&hero.sheet);
        let round = world
            .combat
            .as_ref()
            .filter(|c| c.in_order(source))
            .map_or(1, |c| c.round);
        let mut edits = Changes::default();
        edits.stage_hero(&world, index, hero, false);
        edits.token(&world, pos).effects.push(TimedEffect {
            condition: WINGS.into(),
            source: None,
            until_round: round + rounds,
            drops_temp_hp: false,
            spell: None,
            circle: 0,
        });
        let text = format!(
            "{} отращивает драконьи крылья · скорость полёта на {}.",
            t.name,
            if rounds == 600 {
                "час"
            } else {
                "10 минут"
            }
        );
        let record = entry(
            &world,
            actor,
            if world.player_sees(source) {
                Audience::Public
            } else {
                Audience::Master
            },
            ChatBody::Text { text },
            0,
        );
        self.commit_battle(&mut world, edits, &[record], None)
    }

    /// «Отход» (SRD 5.2.1): до конца хода движение не вызывает атак по
    /// возможности. Плут и монах со 2 уровня — бонусным действием.
    pub(super) fn disengage(&self, actor: &str, token: &str) -> R {
        let cost = {
            let world = self.lock();
            let combat = world
                .combat
                .as_ref()
                .filter(|c| c.in_order(token))
                .ok_or("Отход нужен только в бою.")?;
            // Хитрое действие плута, шаг ветра монаха, «Ловкий побег» гоблина.
            let quick = world.token(token).is_some_and(|t| {
                super::turn::nimble(&world, t) || super::monster_bonus(t, "Отход")
            }) && combat
                .resources(token)
                .iter()
                .any(|r| r.id == crate::casting::BONUS && r.left > 0);
            if quick {
                crate::casting::BONUS
            } else {
                crate::casting::ACTION
            }
        };
        self.with_cost(actor, Some(token), cost, || {
            let mut world = self.lock();
            let (_, t) = world.battle_source(actor, token)?;
            let pos = world.find_token(token).ok_or(NO_TOKEN)?;
            let round = world.combat.as_ref().map_or(1, |c| c.round);
            let mut edits = Changes::default();
            let next = edits.token(&world, pos);
            next.effects.retain(|e| e.condition != DISENGAGED);
            next.effects.push(TimedEffect {
                condition: DISENGAGED.into(),
                source: None,
                // Снимает его конец хода, срок — с запасом.
                until_round: round + 2,
                drops_temp_hp: false,
                spell: None,
                circle: 0,
            });
            let record = entry(
                &world,
                actor,
                if world.player_sees(token) {
                    Audience::Public
                } else {
                    Audience::Master
                },
                ChatBody::Text {
                    text: format!("{} осторожно отходит.", t.name),
                },
                0,
            );
            self.commit_battle(&mut world, edits, &[record], None)
        })
    }

    /// Поднять или опустить токен. Игрок — только со скоростью полёта; в бою
    /// подъём и спуск тратят движение своего хода.
    pub(crate) fn elevate(
        &self,
        world: &mut World,
        actor: &str,
        token: &str,
        feet: u16,
        flying: bool,
    ) -> R {
        let pos = world.find_token(token).ok_or("Такого токена нет.")?;
        let t = world.scenes[pos.0].tokens[pos.1].clone();
        let master = actor == MASTER_ID;
        if !master {
            if fly_speed(world, &t) == 0 {
                return Err(format!(
                    "{} сейчас не летает: нужна скорость полёта или заклинание «Полёт».",
                    t.name
                ));
            }
            if t.hp().is_some_and(|hp| hp.max > 0 && hp.current == 0) {
                return Err("Выбитый из боя токен не может лететь.".into());
            }
            if !has_any(&t, &["fly"]) && has_any(&t, &GROUNDING) {
                return Err("В этом состоянии не взлететь.".into());
            }
        }
        // Игрок в воздухе держится только крыльями.
        let flying = feet > 0 && (flying || !master);
        let mut edits = Changes::default();
        let mut next = t.clone();
        next.elevation = feet;
        next.flying = flying;
        let fight = world.combat.clone().filter(|c| c.in_order(token));
        if let Some(mut combat) = fight {
            retune(world, &mut combat, &t, &next);
            let climb = feet.abs_diff(t.elevation);
            // Мастер правит высоту чужого хода без счёта.
            if !master || combat.mover() == Some(token) {
                combat.spend(master, token, crate::casting::MOVEMENT, climb)?;
            }
            edits.combat = Some(combat);
        }
        let sd = &world.scenes[pos.0];
        if !master
            && let Some(other) = sd.tokens.iter().find(|o| {
                let (a, b) = (i32::from(t.size.max(1)), i32::from(o.size.max(1)));
                o.id != t.id
                    && !o.hidden
                    && o.col < t.col + a
                    && t.col < o.col + b
                    && o.row < t.row + a
                    && t.row < o.row + b
                    && height_gap(&sd.scene.grid, &next, o) < 1.
            })
        {
            return Err(format!("Эту высоту занимает {}.", other.name));
        }
        *edits.token(world, pos) = next;
        self.commit_battle(world, edits, &[], None)
    }

    /// Ядро поправило токен: сбитый с ног в воздухе падает.
    pub(crate) fn token_edited(&self, world: &mut World, before: &Token) -> R {
        let Some(pos) = world.find_token(&before.id) else {
            return Ok(());
        };
        let now = world.scenes[pos.0].tokens[pos.1].clone();
        if exhaustion::forgotten(&now) {
            let mut edits = Changes::default();
            exhaustion::set(edits.token(world, pos), 0);
            self.commit_battle(world, edits, &[], None)?;
        }
        self.settle_grapples(world)?;
        if !drops(world, before, &now) {
            return Ok(());
        }
        let mut edits = Changes::default();
        let mut reports = Vec::new();
        fall(world, &mut edits, pos, &mut reports)?;
        number(world, 0, &mut reports);
        self.commit_battle(world, edits, &reports, None)
    }
}

/// Номера записей подряд: они сохраняются одной транзакцией.
pub(super) fn number(world: &World, from: usize, records: &mut [ChatEntry]) {
    for (i, r) in records.iter_mut().enumerate() {
        r.id = world.next_chat.saturating_add((from + i) as u32);
    }
}

/// Взлетел или сел посреди хода: движение считается от новой скорости,
/// пройденное остаётся пройденным (SRD 5.2.1, «Использование скоростей»).
pub(super) fn retune(world: &World, combat: &mut CombatState, old: &Token, new: &Token) {
    let (before, after) = (move_speed(world, old), move_speed(world, new));
    if before == after {
        return;
    }
    if let Some(m) = combat
        .budgets
        .get_mut(&new.id)
        .and_then(|list| list.iter_mut().find(|r| r.movement))
    {
        // Легендарное движение — доля скорости, а не вся.
        if combat
            .passing
            .as_ref()
            .is_some_and(|p| p.mover.as_deref() == Some(new.id.as_str()))
        {
            let scaled =
                |n: u16| (u32::from(n) * u32::from(after) / u32::from(before.max(1))) as u16;
            let used = m.max.saturating_sub(m.left);
            m.max = scaled(m.max);
            m.left = m.max.saturating_sub(used);
            return;
        }
        let used = m.max.saturating_sub(m.left);
        m.max = if after == 0 {
            0
        } else {
            m.max.saturating_sub(before).saturating_add(after)
        };
        m.left = m.max.saturating_sub(used);
    }
}
