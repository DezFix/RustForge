//! Безоружный удар без урона (SRD 5.2.1): захват, толчок, сбить с ног — и как
//! выбраться из захвата. Каждый вариант занимает одну атаку.
use super::*;
use serde::{Deserialize, Serialize};

const GRAPPLED: &str = "grappled";
/// Как держат схваченного (данные системы на его токене рядом с `GRAPPLER`).
const HOLD: &str = "hold";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Hold {
    /// СЛ высвобождения.
    dc: u8,
    /// Досягаемость держащего: дальше неё захват кончается.
    reach: u16,
}

/// Размер по порядку: Крошечный — 0, Маленький, Средний, Большой…
pub(super) fn size_rank(w: &World, t: &Token) -> u8 {
    let cells = match t.size {
        0 | 1 => 2,
        n => n + 1,
    };
    if t.size > 1 {
        return cells;
    }
    if let Some(m) = monster(t) {
        return match m.size.as_str() {
            "Крошечный" => 0,
            "Маленький" => 1,
            _ => cells,
        };
    }
    let small = w.hero_on(t).is_some_and(|h| {
        rules::species(&h.sheet.species).is_some_and(|s| s.sizes == [crate::srd::Size::Small])
    });
    if small { 1 } else { cells }
}

/// СЛ захвата и толчка: 8 + Сила (у монаха и Ловкость) + бонус мастерства.
fn dc(w: &World, t: &Token) -> u8 {
    let bonus = match w.hero_on(t).filter(|_| beast_form(t).is_none()) {
        // Бонус атаки безоружного удара — те же характеристика и мастерство.
        Some(hero) => hero
            .derived
            .attacks
            .iter()
            .find(|a| a.name == UNARMED)
            .map_or(0, |a| i32::from(a.to_hit)),
        None => monster(t).map_or(2, |m| {
            i32::from(hero::modifier(m.abilities[Ability::Str.index()])) + m.proficiency()
        }),
    };
    (8 + bonus).clamp(1, 40) as u8
}

/// Кого держит `holder`: места токенов на его сцене.
fn held<'a>(w: &'a World, si: usize, holder: &'a str) -> impl Iterator<Item = &'a Token> {
    w.scenes[si].tokens.iter().filter(move |t| {
        has(t, GRAPPLED) && t.system.get::<String>(terms::GRAPPLER).as_deref() == Some(holder)
    })
}

/// Сколько рук героя занято: оружие и щит в руках да схваченные. Двуручное
/// оружие между ударами держат и одной рукой.
fn busy_hands(w: &World, si: usize, t: &Token) -> usize {
    let gear = w.hero_on(t).map_or(0, |h| {
        h.sheet
            .inventory
            .iter()
            .filter(|i| i.equipped && hero::hands(i) > 0)
            .count()
    });
    gear + held(w, si, &t.id).count()
}

/// Двуручным оружием не ударить, пока другой рукой держишь врага.
pub(super) fn hand_taken(w: &World, t: &Token, weapon: &str) -> Option<String> {
    let (si, _) = w.find_token(&t.id)?;
    let foe = held(w, si, &t.id).next()?;
    let hero = w.hero_on(t)?;
    hero.sheet
        .inventory
        .iter()
        .any(|i| {
            i.equipped
                && hero::hands(i) == 2
                && (i.name == weapon || rules::item(&i.item).is_some_and(|x| x.name == weapon))
        })
        .then(|| {
            format!(
                "Двуручное оружие требует обеих рук: одной вы держите {}.",
                foe.name
            )
        })
}

/// Почему этот вариант безоружного удара по цели невозможен.
pub(super) fn refusal(
    w: &World,
    si: usize,
    from: &Token,
    to: &Token,
    what: &str,
) -> Option<String> {
    if size_rank(w, to) > size_rank(w, from) + 1 {
        return Some("Цель крупнее больше чем на размер.".into());
    }
    if what != "grapple" {
        return None;
    }
    if held(w, si, &from.id).any(|t| t.id == to.id) {
        return Some(format!("{} уже в захвате.", to.name));
    }
    (w.hero_on(from).is_some() && beast_form(from).is_none() && busy_hands(w, si, from) >= 2)
        .then(|| "Нет свободной руки: уберите щит или второе оружие.".into())
}

/// Схватить цель: состояние держится, пока его не снимут.
pub(super) fn seize(t: &mut Token, holder: &str, dc: u8, reach: u16) {
    if !t.conditions.iter().any(|c| c == GRAPPLED) {
        t.conditions.push(GRAPPLED.into());
    }
    t.system.set(terms::GRAPPLER, Some(&holder));
    t.system.set(HOLD, Some(&Hold { dc, reach }));
}

