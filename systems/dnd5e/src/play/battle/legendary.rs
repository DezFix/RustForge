//! Легендарные действия (SRD 5.2.1): сразу после чужого хода существо может
//! совершить одно; запас полон в начале каждого его хода. Пока мастер не
//! решит, ход не передаётся ([`Passing`]). Что делает действие, читается из
//! текста блока.
use super::reaction::{Offer, choice};
use super::*;
use crate::abilities::{self, SaveAbility};
use crate::actions::{LegendaryAct, LegendaryAim, LegendaryInfo};
use crate::content::{Monster, Named};
use rustforge_protocol::combat::{PROMPT_PASS, TurnResource};
use rustforge_system_api::{CombatWait, Passing};
use serde::{Deserialize, Serialize};

/// Запас на токене и его ключ в поправках счётчиков.
pub(crate) const LEGENDARY: &str = "legendary";
/// Метка «существо в своём логове».
pub(crate) const LAIR: &str = "lair";
/// Ответ карточки «Не спрашивать до его хода».
const MUTE: &str = "mute";
/// Действий без логова; в логове на одно больше.
const USES: u8 = 3;
/// «+2 к КЗ до конца следующего хода единорога».
pub(super) const WARD: &str = "legend-ward";

/// Что потрачено с начала последнего своего хода. Прошлый бой не в счёт.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Tally {
    combat: String,
    #[serde(default)]
    spent: u8,
    /// Действия, которые до своего хода уже не повторить.
    #[serde(default)]
    used: Vec<String>,
    /// Мастер просил не спрашивать до его хода.
    #[serde(default)]
    muted: bool,
    #[serde(default)]
    pending: Option<Pending>,
}

/// Начатое действие: осталось подвигаться и, может быть, ударить.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Pending {
    name: String,
    strikes: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Stay,
    Walk {
        /// Вся скорость или половина.
        whole: bool,
        fly: bool,
        /// Не провоцирует атак.
        safe: bool,
    },
    Teleport(u16),
}

/// Особый итог, которого нет у обычных действий.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Twist {
    /// Временные хиты и +2 к КЗ одному существу.
    Ward,
    /// Волна в конце движения: концентрация и «Лежащий».
    Quake(u16),
    /// Урон без спасброска вокруг покинутого места.
    Decay(u16),
    /// Своё действие по очарованному или схваченному и лечение.
    Drain,
}

/// Легендарное действие, разобранное сервером.
#[derive(Debug, Clone)]
struct Rule {
    text: &'static Named,
    once: bool,
    step: Step,
    /// Атаки на выбор: названия действий блока.
    strikes: Vec<&'static str>,
    save: Option<SaveAbility>,
    /// «Использует ужасающий взгляд» — обычное действие блока.
    own: Option<&'static Named>,
    spell: Option<(&'static crate::srd::Spell, u8)>,
    twist: Option<Twist>,
}

/// Выбор мастера.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct Act {
    pub name: String,
    pub target: Option<String>,
    pub attack: Option<String>,
    pub placement: Option<PlacedArea>,
    pub cell: Option<[i32; 2]>,
}

