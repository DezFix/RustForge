//! Контент вики, которого нет в данных героев: главы правил, состояния,
//! бестиарий, чудесные предметы (`systems/dnd5e/content/srd`).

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
    R.get_or_init(|| parse_chapters(include_str!("../content/srd/rules.md")))
}

pub fn conditions() -> &'static [Chapter] {
    static R: OnceLock<Vec<Chapter>> = OnceLock::new();
    R.get_or_init(|| parse_chapters(include_str!("../content/srd/conditions.md")))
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
        serde_json::from_str(include_str!("../content/srd/monsters.json"))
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
        serde_json::from_str(include_str!("../content/srd/magic-items.json"))
            .unwrap_or_else(|e| panic!("content/srd/magic-items.json: {e}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Размер в SRD стоит в роде типа («большая аберрация»), импорт должен
    /// переносить его в `size`, иначе крупные существа встают в одну клетку.
    #[test]
    fn monster_sizes_come_from_the_statblock() {
        let cells = |id: &str| monsters().iter().find(|m| m.id == id).unwrap().cells();
        assert_eq!(cells("aboleth"), 2);
        assert_eq!(cells("ogre"), 2);
        assert_eq!(cells("balor"), 3);
        assert_eq!(cells("tarrasque"), 4);
        assert_eq!(cells("goblin-warrior"), 1);
        let stems = ["крошечн", "маленьк", "больш", "огромн", "громадн"];
        for m in monsters() {
            let first = m.kind.split_whitespace().next().unwrap_or("");
            assert!(
                !stems.iter().any(|s| first.starts_with(s)),
                "{}: {}",
                m.id,
                m.kind
            );
        }
    }

    /// Конструктор встречи считает опыт по ПО из таблицы: она и опыт в статблоках
    /// должны совпадать (импорт уже терял тысячи в «13 000»).
    #[test]
    fn monster_xp_matches_challenge_table() {
        let meta = &crate::rules::srd().meta;
        for m in monsters() {
            let table = meta.cr_xp.get(&m.cr).copied();
            let ok = table == Some(m.xp) || (m.cr == "0" && m.xp == 0);
            assert!(
                ok,
                "{}: ПО {} опыт {} (по таблице {table:?})",
                m.id, m.cr, m.xp
            );
        }
        let budget = &meta.xp_budget;
        assert_eq!(budget.len(), 20, "бюджет на уровни 1–20");
        assert_eq!(budget[0], [50, 75, 100]);
        assert_eq!(budget[19], [6400, 13200, 22000]);
        for (i, row) in budget.iter().enumerate() {
            assert!(row[0] < row[1] && row[1] < row[2], "уровень {}", i + 1);
            if i > 0 {
                assert!(
                    (0..3).all(|k| row[k] > budget[i - 1][k]),
                    "уровень {}",
                    i + 1
                );
            }
        }
    }

    /// Встроенная галерея заменена картинками webp: идентификаторы прежние
    /// (на них ссылаются сохранённые герои), у каждого есть файл, старых svg нет.
    #[test]
    fn gallery_portraits_keep_ids_and_have_pictures() {
        let ids: Vec<&str> = crate::rules::gallery()
            .iter()
            .map(|g| g.id.as_str())
            .collect();
        let before = [
            "elf-archer",
            "dwarf-warrior",
            "human-knight",
            "old-wizard",
            "tiefling-warlock",
            "halfling-rogue",
            "orc-barbarian",
            "dragonborn-red",
            "gnome-tinker",
            "goliath",
            "priestess",
            "druid",
            "bard",
            "monk",
            "hooded-ranger",
            "sorceress",
            "paladin",
            "masked-rogue",
            "drow",
            "shield-maiden",
            "dwarf-priest",
            "young-mage",
            "elf-noble",
            "dragonborn-bronze",
            "dragonborn-blue",
            "half-orc-ranger",
            "tiefling-bard",
            "sellsword",
        ];
        for id in before {
            assert!(ids.contains(&id), "пропал портрет {id}");
        }
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/public/portraits");
        for id in &ids {
            assert!(
                dir.join(format!("{id}.webp")).is_file(),
                "нет картинки {id}.webp"
            );
        }
        for e in std::fs::read_dir(&dir).unwrap() {
            let name = e.unwrap().file_name().into_string().unwrap();
            let (id, ext) = name.rsplit_once('.').unwrap();
            assert_eq!(ext, "webp", "лишний файл {name}");
            assert!(ids.contains(&id), "картинка {name} не в галерее");
        }
    }
}
