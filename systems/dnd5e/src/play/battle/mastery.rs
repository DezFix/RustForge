//! «Оружейное мастерство» (SRD 5.2.1): свойства оружия, которые герой освоил.
//! «Задевание» считается в самой атаке (урон при промахе), остальное — здесь,
//! после попадания.
use super::*;

/// Метка «Изматывания»: следующая атака того же существа по цели — с преимуществом.
pub(super) const VEXED: &str = "mastery-vex";
/// Метка «Ослабления»: следующая атака цели — с помехой.
pub(super) const SAPPED: &str = "mastery-sap";
/// Метка «Замедления»: скорость цели −10 фт.
pub(super) const SLOWED: &str = "mastery-slow";

/// Чем наложены метки (вместо заклинания).
const MARK: &str = "mastery";

/// Свойство мастерства атаки: название, модификатор характеристики, СЛ.
#[derive(Debug, Clone)]
pub(crate) struct Mastery {
    pub name: String,
    pub ability: i32,
    pub dc: u8,
    /// Каким оружием и на сколько футов («Рассечение»).
    pub weapon: String,
    pub reach: u16,
}

/// «Задевание»: при промахе — урон, равный модификатору характеристики.
pub(super) fn graze(m: Option<&Mastery>) -> Option<u16> {
    m.filter(|m| m.name == "Задевание" && m.ability > 0)
        .map(|m| m.ability as u16)
}

/// Что делает освоенное свойство после попадания.
#[allow(clippy::too_many_arguments)]
pub(super) fn after_hit(
    w: &mut World,
    edits: &mut Changes,
    reports: &mut Vec<ChatEntry>,
    m: &Mastery,
    caster: &Token,
    t: &Token,
    damaged: bool,
    audience: &Audience,
) -> R {
    // «Рассечение» работает и тогда, когда первое существо пало.
    if m.name == "Рассечение" {
        if let Some(text) = turn::open_cleave(w, edits, caster, t, &m.weapon, m.reach) {
            reports.push(kinds::note(w, audience.clone(), text, reports.len()));
        }
        return Ok(());
    }
    let Some(pos) = w.find_token(&t.id) else {
        return Ok(());
    };
    if edits
        .token(w, pos)
        .hp()
        .is_some_and(|hp| hp.max > 0 && hp.current == 0)
    {
        return Ok(());
    }
    let until_round = terms::next_turn_round(w, &caster.id);
    // Не заклинание: потеря концентрации метку не снимает.
    let mark = |condition: &str, term: &str| TimedEffect {
        condition: condition.into(),
        source: Some(caster.id.clone()),
        until_round,
        drops_temp_hp: false,
        spell: Some(term.into()),
        circle: 0,
    };
    let text = match m.name.as_str() {
        "Опрокидывание" => {
            let (ok, roll) = save(w, t, Ability::Con, m.dc)?;
            let immune = kinds::immune_now(w, t, "prone");
            let target = edits.token(w, pos);
            if !ok && !immune && !target.conditions.iter().any(|c| c == "prone") {
                target.conditions.push("prone".into());
            }
            format!(
                "{} · Опрокидывание: спасбросок Телосложения {} против СЛ {} · {}",
                t.name,
                kinds::rolled(ok, roll),
                m.dc,
                match (ok, immune) {
                    (true, _) => "устоял",
                    (_, true) => "иммунитет",
                    _ => "Лежащий",
                }
            )
        }
        "Толчок" if t.size <= 2 => {
            let grid = w.scenes[pos.0].scene.grid.clone();
            push_away(w, edits, pos, center(&grid, caster), 10);
            format!("{} · Толчок: отброшен на 10 фт", t.name)
        }
        "Ослабление" => {
            let target = edits.token(w, pos);
            target.effects.retain(|e| e.condition != SAPPED);
            target.effects.push(mark(SAPPED, MARK));
            format!("{} · Ослабление: помеха на следующий бросок атаки", t.name)
        }
        "Замедление" if damaged => {
            let target = edits.token(w, pos);
            target.effects.retain(|e| e.condition != SLOWED);
            target.effects.push(mark(SLOWED, MARK));
            format!("{} · Замедление: скорость −10 фт", t.name)
        }
        "Изматывание" if damaged => {
            let target = edits.token(w, pos);
            target
                .effects
                .retain(|e| e.condition != VEXED || e.source.as_deref() != Some(&caster.id));
            target.effects.push(mark(VEXED, terms::SOURCE_END));
            format!(
                "{} · Изматывание: следующая атака {} по цели — с преимуществом",
                t.name, caster.name
            )
        }
        _ => return Ok(()),
    };
    reports.push(kinds::note(w, audience.clone(), text, reports.len()));
    Ok(())
}

/// «Изматывание» и «Ослабление» тратятся на первой же атаке.
pub(super) fn spend_marks(w: &World, edits: &mut Changes, caster: &Token, t: &Token) {
    help::spend_distraction(w, edits, caster, t);
    if let Some(pos) = w.find_token(&t.id)
        && t.effects
            .iter()
            .any(|e| e.condition == VEXED && e.source.as_deref() == Some(&caster.id))
    {
        edits
            .token(w, pos)
            .effects
            .retain(|e| e.condition != VEXED || e.source.as_deref() != Some(&caster.id));
    }
    if let Some(pos) = w.find_token(&caster.id)
        && caster.effects.iter().any(|e| e.condition == SAPPED)
    {
        edits
            .token(w, pos)
            .effects
            .retain(|e| e.condition != SAPPED);
    }
}
