//! Песочница `rules.wasm`.
//!
//! Модуль не получает ни файлов, ни сети: единственный импорт — кости ядра
//! (`rustforge.roll`). Каждый вызов идёт в свежем экземпляре с лимитом
//! памяти и времени, поэтому сбой или зависание теряют только один вызов.

use std::sync::OnceLock;
use std::time::Duration;

use anyhow::{Result, anyhow, ensure};
use rustforge_core::dice::Formula;
use rustforge_protocol::RollResult;
use rustforge_system_sdk::{ABI_VERSION, Call, Reply, RollRequest, Rolled};
use serde_json::Value;
use wasmtime::{
    Caller, Config, Engine, Instance, InstancePre, Linker, Memory, Module, Store, StoreLimits,
    StoreLimitsBuilder, TypedFunc,
};

/// Шаг часов песочницы.
const TICK: Duration = Duration::from_millis(5);
/// Самый длинный запрос или ответ.
const MAX_MESSAGE: usize = 4 * 1024 * 1024;
/// Сколько бросков можно сделать за один вызов.
const MAX_ROLLS: usize = 200;

/// Пределы одного вызова.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Память модуля, байты.
    pub memory: usize,
    /// Время одного вызова.
    pub time: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            memory: 64 * 1024 * 1024,
            time: Duration::from_secs(2),
        }
    }
}

/// Почему вызов не удался.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallError {
    /// Система отказала по правилам («Нет цели»): это ответ игроку.
    Refused(String),
    /// Система упала, зависла или ответила мусором: виноват модуль.
    Crashed(String),
}

impl std::fmt::Display for CallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(e) | Self::Crashed(e) => f.write_str(e),
        }
    }
}

/// Итог вызова: ответ системы и броски ядра по номерам.
#[derive(Debug, Clone)]
pub struct Answer {
    pub value: Value,
    pub rolls: Vec<RollResult>,
}

struct HostState {
    limits: StoreLimits,
    rng: fastrand::Rng,
    rolls: Vec<RollResult>,
}

/// Общий движок: часы песочницы тикают в отдельном потоке.
pub(crate) fn engine() -> &'static Engine {
    static ENGINE: OnceLock<Engine> = OnceLock::new();
    ENGINE.get_or_init(|| {
        let mut config = Config::new();
        config.epoch_interruption(true);
        let engine = Engine::new(&config).expect("движок wasmtime");
        let ticker = engine.weak();
        std::thread::Builder::new()
            .name("rules-clock".into())
            .spawn(move || {
                while let Some(engine) = ticker.upgrade() {
                    engine.increment_epoch();
                    drop(engine);
                    std::thread::sleep(TICK);
                }
            })
            .expect("поток часов песочницы");
        engine
    })
}

/// Скомпилированный модуль правил.
pub struct Rules {
    pre: InstancePre<HostState>,
    limits: Limits,
}

impl Rules {
    /// Скомпилировать модуль (байты `.wasm` или текст `.wat`) и проверить
    /// экспорты и версию интерфейса.
    pub fn new(wasm: &[u8], limits: Limits) -> Result<Self> {
        Self::from_module(&compile(wasm)?, limits)
    }

    /// То же для уже скомпилированного модуля.
    pub fn from_module(module: &Module, limits: Limits) -> Result<Self> {
        Self::with_abi(module, limits, ABI_VERSION)
    }

    /// Модуль с другой версией интерфейса (`plugin.wasm` плагина).
    pub fn with_abi(module: &Module, limits: Limits, abi: u32) -> Result<Self> {
        let module = module.clone();
        let mut linker = Linker::new(engine());
        linker
            .func_wrap("rustforge", "roll", host_roll)
            .map_err(|e| anyhow!("{e:#}"))?;
        let pre = linker.instantiate_pre(&module).map_err(|e| {
            let wanted: Vec<_> = module
                .imports()
                .filter(|i| (i.module(), i.name()) != ("rustforge", "roll"))
                .map(|i| format!("{}.{}", i.module(), i.name()))
                .collect();
            if wanted.is_empty() {
                anyhow!("{e:#}")
            } else {
                anyhow!(
                    "модуль просит недоступное ядру: {} (файлы, сеть и WASI запрещены)",
                    wanted.join(", ")
                )
            }
        })?;
        let rules = Self { pre, limits };
        let (mut store, instance) = rules.instantiate(0).map_err(|e| anyhow!("{e:#}"))?;
        let version: TypedFunc<(), u32> = instance
            .get_typed_func(&mut store, "rf_abi_version")
            .map_err(|_| anyhow!("нет экспорта rf_abi_version"))?;
        let version = version.call(&mut store, ()).map_err(|e| anyhow!("{e:#}"))?;
        ensure!(
            version == abi,
            "модуль собран для интерфейса v{version}, ядро ждёт v{abi}"
        );
        for name in ["rf_alloc", "rf_call", "memory"] {
            ensure!(
                instance.get_export(&mut store, name).is_some(),
                "нет экспорта {name}"
            );
        }
        Ok(rules)
    }

