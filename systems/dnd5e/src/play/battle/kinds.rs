//! Тип существа в бою: кого касаются заклинания, «Изгнание нежити»,
//! магическое оружие против драконов, великанов и нежити.
use super::*;
use crate::creature::{CreatureType, OTHERWORLDLY, SaveTwist, affects, save_twist, wary_in_combat};
use crate::summons::{SUMMON, Summon};

/// Метка «Изгнания нежити» в эффектах токена.
const TURNED: &str = "turn-undead";
/// Ресурс «Проведение божественной силы» жреца.
const CHANNEL: &str = "channel-divinity";

/// Тип существа на токене. Облик зверя и «Превращение» его не меняют.
/// `None` — мастер поставил пустой токен без существа и листа.
pub(super) fn creature_type(w: &World, t: &Token) -> Option<CreatureType> {
    if t.character.is_some() {
        // Все виды героев SRD 5.2.1 — гуманоиды.
        return Some(CreatureType::Humanoid);
    }
    if t.system
        .get::<Summon>(SUMMON)
        .is_some_and(|s| matches!(s.spell.as_str(), "find-familiar" | "find-steed"))
    {
        // Дух в облике животного, а не зверь.
        return Some(CreatureType::Fey);
    }
    let npc = w.npc(t);
    if let Some(kind) = npc.as_ref().and_then(|n| n.creature) {
        return Some(kind);
    }
    let stat = crate::content::monsters()
        .iter()
        .find(|m| t.stat.as_deref() == Some(&m.id));
    match stat {
        Some(m) => CreatureType::parse(&m.kind),
        None => npc.map(|_| CreatureType::Humanoid),
    }
}

/// Спасбросок от заклинания с учётом типа цели и боя с заклинателем.
pub(super) fn spell_save(
    w: &mut World,
    caster: &Token,
    t: &Token,
    ability: Ability,
    dc: u8,
    spell: &str,
) -> R<(bool, Option<i32>)> {
    let twist = save_twist(spell, creature_type(w, t));
    match twist {
        SaveTwist::Fails => return resist::verdict(w, t, ability, dc, (false, None)),
        SaveTwist::Succeeds => return Ok((true, None)),
        SaveTwist::Normal | SaveTwist::Disadvantage => {}
    }
    let wary = wary_in_combat(spell)
        && w.combat
            .as_ref()
            .is_some_and(|c| c.in_order(&caster.id) && c.in_order(&t.id));
    let states = crate::magic::recipe(spell)
        .into_iter()
        .flat_map(|r| &r.effects)
        .filter_map(|e| match e {
            crate::magic::Effect::Condition { id, .. } => class::save::state(id),
            _ => None,
        });
    let magic = (!crate::own::is(spell)).then_some(gear::MAGIC);
    let states: Vec<&str> = states.chain(magic).collect();
    let _against = class::save::against(&states);
    let _by = class::save::by(creature_type(w, caster));
    save_with(w, t, ability, dc, wary, twist == SaveTwist::Disadvantage)
}

/// Результат спасброска для чата: число или «автопровал».
pub(super) fn rolled(passed: bool, roll: Option<i32>) -> String {
    match roll {
        Some(n) => n.to_string(),
        None if passed => "автоуспех".into(),
        None => "автопровал".into(),
    }
}

/// Действует ли заклинание на цель. Если нет — мастеру уходит причина, а
/// игроки видят лишь, что цель устояла (SRD 5.2.1, неподходящие цели).
pub(super) fn reaches(
    w: &World,
    notes: &mut Vec<ChatEntry>,
    t: &Token,
    sp: &crate::srd::Spell,
) -> bool {
    let kind = creature_type(w, t);
    if affects(&sp.id, kind) {
        return true;
    }
    let text = format!(
        "«{}» не действует на цель {}: {}.",
        sp.name,
        t.name,
        kind.map_or("", CreatureType::title).to_lowercase()
    );
    notes.push(note(w, Audience::Master, text, notes.len()));
    false
}

pub(super) fn note(w: &World, audience: Audience, text: String, offset: usize) -> ChatEntry {
    entry(
        w,
        MASTER_ID,
        audience,
        ChatBody::Text { text },
        offset as u32,
    )
}

