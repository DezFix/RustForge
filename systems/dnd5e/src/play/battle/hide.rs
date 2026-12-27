//! «Засада» (SRD 5.2.1): вне поля зрения врагов проверка Скрытности против
//! СЛ 15 даёт состояние «Невидимый». Итог проверки — СЛ, по которой прячущегося
//! находят «Поиском»; его видят только владелец и мастер.
use super::*;

/// Чем наложена невидимость (вместо заклинания).
const HIDE: &str = "hide";
/// Итог проверки Скрытности (данные системы на токене).
pub(crate) const HIDDEN: &str = "stealth";
const DC: i32 = 15;

fn hiding(e: &TimedEffect) -> bool {
    e.condition == "invisible" && e.spell.as_deref() == Some(HIDE)
}

/// Атака, заклинание со словами или чужой «Поиск» выдают прячущегося.
pub(super) fn unhide(w: &World, edits: &mut Changes, t: &Token) {
    if t.effects.iter().any(hiding)
        && let Some(pos) = w.find_token(&t.id)
    {
        edits.token(w, pos).effects.retain(|e| !hiding(e));
    }
}

/// Засада кончилась (в том числе снята мастером) — её число забыто.
pub(super) fn sweep(edits: &mut Changes) {
    for t in edits.tokens.values_mut() {
        if t.system.get::<u8>(HIDDEN).is_some() && !t.effects.iter().any(hiding) {
            t.system.set::<u8>(HIDDEN, None);
        }
    }
}

/// Стоит ли `t` в сильном заслонении для `eye`: темнота без света и тёмного
/// зрения или область, сквозь которую не видно.
fn shrouded(w: &World, si: usize, eye: &Token, t: &Token) -> bool {
    let sd = &w.scenes[si];
    let grid = &sd.scene.grid;
    let foot = grid.size as f32 / grid.feet.max(1) as f32;
    let at = center(grid, t);
    let near = |from: geo::Pt, feet: u16| geo::dist(from, at) <= f32::from(feet) * foot;
    let (dark, pierces) = w.sight(eye);
    let truesight = eye.vision.map_or(0, |v| v.truesight);
    let through = truesight.max(pierces);
    let through = through > 0 && near(center(grid, eye), through);
    let fog = sd.tokens.iter().any(|x| {
        x.concentration.as_ref().is_some_and(|c| {
            c.traits.obscures
                && !(through && c.traits.truesight_pierces)
                && c.area
                    .as_ref()
                    .is_some_and(|a| rustforge_system_api::grid::area_contains(a, foot, at))
        })
    });
    if fog || !sd.scene.lighting.is_dark() {
        return fog;
    }
    let sight = truesight.max(dark);
    let walls = segs(&sd.walls, |b| b.light);
    let lamps = sd
        .lights
        .iter()
        .filter(|l| !l.disabled && !l.hidden)
        .map(|l| ((l.x, l.y), l.bright.max(l.dim)));
    let carried = sd
        .tokens
        .iter()
        .filter_map(|x| Some((center(grid, x), x.vision.map(|v| v.bright.max(v.dim))?)));
    let lit = lamps
        .chain(carried)
        .any(|(p, r)| r > 0 && near(p, r) && !geo::blocked(p, at, &walls));
    !lit && !near(center(grid, eye), sight)
}

/// Враги, которые сейчас видят героя: он не за укрытием на три четверти.
pub(super) fn watchers<'a>(
    w: &'a World,
    si: usize,
    t: &'a Token,
) -> impl Iterator<Item = &'a Token> {
    use rustforge_protocol::Disposition::{Friendly, Neutral};
    w.scenes[si].tokens.iter().filter(move |x| {
        let awake = x.hp().is_none_or(|hp| hp.max == 0 || hp.current > 0)
            && !has_any(x, &["unconscious", "petrified"]);
        awake
            && ability::players_side(x) != ability::players_side(t)
            && !matches!(x.disposition, Some(Friendly | Neutral))
            && reaction::sees(w, si, x, t)
            && cover(&cover::sheltered(w, si, cover::From::Creature(x), t)) < 5
            && !shrouded(w, si, x, t)
    })
}

/// Почему спрятаться нельзя — о тех врагах, которых игрок сам видит.
pub(super) fn seen_by(w: &World, si: usize, t: &Token) -> Option<String> {
    let foe = watchers(w, si, t).find(|x| w.player_sees(&x.id))?;
    Some(format!(
        "Не спрятаться: вас видит {}. Нужно укрытие на три четверти или темнота.",
        foe.name
    ))
}

/// Плут со 2 уровня прячется бонусным действием («Хитрое действие»).
pub(crate) fn cunning(s: &crate::sheet::Sheet) -> bool {
    s.is("rogue", 2)
}

