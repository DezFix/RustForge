//! Стандартные действия D&D 2024 (SRD 5.2.1): Уклонение, Помощь, Засада,
//! Подготовка, Поиск, Изучение, Влияние, Использование — и «Второе дыхание»
//! воина. Что можно посчитать — считает сервер; остальное тратит действие и
//! пишет в хронику, решение за мастером.
use super::*;

/// Стандартное действие: id, название, что делает (для строки списка).
pub(crate) const STANDARD: [(&str, &str, &str); 7] = [
    (
        "dodge",
        "Уклонение",
        "атаки по вам с помехой, спасброски Лвк с преимуществом",
    ),
    (
        "hide",
        "Засада",
        "Скрытность против СЛ 15: атаки с преимуществом, по вам — с помехой",
    ),
    (
        "ready",
        "Подготовка",
        "атака, заклинание или движение — реакцией, когда случится повод",
    ),
    ("search", "Поиск", "проверка Мудрости (Восприятие)"),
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
        match kind {
            "hide" => return self.hide(actor, source),
            "ready" => return Err("Выберите, что подготовить и чего ждать.".into()),
            _ => {}
        }
        self.with_cost(actor, Some(source), crate::casting::ACTION, || {
            let mut w = self.lock();
            let (si, t) = w.battle_source(actor, source)?;
            let pos = w.find_token(source).ok_or(NO_TOKEN)?;
            let mut edits = Changes::default();
            let skill = match kind {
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
                    // Снимает его начало своего хода, срок — с запасом.
                    until_round: round.saturating_add(2),
                    drops_temp_hp: false,
                    spell: None,
                    circle: 0,
                });
                text.push_str(": до начала следующего хода атаки по нему с помехой");
            }
            if let Some(skill) = skill {
                let (total, edge) = check(&mut w, &t, skill)?;
                text.push_str(&format!(" · {}: {total}{edge}", rules::skill_name(skill)));
                help::spend_aid(&w, &mut edits, source, skill);
                if kind == "search" {
                    let names = hide::found(&w, &mut edits, si, &t, total);
                    if !names.is_empty() {
                        text.push_str(&format!(" · находит: {}", names.join(", ")));
                    }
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
            let left = turn::spend_pool(&mut hero, "second-wind")?;
            let level = hero.sheet.class_level("fighter");
            let roll = Formula::parse(&format!("1d10+{level}"))?.roll(&mut w.rng);
            let heal = roll.total.clamp(0, i32::from(u16::MAX)) as u16;
            let mut edits = Changes::default();
            edits.stage_hero(&w, index, hero, false);
            let mut reports = Vec::new();
            edits.apply_hp(&mut w, pos, HpChange::Heal(heal), false, &mut reports)?;
            // «Тактический отход»: половина скорости без атак вслед.
            let shift = if level >= 5 && w.combat.is_some() {
                let half = walking_speed(&w, &t) / 2;
                class::stride(&w, &mut edits, pos, half, true);
                format!(" · ещё {half} фт без атак по возможности")
            } else {
                String::new()
            };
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
                        "{} · Второе дыхание: +{heal} хитов (1к10 + {level}) · осталось {left}{shift}",
                        t.name,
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