    fn instantiate(&self, seed: u64) -> wasmtime::Result<(Store<HostState>, Instance)> {
        let limits = StoreLimitsBuilder::new()
            .memory_size(self.limits.memory)
            .trap_on_grow_failure(true)
            .instances(1)
            .memories(1)
            .tables(4)
            .build();
        let mut store = Store::new(
            engine(),
            HostState {
                limits,
                rng: fastrand::Rng::with_seed(seed),
                rolls: Vec::new(),
            },
        );
        store.limiter(|s| &mut s.limits);
        let ticks = (self.limits.time.as_millis() / TICK.as_millis()).max(1) as u64;
        store.set_epoch_deadline(ticks);
        store.epoch_deadline_trap();
        let instance = self.pre.instantiate(&mut store)?;
        Ok((store, instance))
    }

    /// Вызвать систему. `seed` задаёт кости ядра на этот вызов.
    pub fn call(&self, call: &Call, seed: u64) -> Result<Answer, CallError> {
        let input = serde_json::to_vec(call).map_err(|e| CallError::Crashed(e.to_string()))?;
        self.call_bytes(&input, seed)
    }

    /// Вызвать модуль с запросом в JSON (хуки плагинов).
    pub fn call_json(&self, input: &Value, seed: u64) -> Result<Answer, CallError> {
        let input = serde_json::to_vec(input).map_err(|e| CallError::Crashed(e.to_string()))?;
        self.call_bytes(&input, seed)
    }

    fn call_bytes(&self, input: &[u8], seed: u64) -> Result<Answer, CallError> {
        let crashed = |e: wasmtime::Error| CallError::Crashed(describe(&e));
        let (mut store, instance) = self.instantiate(seed).map_err(crashed)?;
        let output = (|| -> wasmtime::Result<Vec<u8>> {
            let memory = instance
                .get_memory(&mut store, "memory")
                .ok_or_else(|| wasmtime::format_err!("нет памяти"))?;
            let alloc: TypedFunc<u32, u32> = instance.get_typed_func(&mut store, "rf_alloc")?;
            let entry: TypedFunc<(u32, u32), u64> =
                instance.get_typed_func(&mut store, "rf_call")?;
            let ptr = alloc.call(&mut store, input.len() as u32)?;
            memory.write(&mut store, ptr as usize, input)?;
            let packed = entry.call(&mut store, (ptr, input.len() as u32))?;
            read_packed(&memory, &store, packed)
        })()
        .map_err(crashed)?;
        let reply: Reply = serde_json::from_slice(&output)
            .map_err(|e| CallError::Crashed(format!("непонятный ответ: {e}")))?;
        match reply {
            Reply::Ok(value) => Ok(Answer {
                value,
                rolls: std::mem::take(&mut store.data_mut().rolls),
            }),
            Reply::Err(e) => Err(CallError::Refused(e)),
        }
    }
}

/// Скомпилировать `rules.wasm`.
pub fn compile(wasm: &[u8]) -> Result<Module> {
    Module::new(engine(), wasm).map_err(|e| anyhow!("rules.wasm не компилируется: {e:#}"))
}

/// Версия интерфейса модуля (`rf_abi_version`): 1 — система по листам,
/// 2 — полная система ([`crate::RpcSystem`]).
pub fn abi_version(module: &Module) -> Result<u32> {
    let mut linker = Linker::new(engine());
    linker
        .func_wrap("rustforge", "roll", host_roll)
        .map_err(|e| anyhow!("{e:#}"))?;
    let limits = StoreLimitsBuilder::new()
        .memory_size(512 * 1024 * 1024)
        .trap_on_grow_failure(true)
        .build();
    let mut store = Store::new(
        engine(),
        HostState {
            limits,
            rng: fastrand::Rng::with_seed(0),
            rolls: Vec::new(),
        },
    );
    store.limiter(|s| &mut s.limits);
    store.set_epoch_deadline(1000);
    store.epoch_deadline_trap();
    let instance = linker.instantiate(&mut store, module).map_err(|e| {
        let wanted: Vec<_> = module
            .imports()
            .filter(|i| (i.module(), i.name()) != ("rustforge", "roll"))
            .map(|i| format!("{}.{}", i.module(), i.name()))
            .collect();
        if wanted.is_empty() {
            anyhow!("{e:#}")
        } else {
            anyhow!(
                "модуль просит недоступное ядру: {} (файлы, сеть и WASI запрещены)",
                wanted.join(", ")
            )
        }
    })?;
    let version: TypedFunc<(), u32> = instance
        .get_typed_func(&mut store, "rf_abi_version")
        .map_err(|_| anyhow!("нет экспорта rf_abi_version"))?;
    version.call(&mut store, ()).map_err(|e| anyhow!("{e:#}"))
}

