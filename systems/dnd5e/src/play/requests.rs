//! Запрос броска: мастер просит героев сделать проверку или спасбросок со СЛ.
//! Каждый игрок получает в летописи кнопку «Бросить», мастер видит ответы.

use rustforge_protocol::{
    Audience, ChatBody, ChatEntry, MASTER_ID, RequestAnswer, RollFix, RollResult, SystemData,
};

use super::battle::class::checks::{fixes, from_sheet, mend, on_scene, owed, pay};
use super::*;
use crate::actions::SheetRoll;
use crate::rules;

type R = Result<(), String>;

/// Ключ описания броска в данных запроса.
pub(super) const ROLL: &str = "roll";
/// Наибольшая СЛ.
const MAX_DC: i32 = 40;
/// Наибольшее число героев в одном запросе.
const MAX_HEROES: usize = 20;

/// Подпись запроса: «Спасбросок: Ловкость».
pub(crate) fn request_label(roll: &SheetRoll) -> Option<String> {
    Some(match roll {
        SheetRoll::Save { ability } => {
            format!("Спасбросок: {}", rules::ability_name(ability.index()))
        }
        SheetRoll::Ability { ability } => {
            format!("Проверка: {}", rules::ability_name(ability.index()))
        }
        SheetRoll::Skill { skill } => format!("Проверка: {}", rules::skill_name(*skill)),
        _ => return None,
    })
}

