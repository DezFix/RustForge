use super::*;

pub(super) fn can_shield(w: &World, t: &Token) -> bool {
    w.combat.as_ref().is_some_and(|c| {
        c.in_order(&t.id)
            && c.resources(&t.id)
                .iter()
                .any(|r| r.id == "reaction" && r.left > 0)
    }) && !has_any(
        t,
        &[
            "shield",
            "slow",
            "incapacitated",
            "unconscious",
            "stunned",
            "paralyzed",
            "petrified",
            "haste-fatigue",
        ],
    ) && t.hp().is_some_and(|hp| hp.current > 0)
        && w.hero_on(t).is_some_and(|h| known_spell(&h, "shield"))
        && cast_slot(w, t, "shield", None).is_ok()
}

pub(super) fn ask(entry: &mut ChatEntry, combat: &str) {
    use rustforge_protocol::{ButtonWho, CardButton};
    entry.buttons = [("shield", "Щит"), ("pass", "Пропустить")]
        .into_iter()
        .map(|(kind, label)| CardButton {
            id: format!("react-{kind}:{combat}"),
            label: label.into(),
            who: ButtonWho::Everyone,
            targets: false,
        })
        .collect();
    if let ChatBody::Strike { outcome } = &mut entry.body {
        outcome.reason = Some("Ожидается реакция цели".into());
    }
}

impl Ctx<'_> {
    pub(super) fn respond_shield(&self, actor: &str, id: u32, button: &str) -> R {
        let mut w = self.lock();
        let mut combat = w.combat.clone().ok_or("Бой окончен.")?;
        let mut message = w
            .chat
            .iter()
            .find(|e| e.id == id && e.buttons.iter().any(|b| b.id == button))
            .cloned()
            .ok_or("Реакция уже обработана.")?;
        let (kind, encounter) = button.split_once(':').ok_or("Неизвестная реакция.")?;
        if combat.id != encounter {
            return Err("Этот бой окончен.".into());
        }
        // Решение снимает ожидание: бой снова может идти дальше.
        if combat.waiting.as_ref().is_some_and(|w| w.entry == id) {
            combat.waiting = None;
        }
        let ChatBody::Strike { outcome } = &mut message.body else {
            return Err("Нет попадания.".into());
        };
        let pos = w.find_token(&outcome.target).ok_or("Цели нет на карте.")?;
        let t = w.scenes[pos.0].tokens[pos.1].clone();
        if !w.controls_token(actor, &t) {
            return Err("Решение принимает владелец цели.".into());
        }
        let mut edits = Changes::default();
        let mut reports = vec![];
        if kind == "react-shield" {
            if !can_shield(&w, &t) {
                return Err("Щит недоступен. Пропустите реакцию.".into());
            }
            let slot = cast_slot(&w, &t, "shield", None)?;
            combat.spend(false, &t.id, "reaction", 1)?;
            let round = combat.round;
            edits.combat = Some(combat);
            pay_spell(
                &w,
                &mut edits,
                &t,
                rules::spell("shield").ok_or("Нет заклинания.")?,
                slot,
            );
            edits.token(&w, pos).effects.push(TimedEffect {
                condition: "shield".into(),
                source: None,
                until_round: round.saturating_add(2),
                drops_temp_hp: false,
                spell: None,
                circle: 0,
            });
            if kept(&outcome.roll) != 20 && outcome.roll.total < w.armor(&t) + 5 {
                outcome.hit = false;
                outcome.critical = false;
                outcome.damage = None;
                outcome.reason = Some("Щит отразил атаку".into());
            } else {
                outcome.reason = Some("Щит наложен, атака всё равно попала".into());
            }
        } else {
            outcome.reason = Some("Цель пропустила реакцию".into());
            edits.combat = Some(combat);
        }
        if let Some(n) = outcome.damage {
            edits.apply_hp(
                &mut w,
                pos,
                HpChange::Damage(n),
                outcome.critical,
                &mut reports,
            )?;
            outcome.applied = true;
        }
        message.buttons.clear();
        self.commit_battle(&mut w, edits, &reports, Some(message))
    }
}
