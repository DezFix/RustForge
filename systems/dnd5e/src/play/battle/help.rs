//! «Помощь» (SRD 5.2.1): отвлечь врага рядом — следующая атака союзника по
//! нему с преимуществом — или помочь с проверкой навыка, которым владеешь.
//! Держится до начала следующего хода помощника и тратится одним броском.
use super::*;

/// Враг отвлечён: наложивший — помощник.
pub(super) const DISTRACTED: &str = "distracted";
/// Помощь с проверкой: `aided:athletics`.
const AIDED: &str = "aided:";
/// Чем наложены метки (вместо заклинания).
const HELP: &str = "help";

fn aid(skill: Skill) -> String {
    let id = serde_json::to_value(skill).ok();
    format!(
        "{AIDED}{}",
        id.as_ref().and_then(|v| v.as_str()).unwrap_or_default()
    )
}

/// Отвлечён ли `to` для этого нападающего: сам помощник не в счёт.
pub(super) fn distracted(from: &Token, to: &Token) -> bool {
    ability::players_side(from) != ability::players_side(to)
        && to
            .effects
            .iter()
            .any(|e| e.condition == DISTRACTED && e.source.as_deref() != Some(&from.id))
}

/// Первая же атака союзника тратит помощь.
pub(super) fn spend_distraction(w: &World, edits: &mut Changes, from: &Token, to: &Token) {
    if distracted(from, to)
        && let Some(pos) = w.find_token(&to.id)
    {
        edits
            .token(w, pos)
            .effects
            .retain(|e| e.condition != DISTRACTED || e.source.as_deref() == Some(&from.id));
    }
}

pub(crate) fn aided(t: &Token, skill: Skill) -> bool {
    has(t, &aid(skill))
}

/// Проверка брошена — помощь с ней потрачена.
pub(crate) fn spend_aid(w: &World, edits: &mut Changes, id: &str, skill: Skill) {
    let mark = aid(skill);
    if let Some(pos) = w.find_token(id)
        && has(&w.scenes[pos.0].tokens[pos.1], &mark)
    {
        edits.token(w, pos).effects.retain(|e| e.condition != mark);
    }
}

/// Почему этого врага сейчас не отвлечь.
pub(super) fn far(w: &World, si: usize, me: &Token, foe: Option<&Token>) -> Option<&'static str> {
    match foe {
        Some(t) if ability::players_side(t) == ability::players_side(me) => {
            Some("Отвлекают врага, а не союзника.")
        }
        Some(t) if !within(&w.scenes[si].scene.grid, me, t, 5) => {
            Some("Враг далеко: отвлечь можно в 5 футах.")
        }
        Some(_) => None,
        None => Some("Нужен враг в 5 футах от вас."),
    }
}

impl Ctx<'_> {
    pub(super) fn help(&self, actor: &str, source: &str, target: &str, skill: Option<Skill>) -> R {
        self.with_cost(actor, Some(source), crate::casting::ACTION, || {
            let mut w = self.lock();
            let (si, me) = w.battle_source(actor, source)?;
            let ti = w.scenes[si]
                .tokens
                .iter()
                .position(|t| t.id == target)
                .filter(|_| actor == MASTER_ID || w.player_sees(target))
                .ok_or("Цель недоступна.")?;
            let goal = w.scenes[si].tokens[ti].clone();
            let (condition, text) = match skill {
                None => {
                    if let Some(why) = far(&w, si, &me, Some(&goal)) {
                        return Err(why.into());
                    }
                    (
                        DISTRACTED.to_owned(),
                        format!(
                            "{} отвлекает: {} · следующая атака союзника по нему с преимуществом",
                            me.name, goal.name
                        ),
                    )
                }
                Some(skill) => {
                    if source == target
                        || ability::players_side(&goal) != ability::players_side(&me)
                    {
                        return Err("Помогают союзнику.".into());
                    }
                    let name = rules::skill_name(skill);
                    let skilled = w.hero_on(&me).is_none_or(|h| {
                        h.derived
                            .skills
                            .iter()
                            .any(|s| s.skill == skill && s.prof != crate::sheet::Proficiency::None)
                    });
                    if !skilled {
                        return Err(format!(
                            "Помочь можно навыком, которым владеете: {name} — нет."
                        ));
                    }
                    (
                        aid(skill),
                        format!(
                            "{} помогает: {} · следующая проверка «{name}» с преимуществом",
                            me.name, goal.name
                        ),
                    )
                }
            };
            let until_round = terms::next_turn_round(&w, source);
            let mut edits = Changes::default();
            let t = edits.token(&w, (si, ti));
            t.effects
                .retain(|e| e.condition != condition || e.source.as_deref() != Some(source));
            t.effects.push(TimedEffect {
                condition,
                source: Some(source.to_owned()),
                until_round,
                drops_temp_hp: false,
                spell: Some(HELP.into()),
                circle: 0,
            });
            let audience = if w.player_sees(source) && w.player_sees(target) {
                Audience::Public
            } else {
                Audience::Master
            };
            let record = entry(&w, actor, audience, ChatBody::Text { text }, 0);
            self.commit_battle(&mut w, edits, &[record], None)
        })
    }
}
