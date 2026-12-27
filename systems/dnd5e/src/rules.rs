//! Контент правил SRD 5.2 из `systems/dnd5e/content/srd/*.json`, вшитый в бинарник.
//!
//! Те же файлы читает веб-интерфейс (конструктор, вики), так что источник
//! правды один. Загружаются один раз при первом обращении.

use std::sync::OnceLock;

use crate::srd::{Background, Class, Feat, Item, Species, Spell, Srd, SrdMeta};
use serde::Deserialize;

/// Портрет встроенной галереи (`systems/dnd5e/content/portraits.json`, картинки — `web/public/portraits`).
#[derive(Debug, Clone, Deserialize)]
pub struct GalleryPortrait {
    pub id: String,
    pub name: String,
}

/// Весь контент правил.
pub fn srd() -> &'static Srd {
    static SRD: OnceLock<Srd> = OnceLock::new();
    SRD.get_or_init(|| {
        fn parse<T: serde::de::DeserializeOwned>(name: &str, src: &str) -> T {
            serde_json::from_str(src).unwrap_or_else(|e| panic!("content/srd/{name}: {e}"))
        }
        Srd {
            meta: parse::<SrdMeta>("meta.json", include_str!("../content/srd/meta.json")),
            species: parse("species.json", include_str!("../content/srd/species.json")),
            classes: parse("classes.json", include_str!("../content/srd/classes.json")),
            backgrounds: parse(
                "backgrounds.json",
                include_str!("../content/srd/backgrounds.json"),
            ),
            feats: parse("feats.json", include_str!("../content/srd/feats.json")),
            items: parse("items.json", include_str!("../content/srd/items.json")),
            spells: parse("spells.json", include_str!("../content/srd/spells.json")),
        }
    })
}

/// Галерея встроенных портретов.
pub fn gallery() -> &'static [GalleryPortrait] {
    static G: OnceLock<Vec<GalleryPortrait>> = OnceLock::new();
    G.get_or_init(|| {
        serde_json::from_str(include_str!("../content/portraits.json"))
            .expect("content/portraits.json")
    })
}

pub fn species(id: &str) -> Option<&'static Species> {
    let srd = srd().species.iter().find(|s| s.id == id);
    srd.or_else(|| crate::own::species(id))
}
/// Класс SRD вместе с подклассами мастера.
pub fn class(id: &str) -> Option<&'static Class> {
    crate::own::class(id).or_else(|| srd().classes.iter().find(|c| c.id == id))
}
pub fn background(id: &str) -> Option<&'static Background> {
    let srd = srd().backgrounds.iter().find(|b| b.id == id);
    srd.or_else(|| crate::own::background(id))
}
pub fn feat(id: &str) -> Option<&'static Feat> {
    let srd = srd().feats.iter().find(|f| f.id == id);
    srd.or_else(|| crate::own::feat(id))
}
pub fn item(id: &str) -> Option<&'static Item> {
    srd().items.iter().find(|i| i.id == id)
}
pub fn items() -> impl Iterator<Item = &'static Item> {
    srd().items.iter()
}
/// Виды общего предмета: «Лютня», «Флейта»… для «Музыкального инструмента».
pub fn variants(generic: &str) -> impl Iterator<Item = &'static Item> + '_ {
    items().filter(move |i| i.variant_of.as_deref() == Some(generic))
}
pub fn spell(id: &str) -> Option<&'static Spell> {
    srd()
        .spells
        .iter()
        .find(|s| s.id == id)
        .or_else(|| crate::magic::homebrew_spell(id))
}

/// Название характеристики по индексу: «Ловкость».
pub fn ability_name(i: usize) -> &'static str {
    &srd().meta.abilities[i].name
}
/// Сокращение характеристики: «Лвк».
pub fn ability_short(i: usize) -> &'static str {
    &srd().meta.abilities[i].short
}
pub fn skill_name(skill: crate::srd::Skill) -> &'static str {
    srd()
        .meta
        .skills
        .iter()
        .find(|s| s.id == skill)
        .map(|s| s.name.as_str())
        .unwrap_or("?")
}

