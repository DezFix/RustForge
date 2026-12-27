//! Статьи SRD: собираются из тех же данных, по которым считается герой,
//! плюс главы правил, состояния, бестиарий и чудесные предметы.

use crate::rules;
use crate::srd::{ArmorKind, ItemKind, School, Spell};
use rustforge_protocol::wiki::{
    Area, AreaShape, Article, ArticleMeta, ArticleUse, Fact, MonsterAttack, MonsterToken,
    WikiSection,
};

use crate::content::{self, Monster};
use crate::inventory::ItemTemplate;
use rustforge_protocol::wiki::WikiDraft;
use rustforge_protocol::{Item, ItemRecord, SystemData};

/// Указание источника на статьях SRD (CC‑BY‑4.0).
pub const SRD_SOURCE: &str = concat!(
    "В справочнике использованы материалы Системного справочного документа 5.2.1 ",
    "(SRD 5.2.1) компании Wizards of the Coast LLC (https://www.dndbeyond.com/srd). ",
    "Материалы распространяются по международной лицензии Creative Commons ",
    "«С указанием авторства» 4.0 (https://creativecommons.org/licenses/by/4.0/legalcode).\n",
    "Русский перевод OmnisGM Rules © 2026 Petr Radilov (https://rules.omnisgm.com), CC BY 4.0. ",
    "RustForge адаптировал и сократил материал для игрового справочника."
);

/// Ключ шаблона предмета в данных системы статьи.
const ITEM: &str = "item";

/// Шаблон предмета в статье (у предметов и статей мира с предметом).
pub fn item_of(usage: &ArticleUse) -> Option<ItemTemplate> {
    usage.system.get(ITEM)
}

/// Шаблон предмета в статье, которую прислал мастер.
pub fn draft_item(draft: &WikiDraft) -> Option<ItemTemplate> {
    draft.system.get(ITEM)
}

/// Записать шаблон предмета в черновик статьи мира.
pub fn set_draft_item(draft: &mut WikiDraft, item: Option<&ItemTemplate>) {
    draft.system.set(ITEM, item);
}

/// Данные системы статьи с шаблоном предмета.
pub fn item_data(item: &ItemTemplate) -> SystemData {
    let mut data = SystemData::default();
    data.set(ITEM, Some(item));
    data
}

/// Тип записи предмета мира.
pub const ITEM_KIND: &str = "item";

/// Запись предмета мира для статьи с шаблоном (id — как у статьи).
pub fn item_record(id: &str, title: &str, item: &ItemTemplate) -> ItemRecord {
    Item {
        id: id.to_owned(),
        kind: ITEM_KIND.into(),
        name: title.to_owned(),
        img: item.image.clone(),
        owner: None,
        folder: None,
        system: item_data(item),
    }
}

/// Шаблон предмета из записи предмета мира.
pub fn record_item(record: &ItemRecord) -> Option<ItemTemplate> {
    record.system.get(ITEM)
}

/// Статья мира глазами D&D: шаблон предмета (из записи предмета мира с тем же
/// id, а у старых статей — из черновика) даёт сведения, бросок и картинку.
pub fn world_article(items: &[ItemRecord], id: &str, d: &WikiDraft) -> Article {
    let mut article = rustforge_wiki::world_article(id, d);
    if let Some(h) = d
        .system
        .get::<crate::magic::Homebrew>(crate::magic::HOMEBREW)
    {
        let sp = &h.spell;
        article.meta.subtitle = if sp.level == 0 {
            "Заговор · своё заклинание".into()
        } else {
            format!("Заклинание {} круга · своё", sp.level)
        };
        for (label, value) in [
            ("Время", sp.time.clone()),
            ("Дистанция", sp.range.clone()),
            ("Компоненты", sp.components.clone()),
            ("Длительность", sp.duration.clone()),
        ] {
            if !value.is_empty() {
                article.facts.push(rustforge_protocol::wiki::Fact {
                    label: label.into(),
                    value,
                });
            }
        }
        article.usage.spell = Some(id.to_owned());
        article.usage.system.set(crate::magic::HOMEBREW, Some(&h));
        return article;
    }
    let item = items
        .iter()
        .find(|i| i.id == id)
        .and_then(record_item)
        .or_else(|| draft_item(d));
    let Some(item) = item else {
        return article;
    };
    article.usage.system = item_data(&item);
    article.usage.roll = item.formula.clone();
    for (label, value) in [
        ("Вид", item.kind.clone()),
        ("Редкость", item.rarity.clone()),
        (
            "Настройка",
            if item.attunement {
                "требуется".into()
            } else {
                String::new()
            },
        ),
        (
            "Заряды",
            if item.max_charges > 0 {
                item.max_charges.to_string()
            } else {
                String::new()
            },
        ),
        ("Даёт", crate::worn::gives(&item)),
    ] {
        if !value.is_empty() {
            article.facts.push(fact(label, value));
        }
    }
    article.meta.inventory_item = Some(true);
    article.meta.art = item
        .image
        .clone()
        .map(|asset| rustforge_protocol::wiki::WikiArt {
            asset,
            custom: false,
        });
    article
}

