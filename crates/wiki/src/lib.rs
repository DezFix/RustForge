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

use rustforge_protocol::wiki::{Article, ArticleMeta, ArticleUse, WikiDraft, WikiHit};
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

/// Вики одного мира: статьи системы + статьи мастера и поисковый индекс по ним.
#[cfg(feature = "index")]
pub struct Wiki {
    articles: HashMap<String, Article>,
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
            own_art,
            index,
        }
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
            .filter(|article| article.meta.visible)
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
            .filter(|a| !player || a.meta.visible)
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
        },
        body: d.body.clone(),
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
