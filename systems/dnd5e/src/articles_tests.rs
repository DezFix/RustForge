use rustforge_protocol::wiki::{WikiDraft, WikiFilter, WikiSection};

use super::*;
use rustforge_wiki::{WORLD_PREFIX, Wiki, titles};

fn wiki() -> Wiki {
    Wiki::new(
        articles(),
        vec![world_article(
            &[],
            "world/forge",
            &WikiDraft {
                section: WikiSection::Places,
                title: "Кузня Вейлмора".into(),
                summary: String::new(),
                body: "Старая кузня, где огненный горн не гаснет сто лет.".into(),
                visible: false,
                pages: Vec::new(),
                system: Default::default(),
            },
        )],
        std::sync::Arc::new(filters),
    )
}

#[test]
fn wiki_draft_item_from_client_json() {
    let draft: WikiDraft = serde_json::from_value(serde_json::json!({
        "section": "homebrew",
        "title": "Чудесный предмет",
        "summary": "",
        "body": "",
        "visible": false,
        "pages": [],
        "item": {
            "kind": "Чудесный предмет",
            "rarity": "необычный",
            "attunement": false,
            "maxCharges": 0,
            "initialCharges": null,
            "consumable": false,
            "formula": null,
            "effect": null,
            "image": "pic.webp",
            "weightTenths": 0,
            "cost": "",
            "damage": null,
            "armor": null
        }
    }))
    .expect("draft");
    let item = draft_item(&draft).expect("item from client");
    assert_eq!(item.image.as_deref(), Some("pic.webp"));
}

#[test]
fn bundled_artwork_matches_srd_articles() {
    let wiki = wiki();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content/images");
    for article in articles() {
        let id = article.meta.id;
        let filename = format!("{}.webp", id.replace('/', "__"));
        assert!(
            path.join(filename).is_file(),
            "missing illustration for {id}"
        );
    }
    for entry in path.read_dir().unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("webp") {
            continue;
        }
        let id = path
            .file_stem()
            .unwrap()
            .to_str()
            .unwrap()
            .replace("__", "/");
        // Картинки школ — запасные иллюстрации заклинаний своей школы.
        if let Some(school) = id.strip_prefix("school/") {
            assert!(
                crate::rules::srd().spells.iter().any(|sp| {
                    serde_json::to_value(sp.school)
                        .ok()
                        .and_then(|v| v.as_str().map(str::to_owned))
                        == Some(school.to_owned())
                }),
                "нет школы {school}"
            );
            continue;
        }
        assert!(wiki.get(&id).is_some(), "no article for {id}");
    }
}

#[test]
fn morphology_and_prefix() {
    let w = wiki();
    let r = w.search("огненный шар", &WikiFilter::default(), false);
    assert_eq!(
        r.hits.first().map(|h| h.meta.title.as_str()),
        Some("Огненный шар")
    );
    let r2 = w.search("огненного шара", &WikiFilter::default(), false);
    assert!(titles(&r2.hits).contains(&"Огненный шар".to_owned()));
    // Недописанное слово тоже находит.
    let r = w.search("огненн", &WikiFilter::default(), false);
    let t = titles(&r.hits);
    for want in [
        "Огненный шар",
        "Огненный снаряд",
        "Огненный щит",
        "Кузня Вейлмора",
    ] {
        assert!(t.iter().any(|x| x == want), "нет «{want}» в {t:?}");
    }
    // Подсветка в заголовке.
    let fb = r
        .hits
        .iter()
        .find(|h| h.meta.title == "Огненный шар")
        .unwrap();
    assert!(fb.title.iter().any(|p| p.hit && p.text == "Огненный"));
}

#[test]
fn filters_and_visibility() {
    let w = wiki();
    let f = WikiFilter {
        section: Some(WikiSection::Spells),
        level: Some(3),
        school: Some("evocation".into()),
        class: Some("wizard".into()),
        cr: None,
        pack: None,
    };
    let r = w.search("урона", &f, false);
    assert!(titles(&r.hits).contains(&"Огненный шар".to_owned()));
    assert!(r.hits.iter().all(|h| h.meta.section == WikiSection::Spells));
    // Скрытая статья мира игроку не находится и не попадает в оглавление.
    assert!(
        !titles(&w.search("кузня", &WikiFilter::default(), true).hits)
            .contains(&"Кузня Вейлмора".to_owned())
    );
    assert!(w.catalog(true).iter().all(|m| m.id != "world/forge"));
    assert!(w.catalog(false).iter().any(|m| m.id == "world/forge"));
}