/// «Защита от добра и зла»: это состояние от этого существа не наложить.
pub(super) fn warded_from(w: &World, from: &Token, to: &Token, condition: &str) -> bool {
    let Some(kind) = creature_type(w, from) else {
        return false;
    };
    buffs(to).any(|m| m.against.contains(&kind) && m.immune.iter().any(|c| c == condition))
}

/// Иммунитет существа бестиария к состоянию.
pub(super) fn immune(t: &Token, condition: &str) -> bool {
    monster(t).is_some_and(|m| crate::abilities::immune_to(m, condition))
}

/// Места всех токенов мира.
pub(super) fn everyone(w: &World) -> Vec<(usize, usize)> {
    let scenes = w.scenes.iter().enumerate();
    scenes
        .flat_map(|(si, sd)| (0..sd.tokens.len()).map(move |ti| (si, ti)))
        .collect()
}

/// То же с умениями: бездумная ярость, ауры паладина, защита природы.
pub(crate) fn immune_now(w: &World, t: &Token, condition: &str) -> bool {
    immune(t, condition)
        || class::save::shielded(w, t, condition)
        || gear::of(w, t).is_some_and(|g| g.conditions.iter().any(|c| c == condition))
}

/// Мгновенная смерть.
pub(super) fn slay(w: &World, edits: &mut Changes, pos: (usize, usize)) {
    edits.break_concentration(w, pos);
    let token = edits.token(w, pos).clone();
    let index = token.character.as_deref().and_then(|id| w.hero_index(id));
    if let Some(i) = index {
        let mut hero = edits
            .heroes
            .get(&i)
            .map_or_else(|| w.hero(i), super::super::parse_hero);
        hero.sheet.hp.current = Some(0);
        hero.sheet.hp.death_failures = 3;
        hero.sheet.hp.death_successes = 0;
        hero.derived = hero::derive(&hero.sheet);
        edits.stage_hero(w, i, hero, false);
    } else {
        let t = edits.token(w, pos);
        if let Some(hp) = t.hp() {
            t.set_hp(Some(TokenHp { current: 0, ..hp }));
        }
        t.health = Some("Мёртв".into());
    }
}

/// «Божественное слово»: эффект зависит от хитов, а пришельцы с других
/// планов отправляются домой.
pub(super) fn divine_word(
    w: &World,
    edits: &mut Changes,
    notes: &mut Vec<ChatEntry>,
    pos: (usize, usize),
    caster: &Token,
    t: &Token,
    round: u32,
) -> String {
    use CreatureType::{Celestial, Elemental, Fey, Fiend};
    let hp = t.hp().map_or(u16::MAX, |hp| hp.current);
    let (conditions, rounds): (&[&str], u32) = match hp {
        21..=30 => (&["blinded", "deafened", "stunned"], 600),
        31..=40 => (&["blinded", "deafened"], 100),
        41..=50 => (&["deafened"], 10),
        _ => (&[], 0),
    };
    let mut parts = Vec::new();
    if hp <= 20 {
        slay(w, edits, pos);
        parts.push("смерть".to_owned());
    } else if conditions.contains(&"stunned") {
        edits.break_concentration(w, pos);
    }
    for c in conditions {
        edits.token(w, pos).effects.push(TimedEffect {
            condition: (*c).into(),
            source: Some(caster.id.clone()),
            until_round: round.saturating_add(rounds),
            drops_temp_hp: false,
            spell: Some("divine-word".into()),
            circle: 0,
        });
        parts.push(crate::magic::condition_title(c));
    }
    let outsider = matches!(
        creature_type(w, t),
        Some(Celestial | Elemental | Fey | Fiend)
    );
    if hp > 20 && outsider {
        edits.break_concentration(w, pos);
        edits.token(w, pos).hidden = true;
        parts.push("возвращается на родной план".into());
        let text = format!(
            "{} отправляется на родной план на 24 часа. Токен скрыт от игроков.",
            t.name
        );
        notes.push(note(w, Audience::Master, text, notes.len()));
    }
    if parts.is_empty() {
        parts.push("без эффекта".into());
    }
    parts.join(", ")
}

/// Последнее попадание источника по цели: «Божественная кара» творится сразу
/// после него. Возвращает, было ли оно критическим.
pub(super) fn last_hit(w: &World, source: &str, target: &str) -> Option<bool> {
    let outcome = w.chat.iter().rev().find_map(|e| match &e.body {
        ChatBody::Strike { outcome } if outcome.source == source => Some(outcome),
        _ => None,
    })?;
    (outcome.hit && outcome.target == target).then_some(outcome.critical)
}

