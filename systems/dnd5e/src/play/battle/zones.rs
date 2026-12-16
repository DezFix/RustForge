//! Зоны заклинаний с повторным действием (SRD 5.2.1): «Облако убийства»,
//! «Лунный луч», «Нашествие насекомых», «Огненное облако», «Духовные стражи»,
//! «Слякотный дождь», «Удушающее облако», «Чёрные щупальца», «Опутывание».
//!
//! Зона живёт в концентрации заклинателя. Существо проходит её спасбросок
//! не чаще раза за ход: отметка [`MARK`] снимается при каждой смене хода.
use super::*;
use crate::casting::{Zone, ZoneTrigger, zone};

/// Отметка «уже проходил спасбросок этой зоны в текущем ходу».
const MARK: &str = "zone-mark";

const IDS: [&str; 9] = [
    "cloudkill",
    "moonbeam",
    "insect-plague",
    "incendiary-cloud",
    "spirit-guardians",
    "sleet-storm",
    "stinking-cloud",
    "black-tentacles",
    "entangle",
];

#[derive(Clone)]
pub(super) struct Active {
    caster: String,
    spell: &'static str,
    area: PlacedArea,
    zone: Zone,
    circle: u8,
    until: u32,
}

/// Действующие зоны на сцене.
pub(super) fn active(w: &World, si: usize) -> Vec<Active> {
    w.scenes[si]
        .tokens
        .iter()
        .filter_map(|s| {
            let c = s.concentration.as_ref()?;
            let area = c.area.clone()?;
            let spell = IDS
                .into_iter()
                .find(|id| area_is(&area, id))
                .or_else(|| crate::magic::zone_spell(&area.label).map(|s| s.id.as_str()))?;
            Some(Active {
                caster: s.id.clone(),
                spell,
                zone: zone(spell)?,
                area,
                circle: c.level,
                until: c.until_round,
            })
        })
        .collect()
}

/// Зона не трогает это существо: «Опутывание» — заклинателя, «Духовные
/// стражи» — заклинателя и героев (по правилам он сам указывает, кого щадить).
fn spared(z: &Active, t: &Token) -> bool {
    t.id == z.caster || (z.spell == "spirit-guardians" && t.character.is_some())
}

fn label(condition: &str) -> &str {
    match condition {
        "prone" => "лежит",
        "poisoned" => "отравлен",
        "restrained" => "опутан",
        other => other,
    }
}

fn marked(t: &Token, z: &Active) -> bool {
    t.effects
        .iter()
        .any(|e| e.condition == MARK && e.source.as_deref() == Some(z.caster.as_str()))
}

pub(super) fn inside(w: &World, si: usize, area: &PlacedArea, t: &Token) -> bool {
    let grid = &w.scenes[si].scene.grid;
    let px = grid.size as f32 / grid.feet.max(1) as f32;
    // Область стоит на земле: выше её размера воздух чист.
    t.elevation <= area.feet && includes(area, px, center(grid, t))
}