/// id состояний SRD (`blinded`, `prone`…).
pub fn condition_ids() -> impl Iterator<Item = &'static str> {
    content::conditions().iter().map(|c| c.id.as_str())
}

fn fact(label: &str, value: impl Into<String>) -> Fact {
    Fact {
        label: label.to_owned(),
        value: value.into(),
    }
}

#[allow(clippy::too_many_arguments)]
fn article(
    id: String,
    section: WikiSection,
    title: &str,
    subtitle: String,
    summary: &str,
    body: String,
    facts: Vec<Fact>,
    usage: ArticleUse,
) -> Article {
    Article {
        meta: ArticleMeta {
            id,
            section,
            title: title.to_owned(),
            subtitle,
            summary: summary.to_owned(),
            visible: true,
            art: None,
            folder: None,
            pack: None,
            inventory_item: matches!(section, WikiSection::Equipment | WikiSection::MagicItems)
                .then_some(true),
        },
        body,
        pages: Vec::new(),
        facts,
        source: Some(SRD_SOURCE.to_owned()),
        editable: false,
        usage,
    }
}

pub fn school_name(s: School) -> &'static str {
    rules::srd()
        .meta
        .schools
        .iter()
        .find(|x| x.id == s)
        .map(|x| x.name.as_str())
        .unwrap_or("")
}

fn class_name(id: &str) -> String {
    rules::class(id).map_or(id.to_owned(), |c| c.name.clone())
}

/// Область заклинания по дистанции или описанию: «Конус 15 фт», «Сфера 20 фт».
pub fn spell_area(sp: &Spell) -> Option<Area> {
    let known = match sp.id.as_str() {
        "burning-hands" => Some((AreaShape::Cone, 15)),
        "cone-of-cold" => Some((AreaShape::Cone, 60)),
        "lightning-bolt" => Some((AreaShape::Line, 100)),
        "web" => Some((AreaShape::Cube, 20)),
        _ => None,
    };
    if let Some((shape, feet)) = known {
        return Some(Area {
            shape,
            feet,
            count: None,
        });
    }
    let shapes = [
        ("Сфера", AreaShape::Sphere),
        ("Конус", AreaShape::Cone),
        ("Линия", AreaShape::Line),
        ("Куб", AreaShape::Cube),
        ("Цилиндр", AreaShape::Cylinder),
        ("Квадрат", AreaShape::Cube),
    ];
    for text in [sp.range.as_str(), sp.summary.as_str()] {
        for (word, shape) in shapes {
            if let Some(i) = text.find(word) {
                let rest = &text[i + word.len()..];
                let digits: String = rest
                    .trim_start()
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect();
                if let Ok(feet) = digits.parse::<u16>() {
                    return Some(Area {
                        shape,
                        feet,
                        count: None,
                    });
                }
            }
        }
    }
    None
}

