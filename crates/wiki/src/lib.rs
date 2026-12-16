//! Вики: статьи игровой системы и статьи мира, полнотекстовый поиск.
//!
//! Статьи системы (у D&D — SRD) и фильтры поиска по ним даёт модуль
//! системы. Статьи мира мастер пишет сам — они приходят из хранилища мира.
//! Поиск — tantivy в памяти с русским стеммером: «огненного шара» находит
//! «Огненный шар».

mod markdown;
#[cfg(feature = "index")]
mod search;

#[cfg(feature = "index")]
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use rustforge_protocol::wiki::{
    Article, ArticleMeta, ArticleUse, CompendiumPack, PackFile, PackSource, WikiDraft, WikiHit,
    WikiSection,
};
#[cfg(feature = "index")]
use rustforge_protocol::wiki::{WikiArt, WikiFilter};

pub use markdown::plain_text;
#[cfg(feature = "index")]
pub use search::SearchResult;

/// Значения фильтров статьи для индекса (их считает игровая система).
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Filters {
    pub level: Option<u8>,
    pub school: Option<String>,
    pub classes: Vec<String>,
    pub cr: Option<String>,
}

/// Как система считает фильтры статьи.
pub type Facets = Arc<dyn Fn(&Article) -> Filters + Send + Sync>;

/// Префикс id статей мира.
pub const WORLD_PREFIX: &str = "world/";
/// Префикс id записей пакетов компендиумов: `pack/<пакет>/<запись>`.
pub const PACK_PREFIX: &str = "pack/";

/// Ключ пакета: источник и id (`world-bestiary`, `system-spells`).
pub fn pack_key(source: PackSource, id: &str) -> String {
    let source = match source {
        PackSource::System => "system",
        PackSource::World => "world",
    };
    format!("{source}-{id}")
}

/// Название раздела вики (пакеты системы называются по разделам).
pub fn section_label(section: WikiSection) -> &'static str {
    use WikiSection::*;
    match section {
        Rules => "Правила",
        Conditions => "Состояния",
        Species => "Виды",
        Classes => "Классы",
        Backgrounds => "Предыстории",
        Feats => "Черты",
        Spells => "Заклинания",
        Equipment => "Снаряжение",
        MagicItems => "Магические предметы",
        Monsters => "Бестиарий",
        Places => "Места",
        People => "Лица",
        Plot => "Сюжет",
        Homebrew => "Своё",
    }
}

const MAX_PACK_ENTRIES: usize = 5000;
const MAX_PACK_BODY: usize = 50_000;

/// Проверить файл пакета (id, размеры) перед загрузкой.
pub fn check_pack(pack: &PackFile) -> Result<(), String> {
    let simple = |id: &str| {
        !id.is_empty()
            && id.len() <= 64
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    };
    if !simple(&pack.id) {
        return Err("id пакета: латиница, цифры, «-» и «_».".into());
    }
    if pack.label.trim().is_empty() || pack.label.chars().count() > 80 {
        return Err("У пакета должно быть название до 80 символов.".into());
    }
    if pack.entries.is_empty() || pack.entries.len() > MAX_PACK_ENTRIES {
        return Err(format!(
            "В пакете должно быть от 1 до {MAX_PACK_ENTRIES} записей."
        ));
    }
    let mut seen = std::collections::HashSet::new();
    for e in &pack.entries {
        if !simple(&e.id) || !seen.insert(e.id.as_str()) {
            return Err(format!("Плохой или повторный id записи «{}».", e.id));
        }
        if e.title.trim().is_empty() || e.title.chars().count() > 80 {
            return Err(format!(
                "У записи «{}» должно быть название до 80 символов.",
                e.id
            ));
        }
        if e.body.chars().count() > MAX_PACK_BODY {
            return Err(format!(
                "Текст записи «{}» длиннее {MAX_PACK_BODY} символов.",
                e.id
            ));
        }
    }
    Ok(())
}

