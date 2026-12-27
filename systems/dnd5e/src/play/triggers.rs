//! Действия зон карты: проверка и урон, уход со сцены и прибытие на новую.

use rustforge_core::dice::Formula;
use rustforge_protocol::combat::HpChange;
use rustforge_protocol::{Audience, ChatBody, MASTER_ID, RequestAnswer, SystemData, Token};
use serde_json::Value;

use super::battle::{self, adjust_damage, check, halved, save};
use super::requests::{ROLL, request_label};
use super::*;
use crate::actions::SheetRoll;
use crate::rules;
use crate::triggers::ZoneRule;

type R<T = ()> = Result<T, String>;

/// Что наложить на героя при провале запрошенной зоной проверки (данные запроса).
const ON_FAIL: &str = "onFail";
const MAX_TYPE: usize = 30;

/// Последствие провала: чей токен и какое состояние.
#[derive(serde::Serialize, serde::Deserialize)]
struct OnFail {
    token: String,
    condition: String,
}

/// Название состояния для людей.
fn condition_name(id: &str) -> &str {
    crate::content::conditions()
        .iter()
        .find(|c| c.id == id)
        .map_or(id, |c| c.title.as_str())
}

/// Проверить правило мастера и описать его словами.
pub(crate) fn zone_rule(raw: &Value) -> R<(Value, String)> {
    let mut rule: ZoneRule =
        serde_json::from_value(raw.clone()).map_err(|_| "Непонятное действие зоны.")?;
    let words = match &mut rule {
        ZoneRule::Check {
            roll,
            dc,
            condition,
            ..
        } => {
            let label = request_label(roll)
                .ok_or("Зона просит проверку характеристики, навыка или спасбросок.")?;
            check_dc(*dc)?;
            if condition.is_empty() {
                format!("{label}, СЛ {dc}")
            } else {
                // Истощение копится уровнями, а захвату нужен держатель.
                if matches!(condition.as_str(), "exhaustion" | "grappled")
                    || !crate::articles::condition_ids().any(|c| c == condition)
                {
                    return Err("Выберите состояние из списка.".into());
                }
                format!(
                    "{label}, СЛ {dc}; при провале — {}",
                    condition_name(condition).to_lowercase()
                )
            }
        }
        ZoneRule::Damage {
            save,
            dc,
            damage,
            damage_type,
            half,
        } => {
            *damage = damage.trim().to_owned();
            Formula::parse(damage).map_err(|_| "Выберите кости урона.")?;
            *damage_type = damage_type.trim().chars().take(MAX_TYPE).collect();
            let mut words = format!("урон {damage}");
            if !damage_type.is_empty() {
                words.push_str(&format!(" ({damage_type})"));
            }
            if let Some(ability) = save {
                check_dc(*dc)?;
                words.push_str(&format!(
                    ", спасбросок {} СЛ {dc}: при успехе {}",
                    rules::ability_short(ability.index()),
                    if *half {
                        "половина"
                    } else {
                        "ничего"
                    }
                ));
            }
            words
        }
    };
    let value = serde_json::to_value(rule).map_err(|e| e.to_string())?;
    Ok((value, words))
}

fn check_dc(dc: u8) -> R {
    if (1..=30).contains(&dc) {
        Ok(())
    } else {
        Err("СЛ — от 1 до 30.".into())
    }
}

/// Урон ловушки или зоны.
pub(super) struct Harm<'a> {
    /// «Ловушка «…»» или «Зона «…»».
    pub what: String,
    pub save: Option<(crate::srd::Ability, u8)>,
    pub damage: &'a str,
    pub kind: &'a str,
    pub half: bool,
}