#[test]
fn world_articles_update_index() {
    let mut w = wiki();
    let draft = WikiDraft {
        section: WikiSection::People,
        title: "Смотритель Орвин".into(),
        summary: String::new(),
        body: "Хранит орвиновы ключи от склепа.".into(),
        visible: true,
        pages: Vec::new(),
        system: Default::default(),
    };
    w.put_world(world_article(&[], "world/orvin", &draft));
    assert_eq!(
        // Другая форма слова тоже находит статью: поиск понимает русские окончания.
        titles(&w.search("орвиновых", &WikiFilter::default(), true).hits),
        ["Смотритель Орвин"]
    );
    w.remove_world("world/orvin");
    assert!(
        w.search("орвиновых", &WikiFilter::default(), true)
            .hits
            .is_empty()
    );
    assert!(
        w.remove_world("spell/fireball").is_none(),
        "статьи SRD не удаляются"
    );
}

#[test]
fn search_is_fast() {
    let w = wiki();
    let r = w.search("спасбросок ловкости", &WikiFilter::default(), false);
    assert!(r.total > 0);
    let limit = if cfg!(debug_assertions) {
        300_000
    } else {
        50_000
    };
    assert!(r.micros < limit, "поиск {} мкс", r.micros);
}

/// Цели ссылок `[[Цель|подпись]]` в тексте.
fn link_targets(md: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = md;
    while let Some(a) = rest.find("[[") {
        let after = &rest[a + 2..];
        let Some(b) = after.find("]]") else { break };
        out.push(after[..b].split('|').next().unwrap_or("").trim().to_owned());
        rest = &after[b + 2..];
    }
    out
}

#[test]
fn srd_links_resolve() {
    let w = wiki();
    let titles: std::collections::HashSet<String> = w
        .catalog(false)
        .into_iter()
        .map(|m| m.title.to_lowercase())
        .collect();
    let mut broken = Vec::new();
    for meta in w.catalog(false) {
        let a = w.get(&meta.id).unwrap();
        for t in link_targets(&a.body) {
            if !titles.contains(&t.to_lowercase()) {
                broken.push(format!("{} → {t}", meta.title));
            }
        }
    }
    assert!(broken.is_empty(), "битые ссылки: {broken:?}");
    assert!(w.catalog(false).len() > 500);
    // Источник указан на всех статьях SRD.
    assert!(
        w.catalog(false)
            .iter()
            .filter(|m| !m.id.starts_with(WORLD_PREFIX))
            .all(|m| w.get(&m.id).unwrap().source.is_some())
    );
}

#[test]
fn srd_content_is_complete() {
    let w = wiki();
    let catalog = w.catalog(false);
    let count = |section: WikiSection| catalog.iter().filter(|m| m.section == section).count();
    assert_eq!(count(WikiSection::Spells), 339, "заклинания SRD 5.2.1");
    // 330 существ бестиария SRD 5.2.1 и дух из «Призыва дракона».
    assert_eq!(count(WikiSection::Monsters), 331, "существа SRD 5.2.1");
    assert_eq!(
        count(WikiSection::MagicItems),
        258,
        "чудесные предметы SRD 5.2.1"
    );
    assert!(
        crate::rules::srd()
            .spells
            .iter()
            .all(|s| !s.text.is_empty())
    );
    assert!(
        catalog
            .iter()
            .filter(|m| !m.id.starts_with(WORLD_PREFIX))
            .all(|m| !w.get(&m.id).unwrap().body.trim().is_empty())
    );
}

#[test]
fn monster_tokens_have_attacks() {
    let w = wiki();
    let troll = w.get("monster/troll").unwrap().usage.token.clone().unwrap();
    assert_eq!(
        (troll.hp, troll.ac, troll.size, troll.initiative),
        (94, 15, 2, 1)
    );
    let claws = troll
        .attacks
        .iter()
        .find(|a| a.name == "Разрывание")
        .unwrap();
    assert_eq!(
        (claws.bonus, claws.damage.as_deref()),
        (Some(7), Some("2d6+4"))
    );
    let dragon = w
        .get("monster/young-red-dragon")
        .unwrap()
        .usage
        .token
        .clone()
        .unwrap();
    let breath = dragon
        .attacks
        .iter()
        .find(|a| a.name.starts_with("Огненное дыхание"))
        .unwrap();
    assert_eq!(
        (breath.damage.as_deref(), breath.save.as_deref()),
        (Some("16d6"), Some("Лвк Сл 17"))
    );
}

