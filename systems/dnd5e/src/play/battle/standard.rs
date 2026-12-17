//! Стандартные действия D&D 2024 (SRD 5.2.1): Уклонение, Помощь, Засада,
//! Подготовка, Поиск, Изучение, Влияние, Использование — и «Второе дыхание»
//! воина. Что можно посчитать — считает сервер; остальное тратит действие и
//! пишет в хронику, решение за мастером.
use super::*;
use crate::srd::Skill;

/// Стандартное действие: id, название, что делает (для строки списка).
pub(crate) const STANDARD: [(&str, &str, &str); 8] = [
    (
        "dodge",
        "Уклонение",
        "атаки по вам с помехой, спасброски Лвк с преимуществом",
    ),
    (
        "help",
        "Помощь",
        "союзник получает преимущество на проверку или атаку",
    ),
    (
        "hide",
        "Засада",
        "проверка Ловкости (Скрытность) СЛ 15 — спрятаться",
    ),
    (
        "ready",
        "Подготовка",
        "отложить действие до условия — реакцией",
    ),
    ("search", "Поиск", "проверка Мудрости (Внимательность)"),
    ("study", "Изучение", "проверка Интеллекта (Анализ)"),
    ("influence", "Влияние", "проверка Харизмы (Убеждение)"),
    (
        "utilize",
        "Использование",
        "воспользоваться предметом или механизмом",
    ),
];

impl Ctx<'_> {
    /// Стандартное действие героя или существа: тратит действие хода.
    pub(crate) fn standard_action(&self, actor: &str, source: &str, kind: &str) -> R {
        let (_, name, _) = *STANDARD
            .iter()
            .find(|(id, ..)| *id == kind)
            .ok_or("Неизвестное действие.")?;
        // «Ловкий побег» гоблина: Скрыться — бонусным действием.
        let cost = {
            let w = self.lock();
            let quick = kind == "hide"
                && w.token(source).is_some_and(|t| monster_bonus(t, "Скрыт"))
                && w.combat.as_ref().is_some_and(|c| {
                    c.resources(source)
                        .iter()
                        .any(|r| r.id == crate::casting::BONUS && r.left > 0)
                });
            if quick {
                crate::casting::BONUS
            } else {
                crate::casting::ACTION
            }
        };
        self.with_cost(actor, Some(source), cost, || {
            let mut w = self.lock();
            let (_, t) = w.battle_source(actor, source)?;
            let pos = w.find_token(source).ok_or(NO_TOKEN)?;
            let mut edits = Changes::default();
            let skill = match kind {
                "hide" => Some(Skill::Stealth),
                "search" => Some(Skill::Perception),
                "study" => Some(Skill::Investigation),
                "influence" => Some(Skill::Persuasion),
                _ => None,
            };
            let mut text = format!("{} · {name}", t.name);
            if kind == "dodge" {
                let round = w.combat.as_ref().map_or(1, |c| c.round);
                let me = edits.token(&w, pos);
                me.effects.retain(|e| e.condition != "dodging");
                me.effects.push(TimedEffect {
                    condition: "dodging".into(),
                    source: None,
                    until_round: round.saturating_add(1),
                    drops_temp_hp: false,
                    spell: None,
                    circle: 0,
                });
                text.push_str(": до начала следующего хода атаки по нему с помехой");
            }
            if let Some(skill) = skill {
                let bonus = w
                    .hero_on(&t)
                    .and_then(|h| {
                        h.derived
                            .skills
                            .iter()
                            .find(|s| s.skill == skill)
                            .map(|s| i32::from(s.bonus))
                    })
                    .unwrap_or(0);
                let roll = roll_d20(&mut w, bonus, false, false, &t)?;
                let label = rules::srd()
                    .meta
                    .skills
                    .iter()
                    .find(|s| s.id == skill)
                    .map_or(String::new(), |s| s.name.clone());
                text.push_str(&format!(" · {label}: {}", roll.total));
                if kind == "hide" {
                    text.push_str(if roll.total >= 15 {
                        " — спрятался (СЛ 15), мастер скрывает токен"
                    } else {
                        " — не удалось (нужно 15)"
                    });
                }
            }
            let audience = if w.player_sees(source) {
                Audience::Public
            } else {
                Audience::Master
            };
            let record = entry(&w, actor, audience, ChatBody::Text { text }, 0);
            self.commit_battle(&mut w, edits, &[record], None)
        })
    }

    /// «Второе дыхание» (воин): бонусным действием восстановить 1к10 + уровень хитов.
    pub(crate) fn second_wind(&self, actor: &str, source: &str) -> R {
        self.with_cost(actor, Some(source), crate::casting::BONUS, || {
            let mut w = self.lock();
            let (_, t) = w.battle_source(actor, source)?;
            let pos = w.find_token(source).ok_or(NO_TOKEN)?;
            let index = t
                .character
                .as_deref()
                .and_then(|id| w.hero_index(id))
                .ok_or("Нет героя.")?;
            let mut hero = w.hero(index);
            let pool = hero
                .derived
                .resources
                .iter()
                .find(|p| p.id == "second-wind")
                .cloned()
                .ok_or("У героя нет «Второго дыхания».")?;
            if pool.remaining == 0 {
                return Err("«Второе дыхание» исчерпано: нужен отдых.".into());
            }
            hero.sheet
                .resources_spent
                .insert(pool.id.clone(), pool.max - pool.remaining + 1);
            let level = hero.sheet.level;
            hero.derived = hero::derive(&hero.sheet);
            let roll = Formula::parse(&format!("1d10+{level}"))?.roll(&mut w.rng);
            let heal = roll.total.clamp(0, i32::from(u16::MAX)) as u16;
            let mut edits = Changes::default();
            edits.stage_hero(&w, index, hero, false);
            let mut reports = Vec::new();
            edits.apply_hp(&mut w, pos, HpChange::Heal(heal), false, &mut reports)?;
            let audience = if w.player_sees(source) {
                Audience::Public
            } else {
                Audience::Master
            };
            let mut records = vec![entry(
                &w,
                actor,
                audience,
                ChatBody::Text {
                    text: format!(
                        "{} · Второе дыхание: +{heal} хитов (1к10 + {level}) · осталось {}",
                        t.name,
                        pool.remaining - 1
                    ),
                },
                0,
            )];
            for mut report in reports {
                report.id = w.next_chat.saturating_add(records.len() as u32);
                records.push(report);
            }
            self.commit_battle(&mut w, edits, &records, None)
        })
    }
}
