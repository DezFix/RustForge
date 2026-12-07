//! Вики: статьи правил SRD и статьи мира мастера, поиск.
//!
//! Статьи SRD собираются из `systems/dnd5e/content/srd` (данные героев, главы правил,
//! бестиарий); статьи мира мастер пишет сам. Ищет сервер (tantivy с русским
//! стеммером), игрокам скрытые статьи мира не уходят никогда.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Раздел оглавления.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum WikiSection {
    Rules,
    Conditions,
    Species,
    Classes,
    Backgrounds,
    Feats,
    Spells,
    Equipment,
    MagicItems,
    Monsters,
    // --- «Мой мир» ---
    Places,
    People,
    Plot,
    Homebrew,
}

impl WikiSection {
    pub const ALL: [WikiSection; 14] = [
        WikiSection::Rules,
        WikiSection::Conditions,
        WikiSection::Species,
        WikiSection::Classes,
        WikiSection::Backgrounds,
        WikiSection::Feats,
        WikiSection::Spells,
        WikiSection::Equipment,
        WikiSection::MagicItems,
        WikiSection::Monsters,
        WikiSection::Places,
        WikiSection::People,
        WikiSection::Plot,
        WikiSection::Homebrew,
    ];

    /// Раздел «Мой мир» (статьи мастера).
    pub fn is_world(self) -> bool {
        matches!(
            self,
            WikiSection::Places | WikiSection::People | WikiSection::Plot | WikiSection::Homebrew
        )
    }

    pub fn key(self) -> &'static str {
        match self {
            WikiSection::Rules => "rules",
            WikiSection::Conditions => "conditions",
            WikiSection::Species => "species",
            WikiSection::Classes => "classes",
            WikiSection::Backgrounds => "backgrounds",
            WikiSection::Feats => "feats",
            WikiSection::Spells => "spells",
            WikiSection::Equipment => "equipment",
            WikiSection::MagicItems => "magicItems",
            WikiSection::Monsters => "monsters",
            WikiSection::Places => "places",
            WikiSection::People => "people",
            WikiSection::Plot => "plot",
            WikiSection::Homebrew => "homebrew",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }
}

/// Статья в оглавлении и для превью ссылок `[[…]]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ArticleMeta {
    pub id: String,
    pub section: WikiSection,
    pub title: String,
    /// «Заклинание 3 круга, воплощение».
    pub subtitle: String,
    /// Одна-две фразы для всплывающей подсказки.
    pub summary: String,
    /// Видна игрокам (статьи SRD — всегда).
    pub visible: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub inventory_item: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub art: Option<WikiArt>,
}

/// Иллюстрация из медиатеки мира.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WikiArt {
    pub asset: String,
    /// Мастер заменил иллюстрацию статьи через вики.
    pub custom: bool,
}

/// Строка «Время: 1 действие».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Fact {
    pub label: String,
    pub value: String,
}

/// Форма области заклинания (шаблон на карту).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum AreaShape {
    Sphere,
    Cone,
    Line,
    Cube,
    Cylinder,
}

/// Область заклинания: форма и размер в футах (радиус, длина или сторона).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Area {
    pub shape: AreaShape,
    pub feet: u16,
}

/// Чем пригодна статья за столом: кнопки «Герою», «Бросить», «Шаблон на карту», «Токен».
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ArticleUse {
    /// Заклинание SRD (id) — можно добавить герою.
    pub spell: Option<String>,
    /// Формула броска: «8d6».
    pub roll: Option<String>,
    pub area: Option<Area>,
    /// Монстр — можно поставить токеном.
    pub token: Option<MonsterToken>,
    /// Данные игровой системы (у D&D — шаблон предмета `item`).
    /// В JSON лежат на одном уровне с полями ядра.
    #[serde(flatten)]
    #[ts(skip)]
    pub system: crate::SystemData,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MonsterToken {
    /// id монстра в бестиарии.
    pub stat: String,
    pub name: String,
    /// Размер в клетках.
    pub size: u8,
    pub color: String,
    /// «ПО 1/2 · Средний».
    pub note: String,
    pub hp: u16,
    pub ac: u8,
    /// Бонус инициативы (модификатор Ловкости).
    pub initiative: i8,
    /// Атаки для карточки: клик — попадание и урон.
    pub attacks: Vec<MonsterAttack>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MonsterAttack {
    pub name: String,
    pub bonus: Option<i8>,
    /// Урон: «2d6+4».
    pub damage: Option<String>,
    /// Спасбросок и Сл, если атака через спасбросок: «Лвк 12».
    pub save: Option<String>,
}

/// Статья целиком.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Article {
    pub meta: ArticleMeta,
    /// Текст в Markdown; ссылки на другие статьи — `[[Название]]`.
    pub body: String,
    pub facts: Vec<Fact>,
    /// Указание источника (для статей SRD — CC‑BY‑4.0).
    pub source: Option<String>,
    /// Статья мира — её можно править.
    pub editable: bool,
    #[serde(rename = "use")]
    #[ts(rename = "use")]
    pub usage: ArticleUse,
}

/// Статья мира, как её присылает мастер.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WikiDraft {
    pub section: WikiSection,
    pub title: String,
    pub summary: String,
    pub body: String,
    pub visible: bool,
    /// Данные игровой системы (у D&D — шаблон предмета `item`), как у статьи.
    #[serde(flatten)]
    #[ts(skip)]
    pub system: crate::SystemData,
}

/// Фильтры поиска (все необязательны).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct WikiFilter {
    pub section: Option<WikiSection>,
    /// Круг заклинания (0 — заговор).
    pub level: Option<u8>,
    /// Школа магии (`evocation`…).
    pub school: Option<String>,
    /// Класс (`wizard`…).
    pub class: Option<String>,
    /// Показатель опасности монстра («1/2», «5»).
    pub cr: Option<String>,
}

/// Кусок фрагмента текста; `hit` — совпадение с запросом (подсветить).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SnippetPart {
    pub text: String,
    pub hit: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WikiHit {
    pub meta: ArticleMeta,
    /// Название с подсветкой совпадений.
    pub title: Vec<SnippetPart>,
    /// Фрагмент текста с подсветкой (может быть пустым).
    pub snippet: Vec<SnippetPart>,
}