/// Спасбросок одного существа от зоны: урон, состояние, отметка хода.
pub(super) fn resolve(
    w: &mut World,
    edits: &mut Changes,
    records: &mut Vec<ChatEntry>,
    pos: (usize, usize),
    z: &Active,
) -> R {
    let t = edits.token(w, pos).clone();
    if spared(z, &t) || marked(&t, z) || t.hp().is_none_or(|hp| hp.current == 0) {
        return Ok(());
    }
    let Some(caster) = w.token(&z.caster).cloned() else {
        return Ok(());
    };
    let Some(hero) = w.hero_on(&caster) else {
        return Ok(());
    };
    let Some(dc) = hero.derived.spellcasting.as_ref().map(|s| s.dc) else {
        return Ok(());
    };
    let level = hero.sheet.level;
    let Some(sp) = rules::spell(z.spell) else {
        return Ok(());
    };
    let round = w.combat.as_ref().map_or(1, |c| c.round);
    let (passed, roll) = save(w, &t, z.zone.save, dc)?;
    let mut damage = 0;
    if !z.zone.damage.is_empty()
        && let Some(formula) = crate::casting::spell_formula(sp, level, Some(z.circle))
    {
        let base = Formula::parse(&formula)?.roll(&mut w.rng).total.max(0) as u16;
        let n = match (passed, z.zone.half) {
            (false, _) => base,
            (true, true) => base / 2,
            (true, false) => 0,
        };
        damage = adjust_damage(w, &t, n, z.zone.damage);
    }
    let target = edits.token(w, pos);
    target.effects.push(TimedEffect {
        condition: MARK.into(),
        source: Some(z.caster.clone()),
        // Снимает отметку смена хода. Срок — с запасом: у последнего в раунде
        // новый раунд начинается раньше, чем обработан конец его хода.
        until_round: round.saturating_add(2),
        drops_temp_hp: false,
        spell: None,
        circle: 0,
    });
    let mut outcome = vec![if passed { "успех" } else { "провал" }.to_owned()];
    if !passed && let Some(condition) = z.zone.condition {
        if condition == "prone" {
            if !target.conditions.iter().any(|c| c == "prone") {
                target.conditions.push("prone".into());
            }
        } else if !target
            .effects
            .iter()
            .any(|e| e.condition == condition && e.source.as_deref() == Some(&z.caster))
        {
            target.effects.push(TimedEffect {
                condition: condition.into(),
                source: Some(z.caster.clone()),
                until_round: if z.zone.lasting { z.until } else { round },
                drops_temp_hp: false,
                spell: None,
                circle: 0,
            });
        }
        outcome.push(label(condition).to_owned());
    }
    if !passed && z.zone.breaks_focus && target.concentration.is_some() {
        edits.break_concentration(w, pos);
        outcome.push("концентрация потеряна".into());
    }
    if damage > 0 {
        outcome.push(format!("{damage} урона"));
    }
    let audience = if w.player_sees(&t.id) {
        Audience::Public
    } else {
        Audience::Master
    };
    records.push(entry(
        w,
        MASTER_ID,
        audience,
        ChatBody::Text {
            text: format!(
                "{} · {} · спасбросок {} против СЛ {dc} · {}",
                t.name,
                sp.name,
                roll.map_or_else(|| "автопровал".into(), |r| r.to_string()),
                outcome.join(" · ")
            ),
        },
        records.len() as u32,
    ));
    if damage > 0 {
        let mut notes = vec![];
        edits.apply_hp(w, pos, HpChange::Damage(damage), false, &mut notes)?;
        for mut note in notes {
            note.id = w.next_chat.saturating_add(records.len() as u32);
            records.push(note);
        }
    }
    Ok(())
}

/// Существо в начале или конце хода внутри зон.
pub(super) fn on_turn(
    w: &mut World,
    edits: &mut Changes,
    records: &mut Vec<ChatEntry>,
    id: &str,
    trigger: ZoneTrigger,
) -> R {
    let Some(pos) = w.find_token(id) else {
        return Ok(());
    };
    for z in active(w, pos.0) {
        let t = edits.token(w, pos).clone();
        if z.zone.fires(trigger) && inside(w, pos.0, &z.area, &t) {
            resolve(w, edits, records, pos, &z)?;
        }
    }
    Ok(())
}