/// Проверка целостности контента: все ссылки между файлами ведут на существующие записи.
pub fn check() -> Vec<String> {
    let srd = srd();
    let mut errors = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let ids = srd
        .species
        .iter()
        .map(|s| ("вид", &s.id))
        .chain(srd.classes.iter().map(|c| ("класс", &c.id)))
        .chain(srd.backgrounds.iter().map(|b| ("предыстория", &b.id)))
        .chain(srd.feats.iter().map(|f| ("черта", &f.id)))
        .chain(srd.items.iter().map(|i| ("предмет", &i.id)))
        .chain(srd.spells.iter().map(|s| ("заклинание", &s.id)));
    for (kind, id) in ids {
        if !seen.insert((kind, id)) {
            errors.push(format!("{kind} {id}: повторяется"));
        }
    }
    for s in &srd.species {
        for l in &s.lineages {
            for c in &l.cantrips {
                match spell(c) {
                    Some(sp) if sp.level == 0 => {}
                    _ => errors.push(format!("вид {}: нет заговора {c}", s.id)),
                }
            }
        }
    }
    for c in &srd.classes {
        if c.features.iter().any(|f| f.level == 0 || f.level > 20) {
            errors.push(format!("класс {}: уровень умения вне 1–20", c.id));
        }
        if let Some(sc) = &c.spellcasting {
            if (!sc.cantrips.is_empty() && sc.cantrips.len() != 20) || sc.prepared.len() != 20 {
                errors.push(format!(
                    "класс {}: таблицы заклинаний не на 20 уровней",
                    c.id
                ));
            }
            if !srd.spells.iter().any(|s| s.classes.contains(&c.id)) {
                errors.push(format!("класс {}: нет ни одного заклинания", c.id));
            }
        }
        if c.subclasses.is_empty() {
            errors.push(format!("класс {}: нет подкласса", c.id));
        }
        for kit in &c.equipment {
            for it in &kit.items {
                if item(&it.item).is_none() {
                    errors.push(format!("класс {}: нет предмета {}", c.id, it.item));
                }
            }
        }
    }
    for b in &srd.backgrounds {
        if feat(&b.feat).is_none() {
            errors.push(format!("предыстория {}: нет черты {}", b.id, b.feat));
        }
        if let Some(list) = &b.feat_list
            && class(list).is_none()
        {
            errors.push(format!("предыстория {}: нет класса {list}", b.id));
        }
        if b.abilities.len() != 3 || b.skills.len() != 2 {
            errors.push(format!(
                "предыстория {}: нужно 3 характеристики и 2 навыка",
                b.id
            ));
        }
        for kit in &b.equipment {
            for it in &kit.items {
                if item(&it.item).is_none() {
                    errors.push(format!("предыстория {}: нет предмета {}", b.id, it.item));
                }
            }
        }
    }
    for s in &srd.spells {
        if s.level > 9 {
            errors.push(format!("заклинание {}: круг {}", s.id, s.level));
        }
        for c in &s.classes {
            if class(c).is_none() {
                errors.push(format!("заклинание {}: нет класса {c}", s.id));
            }
        }
        if let Some(d) = &s.damage
            && crate::dice::Formula::parse(d).is_err()
        {
            errors.push(format!("заклинание {}: формула «{d}»", s.id));
        }
    }
    for i in &srd.items {
        if let Some(w) = &i.weapon
            && crate::dice::Formula::parse(&w.damage).is_err()
        {
            errors.push(format!("предмет {}: формула «{}»", i.id, w.damage));
        }
    }
    let mut portraits = std::collections::HashSet::new();
    for p in gallery() {
        if !portraits.insert(&p.id) || !rustforge_core::is_simple_id(&p.id) {
            errors.push(format!("портрет {}: повторяется или плохой id", p.id));
        }
    }
    errors
}

#[cfg(test)]
mod tests {
    #[test]
    fn content_is_consistent() {
        let errors = super::check();
        assert!(errors.is_empty(), "{}", errors.join("\n"));
        let srd = super::srd();
        assert_eq!(srd.classes.len(), 12);
        assert_eq!(srd.species.len(), 9);
        assert_eq!(srd.backgrounds.len(), 4);
        assert!(srd.spells.len() > 300);
        assert!(!super::gallery().is_empty());
    }
}
