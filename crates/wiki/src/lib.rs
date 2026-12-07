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

use std::collections::{BTreeMap, HashMap};

use rustforge_protocol::wiki::{
    Article, ArticleMeta, ArticleUse, WikiArt, WikiDraft, WikiFilter, WikiHit,
};

pub use content::{Monster, monsters};
pub use markdown::plain_text;
pub use search::SearchResult;

/// id состояний SRD (`blinded`, `prone`…).
pub fn condition_ids() -> impl Iterator<Item = &'static str> {
    content::conditions().iter().map(|c| c.id.as_str())
}

/// Указание источника на статьях SRD (CC‑BY‑4.0).
pub const SRD_SOURCE: &str = "System Reference Document 5.2.1 © Wizards of the Coast LLC, лицензия CC‑BY‑4.0 (creativecommons.org/licenses/by/4.0). Русский перевод — OmnisGM (rules.omnisgm.com), CC‑BY‑4.0.";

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

    pub fn set_art(&mut self, id: &str, asset: Option<String>) -> Option<ArticleMeta> {
        let article = self.articles.get_mut(id)?;
        article.meta.art = asset
            .map(|asset| WikiArt {
                asset,
                custom: true,
            })
            .or_else(|| item_art(&article.usage));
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
        self.articles.remove(id)
    }
}

fn item_art(usage: &ArticleUse) -> Option<WikiArt> {
    Some(WikiArt {
        asset: usage.item.as_ref()?.image.clone()?,
        custom: false,
    })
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
    let usage = ArticleUse {
        item: d.item.clone(),
        roll: d.item.as_ref().and_then(|item| item.formula.clone()),
        ..ArticleUse::default()
    };
    let mut facts = Vec::new();
    if let Some(item) = &d.item {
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
        ] {
            if !value.is_empty() {
                facts.push(rustforge_protocol::wiki::Fact {
                    label: label.into(),
                    value,
                });
            }
        }
    }
    Article {
        meta: ArticleMeta {
            id: id.to_owned(),
            section: d.section,
            title: d.title.trim().to_owned(),
            subtitle: subtitle_world(d),
            summary,
            visible: d.visible,
            inventory_item: d.item.is_some().then_some(true),
            art: item_art(&usage),
        },
        body: d.body.clone(),
        facts,
        source: None,
        editable: true,
        usage,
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
