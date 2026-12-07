//! «Простая к6» — пример игровой системы RustForge.
//!
//! Три характеристики (Сила, Ловкость, Ум) от 1 до 6, хиты и один бросок:
//! к6 + характеристика. Проверка успешна при итоге 6 и больше. Атака —
//! к6 + Сила против Защиты цели (3 + Ловкость); урон — 1 + на сколько итог
//! превысил Защиту. «Защищаться» даёт +1 к Защите до начала своего хода.

use rustforge_system_sdk::{
    ActionInfo, ActorPatch, ActorView, Card, Context, Derived, Hp, HpChange, Outcome, System,
    TokenPatch, TokenView, Value, apply_hp, export_system, json, roll,
};

pub const DEFENDING: &str = "defending";
pub const OUT: &str = "out";
const CHECK_TARGET: i32 = 6;

/// Данные персонажа.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stats {
    pub might: i32,
    pub agility: i32,
    pub wits: i32,
    pub hp: i32,
}

impl Stats {
    pub fn read(data: &Value) -> Self {
        let get = |key: &str, default: i64, max: i64| {
            data.get(key)
                .and_then(Value::as_i64)
                .unwrap_or(default)
                .clamp(if key == "hp" { 0 } else { 1 }, max) as i32
        };
        let might = get("might", 2, 6);
        Self {
            might,
            agility: get("agility", 2, 6),
            wits: get("wits", 2, 6),
            hp: get("hp", i64::from(max_hp(might)), i64::from(max_hp(might))),
        }
    }

    pub fn max_hp(&self) -> i32 {
        max_hp(self.might)
    }

    pub fn defense(&self) -> i32 {
        3 + self.agility
    }

    fn stat(&self, key: &str) -> Option<i32> {
        match key {
            "might" => Some(self.might),
            "agility" => Some(self.agility),
            "wits" => Some(self.wits),
            _ => None,
        }
    }
}

fn max_hp(might: i32) -> i32 {
    4 + 2 * might
}

fn stat_name(key: &str) -> &'static str {
    match key {
        "might" => "Сила",
        "agility" => "Ловкость",
        _ => "Ум",
    }
}

/// «1 хит», «3 хита», «5 хитов».
pub fn hits_word(n: u16) -> &'static str {
    match (n % 10, n % 100) {
        (1, r) if r != 11 => "хит",
        (2..=4, r) if !(12..=14).contains(&r) => "хита",
        _ => "хитов",
    }
}

fn hp_of(stats: &Stats) -> Hp {
    Hp {
        current: stats.hp.max(0) as u16,
        max: stats.max_hp() as u16,
        temp: 0,
    }
}

/// Данные с новыми хитами (остальные поля сохраняются).
fn with_hp(data: &Value, hp: i32) -> Value {
    let mut data = data.clone();
    if !data.is_object() {
        data = json!({});
    }
    data["hp"] = json!(hp);
    data
}

/// Защита токена-цели: открытое значение персонажа, данные токена
/// существа или защита по умолчанию.
fn defense_of(target: &TokenView) -> i32 {
    let base = target
        .public
        .get("defense")
        .and_then(Value::as_i64)
        .map_or_else(|| Stats::read(&target.data).defense(), |d| d as i32);
    base + i32::from(target.conditions.iter().any(|c| c == DEFENDING))
}

/// Нанести урон токену. Хиты персонажа ядро перенесёт в его лист само.
fn damage(target: &TokenView, amount: u16, out: &mut Outcome) {
    let before = target
        .hp
        .unwrap_or_else(|| hp_of(&Stats::read(&target.data)));
    let hp = apply_hp(before, HpChange::Damage(amount));
    let out_now = hp.current == 0 && target.actor.is_none();
    let conditions = (out_now && !target.conditions.iter().any(|c| c == OUT)).then(|| {
        let mut list = target.conditions.clone();
        list.push(OUT.to_owned());
        list
    });
    out.tokens.push(TokenPatch {
        id: target.id.clone(),
        hp: Some(hp),
        conditions,
    });
}

pub struct SimpleD6;

impl System for SimpleD6 {
    fn derive(&self, actor: &ActorView) -> Result<Derived, String> {
        let s = Stats::read(&actor.data);
        Ok(Derived {
            card: Card {
                line: format!("Сила {} · Ловкость {} · Ум {}", s.might, s.agility, s.wits),
                level: 1,
                hp: Some(hp_of(&s)),
                health: (s.hp <= 0).then(|| "Выбыл".to_owned()),
                darkvision: 0,
                speed: 30,
                initiative: s.agility,
            },
            values: json!({ "maxHp": s.max_hp(), "defense": s.defense() }),
            public: json!({ "defense": s.defense() }),
        })
    }

    fn sanitize(&self, actor: &ActorView) -> Result<Value, String> {
        if !actor.data.is_null() && !actor.data.is_object() {
            return Err("Данные персонажа должны быть объектом.".into());
        }
        let s = Stats::read(&actor.data);
        let notes: String = actor
            .data
            .get("notes")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .chars()
            .take(2000)
            .collect();
        Ok(json!({
            "might": s.might,
            "agility": s.agility,
            "wits": s.wits,
            "hp": s.hp,
            "notes": notes,
        }))
    }