/// Все заклинания, которые названы в действиях существ, находятся в списке:
/// ни одного нераспознанного курсива.
#[test]
fn monster_spells_are_recognised_and_linked() {
    let mut casters = 0;
    for m in crate::content::monsters() {
        let mut found = false;
        for a in m.actions.iter().chain(&m.bonus).chain(&m.reactions) {
            let listed = ["Сотворение заклинаний", "Колдовство"]
                .iter()
                .any(|name| a.name.starts_with(name));
            if !listed {
                continue;
            }
            let text = a.text.replace("**", "");
            for name in text.split('*').skip(1).step_by(2) {
                assert!(
                    crate::content::monster_spell(m, name).is_some(),
                    "{}: «{name}»",
                    m.name
                );
                found = true;
            }
        }
        casters += usize::from(found);
    }
    assert!(casters >= 44, "заклинателей {casters}");
    let w = wiki();
    let lord = w.get("monster/mummy-lord").unwrap();
    assert!(lord.body.contains("\n- **По желанию:** "), "{}", lord.body);
    assert!(!lord.body.contains(" - **"), "{}", lord.body);
    let priest = w.get("monster/priest").unwrap();
    assert!(
        priest.body.contains("*[[Тауматургия|Тауматургия]]*"),
        "{}",
        priest.body
    );
    let oni = w.get("monster/oni").unwrap();
    assert!(oni.body.contains("[[Усыпление|"), "{}", oni.body);
}

fn fact_of(id: &str, label: &str) -> Option<String> {
    let w = wiki();
    let article = w.get(id).unwrap();
    article
        .facts
        .iter()
        .find(|f| f.label == label)
        .map(|f| f.value.clone())
}

#[test]
fn articles_show_srd_facts_once() {
    let fact = |id: &str, label: &str| fact_of(id, label).unwrap_or_default();
    assert_eq!(fact("monster/lich", "Инициатива"), "+17 (27)");
    assert_eq!(
        fact("monster/lich", "Опасность"),
        "21 (33000 опыта, 41000 в логове)"
    );
    assert_eq!(fact("monster/skeleton", "Уязвимости"), "Дробящий");
    assert_eq!(
        fact("monster/skeleton", "Снаряжение"),
        "Короткий лук, короткий меч"
    );
    assert_eq!(
        fact("item/dagger", "Свойства"),
        "фехтовальное, лёгкое, метательное"
    );
    assert!(fact("spell/bless", "Длительность").starts_with("Концентрация, до 1 мин"));
    let w = wiki();
    for m in crate::content::monsters() {
        let id = format!("monster/{}", m.id);
        assert!(
            !m.kind.contains(" или "),
            "{id}: размер попал в тип: {}",
            m.kind
        );
        let line = w.get(&id).unwrap().body.lines().next().unwrap().to_owned();
        assert!(line.matches("средний").count() < 2, "{line}");
        assert!(
            !m.summary.starts_with("Рукопашная атака:"),
            "{id}: {}",
            m.summary
        );
    }
    for sp in &crate::rules::srd().spells {
        let line = fact_of_spell(&w, &sp.id);
        assert!(
            line.to_lowercase().matches("концентрация").count() < 2,
            "{line}"
        );
    }
}

/// Что даёт предмет мастера, видно в его статье, а не только в тексте.
#[test]
fn a_world_item_shows_what_it_gives() {
    let draft: WikiDraft = serde_json::from_value(serde_json::json!({
        "section": "homebrew", "title": "Плащ", "summary": "", "visible": true,
        "item": {
            "kind": "Чудесный предмет", "rarity": "редкий",
            "props": [{ "prop": "ac", "value": "1" }],
            "extra": { "damage": "1d6", "damageType": "огонь" },
        },
    }))
    .unwrap();
    let article = world_article(&[], "world/cloak", &draft);
    let gives = article.facts.iter().find(|f| f.label == "Даёт").unwrap();
    assert!(gives.value.contains("+1"), "{}", gives.value);
    assert!(gives.value.contains("1к6 огонь"), "{}", gives.value);
}

fn fact_of_spell(w: &rustforge_wiki::Wiki, id: &str) -> String {
    let article = w.get(&format!("spell/{id}")).unwrap();
    let fact = article.facts.iter().find(|f| f.label == "Длительность");
    fact.map(|f| f.value.clone()).unwrap_or_default()
}

/// Английская вика — отдельные тексты по тем же id. Автоматика о них не знает:
/// механика одна, поэтому числа и состав у обеих вик обязаны совпадать.
mod english {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    #[derive(serde::Deserialize)]
    struct Text {
        title: String,
        subtitle: String,
        summary: String,
        body: String,
        facts: Vec<[String; 2]>,
    }

