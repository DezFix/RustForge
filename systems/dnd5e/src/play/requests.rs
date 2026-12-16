//! Запрос броска: мастер просит героев сделать проверку или спасбросок со СЛ.
//! Каждый игрок получает в летописи кнопку «Бросить», мастер видит ответы.

use rustforge_core::dice::Formula;
use rustforge_protocol::{Audience, ChatBody, MASTER_ID, RequestAnswer, SystemData};

use super::*;
use crate::actions::SheetRoll;
use crate::hero;
use crate::rules;

type R = Result<(), String>;

/// Ключ описания броска в данных запроса.
const ROLL: &str = "roll";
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
        // Пустой список — вся группа: герои с токенами на активной сцене.
        let ids: Vec<String> = if heroes.is_empty() {
            inner
                .active_scene()
                .tokens
                .iter()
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
    pub(crate) fn answer_request(&self, actor: &str, entry_id: u32, hero_id: &str) -> R {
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
        if answers[slot].total.is_some() {
            return Err("Герой уже бросил.".into());
        }
        let dc = *dc;
        let roll: SheetRoll = roll.get(ROLL).ok_or("Запрос испорчен.")?;
        let c = inner.hero(i);
        let (mut formula, mut label) = hero::sheet_formula(&c.sheet, &c.derived, &roll)?;
        if let Some(token) = inner
            .active_scene()
            .tokens
            .iter()
            .filter(|t| t.character.as_deref() == Some(hero_id))
            .min_by_key(|t| t.hidden)
            && let Some((adjusted, reason)) = super::battle::sheet_modifier(token, &roll, &formula)
        {
            formula = adjusted;
            label.push_str(&format!(" · {reason}"));
        }
        let result = Formula::parse(&formula)?.roll(&mut inner.rng);
        let success = dc.map(|dc| result.total >= dc);
        let mut updated = old.clone();
        if let ChatBody::Request { answers, .. } = &mut updated.body {
            answers[slot].total = Some(result.total);
            answers[slot].success = success;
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
        self.commit_changes(
            &mut inner,
            Changes::default(),
            &[record],
            Some(updated),
            false,
        )
    }
}
