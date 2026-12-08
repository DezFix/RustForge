//! Плагины мира: какие включены, их параметры, хуки и эффекты.
//!
//! Серверная часть плагина вызывается без замка стола: ядро собирает
//! контекст, отпускает замок, вызывает песочницу и только потом применяет
//! эффекты, на которые у плагина есть права. Сбой плагина не трогает стол:
//! мастеру уходит сообщение, а после [`MAX_FAILURES`] сбоев подряд плагин
//! останавливается до повторного включения.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use base64::Engine as _;
use rustforge_plugin_sdk::{CampaignRef, Ctx, Effect, NewScene, Preview};
use rustforge_protocol::plugin::{Permission, PluginAction, PluginInfo, SettingValues};
use rustforge_protocol::vision::{Door, Light, Wall};
use rustforge_protocol::{
    Audience, Author, ChatBody, ChatEntry, MapImage, SceneObject, ServerMsg, SystemData,
};
use rustforge_systems::sandbox::CallError;
use rustforge_systems::{PluginPackage, Plugins};
use serde_json::{Value, json};

use super::{Inner, Outbound, SceneData, Table, Visibility, new_id, new_scene, now_ms};

/// Включённые плагины мира (`meta`).
pub(super) const META_PLUGINS: &str = "plugins_enabled";
/// Значения параметров мира (`meta`).
pub(super) const META_SETTINGS: &str = "settings";
/// Сколько сбоев подряд терпит плагин.
pub const MAX_FAILURES: u32 = 3;

/// Раздел параметров ядра.
pub const CORE: &str = "core";
/// Раздел параметров системы.
pub const SYSTEM: &str = "system";

/// Параметры ядра: ключ и значение по умолчанию.
pub const CORE_SETTINGS: [(&str, bool); 2] = [
    // Имена под токенами на карте.
    ("tokenNames", true),
    // Игроки могут рисовать на карте.
    ("playerDrawing", true),
];

type R = Result<(), String>;

/// Плагины в состоянии мира.
#[derive(Default)]
pub(super) struct PluginState {
    pub enabled: Vec<String>,
    pub settings: SettingValues,
    /// Сбои подряд.
    failures: HashMap<String, u32>,
    /// Остановленные после сбоев: причина.
    stopped: BTreeMap<String, String>,
}

impl PluginState {
    pub fn load(store: &rustforge_storage::Store) -> Self {
        let enabled = store
            .meta(META_PLUGINS)
            .ok()
            .flatten()
            .and_then(|j| serde_json::from_str(&j).ok())
            .unwrap_or_default();
        let settings = store
            .meta(META_SETTINGS)
            .ok()
            .flatten()
            .and_then(|j| serde_json::from_str(&j).ok())
            .unwrap_or_default();
        Self {
            enabled,
            settings,
            ..Self::default()
        }
    }

    fn active(&self, id: &str) -> bool {
        self.enabled.iter().any(|e| e == id) && !self.stopped.contains_key(id)
    }

    /// Параметр ядра (`bool`).
    pub fn core_flag(&self, key: &str) -> bool {
        self.settings
            .get(CORE, key)
            .and_then(Value::as_bool)
            .unwrap_or_else(|| {
                CORE_SETTINGS
                    .iter()
                    .find(|(k, _)| *k == key)
                    .is_some_and(|(_, d)| *d)
            })
    }
}

impl Table {
    /// Подключить установленные плагины (после открытия мира или установки).
    pub fn attach_plugins(&self, plugins: Arc<Plugins>) {
        *self.plugins.write().unwrap_or_else(|e| e.into_inner()) = plugins;
        self.send_plugins();
    }

