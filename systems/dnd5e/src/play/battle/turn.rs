//! Атаки одного хода героя (SRD 5.2.1): дополнительная атака, вторая рука со
//! свойством «Надрез», «Рассечение», перезарядка оружия — и ярость варвара.
use super::*;
use crate::casting::{ACTION, BONUS};
use rustforge_protocol::combat::TurnResource;
use serde::{Deserialize, Serialize};

/// Атака второй рукой: появляется после атаки лёгким оружием.
pub(crate) const OFFHAND: &str = "offhand";
/// «Рассечение»: появляется после попадания.
pub(crate) const CLEAVE: &str = "cleave";
/// Эффект ярости на токене.
pub(crate) const RAGE: &str = "rage";

/// Чем герой бил в этом ходу (данные системы на токене).
const HANDS: &str = "turnHands";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Hands {
    combat: String,
    round: u32,
    /// Оружие, которым уже атаковали.
    used: Vec<String>,
    /// Оружие «Рассечения» и существо, в которое оно попало.
    #[serde(default)]
    cleft: Option<(String, String)>,
    /// Кого уже атаковали оружием в этот ход.
    #[serde(default)]
    foes: Vec<String>,
    /// «Убийца орд»: оружие и первая цель.
    #[serde(default)]
    horde: Option<(String, String)>,
}

/// Записи этого хода; прошлые забываются сами.
fn hands(w: &World, t: &Token) -> Hands {
    let Some(c) = &w.combat else {
        return Hands::default();
    };
    t.system
        .get::<Hands>(HANDS)
        .filter(|h| h.combat == c.id && h.round == c.round)
        .unwrap_or_else(|| Hands {
            combat: c.id.clone(),
            round: c.round,
            ..Default::default()
        })
}

/// Бил ли уже этот герой в свой ход.
pub(super) fn struck(w: &World, t: &Token) -> bool {
    !hands(w, t).used.is_empty()
}

pub(super) fn left(w: &World, token: &str, id: &str) -> bool {
    w.combat
        .as_ref()
        .is_some_and(|c| c.resources(token).iter().any(|r| r.id == id && r.left > 0))
}

/// Плут («Хитрое действие») и монах со 2 уровня делают Рывок и Отход
/// бонусным действием, пока оно не потрачено.
pub(super) fn nimble(w: &World, t: &Token) -> bool {
    left(w, &t.id, BONUS) && w.hero_on(t).is_some_and(|h| hero::nimble(&h.sheet))
}

/// Ярость помогает, пока варвар дееспособен.
pub(super) fn raging(t: &Token) -> bool {
    has(t, RAGE)
        && !has_any(
            t,
            &[
                "incapacitated",
                "stunned",
                "paralyzed",
                "petrified",
                "unconscious",
            ],
        )
}

/// Ярость до конца следующего хода варвара.
pub(super) fn rage_on(w: &World, t: &mut Token) {
    // «Постоянная ярость» держится 10 минут без продления.
    let steady = w.hero_on(t).is_some_and(|h| h.system.is("barbarian", 15));
    if steady {
        if !has(t, RAGE) {
            let until = class::round(w) + 100;
            t.effects.push(class::effect(RAGE, &t.id, until, ""));
        }
        return;
    }
    t.effects.retain(|e| e.condition != RAGE);
    t.effects.push(TimedEffect {
        condition: RAGE.into(),
        source: Some(t.id.clone()),
        until_round: terms::next_turn_round(w, &t.id),
        drops_temp_hp: false,
        spell: Some(terms::SOURCE_END.into()),
        circle: 0,
    });
}

/// Потратить единицу запаса героя. Возвращает, сколько осталось.
pub(super) fn spend_pool(hero: &mut Character, id: &str) -> R<u8> {
    let pool = hero
        .derived
        .resources
        .iter()
        .find(|p| p.id == id)
        .cloned()
        .ok_or("У героя нет такого умения.")?;
    if pool.remaining == 0 {
        return Err(format!("«{}» исчерпано: нужен отдых.", pool.name));
    }
    hero.sheet
        .resources_spent
        .insert(pool.id, pool.max - pool.remaining + 1);
    hero.derived = hero::derive(&hero.sheet);
    Ok(pool.remaining - 1)
}