/// Записи пакета как статьи вики (только для чтения).
pub fn pack_articles(source: PackSource, pack: &PackFile) -> (CompendiumPack, Vec<Article>) {
    let key = pack_key(source, &pack.id);
    let label = pack.label.trim().to_owned();
    let articles: Vec<Article> = pack
        .entries
        .iter()
        .map(|e| {
            let text = plain_text(&e.body);
            let summary = if e.summary.trim().is_empty() {
                text.chars().take(160).collect()
            } else {
                e.summary.trim().to_owned()
            };
            Article {
                meta: ArticleMeta {
                    id: format!("{PACK_PREFIX}{key}/{}", e.id),
                    section: e.section,
                    title: e.title.trim().to_owned(),
                    subtitle: format!("{label} · {}", section_label(e.section)),
                    summary,
                    visible: true,
                    inventory_item: None,
                    art: None,
                    folder: None,
                    pack: Some(key.clone()),
                },
                body: e.body.clone(),
                pages: Vec::new(),
                facts: Vec::new(),
                source: Some(pack.source.trim().to_owned()).filter(|s| !s.is_empty()),
                editable: false,
                usage: ArticleUse {
                    system: e.system.clone(),
                    ..ArticleUse::default()
                },
            }
        })
        .collect();
    let info = CompendiumPack {
        id: key,
        label,
        source,
        count: articles.len() as u32,
    };
    (info, articles)
}

/// Вики одного мира: статьи системы + статьи мастера и поисковый индекс по ним.
#[cfg(feature = "index")]
pub struct Wiki {
    articles: HashMap<String, Article>,
    /// Пакеты компендиумов: системы (по разделам), плагинов и мира.
    packs: Vec<CompendiumPack>,
    /// Иллюстрация статьи без замены мастером (картинка предмета системы).
    own_art: HashMap<String, WikiArt>,
    index: search::Index,
}

#[cfg(feature = "index")]
impl Wiki {
    /// Собрать вики: статьи системы и статьи мира; `facets` — фильтры системы.
    pub fn new(system: Vec<Article>, world: Vec<Article>, facets: Facets) -> Self {
        let mut articles: HashMap<String, Article> = HashMap::new();
        let mut own_art = HashMap::new();
        // Статьи системы — пакеты по разделам.
        let mut counts: HashMap<WikiSection, u32> = HashMap::new();
        let system = system.into_iter().map(|mut a| {
            *counts.entry(a.meta.section).or_default() += 1;
            a.meta.pack = Some(pack_key(PackSource::System, a.meta.section.key()));
            a
        });
        let system: Vec<Article> = system.collect();
        let packs = WikiSection::ALL
            .into_iter()
            .filter_map(|section| Some((section, *counts.get(&section)?)))
            .map(|(section, count)| CompendiumPack {
                id: pack_key(PackSource::System, section.key()),
                label: section_label(section).to_owned(),
                source: PackSource::System,
                count,
            })
            .collect();
        for a in system.into_iter().chain(world) {
            if let Some(art) = a.meta.art.clone().filter(|art| !art.custom) {
                own_art.insert(a.meta.id.clone(), art);
            }
            articles.insert(a.meta.id.clone(), a);
        }
        let mut index = search::Index::new(facets);
        index.rebuild(articles.values());
        Self {
            articles,
            packs,
            own_art,
            index,
        }
    }

    /// Пакеты компендиумов: сначала системы, потом мира. Игроку (`player`) —
    /// со счётом только тех записей, которые он видит.
    pub fn packs(&self, player: bool) -> Vec<CompendiumPack> {
        let mut out = self.packs.clone();
        if player {
            for pack in &mut out {
                pack.count = self
                    .articles
                    .values()
                    .filter(|a| a.meta.pack.as_ref() == Some(&pack.id) && a.meta.player_visible())
                    .count() as u32;
            }
            out.retain(|p| p.count > 0);
        }
        out.sort_by_key(|p| match p.source {
            PackSource::System => 0,
            PackSource::World => 1,
        });
        out
    }

    /// Добавить или заменить пакет мира.
    pub fn put_pack(&mut self, source: PackSource, pack: &PackFile) -> CompendiumPack {
        let (info, list) = pack_articles(source, pack);
        self.remove_pack(&info.id);
        for a in list {
            self.index.upsert(&a);
            self.articles.insert(a.meta.id.clone(), a);
        }
        self.packs.push(info.clone());
        info
    }

