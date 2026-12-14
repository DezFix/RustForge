//! Медиатека мира: картинки и звуки, которые мастер раскладывает по папкам.
//! Файлы лежат в мире (ассеты), здесь — только их подписи. Игрокам не отправляется.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Что лежит в медиатеке.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MediaLibrary {
    /// Пути папок («Карты/Подземелья»), по алфавиту.
    pub folders: Vec<String>,
    /// Все файлы мира. Неразложенные — с пустой папкой.
    pub files: Vec<MediaFile>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum MediaKind {
    Image,
    Sound,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MediaFile {
    /// Имя ассета мира.
    pub asset: String,
    pub kind: MediaKind,
    pub name: String,
    /// Путь папки; пусто — «Без папки».
    pub folder: String,
    pub tags: String,
    /// Размер картинки в пикселях (у звука — нет).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub size: Option<[u32; 2]>,
    /// Байт в файле.
    #[ts(type = "number")]
    pub bytes: u64,
}

/// Правка медиатеки (только мастер).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum MediaAction {
    /// Подписать файл мира: название, папка, теги. Так же — после загрузки.
    Edit {
        asset: String,
        name: String,
        folder: String,
        tags: String,
    },
    /// Убрать файл из медиатеки. Сам файл остаётся в мире, если где-то нужен.
    Remove { asset: String },
    /// Создать папку (путь целиком).
    NewFolder { path: String },
    /// Удалить папку; файлы и подпапки поднимаются на уровень выше.
    DeleteFolder { path: String },
    /// Сделать картинку картой сцены.
    UseAsMap { asset: String, scene: String },
}