/// После удара оружием: запомнить его, предложить вторую руку, продлить ярость.
pub(super) fn after_strike(
    w: &World,
    edits: &mut Changes,
    caster: &Token,
    attack: &AttackChoice,
    target: &str,
) {
    let (AttackChoice::Weapon(i) | AttackChoice::Offhand(i) | AttackChoice::Cleave(i)) = attack
    else {
        return;
    };
    let (Some(combat), Some(pos)) = (&w.combat, w.find_token(&caster.id)) else {
        return;
    };
    if !combat.in_order(&caster.id) {
        return;
    }
    let Some(hero) = w.hero_on(caster) else {
        return;
    };
    let Some(a) = hero.derived.attacks.get(usize::from(*i)) else {
        return;
    };
    let me = edits.token(w, pos);
    if has(me, RAGE) {
        rage_on(w, me);
    }
    if combat.current() != Some(caster.id.as_str()) {
        return;
    }
    let mut now = hands(w, me);
    now.used.push(a.name.clone());
    if !now.foes.iter().any(|id| id == target) {
        now.foes.push(target.to_owned());
    }
    let horde = hero.system.picked("hunters-prey", "horde-breaker")
        && a.name != UNARMED
        && now.horde.is_none();
    if horde {
        now.horde = Some((a.name.clone(), target.to_owned()));
    }
    me.system.set(HANDS, Some(&now));
    let budget = edits
        .combat
        .get_or_insert_with(|| combat.clone())
        .budgets
        .entry(caster.id.clone())
        .or_default();
    if horde {
        budget.push(TurnResource::new(class::deeds::HORDE, "убийца орд", 1));
    }
    match attack {
        AttackChoice::Weapon(_) => {
            let second = hero
                .derived
                .actions
                .iter()
                .any(|x| x.id.starts_with("offhand:"));
            if second && a.offhand.is_some() && !budget.iter().any(|r| r.id == OFFHAND) {
                budget.push(TurnResource::new(OFFHAND, "вторая рука", 1));
            }
        }
        // Бонусное действие уже потрачено; сама вторая атака — раз в ход.
        AttackChoice::Offhand(_) => {
            for r in budget.iter_mut().filter(|r| r.id == OFFHAND) {
                r.left = 0;
            }
        }
        _ => {}
    }
}

/// «Рассечение» (раз в ход): попадание открывает удар по второму существу в
/// 5 футах от первого и в досягаемости. Возвращает строку для летописи.
pub(super) fn open_cleave(
    w: &World,
    edits: &mut Changes,
    caster: &Token,
    t: &Token,
    weapon: &str,
    reach: u16,
) -> Option<String> {
    let combat = w.combat.as_ref()?;
    if combat.current() != Some(caster.id.as_str()) {
        return None;
    }
    let pos = w.find_token(&caster.id)?;
    let sd = &w.scenes[pos.0];
    let second = sd.tokens.iter().any(|o| {
        o.id != t.id
            && o.id != caster.id
            && !o.hidden
            && o.hp().is_none_or(|hp| hp.max == 0 || hp.current > 0)
            && within(&sd.scene.grid, t, o, 5)
            && within(&sd.scene.grid, caster, o, reach)
    });
    let budget = edits
        .combat
        .get_or_insert_with(|| combat.clone())
        .budgets
        .entry(caster.id.clone())
        .or_default();
    if !second || budget.iter().any(|r| r.id == CLEAVE) {
        return None;
    }
    budget.push(TurnResource::new(CLEAVE, "рассечение", 1));
    let me = edits.token(w, pos);
    let mut now = hands(w, me);
    now.cleft = Some((weapon.to_owned(), t.id.clone()));
    me.system.set(HANDS, Some(&now));
    Some(format!(
        "{} · Рассечение: можно ударить второе существо рядом с целью",
        caster.name
    ))
}

