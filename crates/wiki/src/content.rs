//! Контент вики, которого нет в данных героев: главы правил, состояния,
//! бестиарий, чудесные предметы (`content/srd`).

use std::sync::OnceLock;

use serde::Deserialize;

/// Глава из Markdown-файла. Формат:
///
/// ```text
/// ## Название {#id}
/// > Краткое содержание одной строкой.
///
/// Текст…
/// ```
pub struct Chapter {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub body: String,
}

pub fn parse_chapters(src: &str) -> Vec<Chapter> {
    let mut out: Vec<Chapter> = Vec::new();
    for line in src.lines() {
        if let Some(head) = line.strip_prefix("## ") {
            let (title, id) = match (head.rfind("{#"), head.rfind('}')) {
                (Some(a), Some(b)) if a < b => (head[..a].trim(), head[a + 2..b].trim()),
                _ => (head.trim(), ""),
            };
            out.push(Chapter {
                id: id.to_owned(),
                title: title.to_owned(),
                summary: String::new(),
                body: String::new(),
            });
            continue;
        }
        let Some(ch) = out.last_mut() else {
            continue;
        };
        if ch.summary.is_empty()
            && ch.body.trim().is_empty()
            && let Some(s) = line.strip_prefix("> ")
        {
            ch.summary = s.trim().to_owned();
            continue;
        }
        ch.body.push_str(line);
        ch.body.push('\n');
    }
    for ch in &mut out {
        ch.body = ch.body.trim().to_owned();
    }
    out
}

pub fn rules() -> &'static [Chapter] {
    static R: OnceLock<Vec<Chapter>> = OnceLock::new();
    R.get_or_init(|| parse_chapters(include_str!("../../../content/srd/rules.md")))
}

pub fn conditions() -> &'static [Chapter] {
    static R: OnceLock<Vec<Chapter>> = OnceLock::new();
    R.get_or_init(|| parse_chapters(include_str!("../../../content/srd/conditions.md")))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Named {
    pub name: String,
    pub text: String,
}

/// Монстр бестиария (блок характеристик).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Monster {
    pub id: String,
    pub name: String,
    /// «Средний», «Большой»…
    pub size: String,
    /// «гуманоид (гоблиноид)».
    #[serde(rename = "type")]
    pub kind: String,
    pub alignment: String,
    pub ac: u8,
    #[serde(default)]
    pub ac_note: String,
    pub hp: u16,
    pub hp_dice: String,
    pub speed: String,
    /// Сил, Лвк, Тел, Инт, Мдр, Хар.
    pub abilities: [u8; 6],
    #[serde(default)]
    pub saves: String,
    #[serde(default)]
    pub skills: String,
    #[serde(default)]
    pub resist: String,
    #[serde(default)]
    pub immune: String,
    pub senses: String,
    pub languages: String,
    pub cr: String,
    pub xp: u32,
    pub summary: String,
    #[serde(default)]
    pub traits: Vec<Named>,
    pub actions: Vec<Named>,
    #[serde(default)]
    pub bonus: Vec<Named>,
    #[serde(default)]
    pub reactions: Vec<Named>,
    #[serde(default)]
    pub legendary: Vec<Named>,
    /// Цвет токена.
    pub color: String,
}

impl Monster {
    /// Размер токена в клетках.
    pub fn cells(&self) -> u8 {
        match self.size.as_str() {
            "Большой" => 2,
            "Огромный" => 3,
            "Громадный" => 4,
            _ => 1,
        }
    }
}

pub fn monsters() -> &'static [Monster] {
    static M: OnceLock<Vec<Monster>> = OnceLock::new();
    M.get_or_init(|| {
        serde_json::from_str(include_str!("../../../content/srd/monsters.json"))
            .unwrap_or_else(|e| panic!("content/srd/monsters.json: {e}"))
    })
}

/// Чудесный предмет.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MagicItem {
    pub id: String,
    pub name: String,
    /// «Чудесный предмет», «Оружие (любое)», «Зелье».
    pub kind: String,
    /// «обычный», «необычный», «редкий»…
    pub rarity: String,
    #[serde(default)]
    pub attunement: bool,
    pub summary: String,
    pub text: String,
    #[serde(default)]
    pub roll: Option<String>,
}

pub fn magic_items() -> &'static [MagicItem] {
    static M: OnceLock<Vec<MagicItem>> = OnceLock::new();
    M.get_or_init(|| {
        serde_json::from_str(include_str!("../../../content/srd/magic-items.json"))
            .unwrap_or_else(|e| panic!("content/srd/magic-items.json: {e}"))
    })
}