/// «Обнаружение добра и зла»: где рядом такие существа. Вид не называется —
/// заклинание даёт только место.
pub(super) fn sense(w: &World, si: usize, caster: &Token, name: &str, feet: u16) -> String {
    let grid = &w.scenes[si].scene.grid;
    let from = center(grid, caster);
    let found: Vec<String> = w.scenes[si]
        .tokens
        .iter()
        .filter(|t| t.id != caster.id && within(grid, caster, t, feet))
        .filter(|t| creature_type(w, t).is_some_and(|k| OTHERWORLDLY.contains(&k)))
        .map(|t| {
            let at = center(grid, t);
            let cells = (at.0 - from.0).abs().max((at.1 - from.1).abs()) / grid.size as f32;
            let who = if w.player_sees(&t.id) {
                t.name.as_str()
            } else {
                "кто-то невидимый вам"
            };
            format!(
                "{who} — {} фт {}",
                (cells * grid.feet as f32).round(),
                side(at.0 - from.0, at.1 - from.1)
            )
        })
        .collect();
    if found.is_empty() {
        format!("«{name}»: в {feet} фт таких существ нет.")
    } else {
        format!("«{name}»: {}.", found.join("; "))
    }
}

fn side(dx: f32, dy: f32) -> &'static str {
    const SIDES: [&str; 8] = [
        "на восток",
        "на юго-восток",
        "на юг",
        "на юго-запад",
        "на запад",
        "на северо-запад",
        "на север",
        "на северо-восток",
    ];
    let turn = dy.atan2(dx) / std::f32::consts::FRAC_PI_4;
    SIDES[(turn.round() as i32).rem_euclid(8) as usize]
}

/// Урон магического оружия сверх обычного: формула и вид.
pub(super) fn arm_damage(
    arm: &crate::arms::Arm,
    foe: Option<CreatureType>,
    natural: u32,
    ranged: bool,
    weapon_kind: &str,
) -> Vec<(String, String)> {
    use CreatureType::{Construct, Giant, Undead};
    let mut out = Vec::new();
    if let Some((dice, kind)) = arm.extra {
        let kind = if kind.is_empty() { weapon_kind } else { kind };
        out.push((dice.to_owned(), kind.to_owned()));
    }
    if let Some(b) = arm
        .bane
        .filter(|b| foe.is_some_and(|k| b.kinds.contains(&k)))
    {
        let kind = if b.kind.is_empty() {
            weapon_kind
        } else {
            b.kind
        };
        out.push((b.dice.to_owned(), kind.to_owned()));
    }
    match arm.id {
        "dwarven-thrower" if ranged => {
            let dice = if foe == Some(Giant) { "2d8" } else { "1d8" };
            out.push((dice.into(), "силов".into()));
        }
        "mace-of-smiting" if natural == 20 => {
            let n = if foe == Some(Construct) { "14" } else { "7" };
            out.push((n.into(), "дробящ".into()));
        }
        // Кубов в этой прибавке нет: критическое попадание её не удваивает.
        "sword-of-sharpness" if natural == 20 => {
            out.push(("14".into(), "рубящ".into()));
        }
        "sword-of-life-stealing" if natural == 20 && !matches!(foe, Some(Construct | Undead)) => {
            out.push(("15".into(), "некрот".into()));
        }
        _ => {}
    }
    out
}

