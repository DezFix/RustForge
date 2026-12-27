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
    /// Папка предмета мира в каталоге «Предметы».
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub folder: Option<String>,
    /// Пакет компендиума, откуда запись (`None` — статья мира).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub pack: Option<String>,
}

impl ArticleMeta {
    /// Что игрок видит в вики: компендиум системы (только чтение) без статей,
    /// которые система оставила мастеру, и открытые мастером статьи мира.
    pub fn player_visible(&self) -> bool {
        matches!(self.section, WikiSection::Rules | WikiSection::Conditions)
            || (self.visible
                && (self.section.is_world()
                    || self
                        .pack
                        .as_deref()
                        .is_some_and(|p| p.starts_with("system-"))))
    }
}

/// Откуда пакет компендиума.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PackSource {
    /// Поставляет игровая система (у D&D — разделы SRD).
    System,
    /// Загружен мастером в этот мир.
    World,
}

/// Пакет компендиума в списке.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CompendiumPack {
    pub id: String,
    pub label: String,
    pub source: PackSource,
    /// Сколько в пакете записей.
    pub count: u32,
}

/// Файл пакета компендиума (его загружает мастер).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PackFile {
    /// Латиница, цифры, `-` и `_`.
    pub id: String,
    pub label: String,
    /// Указание источника и лицензии для всех записей пакета.
    #[serde(default)]
    pub source: String,
    pub entries: Vec<PackEntry>,
}

/// Запись пакета: статья, как её пишет мастер, с id внутри пакета.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PackEntry {
    pub id: String,
    #[serde(default = "homebrew")]
    pub section: WikiSection,
    pub title: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub body: String,
    /// Данные игровой системы (у D&D — шаблон предмета `item`).
    #[serde(flatten)]
    #[ts(skip)]
    pub system: crate::SystemData,
}

fn homebrew() -> WikiSection {
    WikiSection::Homebrew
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
    /// Кольцо: стена по окружности радиусом `feet` («Стена огня» кольцом).
    Ring,
}

/// Область заклинания: форма и размер в футах (радиус, длина или сторона).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Area {
    pub shape: AreaShape,
    pub feet: u16,
    /// Сколько таких областей ставит заклинание (по умолчанию одну).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub count: Option<u8>,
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
    /// Прочие умения с ценой в ходу (по словам системы): название, текст,
    /// какой ресурс хода тратят.
    #[serde(default)]
    pub features: Vec<MonsterFeature>,
}

/// Умение существа для окна действий: «Ловкий побег» за бонусное действие.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MonsterFeature {
    pub name: String,
    pub text: String,
    /// id ресурса хода системы, который тратит умение.
    pub cost: String,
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
    /// Область способности: её ставят шаблоном, а не выбором цели.
    #[serde(default)]
    pub area: Option<Area>,
    /// Сервер сам считает попадание, спасброски и урон.
    #[serde(default)]
    pub auto: bool,
}

/// Статья целиком.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Article {
    pub meta: ArticleMeta,
    /// Текст в Markdown; ссылки на другие статьи — `[[Название]]`.
    pub body: String,
    /// Страницы записи журнала (у статей мира). Секретные игрокам не уходят.
    #[serde(default)]
    pub pages: Vec<JournalPage>,
    pub facts: Vec<Fact>,
    /// Указание источника (для статей SRD — CC‑BY‑4.0).
    pub source: Option<String>,
    /// Статья мира — её можно править.
    pub editable: bool,
    #[serde(rename = "use")]
    #[ts(rename = "use")]
    pub usage: ArticleUse,
}

/// Страница записи журнала.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct JournalPage {
    /// id страницы внутри записи (назначает сервер, если пусто).
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    /// Текст в Markdown: `[[Статья]]`, `[[@actor:id|Имя]]`, `[[@item:id|Предмет]]`.
    #[serde(default)]
    pub body: String,
    /// Секрет мастера: игроки страницу не получают.
    #[serde(default)]
    pub secret: bool,
}

/// Статья мира, как её присылает мастер.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WikiDraft {
    pub section: WikiSection,
    pub title: String,
    pub summary: String,
    /// Текст статьи до журнала; при сохранении становится первой страницей.
    #[serde(default)]
    pub body: String,
    pub visible: bool,
    /// Страницы записи журнала.
    #[serde(default)]
    pub pages: Vec<JournalPage>,
    /// Данные игровой системы (у D&D — шаблон предмета `item`), как у статьи.
    #[serde(flatten)]
    #[ts(skip)]
    pub system: crate::SystemData,
}

/// Текст записи компендиума на языке мастера — для копии в «Мой мир».
/// Механику копия всегда берёт из самой записи.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CopyText {
    pub title: String,
    pub summary: String,
    pub body: String,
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
    /// Только записи этого пакета компендиума.
    #[ts(optional)]
    pub pack: Option<String>,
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