pub fn articles() -> Vec<Article> {
    let srd = rules::srd();
    let mut out = Vec::new();

    for ch in content::rules() {
        out.push(article(
            format!("rule/{}", ch.id),
            WikiSection::Rules,
            &ch.title,
            "Правила".into(),
            &ch.summary,
            ch.body.clone(),
            Vec::new(),
            ArticleUse::default(),
        ));
    }
    for ch in content::conditions() {
        out.push(article(
            format!("condition/{}", ch.id),
            WikiSection::Conditions,
            &ch.title,
            "Состояние".into(),
            &ch.summary,
            ch.body.clone(),
            Vec::new(),
            ArticleUse::default(),
        ));
    }

    for s in &srd.species {
        let mut body = format!("{}\n\n### Черты\n", s.summary);
        for t in &s.traits {
            body.push_str(&format!("- **{}.** {}\n", t.name, t.text));
        }
        if !s.lineages.is_empty() {
            body.push_str(&format!("\n### {}\n", s.lineage_label));
            for l in &s.lineages {
                body.push_str(&format!("- **{}.** {}\n", l.name, l.summary));
            }
        }
        let size = s
            .sizes
            .iter()
            .map(|z| match z {
                crate::srd::Size::Small => "Маленький",
                crate::srd::Size::Medium => "Средний",
            })
            .collect::<Vec<_>>()
            .join(" или ");
        let mut facts = vec![
            fact("Размер", size),
            fact("Скорость", format!("{} фт", s.speed)),
        ];
        if s.darkvision > 0 {
            facts.push(fact("Тёмное зрение", format!("{} фт", s.darkvision)));
        }
        out.push(article(
            format!("species/{}", s.id),
            WikiSection::Species,
            &s.name,
            "Вид".into(),
            &s.summary,
            body,
            facts,
            ArticleUse::default(),
        ));
    }

    for c in &srd.classes {
        let mut body = format!(
            "{}\n\n### Умения по уровням\n| Ур. | Умение | Суть |\n|---|---|---|\n",
            c.summary
        );
        for f in &c.features {
            body.push_str(&format!("| {} | {} | {} |\n", f.level, f.name, f.text));
        }
        for sc in &c.subclasses {
            body.push_str(&format!(
                "\n### {}: {}\n{}\n\n",
                c.subclass_label, sc.name, sc.summary
            ));
            for f in &sc.features {
                body.push_str(&format!("- **{} ({} ур.).** {}\n", f.name, f.level, f.text));
            }
        }
        if c.spellcasting.is_some() {
            body.push_str(&format!(
                "\nСписок заклинаний — в разделе «Заклинания» с фильтром «{}».\n",
                c.name
            ));
        }
        let primary = c
            .primary
            .iter()
            .map(|a| rules::ability_name(a.index()))
            .collect::<Vec<_>>()
            .join(", ");
        let saves = c
            .saves
            .iter()
            .map(|a| rules::ability_name(a.index()))
            .collect::<Vec<_>>()
            .join(", ");
        let armor = c
            .armor
            .iter()
            .map(|a| match a {
                ArmorKind::Light => "лёгкие",
                ArmorKind::Medium => "средние",
                ArmorKind::Heavy => "тяжёлые",
                ArmorKind::Shield => "щиты",
            })
            .collect::<Vec<_>>()
            .join(", ");
        out.push(article(
            format!("class/{}", c.id),
            WikiSection::Classes,
            &c.name,
            "Класс".into(),
            &c.summary,
            body,
            vec![
                fact("Кость хитов", format!("к{}", c.hit_die)),
                fact("Основные", primary),
                fact("Спасброски", saves),
                fact(
                    "Доспехи",
                    if armor.is_empty() {
                        "нет".into()
                    } else {
                        armor
                    },
                ),
                fact("Оружие", c.weapons_text.clone()),
            ],
            ArticleUse::default(),
        ));
    }

    for b in &srd.backgrounds {
        let feat = rules::feat(&b.feat).map_or(b.feat.clone(), |f| f.name.clone());
        let skills = b
            .skills
            .iter()
            .map(|s| rules::skill_name(*s))
            .collect::<Vec<_>>()
            .join(", ");
        let abilities = b
            .abilities
            .iter()
            .map(|a| rules::ability_name(a.index()))
            .collect::<Vec<_>>()
            .join(", ");
        out.push(article(
            format!("background/{}", b.id),
            WikiSection::Backgrounds,
            &b.name,
            "Предыстория".into(),
            &b.summary,
            format!(
                "{}\n\nЧерта происхождения: [[{feat}]]. Бонусы характеристик: +2 и +1 (или +1 трижды) к {abilities}.",
                b.summary
            ),
            vec![
                fact("Характеристики", abilities.clone()),
                fact("Черта", feat),
                fact("Навыки", skills),
                fact("Инструменты", b.tool.clone()),
            ],
            ArticleUse::default(),
        ));
    }

    for f in &srd.feats {
        use crate::srd::FeatCategory::*;
        let cat = match f.category {
            Origin => "Черта происхождения",
            General => "Общая черта",
            FightingStyle => "Боевой стиль",
            EpicBoon => "Эпический дар",
        };
        let mut facts = vec![fact("Вид черты", cat)];
        if f.level > 0 {
            facts.push(fact("Уровень", format!("{}+", f.level)));
        }
        if f.repeatable {
            facts.push(fact("Повторяемая", "да"));
        }
        out.push(article(
            format!("feat/{}", f.id),
            WikiSection::Feats,
            &f.name,
            cat.into(),
            &f.summary,
            f.summary.clone(),
            facts,
            ArticleUse::default(),
        ));
    }

    for i in &srd.items {
        let mut facts = vec![fact("Цена", i.cost.clone())];
        if i.weight > 0.0 {
            facts.push(fact("Вес", format!("{} фнт", i.weight)));
        }
        let mut subtitle = match i.kind {
            ItemKind::Weapon => "Оружие",
            ItemKind::Armor => "Доспех",
            ItemKind::Tool => "Инструменты",
            ItemKind::Ammo => "Боеприпасы",
            ItemKind::Focus => "Фокусировка",
            ItemKind::Pack => "Набор снаряжения",
            ItemKind::Gear => "Снаряжение",
        }
        .to_owned();
        let mut usage = ArticleUse::default();
        if let Some(w) = &i.weapon {
            subtitle = format!(
                "{} оружие{}",
                if w.martial {
                    "Воинское"
                } else {
                    "Простое"
                },
                if w.ranged {
                    ", дальнобойное"
                } else {
                    ""
                }
            );
            facts.push(fact("Урон", format!("{} {}", w.damage, w.damage_type)));
            if let Some(v) = &w.versatile {
                facts.push(fact("Двумя руками", v.clone()));
            }
            if let Some(r) = &w.range {
                facts.push(fact("Дистанция", format!("{r} фт")));
            }
            if !w.properties.is_empty() {
                let names: Vec<_> = w.properties.iter().map(|p| p.name()).collect();
                facts.push(fact("Свойства", names.join(", ")));
            }
            facts.push(fact("Мастерство", w.mastery.clone()));
            usage.roll = Some(w.damage.clone());
        }
        if let Some(a) = &i.armor {
            let ac = match (a.category, a.dex_cap) {
                (ArmorKind::Shield, _) => format!("+{}", a.base),
                (_, Some(0)) => a.base.to_string(),
                (_, Some(cap)) => format!("{} + Лвк (макс. {cap})", a.base),
                (_, None) => format!("{} + Лвк", a.base),
            };
            facts.push(fact("КЗ", ac));
            if a.strength > 0 {
                facts.push(fact("Сила", a.strength.to_string()));
            }
            if a.stealth_disadvantage {
                facts.push(fact("Скрытность", "помеха"));
            }
        }
        facts.extend(crate::crafts::fact(&i.id).map(|text| fact("Ремесло", text)));
        let summary = if i.summary.is_empty() {
            subtitle.clone()
        } else {
            i.summary.clone()
        };
        out.push(article(
            format!("item/{}", i.id),
            WikiSection::Equipment,
            &i.name,
            subtitle,
            &summary,
            i.summary.clone(),
            facts,
            usage,
        ));
    }

    for sp in &srd.spells {
        let school = school_name(sp.school);
        let subtitle = if sp.level == 0 {
            format!("Заговор, {school}")
        } else {
            format!("Заклинание {} круга, {school}", sp.level)
        };
        let classes = sp
            .classes
            .iter()
            .map(|c| class_name(c))
            .collect::<Vec<_>>()
            .join(", ");
        let mut duration = sp.duration.clone();
        if sp.concentration {
            // В данных: «Концентрация, до 1 часа» — или просто срок.
            let term = duration.to_lowercase();
            if !term.starts_with("концентрация") {
                duration = format!("Концентрация, до {term}");
            }
        }
        let mut facts = vec![
            fact("Время", sp.time.clone()),
            fact("Дистанция", sp.range.clone()),
            fact("Компоненты", sp.components.clone()),
            fact("Длительность", duration),
        ];
        if sp.ritual {
            facts.push(fact("Ритуал", "да"));
        }
        let mut body = sp.summary.clone();
        if !sp.text.is_empty() {
            body = sp.text.clone();
        }
        if let Some(a) = sp.save {
            body.push_str(&format!(
                "\n\nСпасбросок: [[Спасброски|{}]].",
                rules::ability_name(a.index())
            ));
        }
        body.push_str(&format!("\n\n**Классы:** {classes}."));
        out.push(article(
            format!("spell/{}", sp.id),
            WikiSection::Spells,
            &sp.name,
            subtitle,
            &sp.summary,
            body,
            facts,
            ArticleUse {
                spell: Some(sp.id.clone()),
                roll: sp.damage.clone(),
                area: spell_area(sp),
                token: None,
                system: Default::default(),
            },
        ));
    }

    for m in content::magic_items() {
        let mut facts = vec![
            fact("Вид", m.kind.clone()),
            fact("Редкость", m.rarity.clone()),
        ];
        if m.attunement {
            facts.push(fact("Настройка", "требуется"));
        }
        out.push(article(
            format!("magic/{}", m.id),
            WikiSection::MagicItems,
            &m.name,
            format!("{}, {}", m.kind, m.rarity),
            &m.summary,
            m.text.clone(),
            facts,
            ArticleUse {
                roll: m.roll.clone(),
                system: item_data(&magic_template(m)),
                ..ArticleUse::default()
            },
        ));
    }

    for m in content::monsters() {
        out.push(monster_article(m));
    }
    out
}

