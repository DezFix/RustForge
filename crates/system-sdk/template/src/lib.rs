//! Шаблон игровой системы RustForge: хиты и одна атака к20.
//! Сборка: `cargo build --target wasm32-unknown-unknown --release`,
//! затем `target/wasm32-unknown-unknown/release/my_system.wasm` → `rules.wasm`.

use rustforge_system_sdk::{
    ActionInfo, ActorView, Card, Context, Derived, Hp, Outcome, System, TokenPatch, Value,
    apply_hp, export_system, json, roll,
};

pub struct MySystem;

fn hp(actor: &ActorView) -> u16 {
    actor
        .data
        .get("hp")
        .and_then(Value::as_u64)
        .unwrap_or(10)
        .min(99) as u16
}

impl System for MySystem {
    fn derive(&self, actor: &ActorView) -> Result<Derived, String> {
        Ok(Derived {
            card: Card {
                hp: Some(Hp {
                    current: hp(actor),
                    max: 10,
                    temp: 0,
                }),
                speed: 30,
                ..Card::default()
            },
            values: json!({ "maxHp": 10 }),
            public: Value::Null,
        })
    }

    fn sanitize(&self, actor: &ActorView) -> Result<Value, String> {
        Ok(json!({ "hp": hp(actor) }))
    }

    fn actions(&self, _ctx: &Context) -> Result<Vec<ActionInfo>, String> {
        Ok(vec![ActionInfo {
            id: "attack".into(),
            name: "Атака".into(),
            hint: "к20 против 10, урон к6".into(),
            targets: 1,
        }])
    }

    fn resolve(&self, ctx: &Context, action: &str, targets: &[String]) -> Result<Outcome, String> {
        if action != "attack" {
            return Err("Неизвестное действие.".into());
        }
        let [target] = targets else {
            return Err("Выберите цель.".into());
        };
        let target = ctx.token(target).ok_or("Цель не видна.")?;
        let hit = roll("1d20")?;
        let mut out = Outcome::default().roll(format!("{} атакует", ctx.actor.name), &hit);
        if hit.total < 10 {
            return Ok(out.text("Промах."));
        }
        let damage = roll("1d6")?;
        out = out.roll("Урон", &damage);
        out.tokens.push(TokenPatch {
            id: target.id.clone(),
            hp: Some(apply_hp(
                target.hp.unwrap_or_default(),
                rustforge_system_sdk::HpChange::Damage(damage.total.max(0) as u16),
            )),
            conditions: None,
        });
        Ok(out)
    }
}

export_system!(MySystem);
