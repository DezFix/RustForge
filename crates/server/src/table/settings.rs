//! Параметры мира (окно «Параметры»): меняет мастер, видят все.

use rustforge_protocol::ServerMsg;
use rustforge_protocol::settings::SettingValues;
use serde_json::Value;

use super::{Outbound, Table, Visibility};

/// Значения параметров мира (`meta`).
pub(super) const META_SETTINGS: &str = "settings";

/// Раздел параметров ядра.
pub const CORE: &str = "core";

/// Вид параметра и его границы.
#[derive(Debug, Clone, Copy)]
pub(super) enum Kind {
    Bool(bool),
    /// Минимум и максимум (по умолчанию — 1).
    Number(f64, f64),
}

/// Параметры ядра: ключ и вид. Подписи — в окне «Параметры» клиента.
pub(super) const CORE_SETTINGS: [(&str, Kind); 7] = [
    // Имена под токенами на карте.
    ("tokenNames", Kind::Bool(true)),
    // Игроки могут рисовать на карте.
    ("playerDrawing", Kind::Bool(true)),
    // Секунды на решение о реакции; 0 — ждать без таймера.
    ("reactionSeconds", Kind::Number(0.0, 300.0)),
    // Плотность дождя, снега и листопада.
    ("weatherDensity", Kind::Number(0.25, 2.0)),
    // Полёт удара и вспышка попадания.
    ("attackFx", Kind::Bool(true)),
    ("attackSound", Kind::Bool(true)),
    ("attackSpeed", Kind::Number(0.5, 3.0)),
];

/// Старые параметры плагинов «Погода» и «Анимации атак» → параметры ядра.
const MIGRATED: [(&str, &str, &str); 3] = [
    ("weather", "density", "weatherDensity"),
    ("attack-fx", "sound", "attackSound"),
    ("attack-fx", "speed", "attackSpeed"),
];

type R = Result<(), String>;

/// Прочитать параметры мира. Разделы удалённых плагинов переносятся в ядро
/// (если значение подходит) и отбрасываются.
pub(super) fn load(store: &rustforge_storage::Store) -> SettingValues {
    let mut settings: SettingValues = store
        .meta(META_SETTINGS)
        .ok()
        .flatten()
        .and_then(|j| serde_json::from_str(&j).ok())
        .unwrap_or_default();
    for (scope, key, core) in MIGRATED {
        if let Some(v) = settings.get(scope, key).cloned()
            && settings.get(CORE, core).is_none()
            && valid(core, &v)
        {
            settings
                .values
                .entry(CORE.into())
                .or_default()
                .insert(core.into(), v);
        }
    }
    settings.values.retain(|scope, _| scope == CORE);
    settings
}

fn valid(key: &str, value: &Value) -> bool {
    CORE_SETTINGS
        .iter()
        .find(|(k, _)| *k == key)
        .is_some_and(|(_, kind)| match *kind {
            Kind::Bool(_) => value.is_boolean(),
            Kind::Number(min, max) => value.as_f64().is_some_and(|v| (min..=max).contains(&v)),
        })
}

/// Параметр ядра (`bool`) с учётом значения по умолчанию.
pub(super) fn core_flag(settings: &SettingValues, key: &str) -> bool {
    settings
        .get(CORE, key)
        .and_then(Value::as_bool)
        .unwrap_or_else(|| {
            CORE_SETTINGS
                .iter()
                .find(|(k, _)| *k == key)
                .is_some_and(|(_, kind)| matches!(kind, Kind::Bool(true)))
        })
}

impl Table {
    pub(super) fn set_setting(&self, scope: String, key: String, value: Value) -> R {
        let mut inner = self.lock();
        if scope != CORE || !valid(&key, &value) {
            return Err("Такого параметра нет.".into());
        }
        inner
            .settings
            .values
            .entry(scope)
            .or_default()
            .insert(key, value);
        let json = serde_json::to_string(&inner.settings).map_err(|e| e.to_string())?;
        inner.store.set_meta(META_SETTINGS, &json).map_err(|e| {
            tracing::error!("не удалось сохранить параметры: {e:#}");
            "Не удалось сохранить параметры.".to_owned()
        })?;
        let settings = inner.settings.clone();
        drop(inner);
        self.send(Outbound::to(
            Visibility::All,
            ServerMsg::Settings { settings },
        ));
        Ok(())
    }
}
