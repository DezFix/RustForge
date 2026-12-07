//! Набор для авторов игровых систем RustForge.
//!
//! Система — обычный крейт Rust с `crate-type = ["cdylib", "rlib"]`, который
//! реализует [`System`] и вызывает [`export_system!`]. Собранный
//! `wasm32-unknown-unknown` модуль кладётся в папку системы как `rules.wasm`.
//! Подробности — в `docs/systems.md`.
//!
//! ```ignore
//! use rustforge_system_sdk::{System, export_system};
//! struct MySystem;
//! impl System for MySystem { /* … */ }
//! export_system!(MySystem);
//! ```

pub mod abi;

pub use abi::*;
pub use serde_json::{self, Value, json};

/// Правила игровой системы. Каждый вызов независим: модуль создаётся заново,
/// поэтому всё состояние живёт в данных персонажей и токенов.
pub trait System {
    /// Производные значения и карточка персонажа для ядра.
    fn derive(&self, actor: &ActorView) -> Result<Derived, String>;

    /// Проверить данные персонажа и вернуть исправленные.
    fn sanitize(&self, actor: &ActorView) -> Result<Value, String>;

    /// Действия, доступные персонажу сейчас.
    fn actions(&self, ctx: &Context) -> Result<Vec<ActionInfo>, String>;

    /// Разрешить действие.
    fn resolve(&self, ctx: &Context, action: &str, targets: &[String]) -> Result<Outcome, String>;

    fn turn_start(&self, _ctx: &Context) -> Result<Outcome, String> {
        Ok(Outcome::default())
    }

    fn turn_end(&self, _ctx: &Context) -> Result<Outcome, String> {
        Ok(Outcome::default())
    }

    fn rest(&self, _ctx: &Context, _kind: &str) -> Result<Outcome, String> {
        Ok(Outcome::default())
    }

    /// Изменить хиты токена. По умолчанию — хиты самого токена.
    fn change_hp(&self, ctx: &Context, token: &str, change: HpChange) -> Result<Outcome, String> {
        let t = ctx.token(token).ok_or("Токен не найден.")?;
        let hp = apply_hp(t.hp.unwrap_or_default(), change);
        Ok(Outcome {
            tokens: vec![TokenPatch {
                id: t.id.clone(),
                hp: Some(hp),
                conditions: None,
            }],
            ..Outcome::default()
        })
    }
}

/// Обычное правило хитов: урон сначала снимает временные хиты.
pub fn apply_hp(mut hp: Hp, change: HpChange) -> Hp {
    match change {
        HpChange::Damage(n) => {
            let from_temp = n.min(hp.temp);
            hp.temp -= from_temp;
            hp.current = hp.current.saturating_sub(n - from_temp);
        }
        HpChange::Heal(n) => hp.current = hp.current.saturating_add(n).min(hp.max),
        HpChange::SetTemp(n) => hp.temp = n,
        HpChange::SetMax(n) => {
            hp.max = n;
            hp.current = hp.current.min(n);
        }
    }
    hp
}

/// Выполнить запрос ядра. Его вызывает код, который создаёт [`export_system!`].
pub fn dispatch<S: System>(system: &S, input: &[u8]) -> Vec<u8> {
    fn ok<T: serde::Serialize>(v: Result<T, String>) -> Reply {
        match v.and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())) {
            Ok(v) => Reply::Ok(v),
            Err(e) => Reply::Err(e),
        }
    }
    let reply = match serde_json::from_slice::<Call>(input) {
        Err(e) => Reply::Err(format!("Непонятный вызов: {e}")),
        Ok(Call::Derive { actor }) => ok(system.derive(&actor)),
        Ok(Call::Sanitize { actor }) => ok(system.sanitize(&actor)),
        Ok(Call::Actions { ctx }) => ok(system.actions(&ctx)),
        Ok(Call::Resolve {
            ctx,
            action,
            targets,
        }) => ok(system.resolve(&ctx, &action, &targets)),
        Ok(Call::TurnStart { ctx }) => ok(system.turn_start(&ctx)),
        Ok(Call::TurnEnd { ctx }) => ok(system.turn_end(&ctx)),
        Ok(Call::Rest { ctx, kind }) => ok(system.rest(&ctx, &kind)),
        Ok(Call::ChangeHp { ctx, token, change }) => ok(system.change_hp(&ctx, &token, change)),
    };
    serde_json::to_vec(&reply).unwrap_or_else(|_| br#"{"err":"serialize"}"#.to_vec())
}