/// СЛ высвобождения из текста способности: «(СЛ высвобождения 14)».
pub(super) fn escape_dc(w: &World, caster: &Token, name: &str) -> u8 {
    ability::action(caster, name)
        .and_then(|a| {
            let (_, rest) = a.text.split_once("СЛ высвобождения ")?;
            rest.split(|c: char| !c.is_ascii_digit())
                .next()?
                .parse()
                .ok()
        })
        .unwrap_or_else(|| dc(w, caster))
}

fn let_go(t: &mut Token) {
    t.conditions.retain(|c| c != GRAPPLED);
    t.effects.retain(|e| e.condition != GRAPPLED);
    t.system.set::<String>(terms::GRAPPLER, None);
    t.system.set::<Hold>(HOLD, None);
}

/// Захват кончается сам, когда держащий недееспособен или схваченный
/// оказался дальше его досягаемости.
pub(super) fn settle(w: &World, edits: &mut Changes) {
    for (si, sd) in w.scenes.iter().enumerate() {
        for ti in 0..sd.tokens.len() {
            let now = |i: usize| edits.tokens.get(&(si, i)).unwrap_or(&sd.tokens[i]);
            let t = now(ti);
            let Some(holder) = t.system.get::<String>(terms::GRAPPLER) else {
                continue;
            };
            let loose = !has(t, GRAPPLED)
                || sd
                    .tokens
                    .iter()
                    .position(|x| x.id == holder)
                    .map(now)
                    .is_none_or(|h| {
                        let down = h.hp().is_some_and(|hp| hp.max > 0 && hp.current == 0);
                        let far = t
                            .system
                            .get::<Hold>(HOLD)
                            .is_some_and(|hold| !within(&sd.scene.grid, h, t, hold.reach));
                        down || far
                            || has_any(
                                h,
                                &[
                                    "incapacitated",
                                    "stunned",
                                    "paralyzed",
                                    "petrified",
                                    "unconscious",
                                ],
                            )
                    });
            if loose {
                let_go(edits.token(w, (si, ti)));
            }
        }
    }
}