fn magic_template(m: &content::MagicItem) -> crate::inventory::ItemTemplate {
    use rustforge_protocol::combat::RollEffect;
    let kind = m.kind.to_lowercase();
    let charge_words: Vec<_> = m.text.split_whitespace().collect();
    let max_charges = charge_words
        .windows(3)
        .find_map(|words| {
            if matches!(words[0], "имеет" | "имеют" | "содержит" | "содержат")
                && words[2].starts_with("заряд")
            {
                words[1].parse::<u16>().ok()
            } else {
                None
            }
        })
        .unwrap_or(match m.id.as_str() {
            "ring-of-three-wishes" | "luck-blade" => 3,
            "nine-lives-stealer" => 9,
            "cube-of-force" => 10,
            _ => 0,
        });
    let (formula, effect) = match m.id.as_str() {
        "potions-of-healing" => (Some("2d4+2".into()), Some(RollEffect::Healing)),
        "potion-of-poison" => (Some("4d6".into()), Some(RollEffect::Damage)),
        _ => (m.roll.clone(), None),
    };
    crate::inventory::ItemTemplate {
        kind: m.kind.clone(),
        rarity: m.rarity.clone(),
        attunement: m.attunement,
        max_charges,
        initial_charges: match m.id.as_str() {
            "nine-lives-stealer" => Some("1d8+1".into()),
            "luck-blade" => Some("1d3".into()),
            _ => None,
        },
        consumable: kind.starts_with("зель")
            || kind.starts_with("свит")
            || kind.starts_with("масло")
            || m.name.starts_with("Эликсир"),
        formula,
        effect,
        ..Default::default()
    }
}

