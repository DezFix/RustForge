//! Ловушки: мастер задаёт правила, ядро сообщает о срабатывании, система
//! бросает спасбросок и наносит урон.

use rustforge_core::dice::Formula;
use rustforge_protocol::{
    Audience, ChatBody, MASTER_ID, Note, NoteMechanism, ServerMsg, Token, combat::HpChange,
};

use super::battle::{adjust_damage, save};
use super::*;
use crate::rules;
use crate::srd::Skill;
use crate::traps::{TrapRule, TrapTrigger};

/// Ключ правил ловушки в данных системы на заметке.
const TRAP: &str = "trap";
/// Токены, которые уже бросали проверку на эту ловушку (бросок один раз).
const CHECKED: &str = "trapChecked";
const MAX_RADIUS: u16 = 120;
/// Герои, которые уже искали эту тайную дверь (данные системы на стене).
const SECRET_CHECKED: &str = "secretChecked";
/// Тайная дверь: «средняя» СЛ из таблицы сложностей SRD 5.2.
const SECRET_DC: i32 = 15;
/// Радиус поиска тайной двери вокруг героя, футы.
const SECRET_RADIUS: f32 = 10.0;
const MAX_TYPE: usize = 30;

pub(crate) fn trap_of(note: &Note) -> Option<TrapRule> {
    note.system.get(TRAP)
}

/// Срабатывает ли ловушка на токен. Без правил — на всех, как в ядре.
pub(crate) fn trap_fires(note: &Note, token: &Token) -> bool {
    // Герой — токен игрока или токен листа героя.
    let hero = token.owner.is_some() || token.character.is_some();
    match trap_of(note).map(|r| r.trigger).unwrap_or_default() {
        TrapTrigger::Anyone => true,
        TrapTrigger::Heroes => hero,
        TrapTrigger::Others => !hero,
    }
}

impl Ctx<'_> {
    /// Мастер задаёт или снимает правила ловушки на заметке.
    pub(crate) fn set_trap(&self, actor: &str, note: &str, rule: Option<TrapRule>) -> R {
        if actor != MASTER_ID {
            return Err("Это может только мастер.".into());
        }
        let rule = rule.map(check_rule).transpose()?;
        let mut inner = self.lock();
        let (si, ni) = inner
            .scenes
            .iter()
            .enumerate()
            .find_map(|(si, sd)| {
                sd.notes
                    .iter()
                    .position(|n| n.id == note)
                    .map(|ni| (si, ni))
            })
            .ok_or("Такой заметки нет.")?;
        let mut n = inner.scenes[si].notes[ni].clone();
        if !matches!(n.mechanism, Some(NoteMechanism::Trap { .. })) {
            return Err("Заметка не ловушка.".into());
        }
        n.system.set(TRAP, rule.as_ref());
        let scene_id = inner.scenes[si].scene.id.clone();
        inner
            .store
            .transaction(|store| store.save_note(&scene_id, &n))
            .map_err(|e| format!("Не удалось сохранить ловушку: {e}"))?;
        inner.scenes[si].notes[ni] = n.clone();
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::NoteUpsert { scene_id, note: n },
        ));
        Ok(())
    }

    /// Ловушка сработала на токен: спасбросок, урон и запись в летопись.
    pub(crate) fn trap_sprung(&self, inner: &mut World, scene: &str, note: &str, token: &str) -> R {
        let Some(sd) = inner.scenes.iter().find(|sd| sd.scene.id == scene) else {
            return Ok(());
        };
        let Some(n) = sd.notes.iter().find(|n| n.id == note) else {
            return Ok(());
        };
        let Some(rule) = trap_of(n) else {
            return Ok(());
        };
        let title = n.title.clone();
        let (si, ti) = inner.find_token(token).ok_or("Такого токена нет.")?;
        let target = inner.scenes[si].tokens[ti].clone();
        let (pass, roll) = save(inner, &target, rule.save, rule.dc)?;
        let base = if rule.damage.trim().is_empty() {
            0
        } else {
            let f = Formula::parse(&rule.damage)?;
            f.roll(&mut inner.rng).total.clamp(0, i32::from(u16::MAX)) as u16
        };
        let dealt = if pass {
            if rule.half { base / 2 } else { 0 }
        } else {
            base
        };
        let damage = adjust_damage(inner, &target, dealt, &rule.damage_type);
        let mut edits = Changes::default();
        let mut reports = Vec::new();
        if damage > 0 && target.hp().is_some() {
            edits.apply_hp(
                inner,
                (si, ti),
                HpChange::Damage(damage),
                false,
                &mut reports,
            )?;
        }
        let text = format!(
            "Ловушка «{title}»: {} — спасбросок {} {} против СЛ {}, {}{}.",
            target.name,
            rules::ability_short(rule.save.index()),
            roll.map_or_else(|| "автопровал".into(), |r| r.to_string()),
            rule.dc,
            if pass { "успех" } else { "провал" },
            if damage > 0 {
                let kind = rule.damage_type.trim();
                if kind.is_empty() {
                    format!(" · {damage} урона")
                } else {
                    format!(" · {damage} урона ({kind})")
                }
            } else {
                String::new()
            }
        );
        let public = scene == inner.active && inner.player_sees(token);
        let mut records = vec![entry(
            inner,
            MASTER_ID,
            if public {
                Audience::Public
            } else {
                Audience::Master
            },
            ChatBody::Text { text },
            0,
        )];
        for mut report in reports {
            report.id = inner.next_chat.saturating_add(records.len() as u32);
            records.push(report);
        }
        self.commit_battle(inner, edits, &records, None)
    }
}

