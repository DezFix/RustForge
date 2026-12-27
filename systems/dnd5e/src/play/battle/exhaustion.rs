//! Истощение (SRD 5.2.1): шесть уровней. Каждый — −2 ко всем броскам к20 и
//! −5 футов скорости, шестой убивает; долгий отдых снимает один.
use super::*;

/// Состояние на токене.
const WEARY: &str = "exhaustion";
/// Уровень в данных системы; отметка без числа — первый уровень (старые миры).
const LEVEL: &str = "exhaustion";
pub(crate) const DEATH: u8 = 6;

/// Уровень истощения (0 — нет).
pub(crate) fn level(t: &Token) -> u8 {
    if has(t, WEARY) {
        t.system.get(LEVEL).unwrap_or(1).clamp(1, DEATH)
    } else {
        0
    }
}

/// Штраф к броскам к20.
pub(super) fn penalty(t: &Token) -> i32 {
    i32::from(level(t)) * 2
}

/// На сколько футов меньше скорость.
pub(super) fn slower(t: &Token) -> u16 {
    u16::from(level(t)) * 5
}

pub(super) fn set(t: &mut Token, level: u8) {
    t.conditions.retain(|c| c != WEARY);
    t.effects.retain(|e| e.condition != WEARY);
    if level > 0 {
        t.conditions.push(WEARY.into());
    }
    t.system.set(LEVEL, (level > 1).then_some(&level));
}

/// Добавить уровни на все токены существа; шестой убивает. `None` — иммунитет.
pub(super) fn add(w: &World, edits: &mut Changes, pos: (usize, usize), more: u8) -> Option<u8> {
    let t = edits.token(w, pos).clone();
    if kinds::immune(&t, WEARY) {
        return None;
    }
    let now = level(&t).saturating_add(more).min(DEATH);
    for (si, sd) in w.scenes.iter().enumerate() {
        for (ti, other) in sd.tokens.iter().enumerate() {
            if (si, ti) == pos || (t.character.is_some() && other.character == t.character) {
                set(edits.token(w, (si, ti)), now);
            }
        }
    }
    if now == DEATH {
        kinds::slay(w, edits, pos);
    }
    Some(now)
}

/// Отметку сняли в палитре: прежний уровень забыт.
pub(super) fn forgotten(t: &Token) -> bool {
    level(t) == 0 && t.system.get::<u8>(LEVEL).is_some()
}

impl Ctx<'_> {
    /// Мастер ставит уровень. У героя он один на все его токены.
    pub(super) fn exhaust(&self, token: &str, level: u8) -> R {
        if level > DEATH {
            return Err("Уровней истощения — шесть.".into());
        }
        let mut w = self.lock();
        let pos = w.find_token(token).ok_or("Такого токена нет.")?;
        let t = w.scenes[pos.0].tokens[pos.1].clone();
        if level > 0 && kinds::immune(&t, WEARY) {
            return Err(format!("{}: иммунитет к истощению.", t.name));
        }
        let mut edits = Changes::default();
        for (si, sd) in w.scenes.iter().enumerate() {
            for (ti, other) in sd.tokens.iter().enumerate() {
                if (si, ti) == pos || (t.character.is_some() && other.character == t.character) {
                    set(edits.token(&w, (si, ti)), level);
                }
            }
        }
        let mut records = Vec::new();
        if level == DEATH {
            kinds::slay(&w, &mut edits, pos);
            let audience = if w.player_sees(token) {
                Audience::Public
            } else {
                Audience::Master
            };
            let text = format!("{} умирает от истощения.", t.name);
            records.push(kinds::note(&w, audience, text, 0));
        }
        self.commit_battle(&mut w, edits, &records, None)
    }
}