/// Понятная причина сбоя модуля.
pub(crate) fn describe(e: &wasmtime::Error) -> String {
    if let Some(trap) = e.downcast_ref::<wasmtime::Trap>() {
        return match trap {
            wasmtime::Trap::Interrupt => "превышено время вызова".into(),
            wasmtime::Trap::UnreachableCodeReached => "модуль аварийно завершился".into(),
            wasmtime::Trap::MemoryOutOfBounds => "обращение за пределы памяти".into(),
            other => format!("ловушка: {other}"),
        };
    }
    let text = format!("{e:#}");
    if text.contains("growing memory") || (text.contains("memory") && text.contains("limit")) {
        return "превышен лимит памяти".into();
    }
    text
}

pub(crate) fn read_packed_max(
    memory: &Memory,
    store: impl wasmtime::AsContext,
    packed: u64,
    max: usize,
) -> wasmtime::Result<Vec<u8>> {
    let (ptr, len) = ((packed >> 32) as usize, (packed & 0xffff_ffff) as usize);
    if len > max {
        wasmtime::bail!("слишком длинный ответ");
    }
    let mut out = vec![0; len];
    memory
        .read(store, ptr, &mut out)
        .map_err(|_| wasmtime::format_err!("ответ за пределами памяти"))?;
    Ok(out)
}

fn read_packed(
    memory: &Memory,
    store: impl wasmtime::AsContext,
    packed: u64,
) -> wasmtime::Result<Vec<u8>> {
    let (ptr, len) = ((packed >> 32) as usize, (packed & 0xffff_ffff) as usize);
    if len > MAX_MESSAGE {
        wasmtime::bail!("слишком длинный ответ");
    }
    let mut out = vec![0; len];
    memory
        .read(store, ptr, &mut out)
        .map_err(|_| wasmtime::format_err!("ответ за пределами памяти"))?;
    Ok(out)
}

/// Импорт `rustforge.roll`: бросок костей ядра.
fn host_roll(mut caller: Caller<'_, HostState>, ptr: u32, len: u32) -> wasmtime::Result<u64> {
    let memory = caller
        .get_export("memory")
        .and_then(|e| e.into_memory())
        .ok_or_else(|| wasmtime::format_err!("нет памяти"))?;
    if len as usize > 4096 {
        wasmtime::bail!("слишком длинный запрос броска");
    }
    let mut request = vec![0; len as usize];
    memory.read(&caller, ptr as usize, &mut request)?;
    let rolled = (|| -> Result<Rolled, String> {
        let request: RollRequest =
            serde_json::from_slice(&request).map_err(|e| format!("непонятный бросок: {e}"))?;
        let formula = Formula::parse(&request.formula)?;
        let state = caller.data_mut();
        if state.rolls.len() >= MAX_ROLLS {
            return Err("Слишком много бросков за одно действие.".into());
        }
        let roll = formula.roll(&mut state.rng);
        let rolled = Rolled {
            index: state.rolls.len() as u32,
            formula: roll.formula.clone(),
            total: roll.total,
        };
        state.rolls.push(roll);
        Ok(rolled)
    })();
    let reply = match rolled {
        Ok(r) => Reply::Ok(serde_json::to_value(r).expect("бросок сериализуется")),
        Err(e) => Reply::Err(e),
    };
    let bytes = serde_json::to_vec(&reply).expect("ответ сериализуется");
    let alloc = caller
        .get_export("rf_alloc")
        .and_then(|e| e.into_func())
        .ok_or_else(|| wasmtime::format_err!("нет rf_alloc"))?
        .typed::<u32, u32>(&caller)?;
    let out = alloc.call(&mut caller, bytes.len() as u32)?;
    memory.write(&mut caller, out as usize, &bytes)?;
    Ok((u64::from(out) << 32) | bytes.len() as u64)
}