impl Ctx<'_> {
    /// Герой прошёл путь: за каждую невидимую ловушку в радиусе — тихий
    /// бросок навыка против СЛ. Бросок один раз на токен; итог видит мастер,
    /// а заметивший — шёпот и метку ловушки на карте. Так же ищутся тайные
    /// двери: Восприятие против СЛ 15 в 10 футах; найденная становится обычной.
    pub(crate) fn token_moved(
        &self,
        inner: &mut World,
        scene: &str,
        token: &str,
        path: &[[i32; 2]],
    ) -> R {
        let Some((si, ti)) = inner.find_token(token) else {
            return Ok(());
        };
        let t = inner.scenes[si].tokens[ti].clone();
        let hero = t.owner.is_some() || t.character.is_some();
        if inner.scenes[si].scene.id != scene || !hero || t.hp().is_some_and(|hp| hp.current == 0) {
            return Ok(());
        }
        let grid = inner.scenes[si].scene.grid.clone();
        let per_foot = grid.size as f32 / grid.feet.max(1) as f32;
        let steps: Vec<_> = path
            .iter()
            .map(|&[col, row]| cell_center(&grid, col, row, t.size))
            .collect();
        let sheet = inner.hero_on(&t);
        let mut found = Vec::new();
        let mut records = Vec::new();
        // Ловушки в порядке, в каком герой к ним подходит: заметил — встал.
        let mut near: Vec<(usize, usize)> = (0..inner.scenes[si].notes.len())
            .filter_map(|ni| {
                let n = &inner.scenes[si].notes[ni];
                if !matches!(n.mechanism, Some(NoteMechanism::Trap { armed: true, found }) if found != Some(true))
                {
                    return None;
                }
                let rule = trap_of(n)?;
                rule.detect_dc?;
                let checked: Vec<String> = n.system.get(CHECKED).unwrap_or_default();
                let reach = f32::from(rule.detect_radius) * per_foot + grid.size as f32 / 2.0;
                if checked.contains(&t.id) {
                    return None;
                }
                let first = steps
                    .iter()
                    .position(|p| (p.0 - n.x).hypot(p.1 - n.y) <= reach)?;
                Some((ni, first))
            })
            .collect();
        near.sort_by_key(|&(_, first)| first);
        let mut stop = steps.len().saturating_sub(1);
        let ice: std::collections::HashSet<_> = inner.scenes[si]
            .scene
            .surfaces
            .iter()
            .filter(|s| s.kind == rustforge_protocol::SurfaceKind::Ice)
            .map(|s| [s.col, s.row])
            .collect();
        let mut slipped = false;
        let mut near = near.into_iter().peekable();
        for (first, cell) in path.iter().enumerate() {
            while let Some((ni, _)) = near.next_if(|(_, step)| *step == first) {
                let n = &inner.scenes[si].notes[ni];
                let Some(rule) = trap_of(n) else { continue };
                let Some(dc) = rule.detect_dc else { continue };
                let mut checked: Vec<String> = n.system.get(CHECKED).unwrap_or_default();
                let bonus = sheet.as_ref().map_or(0, |c| {
                    c.derived
                        .skills
                        .iter()
                        .find(|s| s.skill == rule.detect_skill)
                        .map_or(0, |s| i32::from(s.bonus))
                });
                let roll = Formula::parse(&format!("1d20{bonus:+}"))?
                    .roll(&mut inner.rng)
                    .total;
                let seen = roll >= i32::from(dc);
                let mut note = n.clone();
                checked.push(t.id.clone());
                note.system.set(CHECKED, Some(&checked));
                if seen {
                    note.mechanism = Some(NoteMechanism::Trap {
                        armed: true,
                        found: Some(true),
                    });
                    stop = stop.min(first);
                }
                records.push(entry(
                    inner,
                    MASTER_ID,
                    Audience::Master,
                    ChatBody::Text {
                        text: format!(
                            "Тихая проверка: {} — {} {roll} против СЛ {dc}, {} ловушку «{}».",
                            t.name,
                            rules::skill_name(rule.detect_skill),
                            if seen {
                                "замечает"
                            } else {
                                "не замечает"
                            },
                            note.title,
                        ),
                    },
                    records.len() as u32,
                ));
                if seen && let Some(owner) = t.owner.clone() {
                    records.push(entry(
                        inner,
                        MASTER_ID,
                        Audience::Whisper { to: vec![owner] },
                        ChatBody::Text {
                            text: if first + 1 < steps.len() {
                                format!("{} замечает ловушку и останавливается!", t.name)
                            } else {
                                format!("{} замечает ловушку!", t.name)
                            },
                        },
                        records.len() as u32,
                    ));
                }
                found.push((ni, note));
            }
            if first > 0
                && ice.contains(cell)
                && !ice.contains(&path[first - 1])
                && !t.conditions.iter().any(|c| c == "prone")
            {
                // Скользкий лёд: проверка Ловкости (Акробатика) СЛ 10, при провале — «Сбит с ног».
                let bonus = sheet
                    .as_ref()
                    .and_then(|c| {
                        c.derived
                            .skills
                            .iter()
                            .find(|s| s.skill == crate::srd::Skill::Acrobatics)
                    })
                    .map_or(0, |s| i32::from(s.bonus));
                let roll = Formula::parse(&format!("1d20{bonus:+}"))?
                    .roll(&mut inner.rng)
                    .total;
                slipped = roll < 10;
                records.push(entry(
                    inner,
                    MASTER_ID,
                    if t.hidden {
                        Audience::Master
                    } else {
                        Audience::Public
                    },
                    ChatBody::Text {
                        text: format!(
                            "{} на льду: Ловкость (Акробатика) {roll} против СЛ 10 — {}.",
                            t.name,
                            if slipped {
                                "падение"
                            } else {
                                "устоял"
                            }
                        ),
                    },
                    records.len() as u32,
                ));
                if slipped {
                    stop = first;
                }
            }
            if first == stop {
                break;
            }
        }
        let perception = sheet.as_ref().map_or(0, |c| {
            c.derived
                .skills
                .iter()
                .find(|s| s.skill == Skill::Perception)
                .map_or(0, |s| i32::from(s.bonus))
        });
        let reach = SECRET_RADIUS * per_foot + grid.size as f32 / 2.0;
        let mut doors = Vec::new();
        for wi in 0..inner.scenes[si].walls.len() {
            let w = &inner.scenes[si].walls[wi];
            if !w.hidden_door() {
                continue;
            }
            let mut checked: Vec<String> = w.system.get(SECRET_CHECKED).unwrap_or_default();
            let mid = ((w.x1 + w.x2) / 2.0, (w.y1 + w.y2) / 2.0);
            if checked.contains(&t.id)
                || !steps[..=stop]
                    .iter()
                    .any(|p| (p.0 - mid.0).hypot(p.1 - mid.1) <= reach)
            {
                continue;
            }
            let roll = Formula::parse(&format!("1d20{perception:+}"))?
                .roll(&mut inner.rng)
                .total;
            let seen = roll >= SECRET_DC;
            let mut wall = w.clone();
            checked.push(t.id.clone());
            wall.system.set(SECRET_CHECKED, Some(&checked));
            if seen && let Some(door) = wall.door.as_mut() {
                door.secret = false;
            }
            records.push(entry(
                inner,
                MASTER_ID,
                Audience::Master,
                ChatBody::Text {
                    text: format!(
                        "Тихая проверка: {} — {} {roll} против СЛ {SECRET_DC}, {} тайную дверь.",
                        t.name,
                        rules::skill_name(Skill::Perception),
                        if seen {
                            "находит"
                        } else {
                            "не находит"
                        },
                    ),
                },
                records.len() as u32,
            ));
            if seen && let Some(owner) = t.owner.clone() {
                records.push(entry(
                    inner,
                    MASTER_ID,
                    Audience::Whisper { to: vec![owner] },
                    ChatBody::Text {
                        text: format!("{} замечает тайный проход!", t.name),
                    },
                    records.len() as u32,
                ));
            }
            doors.push((wi, wall));
        }
        if found.is_empty() && doors.is_empty() && records.is_empty() {
            return Ok(());
        }
        let scene_id = inner.scenes[si].scene.id.clone();
        let saved_token = (slipped || stop + 1 < path.len()).then(|| {
            let mut token = t.clone();
            [token.col, token.row] = path[stop];
            if slipped {
                token.conditions.push("prone".into());
            }
            token
        });
        inner
            .store
            .transaction(|store| {
                if let Some(token) = &saved_token {
                    store.save_token(&scene_id, token)?;
                }
                for (_, note) in &found {
                    store.save_note(&scene_id, note)?;
                }
                for (_, wall) in &doors {
                    store.save_wall(&scene_id, wall)?;
                }
                Ok(())
            })
            .map_err(|e| format!("Не удалось сохранить находку: {e}"))?;
        if let Some(token) = saved_token {
            inner.scenes[si].tokens[ti] = token.clone();
            self.send(Outbound::to(
                if token.hidden {
                    Visibility::Master
                } else {
                    Visibility::All
                },
                ServerMsg::TokenUpsert {
                    scene_id: scene_id.clone(),
                    token,
                },
            ));
        }
        for (ni, note) in found {
            inner.scenes[si].notes[ni] = note.clone();
            self.send(Outbound::to(
                Visibility::Master,
                ServerMsg::NoteUpsert {
                    scene_id: scene_id.clone(),
                    note,
                },
            ));
        }
        for (wi, wall) in doors {
            inner.scenes[si].walls[wi] = wall.clone();
            self.send(Outbound::to(
                Visibility::Master,
                ServerMsg::WallUpsert {
                    scene_id: scene_id.clone(),
                    wall,
                },
            ));
        }
        self.commit_battle(inner, Changes::default(), &records, None)
    }
}

/// Проверить правила от мастера.
fn check_rule(mut rule: TrapRule) -> R<TrapRule> {
    if !(1..=30).contains(&rule.dc) {
        return Err("СЛ ловушки — от 1 до 30.".into());
    }
    rule.damage = rule.damage.trim().to_owned();
    if !rule.damage.is_empty() {
        Formula::parse(&rule.damage).map_err(|_| "Урон — формула костей, например 2d10.")?;
    }
    rule.damage_type = rule.damage_type.trim().chars().take(MAX_TYPE).collect();
    if rule.detect_dc.is_some_and(|dc| !(1..=30).contains(&dc)) {
        return Err("СЛ обнаружения — от 1 до 30.".into());
    }
    if rule.detect_radius > MAX_RADIUS {
        return Err("Радиус обнаружения — не больше 120 футов.".into());
    }
    Ok(rule)
}