    /// Убрать пакет со всеми записями; `false` — такого пакета не было.
    pub fn remove_pack(&mut self, key: &str) -> bool {
        let before = self.packs.len();
        self.packs.retain(|p| p.id != key);
        let prefix = format!("{PACK_PREFIX}{key}/");
        let gone: Vec<String> = self
            .articles
            .keys()
            .filter(|id| id.starts_with(&prefix))
            .cloned()
            .collect();
        for id in gone {
            self.index.remove(&id);
            self.articles.remove(&id);
        }
        before != self.packs.len()
    }

    pub fn get(&self, id: &str) -> Option<&Article> {
        self.articles.get(id)
    }

    pub fn set_art(&mut self, id: &str, asset: Option<String>) -> Option<ArticleMeta> {
        let article = self.articles.get_mut(id)?;
        article.meta.art = asset
            .map(|asset| WikiArt {
                asset,
                custom: true,
            })
            .or_else(|| self.own_art.get(id).cloned());
        Some(article.meta.clone())
    }

    pub fn monster_art(&self) -> BTreeMap<String, String> {
        self.articles
            .values()
            .filter_map(|article| {
                let id = article.meta.id.strip_prefix("monster/")?;
                Some((id.to_owned(), article.meta.art.as_ref()?.asset.clone()))
            })
            .collect()
    }

    /// Оглавление: статьи, которые видит участник (`player` — без скрытых статей мира).
    pub fn catalog(&self, player: bool) -> Vec<ArticleMeta> {
        let mut out: Vec<ArticleMeta> = self
            .articles
            .values()
            .filter(|a| !player || a.meta.player_visible())
            .map(|a| a.meta.clone())
            .collect();
        out.sort_by(|a, b| a.title.cmp(&b.title));
        out
    }

    pub fn search(&self, query: &str, filter: &WikiFilter, player: bool) -> SearchResult {
        self.index.search(&self.articles, query, filter, player)
    }

    /// Создать или заменить статью мира.
    pub fn put_world(&mut self, mut article: Article) {
        match article.meta.art.clone().filter(|art| !art.custom) {
            Some(art) => self.own_art.insert(article.meta.id.clone(), art),
            None => self.own_art.remove(&article.meta.id),
        };
        if let Some(art) = self
            .get(&article.meta.id)
            .and_then(|a| a.meta.art.as_ref())
            .filter(|art| art.custom)
        {
            article.meta.art = Some(art.clone());
        }
        self.index.upsert(&article);
        self.articles.insert(article.meta.id.clone(), article);
    }

    pub fn remove_world(&mut self, id: &str) -> Option<Article> {
        if !id.starts_with(WORLD_PREFIX) {
            return None;
        }
        self.index.remove(id);
        self.own_art.remove(id);
        self.articles.remove(id)
    }
}

/// Статья мира из того, что прислал мастер. Данные системы (у D&D — шаблон
/// предмета) переходят в статью как есть; дополнить её может система.
pub fn world_article(id: &str, d: &WikiDraft) -> Article {
    let summary = if d.summary.trim().is_empty() {
        // Первая фраза текста — подсказка при наведении.
        let text = plain_text(&d.body);
        let first: String = text.chars().take(160).collect();
        match first.find(". ") {
            Some(i) => first[..=i].to_owned(),
            None => first,
        }
    } else {
        d.summary.trim().to_owned()
    };
    Article {
        meta: ArticleMeta {
            id: id.to_owned(),
            section: d.section,
            title: d.title.trim().to_owned(),
            subtitle: subtitle_world(d),
            summary,
            visible: d.visible,
            inventory_item: None,
            art: None,
            folder: None,
            pack: None,
        },
        body: d.body.clone(),
        pages: Vec::new(),
        facts: Vec::new(),
        source: None,
        editable: true,
        usage: ArticleUse {
            system: d.system.clone(),
            ..ArticleUse::default()
        },
    }
}

fn subtitle_world(d: &WikiDraft) -> String {
    use rustforge_protocol::wiki::WikiSection::*;
    let kind = match d.section {
        Places => "Место",
        People => "Лицо",
        Plot => "Сюжет",
        _ => "Своё",
    };
    format!(
        "Мой мир · {kind}{}",
        if d.visible {
            " · видна игрокам"
        } else {
            ""
        }
    )
}

/// Совпадение для теста и отладки.
pub fn titles(hits: &[WikiHit]) -> Vec<String> {
    hits.iter().map(|h| h.meta.title.clone()).collect()
}