    fn actions(&self, ctx: &Context) -> Result<Vec<ActionInfo>, String> {
        let s = Stats::read(&ctx.actor.data);
        if s.hp <= 0 {
            return Ok(Vec::new());
        }
        let mut list = vec![ActionInfo {
            id: "attack".into(),
            name: "Атака".into(),
            hint: format!("к6 + Сила ({}) против Защиты цели", s.might),
            targets: 1,
        }];
        list.push(ActionInfo {
            id: "defend".into(),
            name: "Защищаться".into(),
            hint: "+1 к Защите до начала своего хода".into(),
            targets: 0,
        });
        for key in ["might", "agility", "wits"] {
            list.push(ActionInfo {
                id: format!("check:{key}"),
                name: format!("Проверка: {}", stat_name(key)),
                hint: format!("к6 + {} против {CHECK_TARGET}", s.stat(key).unwrap_or(0)),
                targets: 0,
            });
        }
        Ok(list)
    }

    fn resolve(&self, ctx: &Context, action: &str, targets: &[String]) -> Result<Outcome, String> {
        let me = Stats::read(&ctx.actor.data);
        if me.hp <= 0 {
            return Err(format!("{} выбыл и не может действовать.", ctx.actor.name));
        }
        let name = &ctx.actor.name;
        if let Some(key) = action.strip_prefix("check:") {
            let stat = me.stat(key).ok_or("Нет такой характеристики.")?;
            let r = roll(&format!("1d6+{stat}"))?;
            let verdict = if r.total >= CHECK_TARGET {
                "успех"
            } else {
                "провал"
            };
            return Ok(Outcome::default()
                .roll(format!("{name}: проверка, {}", stat_name(key)), &r)
                .text(format!("{name}: {verdict}.")));
        }
        match action {
            "attack" => {
                let [target] = targets else {
                    return Err("Выберите одну цель.".into());
                };
                let target = ctx.token(target).ok_or("Цель не видна.")?;
                if ctx.token.as_deref() == Some(target.id.as_str()) {
                    return Err("Нельзя атаковать себя.".into());
                }
                let defense = defense_of(target);
                let r = roll(&format!("1d6+{}", me.might))?;
                let mut out =
                    Outcome::default().roll(format!("{name} атакует: {}", target.name), &r);
                if r.total < defense {
                    return Ok(out.text(format!("Промах (Защита {defense}).")));
                }
                let amount = (1 + r.total - defense) as u16;
                damage(target, amount, &mut out);
                Ok(out.text(format!(
                    "Попадание (Защита {defense}): {} теряет {amount} {}.",
                    target.name,
                    hits_word(amount)
                )))
            }
            "defend" => {
                let token = ctx.own_token().ok_or("Персонажа нет на сцене.")?;
                let mut conditions = token.conditions.clone();
                if !conditions.iter().any(|c| c == DEFENDING) {
                    conditions.push(DEFENDING.to_owned());
                }
                Ok(Outcome {
                    tokens: vec![TokenPatch {
                        id: token.id.clone(),
                        hp: None,
                        conditions: Some(conditions),
                    }],
                    ..Outcome::default()
                }
                .text(format!("{name} защищается: +1 к Защите до своего хода.")))
            }
            _ => Err("Неизвестное действие.".into()),
        }
    }

    fn turn_start(&self, ctx: &Context) -> Result<Outcome, String> {
        let Some(token) = ctx.own_token() else {
            return Ok(Outcome::default());
        };
        if !token.conditions.iter().any(|c| c == DEFENDING) {
            return Ok(Outcome::default());
        }
        Ok(Outcome {
            tokens: vec![TokenPatch {
                id: token.id.clone(),
                hp: None,
                conditions: Some(
                    token
                        .conditions
                        .iter()
                        .filter(|c| *c != DEFENDING)
                        .cloned()
                        .collect(),
                ),
            }],
            ..Outcome::default()
        })
    }

    fn rest(&self, ctx: &Context, _kind: &str) -> Result<Outcome, String> {
        let s = Stats::read(&ctx.actor.data);
        Ok(Outcome {
            actors: vec![ActorPatch {
                id: ctx.actor.id.clone(),
                data: with_hp(&ctx.actor.data, s.max_hp()),
            }],
            ..Outcome::default()
        }
        .text(format!("{} отдыхает: хиты восстановлены.", ctx.actor.name)))
    }

    fn change_hp(&self, ctx: &Context, token: &str, change: HpChange) -> Result<Outcome, String> {
        let t = ctx.token(token).ok_or("Токен не найден.")?;
        let Some(actor) = t.actor.as_deref().and_then(|id| ctx.actor(id)) else {
            let hp = apply_hp(t.hp.unwrap_or_default(), change);
            return Ok(Outcome {
                tokens: vec![TokenPatch {
                    id: t.id.clone(),
                    hp: Some(hp),
                    conditions: None,
                }],
                ..Outcome::default()
            });
        };
        let s = Stats::read(&actor.data);
        let hp = apply_hp(hp_of(&s), change);
        Ok(Outcome {
            actors: vec![ActorPatch {
                id: actor.id.clone(),
                data: with_hp(&actor.data, i32::from(hp.current)),
            }],
            ..Outcome::default()
        })
    }
}

export_system!(SimpleD6);

#[cfg(test)]
mod tests;