/// Смена хода: «Удушающее облако» отпускает в конце хода, отметки «раз за
/// ход» снимаются, облака дрейфуют в начале хода заклинателя.
pub(super) fn turn_changed(
    w: &mut World,
    edits: &mut Changes,
    records: &mut Vec<ChatEntry>,
    ended: Option<&str>,
    started: Option<&str>,
) -> R {
    if let Some(id) = ended {
        on_turn(w, edits, records, id, ZoneTrigger::End)?;
        if let Some(pos) = w.find_token(id) {
            let zones = active(w, pos.0);
            let t = edits.token(w, pos);
            // «Отравленный до конца текущего хода» от «Удушающего облака».
            t.effects.retain(|e| {
                e.condition != "poisoned"
                    || !zones.iter().any(|z| {
                        z.spell == "stinking-cloud" && e.source.as_deref() == Some(&z.caster)
                    })
            });
        }
    }
    for si in 0..w.scenes.len() {
        for ti in 0..w.scenes[si].tokens.len() {
            let has_mark = edits
                .tokens
                .get(&(si, ti))
                .unwrap_or(&w.scenes[si].tokens[ti])
                .effects
                .iter()
                .any(|e| e.condition == MARK);
            if has_mark {
                edits
                    .token(w, (si, ti))
                    .effects
                    .retain(|e| e.condition != MARK);
            }
        }
    }
    if let Some(id) = started {
        drift(w, edits, records, id)?;
        on_turn(w, edits, records, id, ZoneTrigger::Start)?;
    }
    Ok(())
}

/// «Облако убийства» и «Огненное облако» смещаются на 10 фт от заклинателя.
fn drift(w: &mut World, edits: &mut Changes, records: &mut Vec<ChatEntry>, caster: &str) -> R {
    let Some(pos) = w.find_token(caster) else {
        return Ok(());
    };
    let Some(z) = active(w, pos.0)
        .into_iter()
        .find(|z| z.caster == caster && z.zone.drifts)
    else {
        return Ok(());
    };
    let grid = w.scenes[pos.0].scene.grid.clone();
    let from = center(&grid, &w.scenes[pos.0].tokens[pos.1]);
    let (dx, dy) = (z.area.x - from.0, z.area.y - from.1);
    let len = dx.hypot(dy);
    let step = grid.size as f32 * 10.0 / grid.feet.max(1) as f32;
    let (ux, uy) = if len > 0.01 {
        (dx / len, dy / len)
    } else {
        (1.0, 0.0)
    };
    let mut moved = z.area.clone();
    moved.x += ux * step;
    moved.y += uy * step;
    moved.tx += ux * step;
    moved.ty += uy * step;
    if let Some(c) = edits.token(w, pos).concentration.as_mut() {
        c.area = Some(moved.clone());
    }
    // «Огненное облако»: спасбросок, когда сфера входит в пространство существа.
    if z.spell == "incendiary-cloud" {
        let z = Active { area: moved, ..z };
        enter_all(w, edits, records, &z, Some(&z.area))?;
    }
    Ok(())
}

/// Зона появилась или сдвинулась: спасбросок всех, кого она накрыла впервые.
fn enter_all(
    w: &mut World,
    edits: &mut Changes,
    records: &mut Vec<ChatEntry>,
    z: &Active,
    area: Option<&PlacedArea>,
) -> R {
    let Some((si, _)) = w.find_token(&z.caster) else {
        return Ok(());
    };
    let area = area.unwrap_or(&z.area).clone();
    for ti in 0..w.scenes[si].tokens.len() {
        let t = w.scenes[si].tokens[ti].clone();
        if inside(w, si, &area, &t) {
            resolve(w, edits, records, (si, ti), z)?;
        }
    }
    Ok(())
}

/// Движение токена: вход в зоны и эманация «Духовных стражей» вслед за
/// заклинателем.
/// Эманации-баффы, которые идут вместе с заклинателем, как свет: (id
/// заклинания, радиус в футах). Эффект получают герои в радиусе (по SRD —
/// существа на выбор заклинателя), вышедшие из него — теряют.
const AURAS: [(&str, i32); 1] = [("holy-aura", 30)];

