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

/// Несёт ли заклинатель область с собой: эманация двигается вместе с ним.
pub(crate) fn carries_area(w: &World, pos: (usize, usize)) -> bool {
    let id = &w.scenes[pos.0].tokens[pos.1].id;
    active(w, pos.0)
        .iter()
        .any(|z| z.caster == *id && z.zone.aura)
}

/// Зона не трогает это существо: «Опутывание» — заклинателя, «Духовные
/// стражи» — заклинателя и сторону игроков: героев, их спутников и призванных
/// существ (по правилам он сам указывает, кого щадить).
fn spared(z: &Active, t: &Token) -> bool {
    t.id == z.caster || (z.spell == "spirit-guardians" && ability::players_side(t))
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
    if hero.derived.spellcasting.is_none() {
        return Ok(());
    }
    let dc = class::spells::dc(&caster, &hero, z.spell);
    let level = hero.sheet.level;
    let Some(sp) = rules::spell(z.spell) else {
        return Ok(());
    };
    let round = w.combat.as_ref().map_or(1, |c| c.round);
    let (passed, roll) = gear::spell_save(w, &t, z.zone.save, dc)?;
    let mut damage = 0;
    if !z.zone.damage.is_empty()
        && let Some(formula) = crate::casting::spell_formula(sp, level, Some(z.circle))
    {
        let base = Formula::parse(&formula)?.roll(&mut w.rng).total.max(0) as u16;
        let n = class::save::halved(w, &t, z.zone.save, passed, z.zone.half, base);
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
    let grid = w.scenes[pos.0].scene.grid.clone();
    for a in emanations(w, pos.0) {
        let due = match trigger {
            ZoneTrigger::Start => a.when.start,
            ZoneTrigger::End => a.when.end,
        };
        let t = w.scenes[pos.0].tokens[pos.1].clone();
        if due && a.minds(w, &t) && a.covers(&grid, center(&grid, &a.caster), &t, center(&grid, &t))
        {
            touch(w, edits, records, pos, &a)?;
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

/// Горящая аура: рецепт заклинания и круг вокруг заклинателя.
struct Emanation {
    caster: Token,
    spell: &'static crate::srd::Spell,
    recipe: &'static crate::magic::Recipe,
    feet: u16,
    who: crate::magic::Aura,
    when: crate::magic::ZoneWhen,
}

impl Emanation {
    /// Аура, которую держит этот токен. Своя версия мастера может называться
    /// как заклинание SRD: берём ту, что герой знает.
    fn of(w: &World, t: &Token) -> Option<Self> {
        let named = crate::magic::auras_named(&t.concentration.as_ref()?.spell);
        let hero = w.hero_on(t);
        let known = named
            .iter()
            .find(|(s, _)| hero.as_ref().is_some_and(|h| known_spell(h, &s.id)));
        let &(spell, recipe) = known.or(named.first())?;
        let (area, who) = recipe.aura()?;
        Some(Self {
            caster: t.clone(),
            spell,
            recipe,
            feet: area.feet,
            who,
            when: area.zone.unwrap_or_default(),
        })
    }

    /// Круг с центром в `(x, y)`. Эманация считается от краёв пространства
    /// заклинателя, поэтому он шире радиуса из правил на половину существа.
    fn area(&self, grid: &rustforge_protocol::Grid, (x, y): (f32, f32)) -> PlacedArea {
        PlacedArea {
            shape: rustforge_protocol::wiki::AreaShape::Sphere,
            feet: self.feet + (u16::from(self.caster.size.max(1)) * grid.feet as u16).div_ceil(2),
            label: format!("{} · {} фт", self.spell.name, self.feet),
            x,
            y,
            tx: x,
            ty: y,
            more: None,
            follow: None,
        }
    }

    /// Действует ли аура на это существо, если оно внутри.
    fn minds(&self, w: &World, t: &Token) -> bool {
        use crate::magic::AuraWho;
        let friend = super::ability::players_side(&self.caster) == super::ability::players_side(t);
        let chosen = if t.id == self.caster.id {
            self.who.caster
        } else {
            match self.who.who {
                AuraWho::All => true,
                AuraWho::Allies => friend,
                AuraWho::Enemies => !friend,
            }
        };
        chosen && crate::creature::affects(&self.spell.id, kinds::creature_type(w, t))
    }

    /// Стоит ли существо с центром `at` в круге вокруг точки `from`.
    fn covers(
        &self,
        grid: &rustforge_protocol::Grid,
        from: (f32, f32),
        t: &Token,
        at: (f32, f32),
    ) -> bool {
        let px = grid.size as f32 / grid.feet.max(1) as f32;
        t.id == self.caster.id
            || (self.caster.elevation.abs_diff(t.elevation) <= self.feet
                && includes(&self.area(grid, from), px, at))
    }
}

/// Пересчитать ауры на сцене `si`: круг на карте вокруг заклинателя и бафф
/// на тех, кто сейчас внутри. Вышедшие его теряют.
pub(super) fn auras(w: &World, edits: &mut Changes, si: usize) {
    let now = |edits: &Changes, ti: usize| {
        edits
            .tokens
            .get(&(si, ti))
            .cloned()
            .unwrap_or_else(|| w.scenes[si].tokens[ti].clone())
    };
    let grid = &w.scenes[si].scene.grid;
    let count = w.scenes[si].tokens.len();
    let mut burning = Vec::new();
    for ti in 0..count {
        let t = now(edits, ti);
        let Some(a) = Emanation::of(w, &t) else {
            continue;
        };
        let area = a.area(grid, center(grid, &t));
        if t.concentration.as_ref().and_then(|c| c.area.as_ref()) != Some(&area)
            && let Some(c) = edits.token(w, (si, ti)).concentration.as_mut()
        {
            c.area = Some(area);
        }
        // Ауре без баффа отметка нужна, только если она поднимает упавших.
        if a.recipe.constant() || a.recipe.raises() {
            burning.push(a);
        }
    }
    for ti in 0..count {
        let t = now(edits, ti);
        // Одинаковые ауры двух заклинателей не складываются.
        let mut inside: Vec<&Emanation> = Vec::new();
        for a in &burning {
            let from = center(grid, &a.caster);
            if !a.minds(w, &t) || !a.covers(grid, from, &t, center(grid, &t)) {
                continue;
            }
            let held = |x: &Emanation| {
                t.effects
                    .iter()
                    .any(|e| e.condition == x.spell.id && e.source.as_deref() == Some(&x.caster.id))
            };
            match inside.iter_mut().find(|x| x.spell.id == a.spell.id) {
                Some(x) if !held(x) && held(a) => *x = a,
                Some(_) => {}
                None => inside.push(a),
            }
        }
        let fits = |e: &TimedEffect| {
            inside
                .iter()
                .any(|a| e.condition == a.spell.id && e.source.as_deref() == Some(&a.caster.id))
        };
        // Баффы со спасброском накладывает сама аура: их не трогаем.
        let stale = |e: &TimedEffect| {
            !fits(e) && crate::magic::aura(&e.condition).is_some_and(|r| r.constant() || r.raises())
        };
        if t.effects.iter().any(stale) {
            edits.token(w, (si, ti)).effects.retain(|e| !stale(e));
        }
        for a in &inside {
            let id = &a.spell.id;
            let held =
                |e: &TimedEffect| e.condition == *id && e.source.as_deref() == Some(&a.caster.id);
            if t.effects.iter().any(held) {
                continue;
            }
            edits.token(w, (si, ti)).effects.push(TimedEffect {
                condition: id.clone(),
                until_round: a.caster.concentration.as_ref().map_or(0, |f| f.until_round),
                source: Some(a.caster.id.clone()),
                drops_temp_hp: false,
                spell: Some(id.clone()),
                circle: 0,
            });
        }
    }
}

/// Аура лечит упавшего в начале его хода («Аура жизни»).
pub(crate) fn revives(t: &Token) -> bool {
    t.health.as_deref() != Some("Мёртв")
        && t.hp().is_some_and(|hp| hp.max > 0 && hp.current == 0)
        && t.effects
            .iter()
            .any(|e| crate::magic::aura(&e.condition).is_some_and(|r| r.raises()))
}

/// Аура действует на существо по своему поводу — не чаще раза за ход.
fn touch(
    w: &mut World,
    edits: &mut Changes,
    records: &mut Vec<ChatEntry>,
    pos: (usize, usize),
    a: &Emanation,
) -> R {
    use crate::magic::{Check, Effect};
    let t = edits
        .tokens
        .get(&pos)
        .unwrap_or(&w.scenes[pos.0].tokens[pos.1])
        .clone();
    let Some(hp) = t.hp() else { return Ok(()) };
    let spent = t
        .effects
        .iter()
        .any(|e| e.condition == MARK && e.source.as_deref() == Some(&a.caster.id));
    if spent || t.health.as_deref() == Some("Мёртв") {
        return Ok(());
    }
    let due = a.recipe.effects.iter().any(|e| match e {
        Effect::Heal { downed: true, .. } => hp.current == 0,
        Effect::Heal { .. } => hp.current < hp.max,
        Effect::Buff(_) => hp.current > 0 && a.recipe.check != Check::None,
        _ => hp.current > 0,
    });
    if !due {
        return Ok(());
    }
    let Some(hero) = w.hero_on(&a.caster) else {
        return Ok(());
    };
    let Some(stats) = hero.system.stats(&a.spell.id) else {
        return Ok(());
    };
    let round = w.combat.as_ref().map_or(1, |c| c.round);
    edits.token(w, pos).effects.push(TimedEffect {
        condition: MARK.into(),
        source: Some(a.caster.id.clone()),
        until_round: round.saturating_add(2),
        drops_temp_hp: false,
        spell: None,
        circle: 0,
    });
    let cast = recipe::Cast {
        caster: &a.caster,
        spell: a.spell,
        recipe: a.recipe,
        dc: stats.dc,
        modifier: i32::from(hero.derived.mods[stats.ability.index()]),
        level: hero.sheet.level,
        circle: a
            .caster
            .concentration
            .as_ref()
            .map_or(a.spell.level, |c| c.level),
        round,
        variant: None,
        aura: true,
        critical: false,
        rolls: &Default::default(),
    };
    let mut notes = vec![];
    let line = recipe::apply(w, edits, &mut notes, pos, &t, &cast)?;
    let audience = if w.player_sees(&t.id) {
        Audience::Public
    } else {
        Audience::Master
    };
    let text = format!("{} · {} · {line}", t.name, a.spell.name);
    records.push(entry(
        w,
        MASTER_ID,
        audience,
        ChatBody::Text { text },
        records.len() as u32,
    ));
    for mut note in notes {
        note.id = w.next_chat.saturating_add(records.len() as u32);
        records.push(note);
    }
    Ok(())
}

/// Ауры сцены, зажжённые сейчас.
fn emanations(w: &World, si: usize) -> Vec<Emanation> {
    w.scenes[si]
        .tokens
        .iter()
        .filter_map(|t| Emanation::of(w, t))
        .collect()
}

/// Существо вошло в ауру или аура накрыла его на ходу заклинателя.
fn enter_auras(
    w: &mut World,
    edits: &mut Changes,
    records: &mut Vec<ChatEntry>,
    pos: (usize, usize),
    route: &[[i32; 2]],
) -> R {
    let grid = w.scenes[pos.0].scene.grid.clone();
    let mover = w.scenes[pos.0].tokens[pos.1].clone();
    let steps: Vec<_> = route
        .iter()
        .map(|&[x, y]| cell_center(&grid, x, y, mover.size))
        .collect();
    for a in emanations(w, pos.0) {
        if !a.when.enter {
            continue;
        }
        let own = a.caster.id == mover.id;
        for ti in 0..w.scenes[pos.0].tokens.len() {
            let t = w.scenes[pos.0].tokens[ti].clone();
            if t.id == a.caster.id || (!own && ti != pos.1) || !a.minds(w, &t) {
                continue;
            }
            let still = center(&grid, if own { &t } else { &a.caster });
            let within = |&step: &(f32, f32)| {
                let (from, at) = if own { (step, still) } else { (still, step) };
                a.covers(&grid, from, &t, at)
            };
            if steps.windows(2).any(|s| !within(&s[0]) && within(&s[1])) {
                touch(w, edits, records, (pos.0, ti), &a)?;
            }
        }
    }
    Ok(())
}

/// Движение токена: вход в зоны и эманация «Духовных стражей» вслед за
/// заклинателем.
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
    enter_auras(w, edits, records, pos, route)?;
    auras(w, edits, pos.0);
    Ok(())
}
