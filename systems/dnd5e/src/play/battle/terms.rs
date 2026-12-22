//! Сроки эффектов (SRD 5.2.1): «до начала вашего следующего хода», «до конца
//! следующего хода цели». Эффект на N раундов кончается не с новым раундом,
//! а в начале хода того, кто его наложил.
use super::*;

/// Метки срока в `TimedEffect::spell` — там, где заклинания нет.
/// До начала следующего хода цели.
pub(super) const OWN_START: &str = "turn:own-start";
/// До конца следующего хода цели.
pub(super) const OWN_END: &str = "turn:own-end";
/// До конца следующего хода наложившего.
pub(super) const SOURCE_END: &str = "turn:source-end";

/// Кто держит схваченного (данные системы на токене): само состояние снимает
/// мастер, как обычную отметку.
pub(super) const GRAPPLER: &str = "grappler";

fn term(e: &TimedEffect) -> &str {
    e.spell.as_deref().unwrap_or_default()
}

/// Раунд следующего хода `source`: этот же, если в нём он ещё не ходил
/// (метка поставлена реакцией), иначе следующий.
pub(super) fn next_turn_round(w: &World, source: &str) -> u32 {
    let Some(c) = &w.combat else { return 2 };
    let waiting = c.order.iter().skip(c.turn + 1).any(|x| x.token == source);
    c.round.saturating_add(u32::from(!waiting))
}

/// Срок для [`OWN_START`] и [`OWN_END`]: сам эффект снимает ход цели, раунд —
/// запасной предел. Наложенное в ход цели переживает конец этого хода.
pub(super) fn own_until(w: &World, target: &str) -> u32 {
    let Some(c) = &w.combat else { return 3 };
    let during = c.current() == Some(target);
    c.round.saturating_add(2 + u32::from(during))
}

/// Начался раунд `round`, и срок эффекта вышел, но наложивший ещё не ходил:
/// эффект ждёт его хода, там его снимет [`turn_changed`].
pub(super) fn waits(w: &World, e: &TimedEffect, round: u32) -> bool {
    e.until_round == round
        && !matches!(term(e), OWN_START | OWN_END)
        && e.source.as_deref().is_some_and(|id| {
            w.combat.as_ref().is_some_and(|c| c.in_order(id))
                && w.token(id)
                    .is_some_and(|t| t.hp().is_none_or(|hp| hp.max == 0 || hp.current > 0))
        })
}

/// Ход перешёл: снять эффекты, чей срок кончается с этим ходом.
pub(super) fn turn_changed(
    w: &World,
    edits: &mut Changes,
    ended: Option<&str>,
    started: Option<&str>,
) {
    let Some(combat) = &w.combat else { return };
    let round = combat.round;
    let place = |id: Option<&str>| {
        combat
            .order
            .iter()
            .position(|x| Some(x.token.as_str()) == id)
    };
    // Последний ход раунда: счётчик уже показывает следующий.
    let wrapped = matches!((place(ended), place(started)), (Some(a), Some(b)) if a >= b);
    let ended_round = round.saturating_sub(u32::from(wrapped));
    let Some(si) = w.scenes.iter().position(|s| s.scene.id == combat.scene_id) else {
        return;
    };
    for (ti, t) in w.scenes[si].tokens.iter().enumerate() {
        let own = |id: Option<&str>| id == Some(t.id.as_str());
        let over = |e: &TimedEffect| {
            let source = |id: Option<&str>| id.is_some() && e.source.as_deref() == id;
            match term(e) {
                OWN_START => own(started),
                OWN_END => own(ended) && e.until_round <= ended_round.saturating_add(2),
                SOURCE_END => source(ended) && e.until_round <= ended_round,
                _ => source(started) && e.until_round <= round,
            }
        };
        let now = edits.tokens.get(&(si, ti)).unwrap_or(t);
        // Захват кончился — прежний держатель забыт.
        let freed = !has(now, "grappled") && now.system.get::<String>(GRAPPLER).is_some();
        if now.effects.iter().any(over) || freed {
            let t = edits.token(w, (si, ti));
            t.effects.retain(|e| !over(e));
            if freed {
                t.system.set::<String>(GRAPPLER, None);
            }
        }
    }
}