/// Число перед словом «фут» после `mark`.
fn feet_after(text: &str, mark: &str) -> Option<u16> {
    let (_, rest) = text.split_once(mark)?;
    let digits: String = rest
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

/// Действие блока, названное в тексте в другом падеже: «разрывом» — «Разрыв».
fn named(m: &'static Monster, phrase: &str, least: usize) -> Option<&'static Named> {
    let phrase = phrase.trim_matches(['«', '»', ' ']).to_lowercase();
    m.actions
        .iter()
        .map(|a| {
            let title = a.name.to_lowercase();
            let same = title.chars().zip(phrase.chars());
            (same.take_while(|(x, y)| x == y).count(), a)
        })
        .filter(|(n, _)| *n >= least)
        .max_by_key(|(n, _)| *n)
        .map(|(_, a)| a)
}

fn read(m: &'static Monster, a: &'static Named) -> Rule {
    let text = a.text.replace("**", "");
    let low = text.to_lowercase();
    let mut rule = Rule {
        text: a,
        once: low.contains("совершить это действие снова"),
        step: Step::Stay,
        strikes: Vec::new(),
        save: abilities::save_ability(a),
        own: None,
        spell: None,
        twist: None,
    };
    let walks = ["перемещается на", "переместиться на", "пролететь до"]
        .iter()
        .any(|w| low.contains(w));
    if low.contains("телепортир") {
        rule.step = Step::Teleport(feet_after(&low, "расстояние до ").unwrap_or(0));
    } else if walks {
        rule.step = Step::Walk {
            whole: !low.contains("половин"),
            fly: low.contains("пролететь"),
            safe: low.contains("без провоцирования"),
        };
    }
    if let Some((_, rest)) = low.split_once("одну атаку ") {
        let phrase = rest.split(['.', ',']).next().unwrap_or_default();
        rule.strikes = phrase
            .split(" или ")
            .filter_map(|p| named(m, p, 3))
            .map(|a| a.name.as_str())
            .collect();
    }
    if let Some((_, rest)) = low.split_once("использует ") {
        let phrase = rest.split(['.', ',']).next().unwrap_or_default();
        let phrase = phrase.split(" и ").next().unwrap_or_default();
        if !phrase.contains("сотворение") {
            rule.own = named(m, phrase, 5);
        }
    }
    if rule.save.is_none() && (low.contains("творит") || low.contains("сотвор")) {
        rule.spell = text
            .split('*')
            .skip(1)
            .step_by(2)
            .find_map(|name| crate::content::monster_spell(m, name))
            .map(|sp| {
                let level = feet_after(&low, "(версия ").map_or(sp.level, |n| n as u8);
                (sp, level)
            });
    }
    rule.twist = if low.contains("временных хитов") {
        Some(Twist::Ward)
    } else if low.contains("ударную волну") {
        Some(Twist::Quake(feet_after(&low, "волну в ").unwrap_or(60)))
    } else if low.contains("покинутого пространства") {
        Some(Twist::Decay(
            feet_after(&low, "существо в пределах ").unwrap_or(10),
        ))
    } else if low.contains("восстанавливает") {
        Some(Twist::Drain)
    } else {
        None
    };
    // Движение после спасброска сервер даёт сам, решать мастеру нечего.
    if rule.step != Step::Stay
        && let Some(save) = &mut rule.save
    {
        save.note.clear();
    }
    rule
}

impl Rule {
    /// Понято ли действие целиком: есть что выполнить.
    #[cfg(test)]
    fn known(&self) -> bool {
        self.step != Step::Stay
            || !self.strikes.is_empty()
            || self.save.is_some()
            || self.own.is_some()
            || self.spell.is_some()
            || self.twist.is_some()
    }

    fn aim(&self) -> LegendaryAim {
        let save = self.save.clone().or_else(|| {
            let own = self.own?;
            abilities::save_ability(own)
        });
        match (self.step, &save) {
            (Step::Teleport(_), _) => LegendaryAim::Cell,
            (_, Some(save)) if save.area.is_some() => LegendaryAim::Area,
            (_, Some(_)) => LegendaryAim::Target,
            (Step::Stay, None) if self.spell.is_none() => LegendaryAim::Target,
            _ => LegendaryAim::Now,
        }
    }

    /// Коротко, что произойдёт.
    fn brief(&self) -> String {
        let mut parts = Vec::new();
        if let Some((sp, level)) = self.spell {
            parts.push(match level {
                0 => format!("заклинание «{}»", sp.name),
                n => format!("заклинание «{}» {n}-го круга", sp.name),
            });
        }
        if let Some(save) = &self.save {
            let mut s = format!(
                "спасбросок {} СЛ {}",
                resist::of_ability(save.save),
                save.dc.unwrap_or(0)
            );
            for (dice, _) in &save.damage {
                s.push_str(&format!(", {dice}"));
            }
            parts.push(s);
        }
        match self.step {
            Step::Stay => {}
            Step::Walk { whole, fly, .. } => {
                let what = if fly {
                    "скорости полёта"
                } else {
                    "скорости"
                };
                parts.push(match (whole, fly) {
                    (true, _) => "движение до полной скорости".into(),
                    (false, true) => format!("половина {what}"),
                    (false, false) => "половина скорости".into(),
                });
            }
            Step::Teleport(feet) => parts.push(format!("телепортация до {feet} фт")),
        }
        if let Some(own) = self.own {
            parts.push(format!("«{}»", limited::bare(&own.name)));
        }
        if !self.strikes.is_empty() {
            let low = self.text.text.to_lowercase();
            let phrase = low.split_once("одну атаку ").map_or("", |(_, r)| r);
            let phrase = phrase.split(['.', ',']).next().unwrap_or_default();
            parts.push(format!("одна атака {phrase}"));
        }
        match self.twist {
            Some(Twist::Ward) => parts.push("временные хиты 3к6 и +2 к КЗ".into()),
            Some(Twist::Quake(feet)) => parts.push(format!("ударная волна {feet} фт")),
            Some(Twist::Decay(feet)) => parts.push(format!("урон в {feet} фт от старого места")),
            Some(Twist::Drain) => parts.push("лечение 1к10".into()),
            None => {}
        }
        let text = parts
            .join(", ")
            .replacen("скорости, одна", "скорости и одна", 1);
        let mut chars = text.chars();
        chars
            .next()
            .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
    }
}

fn rules_of(t: &Token) -> Vec<Rule> {
    monster(t).map_or_else(Vec::new, |m| {
        m.legendary.iter().map(|a| read(m, a)).collect()
    })
}

/// Существо в своём логове.
pub(super) fn in_lair(t: &Token) -> bool {
    monster(t).is_some_and(|m| m.lair_xp > 0) && t.system.get::<bool>(LAIR).unwrap_or(false)
}

fn most(t: &Token) -> u8 {
    USES + u8::from(in_lair(t))
}

fn tally(w: &World, t: &Token) -> Tally {
    let id = w.combat.as_ref().map_or("", |c| c.id.as_str());
    t.system
        .get::<Tally>(LEGENDARY)
        .filter(|x| x.combat == id)
        .unwrap_or_else(|| Tally {
            combat: id.to_owned(),
            ..Default::default()
        })
}

fn left(w: &World, t: &Token) -> u8 {
    most(t).saturating_sub(tally(w, t).spent)
}

fn pending(w: &World, t: &Token) -> Option<Pending> {
    let acts = w
        .combat
        .as_ref()
        .and_then(|c| c.passing.as_ref())
        .is_some_and(|p| p.mover.as_deref() == Some(t.id.as_str()));
    tally(w, t).pending.filter(|_| acts)
}

/// Начатое движение не провоцирует атак («Атакующий рог» единорога).
pub(super) fn safe_step(w: &World, t: &Token) -> bool {
    pending(w, t).is_some_and(|p| {
        rules_of(t)
            .iter()
            .any(|r| r.text.name == p.name && matches!(r.step, Step::Walk { safe: true, .. }))
    })
}

/// Почему сейчас нельзя ни одного действия.
fn blocked(w: &World, t: &Token) -> Option<String> {
    if let Err(e) = w.battle_source(MASTER_ID, &t.id) {
        return Some(e);
    }
    if w.combat
        .as_ref()
        .is_some_and(|c| c.passing.is_none() && c.current() == Some(t.id.as_str()))
    {
        return Some("В свой ход легендарных действий не совершают.".into());
    }
    (left(w, t) == 0).then(|| "Запас потрачен: вернётся в начале его хода.".into())
}

/// Почему недоступно именно это действие.
fn refusal(w: &World, t: &Token, rule: &Rule) -> Option<String> {
    if rule.once && tally(w, t).used.contains(&rule.text.name) {
        return Some("снова — после начала его следующего хода".into());
    }
    if rule.twist == Some(Twist::Drain) {
        let (si, _) = w.find_token(&t.id)?;
        let prey = w.scenes[si]
            .tokens
            .iter()
            .any(|x| x.id != t.id && has_any(x, &PREY));
        return (!prey).then(|| "нет очарованных или схваченных".into());
    }
    None
}

const PREY: [&str; 2] = ["charmed", "grappled"];

/// Может ли существо вмешаться после чужого хода.
pub(super) fn able(w: &World, t: &Token) -> bool {
    let fights = w.combat.as_ref().is_some_and(|c| {
        c.in_order(&t.id) && c.current() != Some(t.id.as_str()) && w.find_token(&t.id).is_some()
    });
    fights
        && !tally(w, t).muted
        && blocked(w, t).is_none()
        && rules_of(t).iter().any(|r| refusal(w, t, r).is_none())
}

/// Раздел окна существа и карточки.
pub(super) fn info(w: &World, t: &Token) -> Option<LegendaryInfo> {
    let rules = rules_of(t);
    if rules.is_empty() {
        return None;
    }
    let tally = tally(w, t);
    Some(LegendaryInfo {
        left: left(w, t),
        max: most(t),
        lair: monster(t).filter(|m| m.lair_xp > 0).map(|_| in_lair(t)),
        muted: tally.muted,
        blocked: blocked(w, t),
        actions: rules
            .iter()
            .map(|r| LegendaryAct {
                name: r.text.name.clone(),
                text: r.text.text.replace('*', ""),
                brief: r.brief(),
                aim: r.aim(),
                area: r.save.as_ref().and_then(|s| s.area),
                strikes: if r.step == Step::Stay {
                    r.strikes.iter().map(|s| (*s).to_owned()).collect()
                } else {
                    Vec::new()
                },
                refusal: refusal(w, t, r),
            })
            .collect(),
    })
}

/// Начало своего хода: запас снова полон.
pub(super) fn refresh(
    w: &World,
    edits: &mut Changes,
    records: &mut Vec<ChatEntry>,
    pos: (usize, usize),
) {
    let t = edits.token(w, pos);
    if !t.system.0.contains_key(LEGENDARY) {
        return;
    }
    let old = tally(w, t);
    t.system.set::<Tally>(LEGENDARY, None);
    if old.spent > 0 {
        let text = format!("{} · легендарные действия восстановлены", t.name);
        records.push(kinds::note(w, Audience::Master, text, records.len()));
    }
}

/// Поправить счёт на токене.
fn count(w: &World, edits: &mut Changes, token: &str, change: impl FnOnce(&mut Tally)) -> R {
    let pos = w.find_token(token).ok_or("Такого токена нет.")?;
    let mut now = tally(w, edits.token(w, pos));
    change(&mut now);
    edits.token(w, pos).system.set(LEGENDARY, Some(&now));
    Ok(())
}

fn headline(name: &str) -> String {
    format!("Легендарное действие: {name}")
}

impl Ctx<'_> {
    /// Ход `ended` закончен: если есть кому вмешаться, доделать его конец и
    /// спросить мастера — боссов по очереди инициативы.
    pub(crate) fn turn_ending(&self, w: &mut World, ended: &str) -> R {
        let Some(mut combat) = w.combat.clone() else {
            return Ok(());
        };
        if class::quick(w, &mut combat, ended) {
            self.save_fight(w, combat.clone())?;
        }
        let after = w.token(ended).map_or("", |t| t.name.as_str()).to_owned();
        let ready: Vec<CombatWait> = combat
            .order
            .iter()
            .filter(|x| x.token != ended)
            .filter_map(|x| w.token(&x.token))
            .filter(|t| able(w, t))
            .map(|t| question(t, &after))
            .collect();
        if ready.is_empty() {
            return Ok(());
        }
        combat.passing = Some(Passing::default());
        combat.queue = ready;
        self.save_fight(w, combat)?;
        let done = self.judge_in(
            w,
            Deed::Turn {
                ended: Some(ended.into()),
                started: None,
            },
        );
        self.pump_in(w)?;
        done.map(|_| ())
    }

    /// Мастер выбрал действие на карточке.
    pub(crate) fn legendary(&self, actor: &str, token: &str, act: &Act) -> R {
        let wait = {
            let w = self.lock();
            let t = w.token(token).ok_or("Такого токена нет.")?;
            if !w.controls_token(actor, t) {
                return Err("Это не ваш токен.".into());
            }
            w.awaiting()
                .filter(|wait| wait.token == token && reaction::is_legendary(wait))
                .cloned()
                .ok_or("Легендарное действие совершают сразу после чужого хода.")?
        };
        let option = serde_json::to_string(act).map_err(|e| e.to_string())?;
        self.judge(Deed::Answer {
            actor: actor.into(),
            option,
            wait: Box::new(wait),
        })
        .map(|_| ())
    }

    /// Ответ карточки: пропуск, «не спрашивать» или само действие.
    pub(super) fn legendary_answer(&self, actor: &str, token: &str, option: &str) -> R {
        match option {
            PROMPT_PASS => Ok(()),
            MUTE => {
                let mut w = self.lock();
                let mut edits = Changes::default();
                count(&w, &mut edits, token, |x| x.muted = true)?;
                self.commit_battle(&mut w, edits, &[], None)
            }
            _ => {
                let act: Act =
                    serde_json::from_str(option).map_err(|_| "Такого решения нет.".to_owned())?;
                self.legendary_act(actor, token, &act)
            }
        }
    }

    fn legendary_rule(&self, token: &str, name: &str) -> R<Rule> {
        let w = self.lock();
        let t = w.token(token).ok_or("Такого токена нет.")?;
        let rule = rules_of(t)
            .into_iter()
            .find(|r| r.text.name == name)
            .ok_or("Такого легендарного действия нет.")?;
        if let Some(why) = blocked(&w, t).or_else(|| refusal(&w, t, &rule)) {
            return Err(why);
        }
        Ok(rule)
    }

    fn legendary_act(&self, actor: &str, token: &str, act: &Act) -> R {
        let rule = self.legendary_rule(token, &act.name)?;
        let head = headline(&act.name);
        let goal = || act.target.as_deref().ok_or("Отметьте цель.");
        // Свой повод у чужих реакций: атака, заклинание или урон.
        let react = |what: Option<BattleAction>, run: &dyn Fn() -> R| {
            let raw = what.map_or(Ok(serde_json::Value::Null), |action| {
                serde_json::to_value(crate::Dnd5eMsg::Battle {
                    action: Box::new(action),
                })
                .map_err(|e| e.to_string())
            })?;
            self.reacting.set(true);
            let done = self.watched(Some(token), &raw, run);
            self.reacting.set(false);
            done
        };
        match (&rule.save, rule.step, rule.twist) {
            (Some(save), step, _) => {
                let leap = match step {
                    Step::Teleport(feet) => {
                        let cell = act.cell.ok_or("Выберите клетку.")?;
                        self.landing(token, feet, cell)?;
                        Some(cell)
                    }
                    _ => None,
                };
                react(None, &|| {
                    let aim = match (&save.area, leap, &act.placement) {
                        (None, ..) => ability::Aim::Target(goal()?),
                        // Эманация стоит вокруг существа сама.
                        (Some(area), Some(_), _) => ability::Aim::Area {
                            placement: around(area),
                            preview: None,
                        },
                        (Some(_), None, Some(place)) => ability::Aim::Area {
                            placement: place.clone(),
                            preview: None,
                        },
                        _ => return Err("Поставьте область на карту.".into()),
                    };
                    let feat = ability::Feat {
                        name: &act.name,
                        head: &head,
                        rule: save.clone(),
                        leap,
                        price: Vec::new(),
                    };
                    self.perform_feat(actor, token, feat, aim)
                })?;
                if let Step::Walk { .. } = step {
                    self.set_off(actor, token, &rule, false)?;
                }
            }
            (None, Step::Teleport(feet), _) => {
                let cell = act.cell.ok_or("Выберите клетку.")?;
                self.landing(token, feet, cell)?;
                react(None, &|| self.jump(actor, token, &rule, cell))?;
            }
            (None, Step::Stay, Some(Twist::Ward)) => {
                self.ward(actor, token, goal()?, &rule)?;
            }
            _ => {
                if let Some((sp, level)) = rule.spell {
                    let what = BattleAction::Declare {
                        source: token.into(),
                        spell: sp.id.clone(),
                    };
                    let note = match level {
                        0 | 1 => format!("творит «{}».", sp.name),
                        n => format!("творит «{}» ({n}-й круг).", sp.name),
                    };
                    react(Some(what), &|| {
                        self.announce(actor, token, sp, &format!("{head} — {note}"))
                    })?;
                }
                if let Some(own) = rule.own {
                    let id = goal()?;
                    if rule.twist == Some(Twist::Drain)
                        && !self.lock().token(id).is_some_and(|t| has_any(t, &PREY))
                    {
                        return Err("Цель должна быть очарована или схвачена.".into());
                    }
                    let save =
                        abilities::save_ability(own).ok_or("Это действие разыграйте вручную.")?;
                    react(None, &|| {
                        let feat = ability::Feat {
                            name: &own.name,
                            head: &head,
                            rule: save.clone(),
                            leap: None,
                            price: Vec::new(),
                        };
                        self.perform_feat(actor, token, feat, ability::Aim::Target(id))
                    })?;
                    if rule.twist == Some(Twist::Drain) {
                        self.mend(token, &rule)?;
                    }
                }
                if let Step::Walk { .. } = rule.step {
                    self.set_off(actor, token, &rule, rule.spell.is_none())?;
                } else if !rule.strikes.is_empty() {
                    let attack = act.attack.as_deref().unwrap_or(rule.strikes[0]);
                    if !rule.strikes.contains(&attack) {
                        return Err("Этой атакой так не бьют.".into());
                    }
                    let id = goal()?;
                    react(Some(blow(token, id, attack)), &|| {
                        self.legendary_blow(actor, token, id, attack, &head)
                    })?;
                }
            }
        }
        // Бой мог закончиться этим ударом.
        let mut w = self.lock();
        if w.combat.is_none() || w.token(token).is_none() {
            return Ok(());
        }
        let mut edits = Changes::default();
        count(&w, &mut edits, token, |x| {
            x.spent = x.spent.saturating_add(1);
            if rule.once {
                x.used.push(act.name.clone());
            }
        })?;
        self.commit_battle(&mut w, edits, &[], None)
    }

    /// Показать, кого заденет область действия.
    pub(super) fn preview_legendary(&self, actor: &str, token: &str, act: &Act, request: u32) -> R {
        let rule = {
            let w = self.lock();
            let t = w.token(token).ok_or("Такого токена нет.")?;
            let rule = rules_of(t).into_iter().find(|r| r.text.name == act.name);
            rule.and_then(|r| r.save)
                .ok_or("У этого действия нет области.")?
        };
        let feat = ability::Feat {
            name: &act.name,
            head: &act.name,
            rule,
            leap: None,
            price: Vec::new(),
        };
        let aim = ability::Aim::Area {
            placement: act.placement.clone().ok_or("Поставьте область на карту.")?,
            preview: Some(request),
        };
        self.perform_feat(actor, token, feat, aim)
    }

    fn legendary_blow(
        &self,
        actor: &str,
        token: &str,
        target: &str,
        attack: &str,
        head: &str,
    ) -> R {
        *self.remark.borrow_mut() = Some(head.to_owned());
        let choice = AttackChoice::Monster(attack.into());
        let done = self.strike(actor, token, target, choice, None, None);
        self.remark.take();
        done
    }

    /// Свободна ли клетка и видна ли она.
    fn landing(&self, token: &str, feet: u16, cell: [i32; 2]) -> R {
        let w = self.lock();
        let (_, t) = w.battle_source(MASTER_ID, token)?;
        spell_targets::landing(&w, &t, feet, cell, true)
    }

    /// Дать движение между ходами; `announced` — записать начало в летопись.
    fn set_off(&self, actor: &str, token: &str, rule: &Rule, announced: bool) -> R {
        let mut w = self.lock();
        let pos = w.find_token(token).ok_or(NO_TOKEN)?;
        let mut edits = Changes::default();
        let mut t = w.scenes[pos.0].tokens[pos.1].clone();
        let mut feet = flight::move_speed(&w, &t);
        if let Step::Walk { whole, fly, .. } = rule.step {
            if fly && !t.flying && flight::fly_speed(&w, &t) > 0 {
                // Взлёт — уже часть полёта.
                (t.flying, t.elevation) = (true, t.elevation.max(5));
                feet = flight::fly_speed(&w, &t);
                *edits.token(&w, pos) = t.clone();
            }
            if rule.save.is_some() {
                feet = feet.max(swim(&t));
            }
            if !whole {
                feet /= 2;
            }
        }
        self.await_move(&w, &mut edits, token, rule, feet)?;
        let mut records = Vec::new();
        if announced {
            let text = format!("{} · {}", t.name, headline(&rule.text.name));
            records.push(self.remark_on(&w, actor, token, text, 0));
        }
        self.commit_battle(&mut w, edits, &records, None)
    }

    fn await_move(&self, w: &World, edits: &mut Changes, token: &str, rule: &Rule, feet: u16) -> R {
        let mut combat = w.combat.clone().ok_or("Бой окончен.")?;
        combat.passing = Some(Passing {
            mover: Some(token.to_owned()),
        });
        let budget = combat.budgets.entry(token.to_owned()).or_default();
        budget.retain(|r| !r.movement);
        let mut steps = TurnResource::new(crate::casting::MOVEMENT, "движение", feet);
        steps.unit = "фт".into();
        steps.movement = true;
        budget.push(steps);
        edits.combat = Some(combat);
        count(w, edits, token, |x| {
            x.pending = Some(Pending {
                name: rule.text.name.clone(),
                strikes: rule.strikes.iter().map(|s| (*s).to_owned()).collect(),
            });
        })
    }

    /// Запись о действии существа: игрокам — если они его видят.
    fn remark_on(&self, w: &World, actor: &str, token: &str, text: String, n: u32) -> ChatEntry {
        let (author, audience) = if w.player_sees(token) {
            (actor, Audience::Public)
        } else {
            (MASTER_ID, Audience::Master)
        };
        entry(w, author, audience, ChatBody::Text { text }, n)
    }

    /// Телепортация без спасброска: лич оставляет за собой урон, сфинкс
    /// после неё бьёт.
    fn jump(&self, actor: &str, token: &str, rule: &Rule, [col, row]: [i32; 2]) -> R {
        let mut w = self.lock();
        let pos = w.find_token(token).ok_or(NO_TOKEN)?;
        let from = w.scenes[pos.0].tokens[pos.1].clone();
        let mut edits = Changes::default();
        let mut text = format!("{} · {}", from.name, headline(&rule.text.name));
        let mut secret = Vec::new();
        let mut reports = Vec::new();
        if let Some(Twist::Decay(feet)) = rule.twist {
            let grid = w.scenes[pos.0].scene.grid.clone();
            let (dice, kind) = abilities::damage(&rule.text.text.replace('*', ""))
                .into_iter()
                .next()
                .ok_or("Урон не прочитан.")?;
            let total = Formula::parse(&dice)?.roll(&mut w.rng).total.max(0) as u16;
            text.push_str(&format!(" · урон {dice} = {total}"));
            let near: Vec<_> = w.scenes[pos.0]
                .tokens
                .iter()
                .enumerate()
                .filter(|(_, t)| t.id != token && within(&grid, &from, t, feet))
                .map(|(i, t)| (i, t.clone()))
                .collect();
            for (i, t) in near {
                let n = adjust_damage(&w, &t, total, damage_kind(&kind));
                if t.hp().is_some_and(|hp| hp.max > 0) {
                    let hurt = HpChange::Damage(n);
                    edits.apply_hp(&mut w, (pos.0, i), hurt, false, &mut reports)?;
                }
                let line = format!("{}: {n} урона", t.name);
                if w.player_sees(&t.id) {
                    text.push_str(&format!("; {line}"));
                } else {
                    secret.push(line);
                }
            }
        }
        let t = edits.token(&w, pos);
        (t.col, t.row) = (col, row);
        spell_targets::let_go(t);
        if !rule.strikes.is_empty() {
            self.await_move(&w, &mut edits, token, rule, 0)?;
        }
        let mut records = vec![self.remark_on(&w, actor, token, text, 0)];
        if !secret.is_empty() {
            let text = format!("{}: {}", rule.text.name, secret.join("; "));
            records.push(kinds::note(&w, Audience::Master, text, 1));
        }
        for mut report in reports {
            report.id = w.next_chat.saturating_add(records.len() as u32);
            records.push(report);
        }
        self.commit_battle(&mut w, edits, &records, None)
    }

    /// «Мерцающий щит».
    fn ward(&self, actor: &str, token: &str, target: &str, rule: &Rule) -> R {
        let mut w = self.lock();
        let (si, caster) = w.battle_source(actor, token)?;
        let pos = w.find_token(target).ok_or("Цель недоступна.")?;
        let t = w.scenes[pos.0].tokens[pos.1].clone();
        let near = pos.0 == si && within(&w.scenes[si].scene.grid, &caster, &t, 60);
        if !near || (target != token && !reaction::sees(&w, si, &caster, &t)) {
            return Err("Нужно видимое существо в пределах 60 футов.".into());
        }
        let temp = Formula::parse("3d6")?.roll(&mut w.rng).total.max(0) as u16;
        let mut edits = Changes::default();
        let mut records = Vec::new();
        if t.hp().is_some_and(|hp| hp.max > 0 && temp > hp.temp) {
            edits.apply_hp(&mut w, pos, HpChange::SetTemp(temp), false, &mut records)?;
        }
        let until_round = terms::next_turn_round(&w, token);
        let goal = edits.token(&w, pos);
        goal.effects.retain(|e| e.condition != WARD);
        goal.effects.push(TimedEffect {
            condition: WARD.into(),
            until_round,
            source: Some(token.into()),
            drops_temp_hp: false,
            spell: Some(terms::SOURCE_END.into()),
            circle: 0,
        });
        let text = format!(
            "{} · {} → {}: {temp} временных хитов, +2 к КЗ",
            caster.name,
            headline(&rule.text.name),
            t.name
        );
        let mut all = vec![self.remark_on(&w, actor, token, text, 0)];
        for mut record in records {
            record.id = w.next_chat.saturating_add(all.len() as u32);
            all.push(record);
        }
        self.commit_battle(&mut w, edits, &all, None)
    }

    /// Аболет лечится после «Поглощения воспоминаний».
    fn mend(&self, token: &str, rule: &Rule) -> R {
        let mut w = self.lock();
        let Some(pos) = w.find_token(token) else {
            return Ok(());
        };
        let dice = rule
            .text
            .text
            .split_once('(')
            .and_then(|(_, r)| abilities::dice(r.split(')').next()?))
            .ok_or("Лечение не прочитано.")?;
        let n = Formula::parse(&dice)?.roll(&mut w.rng).total.max(0) as u16;
        let mut edits = Changes::default();
        let mut records = Vec::new();
        edits.apply_hp(&mut w, pos, HpChange::Heal(n), false, &mut records)?;
        let name = w.scenes[pos.0].tokens[pos.1].name.clone();
        let text = format!("{name} · {} · хиты +{n}", rule.text.name);
        records.push(kinds::note(&w, Audience::Master, text, records.len()));
        self.commit_battle(&mut w, edits, &records, None)
    }

    /// Атака после движения или телепортации; ею действие и кончается.
    pub(super) fn legendary_strike(
        &self,
        actor: &str,
        token: &str,
        target: &str,
        attack: &str,
    ) -> R {
        let name = {
            let w = self.lock();
            if let Some(wait) = w.awaiting() {
                return Err(wait.reason.clone());
            }
            let t = w.token(token).ok_or(NO_TOKEN)?;
            if !w.controls_token(actor, t) {
                return Err("Это не ваш токен.".into());
            }
            pending(&w, t)
                .filter(|p| p.strikes.iter().any(|s| s == attack))
                .ok_or("Сейчас этой атакой ударить нельзя.")?
                .name
        };
        self.reacting.set(true);
        let done = self.legendary_blow(actor, token, target, attack, &headline(&name));
        self.reacting.set(false);
        done?;
        self.finish_legendary(actor, token)
    }

    /// Закончить движение: волна тарраски, следующий босс или передача хода.
    /// `false` — этот токен легендарного действия не начинал.
    pub(super) fn end_legendary(&self, actor: &str, token: &str) -> R<bool> {
        {
            let w = self.lock();
            let t = w.token(token).ok_or(NO_TOKEN)?;
            if pending(&w, t).is_none() {
                return Ok(false);
            }
            if !w.controls_token(actor, t) {
                return Err("Это не ваш токен.".into());
            }
            if let Some(wait) = w.awaiting() {
                return Err(wait.reason.clone());
            }
            if w.combat.as_ref().is_some_and(|c| c.loose.is_some()) {
                return Err("Подождите: кто-то движется реакцией.".into());
            }
        }
        self.finish_legendary(actor, token).map(|()| true)
    }

    fn finish_legendary(&self, actor: &str, token: &str) -> R {
        let mut w = self.lock();
        // Удар мог закончить бой.
        let Some(mut combat) = w.combat.clone() else {
            return Ok(());
        };
        let Some(pos) = w.find_token(token) else {
            return Ok(());
        };
        let t = w.scenes[pos.0].tokens[pos.1].clone();
        let begun = pending(&w, &t);
        let twist = begun.and_then(|p| {
            let rules = rules_of(&t);
            rules.into_iter().find(|r| r.text.name == p.name)?.twist
        });
        if let Some(between) = &mut combat.passing {
            between.mover = None;
        }
        if let Some(m) = combat
            .budgets
            .get_mut(token)
            .and_then(|list| list.iter_mut().find(|r| r.movement))
        {
            m.left = 0;
        }
        let mut edits = Changes {
            combat: Some(combat),
            ..Default::default()
        };
        count(&w, &mut edits, token, |x| x.pending = None)?;
        let mut records = Vec::new();
        if let Some(Twist::Quake(feet)) = twist {
            self.quake(&w, &mut edits, &mut records, actor, &t, feet);
        }
        self.commit_battle(&mut w, edits, &records, None)?;
        self.pump_in(&mut w)
    }

    /// «Сотрясающее движение»: все рядом теряют концентрацию, Средние и
    /// меньше падают.
    fn quake(
        &self,
        w: &World,
        edits: &mut Changes,
        records: &mut Vec<ChatEntry>,
        actor: &str,
        from: &Token,
        feet: u16,
    ) {
        const MEDIUM: u8 = 2;
        let Some((si, _)) = w.find_token(&from.id) else {
            return;
        };
        let sd = &w.scenes[si];
        let (mut open, mut secret) = (Vec::new(), Vec::new());
        for (ti, t) in sd.tokens.iter().enumerate() {
            if t.id == from.id || !within(&sd.scene.grid, from, t, feet) {
                continue;
            }
            let mut marks = Vec::new();
            if t.concentration.is_some() {
                edits.break_concentration(w, (si, ti));
                marks.push("концентрация потеряна");
            }
            if grapple::size_rank(w, t) <= MEDIUM && !kinds::immune(t, "prone") && !has(t, "prone")
            {
                edits.token(w, (si, ti)).conditions.push("prone".into());
                marks.push("Лежащий");
            }
            if marks.is_empty() {
                continue;
            }
            let line = format!("{}: {}", t.name, marks.join(", "));
            if w.player_sees(&t.id) {
                open.push(line);
            } else {
                secret.push(line);
            }
        }
        let head = format!("{} · ударная волна {feet} фт", from.name);
        open.insert(0, head.clone());
        records.push(self.remark_on(w, actor, &from.id, open.join("; "), 0));
        if !secret.is_empty() {
            secret.insert(0, head);
            records.push(kinds::note(w, Audience::Master, secret.join("; "), 1));
        }
    }

    /// Мастер отметил, что существо в своём логове.
    pub(super) fn set_lair(&self, token: &str, on: bool) -> R {
        let mut w = self.lock();
        let pos = w.find_token(token).ok_or("Такого токена нет.")?;
        if monster(&w.scenes[pos.0].tokens[pos.1]).is_none_or(|m| m.lair_xp == 0) {
            return Err("У этого существа нет логова.".into());
        }
        let mut edits = Changes::default();
        let t = edits.token(&w, pos);
        t.system.set(LAIR, on.then_some(&true));
        self.commit_battle(&mut w, edits, &[], None)
    }

    /// Мастер поправил остаток легендарных действий.
    pub(super) fn set_legendary(&self, token: &str, left: u8) -> R {
        let mut w = self.lock();
        let t = w.token(token).ok_or("Такого токена нет.")?;
        let max = most(t);
        if rules_of(t).is_empty() {
            return Err("У существа нет легендарных действий.".into());
        }
        if left > max {
            return Err(format!("Больше {max} действий не бывает."));
        }
        if w.combat.as_ref().is_none_or(|c| !c.in_order(token)) {
            return Err("Запас считается в бою.".into());
        }
        let mut edits = Changes::default();
        count(&w, &mut edits, token, |x| x.spent = max - left)?;
        self.commit_battle(&mut w, edits, &[], None)
    }
}

fn blow(token: &str, target: &str, attack: &str) -> BattleAction {
    BattleAction::Attack {
        source: token.into(),
        target: target.into(),
        attack: AttackChoice::Monster(attack.into()),
    }
}

/// Эманация: место и направление сервер берёт у самого существа.
fn around(area: &rustforge_protocol::wiki::Area) -> PlacedArea {
    PlacedArea {
        shape: area.shape,
        feet: area.feet,
        label: String::new(),
        x: 0.,
        y: 0.,
        tx: 0.,
        ty: 0.,
        more: None,
        follow: None,
    }
}

/// Скорость плавания из блока.
fn swim(t: &Token) -> u16 {
    let base = monster(t).and_then(|m| feet_after(&m.speed, "плавание "));
    slowed(t, base.unwrap_or(0))
}

fn question(t: &Token, after: &str) -> CombatWait {
    CombatWait {
        reason: "Подождите: мастер ещё не передал ход.".into(),
        id: rustforge_system_api::new_id(),
        token: t.id.clone(),
        who: String::new(),
        text: format!("После хода: {after}. Можно совершить одно действие."),
        options: vec![choice(MUTE, "Не спрашивать до его хода")],
        title: Some("Легендарные действия".into()),
        kind: Some(LEGENDARY.into()),
        patient: true,
        data: serde_json::to_value(Offer::Legendary).expect("предложение сериализуется"),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<(&'static str, Rule)> {
        crate::content::monsters()
            .iter()
            .flat_map(|m| m.legendary.iter().map(|a| (m.id.as_str(), read(m, a))))
            .collect()
    }

    /// Каждое легендарное действие бестиария разобрано без остатка.
    #[test]
    fn every_legendary_action_is_understood() {
        let all = all();
        assert_eq!(all.len(), 82);
        for (id, r) in &all {
            let (name, text) = (&r.text.name, r.text.text.as_str());
            assert!(r.known(), "{id}: {name}");
            assert!(!r.brief().is_empty(), "{id}: {name}");
            assert_eq!(
                !r.strikes.is_empty(),
                text.contains("одну атаку"),
                "{id}: {name}"
            );
            assert_eq!(
                r.save.is_some(),
                text.contains("Спасбросок"),
                "{id}: {name}"
            );
            let casts = text.contains("творит") || text.contains("сотворения");
            assert_eq!(
                r.spell.is_some(),
                casts || text.contains("сотворяет"),
                "{id}: {name}"
            );
            assert_eq!(r.once, text.contains("действие снова"), "{id}: {name}");
            if let Step::Teleport(feet) = r.step {
                assert!(feet >= 30, "{id}: {name}");
            }
            if let Some(save) = &r.save {
                assert_eq!(save.area.is_some(), text.contains("каждое"), "{id}: {name}");
            }
        }
    }

    #[test]
    fn choices_and_circles_are_read() {
        let one = |id: &str, name: &str| {
            let found = all()
                .into_iter()
                .find(|(m, r)| *m == id && r.text.name == name);
            found.unwrap().1
        };
        assert_eq!(one("tarrasque", "Натиск").strikes, ["Когти", "Хвост"]);
        assert_eq!(
            one("mummy-lord", "Некротический удар").strikes,
            ["Гниющий кулак", "Направленная негативная энергия"]
        );
        assert_eq!(
            one("ancient-gold-dragon", "Направляющий свет")
                .spell
                .unwrap()
                .1,
            4
        );
        assert_eq!(one("adult-red-dragon", "Огненные лучи").spell.unwrap().1, 2);
        let leap = one("adult-red-dragon", "Прыжок");
        assert_eq!(leap.brief(), "Половина скорости и одна атака разрывом");
        assert_eq!(leap.aim(), LegendaryAim::Now);
        assert_eq!(
            one("kraken", "Заряд бури").own.unwrap().name,
            "Электрический удар"
        );
        assert_eq!(
            one("solar", "Сияющая телепортация").aim(),
            LegendaryAim::Cell
        );
        let wave = one("tarrasque", "Сотрясающее движение");
        assert_eq!(wave.twist, Some(Twist::Quake(60)));
        let cold = one("adult-silver-dragon", "Холодный порыв").save.unwrap();
        assert_eq!((cold.width, cold.push), (10, 30));
    }
}