/// Что делает магическое оружие после нанесённого урона.
#[allow(clippy::too_many_arguments)]
pub(super) fn arm_after(
    w: &mut World,
    edits: &mut Changes,
    reports: &mut Vec<ChatEntry>,
    arm: &crate::arms::Arm,
    caster: &Token,
    t: &Token,
    natural: u32,
    audience: &Audience,
) -> R {
    use CreatureType::{Construct, Fiend, Giant, Undead};
    let Some(pos) = w.find_token(&t.id) else {
        return Ok(());
    };
    let foe = creature_type(w, t);
    let left = edits.token(w, pos).hp().map_or(0, |hp| hp.current);
    let weak = (1..=25).contains(&left);
    let text = match arm.id {
        "mace-of-disruption" if weak && matches!(foe, Some(Fiend | Undead)) => {
            let (ok, roll) = save(w, t, Ability::Wis, 15)?;
            if ok {
                edits.token(w, pos).effects.push(TimedEffect {
                    condition: "frightened".into(),
                    source: Some(caster.id.clone()),
                    until_round: terms::next_turn_round(w, &caster.id),
                    drops_temp_hp: false,
                    spell: Some(terms::SOURCE_END.into()),
                    circle: 0,
                });
            } else {
                slay(w, edits, pos);
            }
            format!(
                "{} · «Булава разрушения»: спасбросок {} против СЛ 15 · {}",
                t.name,
                rolled(ok, roll),
                if ok {
                    "Испуганный"
                } else {
                    "уничтожен"
                }
            )
        }
        "mace-of-smiting" if natural == 20 && weak && foe == Some(Construct) => {
            slay(w, edits, pos);
            format!("{} · «Булава крушения» уничтожает конструкта", t.name)
        }
        "giant-slayer" if left > 0 && foe == Some(Giant) => {
            let (ok, roll) = save(w, t, Ability::Str, 15)?;
            let target = edits.token(w, pos);
            if !ok && !target.conditions.iter().any(|c| c == "prone") {
                target.conditions.push("prone".into());
            }
            format!(
                "{} · «Убийца великанов»: спасбросок {} против СЛ 15 · {}",
                t.name,
                rolled(ok, roll),
                if ok { "устоял" } else { "Лежащий" }
            )
        }
        _ => return Ok(()),
    };
    reports.push(note(w, audience.clone(), text, reports.len()));
    Ok(())
}

/// «Аура святости»: исчадие или нежить, попавшие в ближнем бою по
/// защищённому, могут ослепнуть.
pub(super) fn aura_blinds(
    w: &mut World,
    edits: &mut Changes,
    reports: &mut Vec<ChatEntry>,
    attacker: &Token,
    t: &Token,
    audience: &Audience,
) -> R {
    if !matches!(
        creature_type(w, attacker),
        Some(CreatureType::Fiend | CreatureType::Undead)
    ) {
        return Ok(());
    }
    let dc = t
        .effects
        .iter()
        .filter(|e| e.condition == "holy-aura")
        .filter_map(|e| w.token(e.source.as_deref()?))
        .filter_map(|c| w.hero_on(c))
        .find_map(|h| h.system.stats("holy-aura").map(|s| s.dc));
    let (Some(dc), Some(pos)) = (dc, w.find_token(&attacker.id)) else {
        return Ok(());
    };
    let (ok, roll) = gear::spell_save(w, attacker, Ability::Con, dc)?;
    if !ok {
        let round = w.combat.as_ref().map_or(1, |c| c.round);
        edits.token(w, pos).effects.push(TimedEffect {
            condition: "blinded".into(),
            source: None,
            until_round: round.saturating_add(2),
            drops_temp_hp: false,
            spell: Some("holy-aura".into()),
            circle: 0,
        });
    }
    let text = format!(
        "{} · «Аура святости»: спасбросок {} против СЛ {dc} · {}",
        attacker.name,
        rolled(ok, roll),
        if ok {
            "успех"
        } else {
            "Ослеплённый"
        }
    );
    reports.push(note(w, audience.clone(), text, reports.len()));
    Ok(())
}

/// Урон прерывает «Изгнание нежити», а от «Подчинения» даёт новый спасбросок.
pub(super) fn shaken_by_damage(
    w: &mut World,
    edits: &mut Changes,
    pos: (usize, usize),
    reports: &mut Vec<ChatEntry>,
) -> R {
    let t = edits.token(w, pos).clone();
    let shaken = |e: &TimedEffect| is_turned(e) || ability::till_hurt(e) || recipe::until_hurt(e);
    if t.effects.iter().any(shaken) {
        edits.token(w, pos).effects.retain(|e| !shaken(e));
    }
    laughed_off(w, edits, pos, reports)?;
    let grip = t.effects.iter().find(|e| {
        e.spell
            .as_deref()
            .is_some_and(|s| s.starts_with("dominate-"))
    });
    let Some(caster) = grip
        .and_then(|e| e.source.as_deref())
        .and_then(|id| w.token(id))
        .cloned()
    else {
        return Ok(());
    };
    let Some(dc) = w
        .hero_on(&caster)
        .and_then(|h| h.derived.spellcasting.as_ref().map(|s| s.dc))
    else {
        return Ok(());
    };
    let (ok, roll) = gear::spell_save(w, &t, Ability::Wis, dc)?;
    if ok && let Some(at) = w.find_token(&caster.id) {
        edits.break_concentration(w, at);
    }
    let audience = if w.player_sees(&t.id) {
        Audience::Public
    } else {
        Audience::Master
    };
    let text = format!(
        "{} · урон: спасбросок {} против СЛ {dc} · {}",
        t.name,
        rolled(ok, roll),
        if ok {
            "освобождается от подчинения"
        } else {
            "остаётся в подчинении"
        }
    );
    reports.push(note(w, audience, text, reports.len()));
    Ok(())
}