impl Ctx<'_> {
    /// Почему засада и варианты безоружного удара сейчас не выйдут: кнопки
    /// гаснут с той же причиной, с какой отказал бы сервер.
    pub(crate) fn limits(&self, actor: &str, token: String, target: Option<&str>) -> R {
        let mut reasons = std::collections::BTreeMap::new();
        {
            let w = self.lock();
            let (si, ti) = w.find_token(&token).ok_or(NO_TOKEN)?;
            let t = &w.scenes[si].tokens[ti];
            if !w.controls_token(actor, t) {
                return Err("Это не ваш токен.".into());
            }
            if actor != MASTER_ID
                && let Some(why) = seen_by(&w, si, t)
            {
                reasons.insert("hide".to_owned(), why);
            }
            let goal = target
                .filter(|id| *id != token && (actor == MASTER_ID || w.player_sees(id)))
                .and_then(|id| w.scenes[si].tokens.iter().find(|x| x.id == id));
            for what in ["grapple", "push", "prone"] {
                if let Some(why) = goal.and_then(|goal| grapple::refusal(&w, si, t, goal, what)) {
                    reasons.insert(what.to_owned(), why);
                }
            }
        }
        self.send(Outbound::to(
            Visibility::Only(vec![actor.to_owned()]),
            crate::Dnd5eEvent::Limits { token, reasons }.into(),
        ));
        Ok(())
    }

    pub(super) fn hide(&self, actor: &str, source: &str) -> R {
        // «Ловкий побег» гоблина и «Хитрое действие» — бонусным действием.
        let cost = {
            let w = self.lock();
            let quick = w.token(source).is_some_and(|t| {
                monster_bonus(t, "Скрыт") || w.hero_on(t).is_some_and(|h| cunning(&h.sheet))
            });
            if quick && turn::left(&w, source, crate::casting::BONUS) {
                crate::casting::BONUS
            } else {
                crate::casting::ACTION
            }
        };
        self.with_cost(actor, Some(source), cost, || {
            let mut w = self.lock();
            let (si, t) = w.battle_source(actor, source)?;
            let pos = w.find_token(source).ok_or(NO_TOKEN)?;
            // Мастер сам решает, подходит ли место.
            let mut spied = Vec::new();
            if actor != MASTER_ID {
                if let Some(why) = seen_by(&w, si, &t) {
                    return Err(why);
                }
                spied = watchers(&w, si, &t).map(|x| x.name.clone()).collect();
            }
            let (total, edge, price) = class::checks::against(&mut w, &t, Skill::Stealth, DC)?;
            let done = total >= DC;
            let mut edits = Changes::default();
            class::checks::settle(&w, &mut edits, source, &price)?;
            help::spend_aid(&w, &mut edits, source, Skill::Stealth);
            if done {
                let me = edits.token(&w, pos);
                me.effects.retain(|e| !hiding(e));
                me.effects.push(TimedEffect {
                    condition: "invisible".into(),
                    source: Some(source.to_owned()),
                    until_round: u32::MAX,
                    drops_temp_hp: false,
                    spell: Some(HIDE.into()),
                    circle: 0,
                });
                let score = total.clamp(0, i32::from(u8::MAX)) as u8;
                me.system.set(HIDDEN, Some(&score));
                // Владельцу число показывает его лист: на токене игрокам его нет.
                if let Some(i) = t.character.as_deref().and_then(|id| w.hero_index(id)) {
                    let mut hero = w.hero(i);
                    hero.sheet.resources_spent.insert(HIDDEN.into(), score);
                    edits.heroes.insert(i, hero_record(&hero));
                }
            }
            let public = w.player_sees(source);
            let owner = w.hero_on(&t).and_then(|h| h.owner.clone());
            let mut records = Vec::new();
            if public {
                let end = if done {
                    "скрылся из виду"
                } else {
                    "спрятаться не вышло"
                };
                records.push((Audience::Public, format!("{} · Засада — {end}", t.name)));
            }
            if !spied.is_empty() {
                let text = format!(
                    "{} прячется, но его видит: {}. Засчитать ли засаду, решать вам.",
                    t.name,
                    spied.join(", ")
                );
                records.push((Audience::Master, text));
            }
            let end = if done {
                "спрятался"
            } else {
                "не удалось"
            };
            records.push((
                owner.map_or(Audience::Master, |id| Audience::Whisper { to: vec![id] }),
                format!(
                    "{} · Скрытность: {total}{edge} против СЛ {DC} — {end}",
                    t.name
                ),
            ));
            let records: Vec<_> = records
                .into_iter()
                .enumerate()
                .map(|(i, (to, text))| {
                    let who = if to == Audience::Master {
                        MASTER_ID
                    } else {
                        actor
                    };
                    entry(&w, who, to, ChatBody::Text { text }, i as u32)
                })
                .collect();
            self.commit_battle(&mut w, edits, &records, None)
        })
    }
}

/// «Поиск» находит прячущихся врагов, чья Скрытность не выше броска.
pub(super) fn found(
    w: &World,
    edits: &mut Changes,
    si: usize,
    seeker: &Token,
    total: i32,
) -> Vec<String> {
    let spotted: Vec<Token> = w.scenes[si]
        .tokens
        .iter()
        .filter(|x| {
            ability::players_side(x) != ability::players_side(seeker)
                && !x.hidden
                && x.effects.iter().any(hiding)
                && x.system
                    .get::<u8>(HIDDEN)
                    .is_none_or(|n| i32::from(n) <= total)
        })
        .cloned()
        .collect();
    for t in &spotted {
        unhide(w, edits, t);
    }
    spotted.into_iter().map(|t| t.name).collect()
}