impl Ctx<'_> {
    pub(crate) fn request_roll(
        &self,
        actor: &str,
        roll: SheetRoll,
        dc: Option<i32>,
        hide_dc: bool,
        heroes: Vec<String>,
    ) -> R {
        if actor != MASTER_ID {
            return Err("Это может только мастер.".into());
        }
        let label = request_label(&roll)
            .ok_or("Запросить можно проверку характеристики, навыка или спасбросок.")?;
        if dc.is_some_and(|dc| !(1..=MAX_DC).contains(&dc)) {
            return Err(format!("СЛ — от 1 до {MAX_DC}."));
        }
        let inner = self.lock();
        // Пустой список — вся группа: герои с токенами на сценах игроков.
        let ids: Vec<String> = if heroes.is_empty() {
            inner
                .watched_scenes()
                .flat_map(|sd| &sd.tokens)
                .filter_map(|t| t.character.clone())
                .collect()
        } else {
            heroes
        };
        let mut answers: Vec<RequestAnswer> = Vec::new();
        for id in ids {
            if answers.iter().any(|a| a.hero == id) {
                continue;
            }
            let Some(c) = inner.hero_by_id(&id) else {
                continue;
            };
            if c.draft {
                continue;
            }
            answers.push(RequestAnswer {
                hero: id,
                name: hero_name(&c),
                total: None,
                success: None,
                fixes: Vec::new(),
                used: Vec::new(),
                roll: None,
            });
        }
        drop(inner);
        if answers.is_empty() {
            return Err("Некого просить: на сцене нет готовых героев.".into());
        }
        answers.truncate(MAX_HEROES);
        let mut data = SystemData::default();
        data.set(ROLL, Some(&roll));
        self.post(
            actor,
            Audience::Public,
            ChatBody::Request {
                label,
                dc,
                hide_dc: hide_dc && dc.is_some(),
                roll: data,
                answers,
            },
        )
    }

    /// Ответ героя на запрос: бросок считает сервер, итог попадает в запрос.
    /// После неудачи `fix` — умение, которое её исправит; пустое — принять провал.
    pub(crate) fn answer_request(
        &self,
        actor: &str,
        entry_id: u32,
        hero_id: &str,
        fix: Option<&str>,
    ) -> R {
        let mut inner = self.lock();
        let i = inner.editable(actor, hero_id)?;
        let old = inner
            .chat
            .iter()
            .find(|e| e.id == entry_id)
            .cloned()
            .ok_or("Запрос уже не найти в летописи.")?;
        let ChatBody::Request {
            dc, roll, answers, ..
        } = &old.body
        else {
            return Err("Это не запрос броска.".into());
        };
        let slot = answers
            .iter()
            .position(|a| a.hero == hero_id)
            .ok_or("Этого героя не просили бросать.")?;
        let dc = *dc;
        let asked = roll;
        let roll: SheetRoll = roll.get(ROLL).ok_or("Запрос испорчен.")?;
        let c = inner.hero(i);
        if let Some(fix) = fix {
            let answer = answers[slot].clone();
            return self.fix_answer(&mut inner, &old, slot, answer, (&c, &roll, dc), fix);
        }
        if answers[slot].total.is_some() {
            return Err("Герой уже бросил.".into());
        }
        let (result, label) = from_sheet(&mut inner, &c, &roll)?;
        let mut edits = self.aid_spent(&inner, hero_id, &roll);
        let success = dc.map(|dc| result.total >= dc);
        let mut updated = old.clone();
        if let ChatBody::Request { answers, .. } = &mut updated.body {
            answers[slot].total = Some(result.total);
            answers[slot].success = success;
            answers[slot].fixes = offers(&inner, &c, &roll, dc, &result, &[]);
            if !answers[slot].fixes.is_empty() {
                answers[slot].roll = Some(result.clone());
            } else if success == Some(false) {
                super::triggers::failed(&inner, &mut edits, asked);
            }
        }
        let record = entry(
            &inner,
            actor,
            Audience::Public,
            ChatBody::Roll {
                label: Some(format!("{label} · по запросу мастера")),
                roll: result,
                effect: None,
            },
            0,
        );
        self.commit_changes(&mut inner, edits, &[record], Some(updated), false)
    }
    /// Исправить неудачу умением: прибавить кость или перебросить.
    #[allow(clippy::too_many_arguments)]
    fn fix_answer(
        &self,
        w: &mut World,
        old: &ChatEntry,
        slot: usize,
        mut answer: RequestAnswer,
        (c, what, dc): (&Character, &SheetRoll, Option<i32>),
        fix: &str,
    ) -> R {
        const GONE: &str = "Этим умением бросок уже не исправить.";
        let mut edits = Changes::default();
        if fix.is_empty() {
            answer.fixes.clear();
            answer.roll = None;
        } else {
            let mut roll = answer.roll.take().ok_or(GONE)?;
            let need = dc.ok_or(GONE)?;
            let token = on_scene(w, &c.id);
            // Запас мог уйти на другое, пока игрок думал: сверяем заново.
            let gap = need - roll.total;
            let list = fixes(token.as_ref(), c, saves(what), gap, &answer.used);
            let (id, _, mut price) = list.into_iter().find(|f| f.0 == fix).ok_or(GONE)?;
            mend(w, c, &id, &mut roll)?;
            answer.used.push(id);
            if roll.total >= need {
                price.extend(answer.used.iter().filter_map(|id| owed(id)));
            }
            pay(w, &mut edits, c, token.as_ref(), &price)?;
            // Предложения — уже по тому, что останется после оплаты.
            let left = w.hero_index(&c.id).and_then(|i| edits.heroes.get(&i));
            let left = left.map_or_else(|| c.clone(), parse_hero);
            answer.total = Some(roll.total);
            answer.success = Some(roll.total >= need);
            answer.fixes = offers(w, &left, what, dc, &roll, &answer.used);
            answer.roll = (!answer.fixes.is_empty()).then_some(roll);
        }
        let mut updated = old.clone();
        if let ChatBody::Request { answers, roll, .. } = &mut updated.body {
            if answer.fixes.is_empty() && answer.success == Some(false) {
                super::triggers::failed(w, &mut edits, roll);
            }
            answers[slot] = answer;
        }
        self.commit_changes(w, edits, &[], Some(updated), false)
    }
}

fn saves(roll: &SheetRoll) -> bool {
    matches!(roll, SheetRoll::Save { .. })
}

/// Чем герой ещё может исправить неудачный ответ на запрос.
fn offers(
    w: &World,
    c: &Character,
    what: &SheetRoll,
    dc: Option<i32>,
    roll: &RollResult,
    used: &[String],
) -> Vec<RollFix> {
    let Some(gap) = dc.map(|dc| dc - roll.total).filter(|gap| *gap > 0) else {
        return Vec::new();
    };
    let token = on_scene(w, &c.id);
    fixes(token.as_ref(), c, saves(what), gap, used)
        .into_iter()
        .map(|(id, label, _)| RollFix { id, label })
        .collect()
}