/// Урон даёт новый спасбросок с преимуществом («Безудержный смех»).
fn laughed_off(
    w: &mut World,
    edits: &mut Changes,
    pos: (usize, usize),
    reports: &mut Vec<ChatEntry>,
) -> R {
    let t = edits.token(w, pos).clone();
    let grip = t.effects.iter().find_map(|e| {
        let sp = rules::spell(e.spell.as_deref()?)?;
        let recipe = crate::magic::recipe(&sp.id).filter(|r| r.hurt_save)?;
        let crate::magic::Check::Save { ability, .. } = recipe.check else {
            return None;
        };
        Some((sp, ability.or(sp.save)?, e.source.clone()?))
    });
    let Some((sp, ability, source)) = grip else {
        return Ok(());
    };
    let Some(caster) = w.token(&source).cloned() else {
        return Ok(());
    };
    let Some(hero) = w.hero_on(&caster) else {
        return Ok(());
    };
    let dc = class::spells::dc(&caster, &hero, &sp.id);
    let _magic = class::save::also(gear::MAGIC);
    let (ok, roll) = save_with(w, &t, ability, dc, true, false)?;
    if ok {
        let target = edits.token(w, pos);
        target
            .effects
            .retain(|e| e.spell.as_deref() != Some(sp.id.as_str()));
    }
    let audience = if w.player_sees(&t.id) {
        Audience::Public
    } else {
        Audience::Master
    };
    let text = format!(
        "{} · «{}» после урона: спасбросок {} против СЛ {dc} · {}",
        t.name,
        sp.name,
        rolled(ok, roll),
        if ok {
            "освобождается"
        } else {
            "провал"
        }
    );
    reports.push(note(w, audience, text, reports.len()));
    Ok(())
}

fn is_turned(e: &TimedEffect) -> bool {
    e.spell.as_deref() == Some(TURNED)
}

/// Изгнание держится, пока изгоняющий жив и дееспособен.
pub(super) fn sweep_turned(w: &World, edits: &mut Changes) {
    const DOWN: [&str; 5] = [
        "incapacitated",
        "paralyzed",
        "petrified",
        "stunned",
        "unconscious",
    ];
    let fallen: Vec<String> = edits
        .tokens
        .values()
        .filter(|t| has_any(t, &DOWN) || t.hp().is_some_and(|hp| hp.max > 0 && hp.current == 0))
        .map(|t| t.id.clone())
        .collect();
    let lost =
        |e: &TimedEffect| is_turned(e) && e.source.as_ref().is_some_and(|id| fallen.contains(id));
    for (si, sd) in w.scenes.iter().enumerate() {
        for (ti, t) in sd.tokens.iter().enumerate() {
            let now = edits.tokens.get(&(si, ti)).unwrap_or(t);
            if now.effects.iter().any(lost) {
                edits.token(w, (si, ti)).effects.retain(|e| !lost(e));
            }
        }
    }
}