    fn english() -> BTreeMap<String, Text> {
        serde_json::from_str(include_str!("../lang/en/articles.json")).expect("articles.json")
    }

    /// Броски в тексте: «8d6», «2к8» — одно и то же.
    fn dice(text: &str) -> BTreeMap<String, usize> {
        let chars: Vec<char> = text.chars().collect();
        let mut out = BTreeMap::new();
        for i in 1..chars.len().saturating_sub(1) {
            if !matches!(chars[i], 'd' | 'к') || !chars[i - 1].is_ascii_digit() {
                continue;
            }
            let mut from = i;
            while from > 0 && chars[from - 1].is_ascii_digit() {
                from -= 1;
            }
            let to = (i + 1..chars.len())
                .find(|n| !chars[*n].is_ascii_digit())
                .unwrap_or(chars.len());
            if to > i + 1 {
                let count: String = chars[from..i].iter().collect();
                let sides: String = chars[i + 1..to].iter().collect();
                *out.entry(format!("{count}d{sides}")).or_default() += 1;
            }
        }
        out
    }

    fn cyrillic(text: &str) -> bool {
        text.chars().any(|c| ('\u{400}'..'\u{530}').contains(&c))
    }

    #[test]
    fn english_wiki_has_the_same_articles() {
        let ru: BTreeSet<String> = articles().into_iter().map(|a| a.meta.id).collect();
        let en: BTreeSet<String> = english().into_keys().collect();
        assert_eq!(
            ru.difference(&en).collect::<Vec<_>>(),
            Vec::<&String>::new()
        );
        assert_eq!(
            en.difference(&ru).collect::<Vec<_>>(),
            Vec::<&String>::new()
        );
    }

    #[test]
    fn english_wiki_is_all_english() {
        for (id, a) in english() {
            for text in [&a.title, &a.subtitle, &a.summary, &a.body]
                .into_iter()
                .chain(a.facts.iter().flatten())
            {
                assert!(!cyrillic(text), "{id}: {text}");
            }
            assert!(!a.title.is_empty() && !a.body.is_empty(), "{id}: пусто");
        }
    }

    #[test]
    fn english_wiki_has_the_same_numbers() {
        let en = english();
        let mut wrong = Vec::new();
        for a in articles() {
            let e = &en[&a.meta.id];
            assert_eq!(a.facts.len(), e.facts.len(), "{}: сведения", a.meta.id);
            for (r, [_, value]) in a.facts.iter().zip(&e.facts) {
                if dice(&r.value) != dice(value) {
                    wrong.push(format!("{}: {} — {value}", a.meta.id, r.value));
                }
            }
            if dice(&a.body) != dice(&e.body) {
                wrong.push(format!(
                    "{}: {:?} — {:?}",
                    a.meta.id,
                    dice(&a.body),
                    dice(&e.body)
                ));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// Особенности, действия и разделы — одни и те же: ничего не потеряно.
    #[test]
    fn english_wiki_has_the_same_parts() {
        let en = english();
        let parts = |body: &str| {
            let count = |mark: &str| body.lines().filter(|l| l.starts_with(mark)).count();
            [count("### "), count("- **"), count("**_"), count("|")]
        };
        let wrong: Vec<String> = articles()
            .iter()
            .filter(|a| {
                ["spell/", "magic/", "monster/"]
                    .iter()
                    .any(|k| a.meta.id.starts_with(k))
            })
            .filter(|a| parts(&a.body) != parts(&en[&a.meta.id].body))
            .map(|a| {
                format!(
                    "{}: {:?} — {:?}",
                    a.meta.id,
                    parts(&a.body),
                    parts(&en[&a.meta.id].body)
                )
            })
            .collect();
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn english_links_lead_to_articles() {
        let en = english();
        let titles: BTreeSet<String> = en.values().map(|a| a.title.to_lowercase()).collect();
        for (id, a) in &en {
            for link in a.body.split("[[").skip(1) {
                let target = link.split(['|', ']']).next().unwrap_or_default();
                assert!(
                    titles.contains(&target.to_lowercase()),
                    "{id}: [[{target}]]"
                );
            }
        }
    }

    /// Русские статьи файлом — для `tools/srd-en.mjs`, который собирает английские.
    #[test]
    #[ignore = "пишет файл из RUSTFORGE_WIKI_DUMP"]
    fn dump() {
        let path = std::env::var("RUSTFORGE_WIKI_DUMP").expect("куда писать");
        std::fs::write(path, serde_json::to_vec(&articles()).unwrap()).unwrap();
    }
}