impl Ctx<'_> {
    pub(crate) fn zone_fires(
        &self,
        w: &mut World,
        scene: &str,
        token: &str,
        title: &str,
        rule: &Value,
    ) -> R {
        let deed = battle::Deed::Trigger {
            scene: scene.into(),
            token: token.into(),
            title: title.into(),
            rule: rule.clone(),
        };
        self.judge_in(w, deed).map(|_| ())
    }

    /// Исполнить действие зоны.
    pub(super) fn pull_trigger(
        &self,
        w: &mut World,
        scene: &str,
        token: &str,
        title: &str,
        rule: &Value,
    ) -> R {
        let rule: ZoneRule =
            serde_json::from_value(rule.clone()).map_err(|_| "Непонятное действие зоны.")?;
        // Пока токен шёл, его могли убрать или увести.
        let Some((si, ti)) = w
            .find_token(token)
            .filter(|&(si, _)| w.scenes[si].scene.id == scene)
        else {
            return Ok(());
        };
        let t = w.scenes[si].tokens[ti].clone();
        match rule {
            ZoneRule::Damage {
                save,
                dc,
                damage,
                damage_type,
                half,
            } => self.harm(
                w,
                token,
                &Harm {
                    what: format!("Зона «{title}»"),
                    save: save.map(|a| (a, dc)),
                    damage: &damage,
                    kind: &damage_type,
                    half,
                },
            ),
            ZoneRule::Check {
                roll,
                dc,
                hide_dc,
                condition,
            } => match self.hero_to_ask(w, &t) {
                Some(hero) => {
                    let label = request_label(&roll).ok_or("Непонятная проверка.")?;
                    let mut data = SystemData::default();
                    data.set(ROLL, Some(&roll));
                    let on_fail = (!condition.is_empty()).then(|| OnFail {
                        token: token.into(),
                        condition,
                    });
                    data.set(ON_FAIL, on_fail.as_ref());
                    let body = ChatBody::Request {
                        label,
                        dc: Some(i32::from(dc)),
                        hide_dc,
                        roll: data,
                        answers: vec![RequestAnswer {
                            name: hero_name(&hero),
                            hero: hero.id,
                            total: None,
                            success: None,
                            fixes: Vec::new(),
                            used: Vec::new(),
                            roll: None,
                        }],
                    };
                    // Скрытого героя выдавать нельзя: запрос видит его игрок.
                    let audience = match &hero.owner {
                        Some(owner) if t.hidden => Audience::Whisper {
                            to: vec![owner.clone()],
                        },
                        _ => Audience::Public,
                    };
                    let record = entry(w, MASTER_ID, audience, body, 0);
                    self.commit_battle(w, Changes::default(), &[record], None)
                }
                None => self.check_now(w, (si, ti), title, &roll, dc, &condition),
            },
        }
    }

    /// Герой игрока, который бросит сам.
    fn hero_to_ask(&self, w: &World, t: &Token) -> Option<Character> {
        w.hero_on(t)
            .filter(|h| !h.draft && h.owner.as_deref().is_some_and(|o| o != MASTER_ID))
    }

    /// За существо мастера бросает сервер.
    fn check_now(
        &self,
        w: &mut World,
        pos: (usize, usize),
        title: &str,
        roll: &SheetRoll,
        dc: u8,
        condition: &str,
    ) -> R {
        let t = w.scenes[pos.0].tokens[pos.1].clone();
        let (total, passed) = match roll {
            SheetRoll::Save { ability } => {
                let (passed, total) = save(w, &t, *ability, dc)?;
                (total, passed)
            }
            SheetRoll::Skill { skill } => {
                let (total, _) = check(w, &t, *skill)?;
                (Some(total), total >= i32::from(dc))
            }
            SheetRoll::Ability { ability } => {
                let total = battle::ability_check(w, &t, *ability)?;
                (Some(total), total >= i32::from(dc))
            }
            _ => return Err("Непонятная проверка.".into()),
        };
        let mut edits = Changes::default();
        let hit = !passed && afflict(w, &mut edits, pos, condition);
        let text = format!(
            "Зона «{title}»: {} — {} {} против СЛ {dc}, {}{}.",
            t.name,
            request_label(roll).unwrap_or_default(),
            total.map_or_else(|| "автопровал".into(), |n| n.to_string()),
            if passed { "успех" } else { "провал" },
            if hit {
                format!(" · {}", condition_name(condition).to_lowercase())
            } else {
                String::new()
            }
        );
        // Бросок существа мастера игрокам не показывают.
        let record = entry(w, MASTER_ID, Audience::Master, ChatBody::Text { text }, 0);
        self.commit_battle(w, edits, &[record], None)
    }

    /// Спасбросок, урон и запись в летопись: ловушка или зона.
    pub(super) fn harm(&self, w: &mut World, token: &str, harm: &Harm) -> R {
        let pos = w.find_token(token).ok_or("Такого токена нет.")?;
        let target = w.scenes[pos.0].tokens[pos.1].clone();
        let thrown = harm
            .save
            .map(|(ability, dc)| save(w, &target, ability, dc))
            .transpose()?;
        let base = if harm.damage.trim().is_empty() {
            0
        } else {
            let f = Formula::parse(harm.damage)?;
            f.roll(&mut w.rng).total.clamp(0, i32::from(u16::MAX)) as u16
        };
        let dealt = match (harm.save, thrown) {
            (Some((ability, _)), Some((passed, _))) => {
                halved(w, &target, ability, passed, harm.half, base)
            }
            _ => base,
        };
        let damage = adjust_damage(w, &target, dealt, harm.kind);
        let mut edits = Changes::default();
        let mut reports = Vec::new();
        if damage > 0 && target.hp().is_some() {
            battle::BattleChanges::apply_hp(
                &mut edits,
                w,
                pos,
                HpChange::Damage(damage),
                false,
                &mut reports,
            )?;
        }
        let mut parts = Vec::new();
        if let (Some((ability, dc)), Some((passed, roll))) = (harm.save, thrown) {
            parts.push(format!(
                "спасбросок {} {} против СЛ {dc}, {}",
                rules::ability_short(ability.index()),
                roll.map_or_else(|| "автопровал".into(), |r| r.to_string()),
                if passed { "успех" } else { "провал" }
            ));
        }
        if damage > 0 {
            let kind = harm.kind.trim();
            parts.push(if kind.is_empty() {
                format!("{damage} урона")
            } else {
                format!("{damage} урона ({kind})")
            });
        } else if parts.is_empty() {
            parts.push("без урона".into());
        }
        let text = format!("{}: {} — {}.", harm.what, target.name, parts.join(" · "));
        let audience = if w.player_sees(token) {
            Audience::Public
        } else {
            Audience::Master
        };
        let mut records = vec![entry(w, MASTER_ID, audience, ChatBody::Text { text }, 0)];
        for mut report in reports {
            report.id = w.next_chat.saturating_add(records.len() as u32);
            records.push(report);
        }
        self.commit_battle(w, edits, &records, None)
    }

    // ------------------------------------------------------------------
    // Переход на другую сцену
    // ------------------------------------------------------------------

    /// Участник боя уходит через переход: спросить тех, чью досягаемость он
    /// покидает. `true` — бой ждёт их решения.
    pub(crate) fn leaving(&self, w: &mut World, token: &str) -> R<bool> {
        let Some((si, ti)) = w.find_token(token) else {
            return Ok(false);
        };
        let t = &w.scenes[si].tokens[ti];
        let at = [t.col, t.row];
        // Один шаг прочь со сцены: дальше любой досягаемости.
        let away = [at[0] + 10_000, at[1]];
        let Some(p) = battle::provoked(w, token, &[at, away]).filter(|p| p.step == 0) else {
            return Ok(false);
        };
        self.ask_leave(w, token, at, p)?;
        Ok(w.combat
            .as_ref()
            .is_some_and(|c| c.waiting.is_some() || !c.queue.is_empty()))
    }

    /// Токен вышел из перехода: захваты на расстоянии распадаются, область
    /// концентрации остаётся там, где её поставили, — на этой сцене её нет.
    pub(crate) fn arrived(&self, w: &mut World, token: &str, from: [i32; 2], far: bool) -> R {
        self.settle_grapples(w)?;
        let Some(pos) = w.find_token(token) else {
            return Ok(());
        };
        let t = w.scenes[pos.0].tokens[pos.1].clone();
        // С другой сцены в области заклинаний входят снаружи.
        let from = if far { [-10_000, -10_000] } else { from };
        let route = [from, [t.col, t.row]];
        let stays = far
            && t.concentration.as_ref().is_some_and(|c| c.area.is_some())
            // Эманация идёт вместе с заклинателем.
            && !battle::carries_area(w, pos);
        if !stays {
            return self.walk_fields(w, token, &route);
        }
        let mut edits = Changes::default();
        if let Some(focus) = edits.token(w, pos).concentration.as_mut() {
            focus.area = None;
        }
        let text = format!(
            "{}: область заклинания осталась на прежней сцене и снята с карты. Концентрация держится.",
            t.name
        );
        let record = entry(w, MASTER_ID, Audience::Master, ChatBody::Text { text }, 0);
        self.commit_battle(w, edits, &[record], None)?;
        self.walk_fields(w, token, &route)
    }
}

/// Герой окончательно провалил проверку зоны: наложить обещанное состояние.
pub(super) fn failed(w: &World, edits: &mut Changes, asked: &SystemData) {
    let Some(on_fail) = asked.get::<OnFail>(ON_FAIL) else {
        return;
    };
    if let Some(pos) = w.find_token(&on_fail.token) {
        afflict(w, edits, pos, &on_fail.condition);
    }
}

/// Поставить состояние, если к нему нет иммунитета.
fn afflict(w: &World, edits: &mut Changes, pos: (usize, usize), condition: &str) -> bool {
    let t = &w.scenes[pos.0].tokens[pos.1];
    if condition.is_empty()
        || battle::immune_now(w, t, condition)
        || t.conditions.iter().any(|c| c == condition)
    {
        return false;
    }
    edits.token(w, pos).conditions.push(condition.to_owned());
    if battle::HELPLESS_STATES.contains(&condition) {
        battle::BattleChanges::break_concentration(edits, w, pos);
    }
    true
}