impl Ctx<'_> {
    /// «Изгнание нежити»: нежить в 30 фт спасается Мудростью, иначе минуту
    /// испугана и недееспособна; с 5-го уровня — ещё и урон излучением.
    pub(super) fn turn_undead(&self, actor: &str, source: &str) -> R {
        let mut w = self.lock();
        let (si, caster) = w.battle_source(actor, source)?;
        let index = caster
            .character
            .as_deref()
            .and_then(|id| w.hero_index(id))
            .ok_or("Нет героя.")?;
        let mut hero = w.hero(index);
        let left = hero
            .derived
            .resources
            .iter()
            .find(|r| r.id == CHANNEL)
            .map_or(0, |r| r.remaining);
        if left == 0 {
            return Err("«Проведение божественной силы» исчерпано: нужен отдых.".into());
        }
        let dc = (hero.derived.casters.iter())
            .find(|c| c.class == "cleric")
            .map(|c| c.dc)
            .ok_or("Не определена СЛ заклинаний.")?;
        let level = hero.sheet.class_level("cleric");
        let wisdom = hero.derived.mods[Ability::Wis.index()];
        let scene = &w.scenes[si];
        let active = w.watched(&scene.scene.id);
        let round = w
            .combat
            .as_ref()
            .filter(|_| w.fight_here(&scene.scene.id))
            .map_or(1, |c| c.round);
        let targets: Vec<(usize, Token)> = scene
            .tokens
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                within(&scene.scene.grid, &caster, t, 30)
                    // «На ваш выбор»: нежить своей стороны жрец не трогает.
                    && !ability::players_side(t)
                    && !t.hp().is_some_and(|hp| hp.max > 0 && hp.current == 0)
                    && creature_type(&w, t) == Some(CreatureType::Undead)
            })
            .map(|(ti, t)| (ti, t.clone()))
            .collect();

        let mut edits = Changes::default();
        *hero
            .sheet
            .resources_spent
            .entry(CHANNEL.into())
            .or_default() += 1;
        hero.derived = hero::derive(&hero.sheet);
        edits.stage_hero(&w, index, hero, false);
        spell_targets::reveal(&w, &mut edits, &caster);
        let sear = if level >= 5 {
            let dice = format!("{}d8", wisdom.max(1));
            Formula::parse(&dice)?.roll(&mut w.rng).total.max(0) as u16
        } else {
            0
        };
        let (mut open, mut secret) = (Vec::new(), Vec::new());
        let mut reports = Vec::new();
        for (ti, t) in &targets {
            let pos = (si, *ti);
            let _guard = class::save::against(&["frightened"]);
            let (ok, roll) = save(&mut w, t, Ability::Wis, dc)?;
            let mut parts = vec![format!(
                "{} {} против СЛ {dc}, {}",
                t.name,
                rolled(ok, roll),
                if ok { "успех" } else { "провал" }
            )];
            if !ok {
                let burn = adjust_damage(&w, t, sear, "излучен");
                if burn > 0 && t.hp().is_some_and(|hp| hp.max > 0) {
                    // Этот урон изгнание не прерывает: эффект ложится после.
                    edits.apply_hp(&mut w, pos, HpChange::Damage(burn), false, &mut reports)?;
                    parts.push(format!("{burn} урона"));
                }
                edits.break_concentration(&w, pos);
                for condition in ["frightened", "incapacitated"] {
                    if immune_now(&w, t, condition) {
                        continue;
                    }
                    let target = edits.token(&w, pos);
                    target
                        .effects
                        .retain(|e| !(is_turned(e) && e.condition == condition));
                    target.effects.push(TimedEffect {
                        condition: condition.into(),
                        source: Some(source.into()),
                        until_round: round.saturating_add(10),
                        drops_temp_hp: false,
                        spell: Some(TURNED.into()),
                        circle: 0,
                    });
                }
                parts.push("бежит прочь".into());
            }
            let line = parts.join(" · ");
            if active && w.player_sees(&t.id) {
                open.push(line);
            } else {
                secret.push(line);
            }
        }
        let audience = if active && w.player_sees(source) {
            Audience::Public
        } else {
            Audience::Master
        };
        let found = if open.is_empty() {
            "нежити не видно".to_owned()
        } else {
            open.join("; ")
        };
        let text = format!("{} · Изгнание нежити · {found}.", caster.name);
        let mut records = vec![entry(&w, actor, audience, ChatBody::Text { text }, 0)];
        if !secret.is_empty() {
            let text = format!("Изгнание нежити · {}", secret.join("; "));
            records.push(note(&w, Audience::Master, text, 1));
        }
        for mut report in reports {
            report.id = w.next_chat.saturating_add(records.len() as u32);
            records.push(report);
        }
        self.commit_battle(&mut w, edits, &records, None)
    }
}