/// Названия заклинаний в тексте существа (курсив) — ссылками, как в вики.
fn spell_links(m: &Monster, text: &str) -> String {
    let mut out = String::new();
    // Чётные куски — вне курсива; `**` — жирный, не граница курсива.
    let marked = text.replace("**", "\u{1}");
    for (i, part) in marked.split('*').enumerate() {
        let spell = (i % 2 == 1)
            .then(|| content::monster_spell(m, part))
            .flatten();
        match spell {
            Some(sp) => {
                // Название из вики; склонённое — как в тексте.
                let shown = if content::inflected(part) {
                    part
                } else {
                    &sp.name
                };
                out.push_str(&format!("*[[{}|{shown}]]*", sp.name));
            }
            None if i % 2 == 1 => out.push_str(&format!("*{part}*")),
            None => out.push_str(part),
        }
    }
    out.replace('\u{1}', "**")
}

fn monster_article(m: &Monster) -> Article {
    let mods: Vec<String> = m
        .abilities
        .iter()
        .map(|v| {
            let md = (i16::from(*v) - 10).div_euclid(2);
            if md >= 0 {
                format!("{v} (+{md})")
            } else {
                format!("{v} (−{})", -md)
            }
        })
        .collect();
    let mut body = format!(
        "*{}, размер {}, {}*\n\n{}\n\n| Сил | Лвк | Тел | Инт | Мдр | Хар |\n|---|---|---|---|---|---|\n| {} |\n",
        capitalized(&m.kind),
        m.size.to_lowercase(),
        m.alignment,
        m.summary,
        mods.join(" | ")
    );
    let block = |title: &str, list: &[content::Named], body: &mut String| {
        if list.is_empty() {
            return;
        }
        body.push_str(&format!("\n### {title}\n"));
        for n in list {
            // Перечень внутри текста («- **По желанию:** …») — свои пункты списка.
            let text = spell_links(m, &n.text).replace(" - **", "\n- **");
            body.push_str(&format!("- **{}.** {text}\n", n.name));
        }
    };
    block("Особенности", &m.traits, &mut body);
    block("Действия", &m.actions, &mut body);
    block("Бонусные действия", &m.bonus, &mut body);
    block("Реакции", &m.reactions, &mut body);
    block("Легендарные действия", &m.legendary, &mut body);
    let mut facts = vec![
        fact(
            "КЗ",
            if m.ac_note.is_empty() {
                m.ac.to_string()
            } else {
                format!("{} ({})", m.ac, m.ac_note)
            },
        ),
        fact("Хиты", format!("{} ({})", m.hp, m.hp_dice)),
        fact("Скорость", m.speed.clone()),
        fact(
            "Инициатива",
            format!("{0:+} ({1})", m.initiative(), 10 + m.initiative()),
        ),
    ];
    for (label, v) in [
        ("Спасброски", &m.saves),
        ("Навыки", &m.skills),
        ("Уязвимости", &m.vulnerable),
        ("Сопротивления", &m.resist),
        ("Иммунитеты", &m.immune),
        ("Снаряжение", &m.gear),
    ] {
        if !v.is_empty() {
            facts.push(fact(label, v.clone()));
        }
    }
    facts.push(fact("Чувства", m.senses.clone()));
    facts.push(fact("Языки", m.languages.clone()));
    let lair = match m.lair_xp {
        0 => String::new(),
        n => format!(", {n} в логове"),
    };
    facts.push(fact(
        "Опасность",
        format!("{} ({} опыта{lair})", m.cr, m.xp),
    ));
    let mut out = article(
        format!("monster/{}", m.id),
        WikiSection::Monsters,
        &m.name,
        format!("Бестиарий · ПО {} · {}", m.cr, m.kind),
        &m.summary,
        body,
        facts,
        ArticleUse {
            spell: None,
            roll: Some(m.hp_dice.clone()),
            area: None,
            token: Some(MonsterToken {
                stat: m.id.clone(),
                name: m.name.clone(),
                size: m.cells(),
                color: m.color.clone(),
                note: format!("ПО {} · {}", m.cr, m.size.to_lowercase()),
                hp: m.hp,
                ac: m.ac,
                initiative: m.initiative(),
                attacks: m.actions.iter().filter_map(attack_of).collect(),
                features: m
                    .bonus
                    .iter()
                    .map(|n| (n, crate::casting::BONUS))
                    .chain(m.reactions.iter().map(|n| (n, "reaction")))
                    .map(|(n, cost)| rustforge_protocol::wiki::MonsterFeature {
                        name: n.name.clone(),
                        text: n.text.clone(),
                        cost: cost.into(),
                    })
                    .collect(),
            }),
            system: Default::default(),
        },
    );
    // Характеристики врагов — секрет мастера. Звери открыты: из них друид
    // выбирает облик, а «Превращение» — форму.
    out.meta.visible =
        crate::creature::CreatureType::parse(&m.kind) == Some(crate::creature::CreatureType::Beast);
    out
}

