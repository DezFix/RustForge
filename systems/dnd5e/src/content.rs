//! Контент вики, которого нет в данных героев: главы правил, состояния,
//! бестиарий, чудесные предметы (`systems/dnd5e/content/srd`).

use std::sync::OnceLock;

use serde::Deserialize;

use crate::srd::{Ability, Skill};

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
    /// Уязвимости к урону: «Дробящий», «Огненный».
    #[serde(default)]
    pub vulnerable: String,
    /// Бонус инициативы из блока; нет — модификатор Ловкости.
    #[serde(default)]
    pub initiative: Option<i8>,
    /// Снаряжение: оружие и доспехи блока.
    #[serde(default)]
    pub gear: String,
    /// Опыт за победу в логове; 0 — логова нет.
    #[serde(default)]
    pub lair_xp: u32,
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
    /// Бонус инициативы.
    pub fn initiative(&self) -> i8 {
        self.initiative
            .unwrap_or_else(|| crate::hero::modifier(self.abilities[1]))
    }

    /// Бонус навыка: из блока или модификатор характеристики.
    pub fn skill(&self, skill: Skill) -> i32 {
        named_bonus(&self.skills, crate::rules::skill_name(skill)).unwrap_or_else(|| {
            let score = self.abilities[skill.ability().index()];
            i32::from(crate::hero::modifier(score))
        })
    }

    /// Бонус спасброска: из блока или модификатор характеристики.
    pub fn save(&self, ability: Ability) -> i32 {
        let short = crate::rules::ability_short(ability.index());
        named_bonus(&self.saves, short)
            .unwrap_or_else(|| i32::from(crate::hero::modifier(self.abilities[ability.index()])))
    }

    /// Бонус мастерства по показателю опасности.
    pub fn proficiency(&self) -> i32 {
        2 + (self.cr.parse::<i32>().unwrap_or(0) - 1).max(0) / 4
    }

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

/// Как названия заклинаний стоят в текстах бестиария: в переводе SRD они
/// расходятся со списком заклинаний и склоняются.
const SPELL_ALIASES: [(&str, &str); 49] = [
    ("вещий сон", "dream"),
    ("властное слово — оглушение", "power-word-stun"),
    ("власть над водами", "control-water"),
    ("волшебная стрела", "magic-missile"),
    ("вред", "harm"),
    ("истинное зрение", "true-seeing"),
    ("кислотной стрелы", "acid-arrow"),
    ("легенда", "legend-lore"),
    ("ледяного ножа", "ice-knife"),
    ("лечащее слово", "healing-word"),
    ("маскировку", "disguise-self"),
    ("ментального шипа", "mind-spike"),
    ("мечта", "dream"),
    ("мечту", "dream"),
    ("направленного снаряда", "guiding-bolt"),
    ("невидимости", "invisibility"),
    ("область истины", "zone-of-truth"),
    ("обнаружение зла и добра", "detect-evil-and-good"),
    ("общение", "commune"),
    ("огненная стена", "wall-of-fire"),
    ("огненную стену", "wall-of-fire"),
    ("отражение", "mirror-image"),
    ("очарование чудовища", "charm-monster"),
    ("палящего луча", "scorching-ray"),
    ("паутину", "web"),
    ("перевоплощение", "shapechange"),
    ("пляшущие огоньки", "dancing-lights"),
    ("подводное дыхание", "water-breathing"),
    ("подсматривание", "clairvoyance"),
    ("посланник с животным", "animal-messenger"),
    ("приказа", "command"),
    ("пространственный скачок", "dimension-door"),
    ("раскалывание", "shatter"),
    ("раскалывания", "shatter"),
    ("рассеивание зла и добра", "dispel-evil-and-good"),
    ("смятение", "confusion"),
    ("созидание", "creation"),
    ("стену льда", "wall-of-ice"),
    ("страха", "fear"),
    ("тьму", "darkness"),
    ("убежище", "sanctuary"),
    ("ужас", "fear"),
    ("удержания чудовища", "hold-monster"),
    ("управление погодой", "control-weather"),
    ("уход в иной мир", "plane-shift"),
    ("фантазматический убийца", "phantasmal-killer"),
    ("чудотворство", "thaumaturgy"),
    ("шаг ветра", "wind-walk"),
    ("элементализм", "elementalism"),
];

/// Склонённые варианты из [`SPELL_ALIASES`]: в тексте их не заменить на
/// название, не сломав фразу.
pub fn inflected(name: &str) -> bool {
    let name = name.trim().to_lowercase();
    [
        "кислотной стрелы",
        "ледяного ножа",
        "маскировку",
        "ментального шипа",
        "направленного снаряда",
        "невидимости",
        "палящего луча",
        "паутину",
        "приказа",
        "стену льда",
        "страха",
        "тьму",
        "удержания чудовища",
    ]
    .contains(&name.as_str())
}

/// Заклинание, которое текст существа называет `name` (без звёздочек).
pub fn monster_spell(m: &Monster, name: &str) -> Option<&'static crate::srd::Spell> {
    let name = name.trim().to_lowercase();
    // У они в оригинале — Sleep, а не Dream.
    if m.id == "oni" && name == "сон" {
        return crate::rules::spell("sleep");
    }
    let alias = SPELL_ALIASES.iter().find(|(alias, _)| *alias == name);
    match alias {
        Some((_, id)) => crate::rules::spell(id),
        None => crate::rules::srd()
            .spells
            .iter()
            .find(|s| s.name.to_lowercase() == name),
    }
}

/// Число после названия в списке «Скрытность +6, История −1».
fn named_bonus(list: &str, name: &str) -> Option<i32> {
    list.split(',').find_map(|part| {
        let rest = part.trim().strip_prefix(name)?.trim();
        rest.replace('−', "-").parse().ok()
    })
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
