//! Общие записи ядра: персонаж и предмет — то, что одинаково в любой игровой
//! системе.
//!
//! Ядро знает id, тип, имя, картинку, владельца, папку и управление мастером.
//! Всё остальное (лист, расчёты, свойства предмета) — данные системы в поле
//! `system`. По сети и в хранилище они лежат на одном уровне с полями ядра.

use std::ops::{Deref, DerefMut};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Персонаж: поля ядра и данные игровой системы `S`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Actor<S> {
    pub id: String,
    /// Тип записи в системе: `hero` — герой игрока, `npc` — персонаж мастера.
    #[serde(rename = "type", default)]
    #[ts(rename = "type")]
    pub kind: String,
    /// Имя в каталогах и списках.
    #[serde(default)]
    pub name: String,
    /// Картинка (ассет мира).
    #[serde(default)]
    pub img: Option<String>,
    /// id игрока, который играет персонажем; `None` — свободен (персонаж мастера).
    #[serde(default)]
    pub owner: Option<String>,
    /// Мастер временно управляет персонажем игрока.
    #[serde(default)]
    pub master_controlled: bool,
    /// Папка в каталоге (`None` — в корне).
    #[serde(default)]
    pub folder: Option<String>,
    /// Данные игровой системы (лежат на одном уровне с полями ядра).
    #[serde(flatten)]
    #[ts(flatten)]
    pub system: S,
}

/// Предмет: поля ядра и данные игровой системы `S`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Item<S> {
    pub id: String,
    /// Тип записи в системе (у D&D — `item`).
    #[serde(rename = "type", default)]
    #[ts(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub name: String,
    /// Картинка (ассет мира).
    #[serde(default)]
    pub img: Option<String>,
    /// Владелец-игрок; `None` — предмет мира.
    #[serde(default)]
    pub owner: Option<String>,
    /// Папка в каталоге (`None` — в корне).
    #[serde(default)]
    pub folder: Option<String>,
    /// Данные игровой системы (лежат на одном уровне с полями ядра).
    #[serde(flatten)]
    #[ts(flatten)]
    pub system: S,
}

/// Предмет мира: данные системы как JSON.
pub type ItemRecord = Item<SystemData>;

impl<S> Deref for Actor<S> {
    type Target = S;
    fn deref(&self) -> &S {
        &self.system
    }
}

impl<S> DerefMut for Actor<S> {
    fn deref_mut(&mut self) -> &mut S {
        &mut self.system
    }
}

/// Данные игровой системы в записи ядра: ядро их не разбирает.
///
/// Разбирает и пишет их сама система (у D&D — `play::Heroes`).
#[derive(Debug, Clone, PartialEq, Eq, Default, TS)]
#[ts(export, type = "Record<string, unknown>")]
pub struct SystemData(pub serde_json::Map<String, serde_json::Value>);

impl Serialize for SystemData {
    fn serialize<Z: serde::Serializer>(&self, s: Z) -> Result<Z::Ok, Z::Error> {
        self.0.serialize(s)
    }
}

impl<'de> Deserialize<'de> for SystemData {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        serde_json::Map::deserialize(d).map(SystemData)
    }
}

impl SystemData {
    /// Есть ли данные системы.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Разобрать поле `key`; нет поля или оно испорчено — `None`.
    pub fn get<T: serde::de::DeserializeOwned>(&self, key: &str) -> Option<T> {
        self.0
            .get(key)
            .filter(|v| !v.is_null())
            .and_then(|v| T::deserialize(v).ok())
    }

    /// Записать поле `key` (`None` — убрать).
    pub fn set<T: Serialize>(&mut self, key: &str, value: Option<&T>) {
        match value.and_then(|v| serde_json::to_value(v).ok()) {
            Some(v) => {
                self.0.insert(key.to_owned(), v);
            }
            None => {
                self.0.remove(key);
            }
        }
    }
}

/// Персонаж в мире ядра: поля ядра и данные системы как JSON.
pub type ActorRecord = Actor<SystemData>;

/// Данные системы как JSON-объект.
fn to_object<S: Serialize>(system: &S) -> serde_json::Result<SystemData> {
    match serde_json::to_value(system)? {
        serde_json::Value::Object(map) => Ok(SystemData(map)),
        _ => Err(serde::ser::Error::custom(
            "данные системы должны быть объектом",
        )),
    }
}

impl<S> Actor<S> {
    /// Та же запись с другими данными системы.
    pub fn with_system<T>(&self, system: T) -> Actor<T> {
        Actor {
            id: self.id.clone(),
            kind: self.kind.clone(),
            name: self.name.clone(),
            img: self.img.clone(),
            owner: self.owner.clone(),
            master_controlled: self.master_controlled,
            folder: self.folder.clone(),
            system,
        }
    }
}

impl<S: Serialize> Actor<S> {
    /// Запись ядра с теми же полями и данными системы в JSON.
    pub fn to_record(&self) -> serde_json::Result<ActorRecord> {
        Ok(self.with_system(to_object(&self.system)?))
    }
}

impl ActorRecord {
    /// Разобрать данные системы в тип `S`.
    pub fn parse<S: serde::de::DeserializeOwned>(&self) -> serde_json::Result<Actor<S>> {
        Ok(self.with_system(S::deserialize(serde_json::Value::Object(
            self.system.0.clone(),
        ))?))
    }
}

impl<S> Item<S> {
    /// Та же запись с другими данными системы.
    pub fn with_system<T>(&self, system: T) -> Item<T> {
        Item {
            id: self.id.clone(),
            kind: self.kind.clone(),
            name: self.name.clone(),
            img: self.img.clone(),
            owner: self.owner.clone(),
            folder: self.folder.clone(),
            system,
        }
    }
}

impl<S: Serialize> Item<S> {
    /// Запись ядра с теми же полями и данными системы в JSON.
    pub fn to_record(&self) -> serde_json::Result<ItemRecord> {
        Ok(self.with_system(to_object(&self.system)?))
    }
}

impl ItemRecord {
    /// Разобрать данные системы в тип `S`.
    pub fn parse<S: serde::de::DeserializeOwned>(&self) -> serde_json::Result<Item<S>> {
        Ok(self.with_system(S::deserialize(serde_json::Value::Object(
            self.system.0.clone(),
        ))?))
    }
}