impl Ctx<'_> {
    /// Чем платит атака оружием: первая — действием «Атака», остальные её
    /// атаки — уже оплаченным запасом, вторая рука — бонусным действием.
    pub(super) fn weapon_cost(
        &self,
        source: &str,
        target: &str,
        attack: &AttackChoice,
    ) -> R<&'static str> {
        // Атака по возможности: одна, реакцией.
        if self.reacting.get() {
            return Ok(ACTION);
        }
        let w = self.lock();
        let t = w.token(source).ok_or(NO_TOKEN)?;
        let attacks = w
            .hero_on(t)
            .map_or_else(Vec::new, |h| h.system.derived.attacks);
        let now = hands(&w, t);
        let of = |i: u8| attacks.get(usize::from(i)).ok_or("Нет такой атаки.");
        match attack {
            AttackChoice::Unarmed(_) if attacks.is_empty() || beast_form(t).is_some() => {
                drop(w);
                Ok(self.creature_cost(source))
            }
            AttackChoice::Unarmed(_) => Ok(if left(&w, source, class::strike::FLURRY) {
                class::strike::FLURRY
            } else if left(&w, source, ability::MULTI) {
                ability::MULTI
            } else if has(t, "haste") && left(&w, source, "haste") {
                "haste"
            } else {
                ACTION
            }),
            AttackChoice::Weapon(i) => {
                let a = of(*i)?;
                if let Some(why) = grapple::hand_taken(&w, t, &a.name) {
                    return Err(why);
                }
                if a.name == UNARMED && left(&w, source, class::strike::FLURRY) {
                    return Ok(class::strike::FLURRY);
                }
                // Второе существо рядом с первым — тем же оружием и даром.
                if left(&w, source, class::deeds::HORDE)
                    && let Some((weapon, first)) = &now.horde
                    && *weapon == a.name
                    && !now.foes.iter().any(|id| id == target)
                    && let Some((x, y)) = w.token(first).zip(w.token(target))
                    && let Some((si, _)) = w.find_token(source)
                    && within(&w.scenes[si].scene.grid, x, y, 5)
                {
                    return Ok(class::deeds::HORDE);
                }
                if left(&w, source, ability::MULTI) {
                    if a.loading && now.used.contains(&a.name) {
                        return Err(format!(
                            "{}: перезарядка — один выстрел за действие.",
                            a.name
                        ));
                    }
                    return Ok(ability::MULTI);
                }
                if has(t, "haste") && left(&w, source, "haste") {
                    return Ok("haste");
                }
                Ok(ACTION)
            }
            AttackChoice::Offhand(i) => {
                let a = of(*i)?;
                if !left(&w, source, OFFHAND) {
                    return Err("Вторая рука бьёт раз в ход и после атаки лёгким оружием.".into());
                }
                let hero = w.hero_on(t).ok_or("Выберите героя.")?;
                let twins = hero::held_light(&hero.sheet)
                    .iter()
                    .filter(|n| **n == a.name)
                    .count()
                    > 1;
                let other = attacks
                    .iter()
                    .any(|x| x.offhand.is_some() && x.name != a.name && now.used.contains(&x.name));
                if !other && !(twins && now.used.contains(&a.name)) {
                    return Err("Вторая атака — другим лёгким оружием.".into());
                }
                Ok(if a.mastery.as_deref() == Some("Надрез") {
                    OFFHAND
                } else {
                    BONUS
                })
            }
            AttackChoice::Cleave(i) => {
                let a = of(*i)?;
                let (weapon, first) = now
                    .cleft
                    .filter(|_| left(&w, source, CLEAVE))
                    .ok_or("«Рассечение» — раз в ход и после попадания.")?;
                if weapon != a.name {
                    return Err("«Рассечение» — тем же оружием, что попало.".into());
                }
                let (si, _) = w.find_token(source).ok_or(NO_TOKEN)?;
                let near = |id: &str| w.scenes[si].tokens.iter().find(|x| x.id == id);
                let beside = first != target
                    && near(&first)
                        .zip(near(target))
                        .is_some_and(|(a, b)| within(&w.scenes[si].scene.grid, a, b, 5));
                if !beside {
                    return Err("Нужно второе существо в 5 футах от первого.".into());
                }
                Ok(CLEAVE)
            }
            _ => Ok(ACTION),
        }
    }

    /// Первая атака потратила действие — остальные атаки этого действия
    /// бесплатны. Под «Замедлением» атака одна.
    pub(super) fn open_extra_attacks(&self, source: &str) {
        if self.reacting.get() {
            return;
        }
        let mut w = self.lock();
        let Some(t) = w.token(source) else { return };
        if has(t, "slow") {
            return;
        }
        let more = w
            .hero_on(t)
            .map_or(1, |h| hero::attacks_per_action(&h.sheet))
            - 1;
        self.grant_attacks(&mut w, source, "атака", more);
    }

    /// Ярость (варвар): бонусным действием. Повтор в ярости продлевает её
    /// без нового применения.
    pub(crate) fn rage(&self, actor: &str, source: &str) -> R {
        self.with_cost(actor, Some(source), BONUS, || {
            let mut w = self.lock();
            let (_, t) = w.battle_source(actor, source)?;
            if !w.combat.as_ref().is_some_and(|c| c.in_order(source)) {
                return Err("Ярость нужна только в бою.".into());
            }
            let pos = w.find_token(source).ok_or(NO_TOKEN)?;
            let index = t
                .character
                .as_deref()
                .and_then(|id| w.hero_index(id))
                .ok_or("Нет героя.")?;
            let mut hero = w.hero(index);
            let leap = hero.system.is("barbarian", 7);
            if hero::heavy_armor(&hero.sheet) {
                return Err("В тяжёлых доспехах впасть в ярость нельзя.".into());
            }
            let mut edits = Changes::default();
            let text = if has(&t, RAGE) {
                format!("{} продлевает ярость.", t.name)
            } else {
                let left = spend_pool(&mut hero, RAGE)?;
                edits.stage_hero(&w, index, hero, false);
                // В ярости нельзя ни сосредоточиться, ни колдовать.
                edits.break_concentration(&w, pos);
                if leap {
                    // «Инстинктивный прыжок»: половина скорости вместе с яростью.
                    let half = walking_speed(&w, &t) / 2;
                    class::stride(&w, &mut edits, pos, half, false);
                }
                format!("{} впадает в ярость · осталось {left}", t.name)
            };
            rage_on(&w, edits.token(&w, pos));
            let audience = if w.player_sees(source) {
                Audience::Public
            } else {
                Audience::Master
            };
            let record = entry(&w, actor, audience, ChatBody::Text { text }, 0);
            self.commit_battle(&mut w, edits, &[record], None)
        })
    }
}