    fn registry(&self) -> Arc<Plugins> {
        self.plugins
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Клиентский файл включённого плагина (скрипт или ресурс).
    pub fn plugin_file(&self, id: &str, path: &str) -> Option<Vec<u8>> {
        if !self.lock().plugins.active(id) {
            return None;
        }
        self.registry().get(id)?.file(path).map(<[u8]>::to_vec)
    }

    /// Плагины глазами участника: мастеру — все установленные, игроку —
    /// только работающие в этом мире.
    pub(super) fn plugins_for(&self, inner: &Inner, is_master: bool) -> Vec<PluginInfo> {
        let registry = self.registry();
        let system = inner.system.id();
        let state = &inner.plugins;
        registry
            .list()
            .filter(|p| is_master || state.active(&p.manifest.id))
            .map(|p| {
                let id = &p.manifest.id;
                let mut info = p.info();
                info.enabled = state.enabled.contains(id);
                info.problem = state
                    .stopped
                    .get(id)
                    .cloned()
                    .or_else(|| registry.problem(id, system, &state.enabled));
                info
            })
            .collect()
    }

    /// Разослать список плагинов и параметры.
    pub(super) fn send_plugins(&self) {
        let inner = self.lock();
        let master = self.plugins_for(&inner, true);
        let players = self.plugins_for(&inner, false);
        let settings = inner.plugins.settings.clone();
        drop(inner);
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::Plugins {
                plugins: master,
                settings: settings.clone(),
            },
        ));
        self.send(Outbound::to(
            Visibility::Players,
            ServerMsg::Plugins {
                plugins: players,
                settings,
            },
        ));
    }

    pub(super) fn plugin_act(&self, action: PluginAction) -> R {
        match action {
            PluginAction::SetEnabled { enabled } => self.set_enabled(enabled),
            PluginAction::SetSetting { scope, key, value } => self.set_setting(scope, key, value),
            PluginAction::Command {
                plugin,
                command,
                args,
            } => self.plugin_command(&plugin, &command, args),
        }
    }

    fn set_enabled(&self, mut enabled: Vec<String>) -> R {
        enabled.sort();
        enabled.dedup();
        let registry = self.registry();
        let mut inner = self.lock();
        let system = inner.system.id().to_owned();
        for id in &enabled {
            if let Some(problem) = registry.problem(id, &system, &enabled) {
                let title = registry.get(id).map_or(id.as_str(), |p| &p.manifest.title);
                return Err(format!("«{title}»: {problem}"));
            }
        }
        let json = serde_json::to_string(&enabled).map_err(|e| e.to_string())?;
        inner.store.set_meta(META_PLUGINS, &json).map_err(|e| {
            tracing::error!("не удалось сохранить модули мира: {e:#}");
            "Не удалось сохранить модули мира.".to_owned()
        })?;
        // Сохранённый заново список снимает остановку после сбоев.
        let state = &mut inner.plugins;
        state.stopped.clear();
        state.failures.clear();
        state.enabled = enabled;
        drop(inner);
        self.send_plugins();
        Ok(())
    }

    fn set_setting(&self, scope: String, key: String, value: Value) -> R {
        let registry = self.registry();
        let mut inner = self.lock();
        let valid = match scope.as_str() {
            CORE => CORE_SETTINGS.iter().any(|(k, _)| *k == key) && value.is_boolean(),
            SYSTEM => false,
            id => {
                let def = registry
                    .get(id)
                    .filter(|_| inner.plugins.enabled.iter().any(|e| e == id))
                    .and_then(|p| p.manifest.settings.iter().find(|s| s.key == key).cloned());
                def.is_some_and(|d| fits(&d, &value))
            }
        };
        if !valid {
            return Err("Такого параметра нет.".into());
        }
        let state = &mut inner.plugins;
        state
            .settings
            .values
            .entry(scope)
            .or_default()
            .insert(key, value);
        let json = serde_json::to_string(&state.settings).map_err(|e| e.to_string())?;
        inner.store.set_meta(META_SETTINGS, &json).map_err(|e| {
            tracing::error!("не удалось сохранить параметры: {e:#}");
            "Не удалось сохранить параметры.".to_owned()
        })?;
        drop(inner);
        self.send_plugins();
        Ok(())
    }

    /// Контекст вызова и сам плагин; `None` — плагин не работает в этом мире.
    fn prepare(&self, id: &str) -> Option<(Arc<PluginPackage>, Ctx)> {
        let plugin = self.registry().get(id)?.clone();
        let inner = self.lock();
        if !inner.plugins.active(id) || !plugin.has_server() {
            return None;
        }
        let settings = plugin
            .manifest
            .settings
            .iter()
            .map(|d| {
                let v = inner
                    .plugins
                    .settings
                    .get(id, &d.key)
                    .cloned()
                    .unwrap_or_else(|| d.default.clone());
                (d.key.clone(), v)
            })
            .collect();
        let ctx = Ctx {
            system: inner.system.id().to_owned(),
            campaigns: inner
                .campaigns
                .iter()
                .map(|c| CampaignRef {
                    id: c.id.clone(),
                    name: c.name.clone(),
                })
                .collect(),
            settings,
            seed: fastrand::u32(..),
        };
        Some((plugin, ctx))
    }

    fn plugin_command(&self, id: &str, command: &str, args: Value) -> R {
        let (plugin, ctx) = self.prepare(id).ok_or("Этот модуль не включён в мире.")?;
        // Команда кнопки или её предпросмотр; предпросмотр уходит форме кнопки.
        let tool = plugin
            .manifest
            .tools
            .iter()
            .find(|t| t.command == command || (!t.preview.is_empty() && t.preview == command))
            .map(|t| t.command.clone())
            .ok_or("У модуля нет такой команды.")?;
        let input = json!({ "hook": "command", "ctx": ctx, "command": command, "args": args });
        self.run_hook(&plugin, &input, Some(&tool))
    }

    /// Вызвать хук и применить эффекты. Отказ плагина («Выберите от 3 до 12
    /// комнат») — ответ мастеру; сбой — сообщение мастеру и счётчик сбоев.
    /// `tool` — кнопка мастера, из формы которой пришла команда (`None` — хук).
    fn run_hook(&self, plugin: &PluginPackage, input: &Value, tool: Option<&str>) -> R {
        let by_master = tool.is_some();
        let id = &plugin.manifest.id;
        let title = &plugin.manifest.title;
        match plugin.call(input, fastrand::u64(..)) {
            Ok(answer) => {
                let effects: Vec<Effect> = match serde_json::from_value(answer.value) {
                    Ok(e) => e,
                    Err(e) => {
                        self.plugin_failed(plugin, format!("непонятный ответ: {e}"));
                        return Ok(());
                    }
                };
                self.lock().plugins.failures.remove(id);
                if let Err(e) = self.apply_effects(plugin, effects, tool) {
                    self.plugin_failed(plugin, e);
                }
                Ok(())
            }
            Err(CallError::Refused(reason)) if by_master => Err(format!("«{title}»: {reason}")),
            Err(CallError::Refused(_)) => Ok(()),
            Err(CallError::Crashed(reason)) => {
                self.plugin_failed(plugin, reason);
                Ok(())
            }
        }
    }

    fn plugin_failed(&self, plugin: &PluginPackage, reason: String) {
        let id = plugin.manifest.id.clone();
        let title = &plugin.manifest.title;
        tracing::warn!("модуль {id}: {reason}");
        let mut inner = self.lock();
        let failures = inner.plugins.failures.entry(id.clone()).or_default();
        *failures += 1;
        let stop = *failures >= MAX_FAILURES;
        let message = if stop {
            let why = format!("Остановлен после {MAX_FAILURES} сбоев подряд: {reason}");
            inner.plugins.stopped.insert(id.clone(), why.clone());
            format!(
                "Модуль «{title}» остановлен: {reason}. Включите его заново в «Управлении модулями»."
            )
        } else {
            format!("Ошибка модуля «{title}»: {reason}. Стол продолжает работать.")
        };
        drop(inner);
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::PluginError {
                plugin: id,
                message,
            },
        ));
        if stop {
            self.send_plugins();
        }
    }

    /// Выполнить эффекты. Если хоть на один нет права — не выполняется ничего.
    fn apply_effects(
        &self,
        plugin: &PluginPackage,
        effects: Vec<Effect>,
        tool: Option<&str>,
    ) -> Result<(), String> {
        for effect in &effects {
            let needs = match effect {
                Effect::Chat { .. } => Some(Permission::Chat),
                Effect::CreateScene(_) => Some(Permission::Scenes),
                Effect::Client { .. } | Effect::Preview(_) => None,
            };
            if let Some(p) = needs.filter(|p| !plugin.allows(*p)) {
                return Err(format!("нет права «{}»", p.label()));
            }
        }
        for effect in effects {
            match effect {
                Effect::Chat { text } => self.plugin_chat(plugin, text)?,
                Effect::CreateScene(scene) => self.plugin_scene(scene)?,
                Effect::Client { event } => self.send(Outbound::to(
                    Visibility::All,
                    ServerMsg::PluginEvent {
                        plugin: plugin.manifest.id.clone(),
                        event,
                    },
                )),
                Effect::Preview(preview) => {
                    let command = tool.ok_or("предпросмотр вне формы кнопки")?;
                    self.plugin_preview(plugin, command, preview)?;
                }
            }
        }
        Ok(())
    }

    fn plugin_chat(&self, plugin: &PluginPackage, text: String) -> Result<(), String> {
        let text = text.trim();
        if text.is_empty() || text.chars().count() > super::MAX_TEXT {
            return Err("слишком длинное или пустое сообщение".into());
        }
        let mut inner = self.lock();
        let entry = ChatEntry {
            id: inner.next_chat,
            at: now_ms(),
            author: Author {
                id: plugin_author(&plugin.manifest.id),
                name: plugin.manifest.title.clone(),
                color: "#8a8f98".into(),
            },
            audience: Audience::Public,
            buttons: Vec::new(),
            body: ChatBody::Text {
                text: text.to_owned(),
            },
        };
        if let Err(e) = inner.store.append_chat(&entry) {
            tracing::error!("не удалось сохранить запись летописи: {e:#}");
        }
        inner.remember_chat(&entry);
        drop(inner);
        self.send(Outbound::Chat(entry));
        Ok(())
    }

    fn plugin_preview(&self, plugin: &PluginPackage, command: &str, p: Preview) -> R {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(&p.png)
            .map_err(|_| "картинка предпросмотра не в base64")?;
        if !bytes.starts_with(b"\x89PNG") || bytes.len() > MAX_IMAGE {
            return Err("картинка предпросмотра — не PNG или слишком большая".into());
        }
        if p.spots.len() > 64 || p.note.chars().count() > 300 {
            return Err("слишком много точек предпросмотра".into());
        }
        let spots = p
            .spots
            .into_iter()
            .map(|s| rustforge_protocol::plugin::PreviewSpot {
                field: s.field,
                value: s.value,
                x: s.x.clamp(0.0, 1.0),
                y: s.y.clamp(0.0, 1.0),
                label: s.label.chars().take(60).collect(),
            })
            .collect();
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::PluginPreview {
                plugin: plugin.manifest.id.clone(),
                command: command.to_owned(),
                preview: rustforge_protocol::plugin::PluginPreview {
                    png: p.png,
                    width: p.width,
                    height: p.height,
                    spots,
                    note: p.note,
                },
            },
        ));
        Ok(())
    }

    fn plugin_scene(&self, s: NewScene) -> Result<(), String> {
        let name: String = s.name.trim().chars().take(60).collect();
        if name.is_empty() {
            return Err("у сцены нет названия".into());
        }
        if !(8..=400).contains(&s.cell)
            || !(1..=400).contains(&s.cols)
            || !(1..=400).contains(&s.rows)
        {
            return Err("недопустимый размер сетки".into());
        }
        if s.walls.len() > 20_000
            || s.walls.iter().any(|w| {
                [w.x1, w.y1, w.x2, w.y2]
                    .iter()
                    .any(|v| !v.is_finite() || v.abs() > 200_000.0)
            })
        {
            return Err("недопустимые стены".into());
        }
        let png = match &s.map {
            Some(map) => {
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(&map.png)
                    .map_err(|_| "картинка карты не в base64")?;
                if !bytes.starts_with(b"\x89PNG") {
                    return Err("картинка карты — не PNG".into());
                }
                Some((bytes, map.width, map.height))
            }
            None => None,
        };
        if s.lights.len() > MAX_PROPS
            || s.objects.len() > MAX_PROPS
            || s.images.len() > 32
            || s.reveal.len() > 160_000
        {
            return Err("слишком много объектов сцены".into());
        }
        let finite = |v: &[f32]| v.iter().all(|v| v.is_finite() && v.abs() <= 200_000.0);
        let mut images = HashMap::new();
        for image in &s.images {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(&image.data)
                .map_err(|_| "картинка объекта не в base64")?;
            let ext = image.ext.to_ascii_lowercase();
            let ok = match ext.as_str() {
                "png" => bytes.starts_with(b"\x89PNG"),
                "webp" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
                _ => false,
            };
            if !ok || bytes.len() > MAX_IMAGE {
                return Err("картинка объекта — не PNG/WebP или слишком большая".into());
            }
            images.insert(image.key.clone(), (bytes, ext));
        }
        let lights: Vec<Light> = s
            .lights
            .iter()
            .filter(|l| finite(&[l.x, l.y]))
            .map(|l| Light {
                id: new_id(),
                x: l.x,
                y: l.y,
                bright: l.bright.min(1000),
                dim: l.dim.min(1000),
                color: if l.color.len() == 7 && l.color.starts_with('#') {
                    l.color.clone()
                } else {
                    "#ffb35c".into()
                },
                flame: l.flame,
                disabled: false,
                hidden: false,
            })
            .collect();
        if s.objects.iter().any(|o| {
            !finite(&[o.x, o.y, o.w, o.h])
                || o.w < 1.0
                || o.h < 1.0
                || (!o.image.is_empty() && !images.contains_key(&o.image))
                || serde_json::to_string(&o.system).map_or(true, |t| t.len() > 20_000)
        }) {
            return Err("недопустимые объекты".into());
        }
        let mut inner = self.lock();
        if !inner.campaigns.iter().any(|c| c.id == s.campaign_id) {
            return Err("такой кампании нет".into());
        }
        let mut scene = new_scene(&s.campaign_id, Some(new_id()), &name);
        let mut objects = Vec::new();
        let reveal: Vec<[i32; 2]> = s
            .reveal
            .iter()
            .filter(|[c, r]| *c < s.cols && *r < s.rows)
            .map(|&[c, r]| [c as i32, r as i32])
            .collect();
        scene.grid.size = s.cell;
        scene.grid.cols = s.cols;
        scene.grid.rows = s.rows;
        scene.lighting.vision = s.vision;
        // Открытые клетки имеют смысл только при тумане: остальное скрыто.
        scene.lighting.fog = !reveal.is_empty();
        let walls: Vec<Wall> = s
            .walls
            .iter()
            .map(|w| Wall {
                id: new_id(),
                x1: w.x1,
                y1: w.y1,
                x2: w.x2,
                y2: w.y2,
                blocks: Default::default(),
                door: w.door.then_some(Door {
                    secret: w.secret,
                    ..Door::default()
                }),
                system: Default::default(),
            })
            .collect();
        inner
            .store
            .transaction(|store| {
                if let Some((bytes, width, height)) = &png {
                    let asset = store.put_asset(bytes, "png")?;
                    scene.map = Some(MapImage {
                        asset,
                        width: *width,
                        height: *height,
                    });
                }
                store.save_scene(&scene)?;
                for wall in &walls {
                    store.save_wall(&scene.id, wall)?;
                }
                let mut assets = HashMap::new();
                for (key, (bytes, ext)) in &images {
                    assets.insert(key.clone(), store.put_asset(bytes, ext)?);
                }
                for o in &s.objects {
                    let object = SceneObject {
                        id: new_id(),
                        asset: assets.get(&o.image).cloned().unwrap_or_default(),
                        x: o.x,
                        y: o.y,
                        w: o.w,
                        h: o.h,
                        system: SystemData(o.system.clone()),
                    };
                    store.save_object(&scene.id, &object)?;
                    objects.push(object);
                }
                for light in &lights {
                    store.save_light(&scene.id, light)?;
                }
                if !reveal.is_empty() {
                    store.save_fog(&scene.id, &reveal)?;
                }
                Ok(())
            })
            .map_err(|e| {
                tracing::error!("не удалось сохранить сцену модуля: {e:#}");
                "не удалось сохранить сцену".to_owned()
            })?;
        inner.scenes.push(SceneData {
            walls,
            lights,
            objects,
            revealed: reveal.into_iter().collect(),
            ..SceneData::new(scene)
        });
        drop(inner);
        self.send_library();
        Ok(())
    }

    /// Запомнить запись летописи для хуков плагинов. Плагины видят только
    /// открытые записи людей — шёпот, тайные броски и свои сообщения нет.
    /// Вызывается из рассылки, возможно под замком стола, поэтому только копит.
    pub(super) fn queue_chat(&self, entry: &ChatEntry) {
        if entry.audience == Audience::Public
            && !entry.author.id.starts_with(PLUGIN_AUTHOR)
            && !matches!(entry.body, ChatBody::SecretRoll { .. })
        {
            let mut pending = self.pending_chat.lock().unwrap_or_else(|e| e.into_inner());
            if pending.len() < 64 {
                pending.push(entry.clone());
            }
        }
    }

    /// Показать накопленные открытые записи плагинам с правом `chat`.
    pub(super) fn drain_chat_hooks(&self) {
        let pending =
            std::mem::take(&mut *self.pending_chat.lock().unwrap_or_else(|e| e.into_inner()));
        if pending.is_empty() {
            return;
        }
        let registry = self.registry();
        let enabled = self.lock().plugins.enabled.clone();
        for id in enabled {
            let Some(p) = registry.get(&id) else { continue };
            if !p.allows(Permission::Chat) || !p.has_server() {
                continue;
            }
            for entry in &pending {
                let Some((plugin, ctx)) = self.prepare(&id) else {
                    break;
                };
                let input = json!({ "hook": "chat", "ctx": ctx, "entry": entry });
                let _ = self.run_hook(&plugin, &input, None);
            }
        }
    }
}

/// Сколько света и объектов может принести сцена плагина.
const MAX_PROPS: usize = 2000;
/// Предел картинки плагина, байт.
const MAX_IMAGE: usize = 4 * 1024 * 1024;

/// Автор записей плагина в летописи.
const PLUGIN_AUTHOR: &str = "plugin:";

fn plugin_author(id: &str) -> String {
    format!("{PLUGIN_AUTHOR}{id}")
}

/// Значение подходит к описанию параметра.
fn fits(def: &rustforge_protocol::plugin::SettingDef, value: &Value) -> bool {
    match def.kind.as_str() {
        "bool" => value.is_boolean(),
        "number" => value
            .as_f64()
            .is_some_and(|n| def.min.is_none_or(|m| n >= m) && def.max.is_none_or(|m| n <= m)),
        "text" => value.as_str().is_some_and(|s| s.chars().count() <= 200),
        "choice" => value
            .as_str()
            .is_some_and(|s| def.options.iter().any(|(v, _)| v == s)),
        _ => false,
    }
}
