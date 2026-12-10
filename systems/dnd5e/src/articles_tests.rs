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
    let mut sections = Vec::new();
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
        sections.push(
            wiki.get(&id)
                .unwrap_or_else(|| panic!("no article for {id}"))
                .meta
                .section,
        );
    }
    for section in [
        WikiSection::Spells,
        WikiSection::Equipment,
        WikiSection::MagicItems,
        WikiSection::Monsters,
        WikiSection::Conditions,
        WikiSection::Species,
        WikiSection::Classes,
    ] {
        assert!(sections.contains(&section), "{section:?}");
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
    assert_eq!(count(WikiSection::Monsters), 330, "существа SRD 5.2.1");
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