impl Ctx<'_> {
    /// Токен сдвинули или ему поставили состояние: не распался ли захват.
    pub(crate) fn settle_grapples(&self, w: &mut World) -> R {
        let mut edits = Changes::default();
        settle(w, &mut edits);
        if edits.tokens.is_empty() {
            return Ok(());
        }
        self.commit_battle(w, edits, &[], None)
    }

    /// Захват, толчок или сбить с ног: цель делает спасбросок Силы или
    /// Ловкости — сервер берёт для неё лучший.
    pub(super) fn unarmed(&self, actor: &str, source: &str, target: &str, what: &str) -> R {
        let mut w = self.lock();
        let (si, me) = w.battle_source(actor, source)?;
        let ti = w.scenes[si]
            .tokens
            .iter()
            .position(|t| t.id == target)
            .filter(|_| actor == MASTER_ID || w.player_sees(target))
            .ok_or("Цель недоступна.")?;
        let goal = w.scenes[si].tokens[ti].clone();
        let grid = w.scenes[si].scene.grid.clone();
        if source == target {
            return Err("Выберите другую цель.".into());
        }
        if !within(&grid, &me, &goal, 5) {
            return Err("Цель вне досягаемости: нужно стоять рядом (5 фт).".into());
        }
        let walls = segs(&w.scenes[si].walls, |b| b.sight || b.movement);
        if geo::blocked(center(&grid, &me), center(&grid, &goal), &walls) {
            return Err("Цель закрыта стеной.".into());
        }
        if let Some(why) = refusal(&w, si, &me, &goal, what) {
            return Err(why);
        }
        let (verb, state, done) = match what {
            "grapple" => ("хватает", Some(GRAPPLED), "схвачен"),
            "push" => ("толкает", None, "отодвинут на 5 фт"),
            "prone" => ("сбивает с ног", Some("prone"), "Лежащий"),
            _ => return Err("Неизвестный вариант удара.".into()),
        };
        let dc = dc(&w, &me);
        let ability = if save_edge(&w, &goal, Ability::Dex) > save_edge(&w, &goal, Ability::Str) {
            Ability::Dex
        } else {
            Ability::Str
        };
        let (passed, value) = save(&mut w, &goal, ability, dc)?;
        let immune = state.is_some_and(|s| kinds::immune(&goal, s));
        let mut edits = Changes::default();
        let pos = (si, ti);
        if !passed && !immune {
            match what {
                "grapple" => seize(edits.token(&w, pos), source, dc, 5),
                "push" => push_away(&w, &mut edits, pos, center(&grid, &me), 5),
                _ => {
                    let t = edits.token(&w, pos);
                    if !t.conditions.iter().any(|c| c == "prone") {
                        t.conditions.push("prone".into());
                    }
                }
            }
        }
        // Спасбросок врага продлевает ярость, как и бросок атаки.
        if let Some(mine) = w.find_token(source).filter(|_| has(&me, turn::RAGE)) {
            turn::rage_on(&w, edits.token(&w, mine));
        }
        let audience = if w.player_sees(source) && w.player_sees(target) {
            Audience::Public
        } else {
            Audience::Master
        };
        let late = if off_turn(&w, source) {
            " · вне хода"
        } else {
            ""
        };
        let text = format!(
            "{} {verb}: {}{late} · спасбросок {} {} против СЛ {dc} — {}",
            me.name,
            goal.name,
            if ability == Ability::Str {
                "Силы"
            } else {
                "Ловкости"
            },
            value.map_or_else(|| "автопровал".into(), |v| v.to_string()),
            match (passed, immune) {
                (true, _) => "устоял",
                (_, true) => "иммунитет",
                _ => done,
            }
        );
        let record = entry(&w, actor, audience, ChatBody::Text { text }, 0);
        self.commit_battle(&mut w, edits, &[record], None)
    }

    /// Высвободиться действием: лучшая из Атлетики и Акробатики против СЛ.
    pub(super) fn escape(&self, actor: &str, source: &str) -> R {
        self.with_cost(actor, Some(source), crate::casting::ACTION, || {
            let mut w = self.lock();
            let (si, t) = w.battle_source(actor, source)?;
            let pos = w.find_token(source).ok_or(NO_TOKEN)?;
            if !has(&t, GRAPPLED) {
                return Err("Вас никто не держит.".into());
            }
            let holder = t.system.get::<String>(terms::GRAPPLER).or_else(|| {
                t.effects
                    .iter()
                    .find(|e| e.condition == GRAPPLED)
                    .and_then(|e| e.source.clone())
            });
            let dc = match t.system.get::<Hold>(HOLD) {
                Some(hold) => hold.dc,
                None => holder
                    .as_deref()
                    .and_then(|id| w.scenes[si].tokens.iter().find(|x| x.id == id))
                    .map(|h| dc(&w, h))
                    .ok_or("Кто держит, неизвестно: захват снимает мастер.")?,
            };
            let skill = [Skill::Athletics, Skill::Acrobatics]
                .into_iter()
                .max_by_key(|s| skill_bonus(&w, &t, *s))
                .expect("два навыка");
            let (total, edge, price) = class::checks::against(&mut w, &t, skill, i32::from(dc))?;
            let free = total >= i32::from(dc);
            let mut edits = Changes::default();
            class::checks::settle(&w, &mut edits, source, &price)?;
            help::spend_aid(&w, &mut edits, source, skill);
            if free {
                let_go(edits.token(&w, pos));
            }
            let audience = if w.player_sees(source) {
                Audience::Public
            } else {
                Audience::Master
            };
            let text = format!(
                "{} высвобождается · {}: {total}{edge} против СЛ {dc} — {}",
                t.name,
                rules::skill_name(skill),
                if free {
                    "вырвался"
                } else {
                    "не вышло"
                }
            );
            let record = entry(&w, actor, audience, ChatBody::Text { text }, 0);
            self.commit_battle(&mut w, edits, &[record], None)
        })
    }

    /// Отпустить схваченного: в любой момент, без затрат хода.
    pub(super) fn release(&self, actor: &str, source: &str, target: &str) -> R {
        let mut w = self.lock();
        let (si, ti) = w.find_token(source).ok_or(NO_TOKEN)?;
        let me = w.scenes[si].tokens[ti].clone();
        if !w.controls_token(actor, &me) {
            return Err("Это не ваш токен.".into());
        }
        if !held(&w, si, source).any(|t| t.id == target) {
            return Err("Вы не держите эту цель.".into());
        }
        let pos = w.find_token(target).ok_or("Цели нет на карте.")?;
        let mut edits = Changes::default();
        let_go(edits.token(&w, pos));
        let audience = if w.player_sees(source) && w.player_sees(target) {
            Audience::Public
        } else {
            Audience::Master
        };
        let text = format!(
            "{} отпускает: {}",
            me.name, w.scenes[pos.0].tokens[pos.1].name
        );
        let record = entry(&w, actor, audience, ChatBody::Text { text }, 0);
        self.commit_battle(&mut w, edits, &[record], None)
    }
}