/// Пересчитать, кто сейчас внутри аур-баффов на сцене `si`.
pub(super) fn auras(w: &World, edits: &mut Changes, si: usize) {
    let now = |edits: &Changes, ti: usize| {
        edits
            .tokens
            .get(&(si, ti))
            .cloned()
            .unwrap_or_else(|| w.scenes[si].tokens[ti].clone())
    };
    let count = w.scenes[si].tokens.len();
    for (spell, feet) in AURAS {
        let Some(sp) = crate::rules::spell(spell) else {
            continue;
        };
        let casters: Vec<Token> = (0..count)
            .map(|ti| now(edits, ti))
            .filter(|t| t.concentration.as_ref().is_some_and(|c| c.spell == sp.name))
            .collect();
        let cell = w.scenes[si].scene.grid.feet.max(1) as i32;
        for ti in 0..count {
            let t = now(edits, ti);
            let gap = |a: i32, a_size: i32, b: i32, b_size: i32| {
                (b - (a + a_size - 1)).max(a - (b + b_size - 1)).max(0)
            };
            let near = |c: &Token| {
                c.id == t.id
                    || gap(c.col, i32::from(c.size), t.col, i32::from(t.size)).max(gap(
                        c.row,
                        i32::from(c.size),
                        t.row,
                        i32::from(t.size),
                    )) * cell
                        <= feet
            };
            // Свои — те же, что у заклинателя: герои для героя, прочие для прочих.
            let ally = |c: &Token| c.id == t.id || t.character.is_some() == c.character.is_some();
            let wanted: Option<&Token> = casters.iter().find(|c| ally(c) && near(c));
            let has = |src: &str| {
                t.effects
                    .iter()
                    .any(|e| e.condition == spell && e.source.as_deref() == Some(src))
            };
            match wanted {
                Some(c) if has(&c.id) => {}
                Some(c) => {
                    let until = c.concentration.as_ref().map_or(0, |f| f.until_round);
                    let tok = edits.token(w, (si, ti));
                    tok.effects.retain(|e| e.condition != spell);
                    tok.effects.push(TimedEffect {
                        condition: spell.into(),
                        until_round: until,
                        source: Some(c.id.clone()),
                        drops_temp_hp: false,
                        spell: Some(spell.into()),
                        circle: 0,
                    });
                }
                None if t.effects.iter().any(|e| e.condition == spell) => {
                    edits
                        .token(w, (si, ti))
                        .effects
                        .retain(|e| e.condition != spell);
                }
                None => {}
            }
        }
    }
}

pub(super) fn moved(
    w: &mut World,
    edits: &mut Changes,
    records: &mut Vec<ChatEntry>,
    id: &str,
    route: &[[i32; 2]],
) -> R {
    let Some(pos) = w.find_token(id) else {
        return Ok(());
    };
    let grid = w.scenes[pos.0].scene.grid.clone();
    let px = grid.size as f32 / grid.feet.max(1) as f32;
    let mover = w.scenes[pos.0].tokens[pos.1].clone();
    // Эманация движется с заклинателем и накрывает новых существ.
    if let Some(z) = active(w, pos.0)
        .into_iter()
        .find(|z| z.caster == id && z.zone.aura)
    {
        let c = center(&grid, &mover);
        let old = z.area.clone();
        let mut area = z.area.clone();
        let (ox, oy) = (c.0 - area.x, c.1 - area.y);
        area.x += ox;
        area.y += oy;
        area.tx += ox;
        area.ty += oy;
        if let Some(focus) = edits.token(w, pos).concentration.as_mut() {
            focus.area = Some(area.clone());
        }
        let z = Active { area, ..z };
        for ti in 0..w.scenes[pos.0].tokens.len() {
            let t = w.scenes[pos.0].tokens[ti].clone();
            let point = center(&grid, &t);
            if includes(&z.area, px, point) && !includes(&old, px, point) {
                resolve(w, edits, records, (pos.0, ti), &z)?;
            }
        }
    }
    // Вход существа в зону.
    for z in active(w, pos.0) {
        if !z.zone.on_enter {
            continue;
        }
        let mut was_in = route
            .first()
            .is_some_and(|&[x, y]| includes(&z.area, px, cell_center(&grid, x, y, mover.size)));
        for &[x, y] in route.iter().skip(1) {
            let now = includes(&z.area, px, cell_center(&grid, x, y, mover.size));
            if now && !was_in {
                resolve(w, edits, records, pos, &z)?;
                break;
            }
            was_in = now;
        }
    }
    auras(w, edits, pos.0);
    Ok(())
}
