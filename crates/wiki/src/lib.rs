//! Вики: статьи правил SRD и статьи мира, полнотекстовый поиск.
//!
//! Статьи SRD собираются из контента `content/srd` (данные героев, главы
//! правил, состояния, бестиарий, чудесные предметы). Статьи мира мастер пишет
//! сам — они приходят снаружи (из хранилища мира). Поиск — tantivy в памяти
//! с русским стеммером: «огненного шара» находит «Огненный шар».

mod content;
mod markdown;
mod search;
mod srd;

use std::collections::HashMap;

use rustforge_protocol::wiki::{Article, ArticleMeta, ArticleUse, WikiDraft, WikiFilter, WikiHit};

pub use markdown::plain_text;
pub use search::SearchResult;

/// id состояний SRD (`blinded`, `prone`…).
pub fn condition_ids() -> impl Iterator<Item = &'static str> {
    content::conditions().iter().map(|c| c.id.as_str())
}

/// Указание источника на статьях SRD (CC‑BY‑4.0).
pub const SRD_SOURCE: &str = "System Reference Document 5.2 © Wizards of the Coast LLC, лицензия CC‑BY‑4.0 (creativecommons.org/licenses/by/4.0). Перевод и сокращения — RustForge.";

/// Префикс id статей мира.
pub const WORLD_PREFIX: &str = "world/";

/// Вики одного мира: статьи SRD + статьи мастера и поисковый индекс по ним.
pub struct Wiki {
    articles: HashMap<String, Article>,
    index: search::Index,
}

impl Wiki {
    /// Собрать вики: статьи SRD и переданные статьи мира.
    pub fn new(world: Vec<Article>) -> Self {
        let mut articles: HashMap<String, Article> = HashMap::new();
        for a in srd::articles().into_iter().chain(world) {
            articles.insert(a.meta.id.clone(), a);
        }
        let mut index = search::Index::new();
        index.rebuild(articles.values());
        Self { articles, index }
    }

    pub fn get(&self, id: &str) -> Option<&Article> {
        self.articles.get(id)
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
    pub fn put_world(&mut self, article: Article) {
        self.index.upsert(&article);
        self.articles.insert(article.meta.id.clone(), article);
    }

    pub fn remove_world(&mut self, id: &str) -> Option<Article> {
        if !id.starts_with(WORLD_PREFIX) {
            return None;
        }
        self.index.remove(id);
        self.articles.remove(id)
    }
}

/// Статья мира из того, что прислал мастер.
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
        },
        body: d.body.clone(),
        facts: Vec::new(),
        source: None,
        editable: true,
        usage: ArticleUse::default(),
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

#[cfg(test)]
mod tests;

/// Совпадение для теста и отладки.
pub fn titles(hits: &[WikiHit]) -> Vec<String> {
    hits.iter().map(|h| h.meta.title.clone()).collect()
}