/// Бросить кости ядра по формуле (`1d6+2`, `2d20kh1`).
pub fn roll(formula: &str) -> Result<Rolled, String> {
    let request = serde_json::to_vec(&RollRequest {
        formula: formula.to_owned(),
    })
    .map_err(|e| e.to_string())?;
    let reply = host_roll(&request)?;
    match serde_json::from_slice::<Reply>(&reply).map_err(|e| e.to_string())? {
        Reply::Ok(v) => serde_json::from_value(v).map_err(|e| e.to_string()),
        Reply::Err(e) => Err(e),
    }
}

#[cfg(target_arch = "wasm32")]
fn host_roll(request: &[u8]) -> Result<Vec<u8>, String> {
    #[link(wasm_import_module = "rustforge")]
    unsafe extern "C" {
        fn roll(ptr: u32, len: u32) -> u64;
    }
    // SAFETY: ядро читает запрос из памяти модуля и возвращает ответ,
    // записанный через `rf_alloc`; указатель и длина упакованы в u64.
    let packed = unsafe { roll(request.as_ptr() as u32, request.len() as u32) };
    let (ptr, len) = ((packed >> 32) as usize, (packed & 0xffff_ffff) as usize);
    // SAFETY: буфер выделен `rf_alloc` нужной длины и больше никем не занят.
    Ok(unsafe { Vec::from_raw_parts(ptr as *mut u8, len, len) })
}

#[cfg(not(target_arch = "wasm32"))]
fn host_roll(request: &[u8]) -> Result<Vec<u8>, String> {
    let request: RollRequest = serde_json::from_slice(request).map_err(|e| e.to_string())?;
    let rolled = native::ROLLER.with(|r| match r.borrow_mut().as_mut() {
        Some(f) => f(&request.formula),
        None => Err("Кости ядра недоступны вне rules.wasm.".to_owned()),
    });
    let reply = match rolled.and_then(|r| serde_json::to_value(r).map_err(|e| e.to_string())) {
        Ok(v) => Reply::Ok(v),
        Err(e) => Reply::Err(e),
    };
    serde_json::to_vec(&reply).map_err(|e| e.to_string())
}

/// Кости для тестов системы без WASM.
#[cfg(not(target_arch = "wasm32"))]
pub mod native {
    use std::cell::RefCell;

    use crate::Rolled;

    type Roller = Box<dyn FnMut(&str) -> Result<Rolled, String>>;

    thread_local! {
        pub(crate) static ROLLER: RefCell<Option<Roller>> = RefCell::new(None);
    }

    /// Подменить кости ядра в тестах системы.
    pub fn set_roller(f: impl FnMut(&str) -> Result<Rolled, String> + 'static) {
        ROLLER.with(|r| *r.borrow_mut() = Some(Box::new(f)));
    }

    /// Кости, которые выдают заданные итоги по очереди.
    pub fn fixed_rolls(totals: &[i32]) {
        let mut totals = std::collections::VecDeque::from(totals.to_vec());
        let mut index = 0;
        set_roller(move |formula| {
            let total = totals.pop_front().ok_or("Итоги бросков закончились.")?;
            index += 1;
            Ok(Rolled {
                index: index - 1,
                formula: formula.to_owned(),
                total,
            })
        });
    }
}

#[doc(hidden)]
pub fn __alloc(len: u32) -> u32 {
    let mut buf = Vec::<u8>::with_capacity(len as usize);
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr as usize as u32
}

#[doc(hidden)]
pub fn __leak(out: Vec<u8>) -> u64 {
    let out = out.into_boxed_slice();
    let len = out.len() as u64;
    let ptr = Box::into_raw(out) as *mut u8 as usize as u64;
    ((ptr & 0xffff_ffff) << 32) | len
}

/// Экспортировать систему в `rules.wasm`: `rf_abi_version`, `rf_alloc`, `rf_call`.
#[macro_export]
macro_rules! export_system {
    ($system:expr) => {
        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        pub extern "C" fn rf_abi_version() -> u32 {
            $crate::ABI_VERSION
        }

        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        pub extern "C" fn rf_alloc(len: u32) -> u32 {
            $crate::__alloc(len)
        }

        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        pub extern "C" fn rf_call(ptr: u32, len: u32) -> u64 {
            // SAFETY: ядро записало запрос длиной `len` в буфер из `rf_alloc`.
            let input =
                unsafe { ::core::slice::from_raw_parts(ptr as usize as *const u8, len as usize) };
            $crate::__leak($crate::dispatch(&$system, input))
        }
    };
}