pub fn filters(a: &Article) -> rustforge_wiki::Filters {
    let mut f = rustforge_wiki::Filters {
        level: None,
        school: None,
        classes: Vec::new(),
        cr: None,
    };
    let id = a.meta.id.as_str();
    if let Some(sp) = id.strip_prefix("spell/").and_then(rules::spell) {
        f.level = Some(sp.level);
        f.school = serde_json::to_value(sp.school)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned));
        f.classes = sp.classes.clone();
    }
    if let Some(m) = id
        .strip_prefix("monster/")
        .and_then(|mid| content::monsters().iter().find(|m| m.id == mid))
    {
        f.cr = Some(m.cr.clone());
    }
    f
}

/// Атака из текста действия: «… +7 к попаданию … Попадание: 11 (2d6+4) …»
/// или «спасбросок Ловкости Сл 12, 17 (5d6) урона».
pub(crate) fn attack_of(n: &content::Named) -> Option<MonsterAttack> {
    let t = &n.text;
    // «Рукопашная атака: +7», «Дальнобойная атака:* +4».
    let bonus = t.find("атака").and_then(|i| {
        let rest = &t[i..];
        let j = rest.find('+')?;
        let digits: String = rest[j + 1..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        digits.parse::<i8>().ok()
    });
    // Урон в скобках: «11 (2d6 + 4)» — пробелы внутри формулы убираем.
    let damage = t.match_indices('(').find_map(|(i, _)| {
        let rest = &t[i + 1..];
        let inner = &rest[..rest.find(')')?];
        let compact: String = inner.chars().filter(|c| !c.is_whitespace()).collect();
        (compact.contains('d')
            && compact
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '-'))
        .then_some(compact)
    });
    let save = t.find("Спасбросок ").and_then(|i| {
        let rest = &t[i + "Спасбросок ".len()..];
        let word: String = rest.chars().take_while(|c| c.is_alphabetic()).collect();
        let ability = match word.as_str() {
            "Ловкости" | "Лов" => "Лвк",
            "Мудрости" | "Муд" => "Мдр",
            "Телосложения" | "Тел" => "Тел",
            "Силы" | "Сил" => "Сил",
            "Интеллекта" | "Инт" => "Инт",
            "Харизмы" | "Хар" => "Хар",
            _ => return None,
        };
        let dc = rest.find("СЛ ").and_then(|j| {
            let digits: String = rest[j + "СЛ ".len()..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            (!digits.is_empty()).then_some(digits)
        })?;
        Some(format!("{ability} Сл {dc}"))
    });
    let ability = crate::abilities::save_ability(n);
    let caster = t.contains(crate::abilities::CASTER_ATTACK);
    if bonus.is_none() && damage.is_none() && ability.is_none() {
        return None;
    }
    let save = match &ability {
        Some(a) if a.dc.is_none() => Some(format!(
            "{} Сл заклинателя",
            rules::ability_short(a.save.index())
        )),
        _ => save,
    };
    Some(MonsterAttack {
        name: n.name.clone(),
        auto: ability.is_some() || ((bonus.is_some() || caster) && damage.is_some()),
        area: ability.and_then(|a| a.area),
        bonus,
        damage,
        save,
    })
}

#[cfg(test)]
#[path = "articles_tests.rs"]
mod tests;

/// Первая буква заглавной: «аберрация» → «Аберрация».
fn capitalized(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}
