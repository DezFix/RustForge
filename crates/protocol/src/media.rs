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
    /// Анимированная карта (WebM, MP4); звук не проигрывается.
    Video,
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
    /// Размер картинки или кадра видео в пикселях (у звука — нет).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub size: Option<[u32; 2]>,
    /// Кадр видео: миниатюра и карта под туманом.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub still: Option<String>,
    /// Где используется: сцены, герои, предметы (первые несколько).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub used: Vec<String>,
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
    /// Удалить файл: он уходит из папки мира в корзину системы.
    Remove { asset: String },
    /// Создать папку (путь целиком).
    NewFolder { path: String },
    /// Удалить папку; файлы и подпапки поднимаются на уровень выше.
    DeleteFolder { path: String },
    /// Кадр для видео, которое положили в папку: его снимает окно мастера.
    Still { asset: String, still: String },
    /// Сделать картинку картой сцены.
    UseAsMap { asset: String, scene: String },
}
