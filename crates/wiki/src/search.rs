//! Поисковый индекс в памяти (tantivy) с русской морфологией.
//!
//! Каждое слово запроса ищется трижды: по основе слова (стеммер) в заголовке и
//! тексте, и как начало слова — чтобы недописанное «огненн» уже находило
//! «Огненный шар». Все слова запроса должны найтись. Фильтры — точные поля.

use std::collections::HashMap;
use std::time::Instant;

use rustforge_protocol::wiki::{Article, SnippetPart, WikiFilter, WikiHit};
use tantivy::collector::{Count, TopDocs};
use tantivy::query::{AllQuery, BooleanQuery, BoostQuery, Occur, Query, RegexQuery, TermQuery};
use tantivy::schema::{
    Field, IndexRecordOption, STORED, STRING, Schema, TextFieldIndexing, TextOptions, Value,
};
use tantivy::tokenizer::{Language, LowerCaser, SimpleTokenizer, Stemmer, TextAnalyzer};
use tantivy::{IndexReader, IndexWriter, TantivyDocument, Term};

use crate::markdown::plain_text;

const MAX_HITS: usize = 60;
const SNIPPET_BEFORE: usize = 50;
const SNIPPET_LEN: usize = 170;

pub struct SearchResult {
    pub hits: Vec<WikiHit>,
    pub total: u32,
    pub micros: u32,
}

struct Fields {
    id: Field,
    title: Field,
    /// Название целиком (точное совпадение — выше всех).
    exact: Field,
    body: Field,
    words: Field,
    section: Field,
    level: Field,
    school: Field,
    class: Field,
    cr: Field,
    visible: Field,
    pack: Field,
}

use crate::Facets;

pub struct Index {
    _index: tantivy::Index,
    writer: IndexWriter,
    reader: IndexReader,
    f: Fields,
    facets: Facets,
}

/// «ё» и «е» в поиске не различаем.
fn norm(s: &str) -> String {
    s.to_lowercase().replace('ё', "е")
}

fn words(s: &str) -> Vec<String> {
    norm(s)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

impl Index {
    pub fn new(facets: Facets) -> Self {
        let mut sb = Schema::builder();
        let text = |tokenizer: &str| {
            TextOptions::default().set_indexing_options(
                TextFieldIndexing::default()
                    .set_tokenizer(tokenizer)
                    .set_index_option(IndexRecordOption::WithFreqsAndPositions),
            )
        };
        let f = Fields {
            id: sb.add_text_field("id", STRING | STORED),
            title: sb.add_text_field("title", text("ru")),
            exact: sb.add_text_field("exact", STRING),
            body: sb.add_text_field("body", text("ru")),
            words: sb.add_text_field("words", text("lc")),
            section: sb.add_text_field("section", STRING),
            level: sb.add_text_field("level", STRING),
            school: sb.add_text_field("school", STRING),
            class: sb.add_text_field("class", STRING),
            cr: sb.add_text_field("cr", STRING),
            visible: sb.add_text_field("visible", STRING),
            pack: sb.add_text_field("pack", STRING),
        };
        let index = tantivy::Index::create_in_ram(sb.build());
        index.tokenizers().register("ru", analyzer(true));
        index.tokenizers().register("lc", analyzer(false));
        let writer = index
            .writer_with_num_threads(1, 15_000_000)
            .expect("индекс вики в памяти");
        let reader = index.reader().expect("чтение индекса вики");
        Self {
            _index: index,
            writer,
            reader,
            f,
            facets,
        }
    }

    pub fn rebuild<'a>(&mut self, articles: impl Iterator<Item = &'a Article>) {
        let _ = self.writer.delete_all_documents();
        for a in articles {
            let _ = self.writer.add_document(self.doc(a));
        }
        self.commit();
    }

    pub fn upsert(&mut self, a: &Article) {
        self.writer
            .delete_term(Term::from_field_text(self.f.id, &a.meta.id));
        let _ = self.writer.add_document(self.doc(a));
        self.commit();
    }

    pub fn remove(&mut self, id: &str) {
        self.writer
            .delete_term(Term::from_field_text(self.f.id, id));
        self.commit();
    }

    fn commit(&mut self) {
        if let Err(e) = self.writer.commit() {
            eprintln!("индекс вики: {e}");
        }
        let _ = self.reader.reload();
    }

    fn doc(&self, a: &Article) -> TantivyDocument {
        let f = &self.f;
        let body = plain_text(&a.body);
        let facts: String = a
            .facts
            .iter()
            .map(|x| format!("{} {}", x.label, x.value))
            .collect::<Vec<_>>()
            .join(" ");
        let mut d = TantivyDocument::default();
        d.add_text(f.id, &a.meta.id);
        d.add_text(f.title, norm(&a.meta.title));
        d.add_text(f.exact, words(&a.meta.title).join(" "));
        d.add_text(
            f.body,
            norm(&format!("{} {} {}", a.meta.summary, body, facts)),
        );
        d.add_text(
            f.words,
            norm(&format!("{} {} {}", a.meta.title, a.meta.summary, body)),
        );
        d.add_text(f.section, a.meta.section.key());
        d.add_text(f.visible, if a.meta.visible { "1" } else { "0" });
        if let Some(pack) = &a.meta.pack {
            d.add_text(f.pack, pack);
        }
        let filt = (self.facets)(a);
        if let Some(l) = filt.level {
            d.add_text(f.level, l.to_string());
        }
        if let Some(s) = &filt.school {
            d.add_text(f.school, s);
        }
        for c in &filt.classes {
            d.add_text(f.class, c);
        }
        if let Some(cr) = &filt.cr {
            d.add_text(f.cr, cr);
        }
        d
    }

    /// Основы слова по русскому стеммеру.
    fn stems(&self, word: &str) -> Vec<String> {
        let mut a = analyzer(true);
        let mut out = Vec::new();
        let mut ts = a.token_stream(word);
        while ts.advance() {
            out.push(ts.token().text.clone());
        }
        out
    }

    pub fn search(
        &self,
        articles: &HashMap<String, Article>,
        query: &str,
        filter: &WikiFilter,
        player: bool,
    ) -> SearchResult {
        let start = Instant::now();
        let f = &self.f;
        let tokens = words(query);
        let mut clauses: Vec<(Occur, Box<dyn Query>)> = Vec::new();
        // Для подсветки: начала слов, которые считаются совпадением.
        let mut prefixes: Vec<String> = Vec::new();
        for tok in tokens.iter().take(8) {
            let mut should: Vec<(Occur, Box<dyn Query>)> = Vec::new();
            let stems = self.stems(tok);
            for st in &stems {
                should.push((
                    Occur::Should,
                    Box::new(BoostQuery::new(
                        Box::new(TermQuery::new(
                            Term::from_field_text(f.title, st),
                            IndexRecordOption::WithFreqs,
                        )),
                        3.0,
                    )),
                ));
                should.push((
                    Occur::Should,
                    Box::new(TermQuery::new(
                        Term::from_field_text(f.body, st),
                        IndexRecordOption::WithFreqs,
                    )),
                ));
            }
            // Слова из одних букв и цифр — экранировать в регулярном выражении нечего.
            if let Ok(q) = RegexQuery::from_pattern(&format!("{tok}.*"), f.words) {
                should.push((Occur::Should, Box::new(q)));
            }
            let shortest = stems
                .iter()
                .filter(|s| !s.is_empty() && s.chars().count() < tok.chars().count())
                .min_by_key(|s| s.chars().count())
                .cloned()
                .unwrap_or_else(|| tok.clone());
            prefixes.push(shortest);
            clauses.push((Occur::Must, Box::new(BooleanQuery::new(should))));
        }
        if clauses.is_empty() {
            clauses.push((Occur::Must, Box::new(AllQuery)));
        } else {
            clauses.push((
                Occur::Should,
                Box::new(BoostQuery::new(
                    Box::new(TermQuery::new(
                        Term::from_field_text(f.exact, &tokens.join(" ")),
                        IndexRecordOption::Basic,
                    )),
                    20.0,
                )),
            ));
        }
        let mut exact = |field: Field, value: &str| {
            clauses.push((
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_text(field, value),
                    IndexRecordOption::Basic,
                )),
            ));
        };
        if let Some(s) = filter.section {
            exact(f.section, s.key());
        }
        if let Some(l) = filter.level {
            exact(f.level, &l.to_string());
        }
        if let Some(s) = &filter.school {
            exact(f.school, s);
        }
        if let Some(c) = &filter.class {
            exact(f.class, c);
        }
        if let Some(cr) = &filter.cr {
            exact(f.cr, cr);
        }
        if let Some(pack) = &filter.pack {
            exact(f.pack, pack);
        }
        if player {
            exact(f.visible, "1");
        }
        let q = BooleanQuery::new(clauses);
        let searcher = self.reader.searcher();
        let limit = if tokens.is_empty() { 2000 } else { MAX_HITS };
        let (top, total) = searcher
            .search(&q, &(TopDocs::with_limit(limit).order_by_score(), Count))
            .unwrap_or_default();
        let mut hits: Vec<WikiHit> = top
            .into_iter()
            .filter_map(|(_, addr)| {
                let doc: TantivyDocument = searcher.doc(addr).ok()?;
                let id = doc.get_first(f.id)?.as_str()?.to_owned();
                let a = articles.get(&id)?;
                if player && !a.meta.player_visible() {
                    return None;
                }
                Some(WikiHit {
                    meta: a.meta.clone(),
                    title: highlight(&a.meta.title, &prefixes),
                    snippet: if prefixes.is_empty() {
                        Vec::new()
                    } else {
                        snippet(&plain_text(&a.body), &prefixes)
                    },
                })
            })
            .collect();
        if tokens.is_empty() {
            hits.sort_by(|a, b| a.meta.title.cmp(&b.meta.title));
            hits.truncate(MAX_HITS * 10);
        }
        SearchResult {
            hits,
            total: total as u32,
            micros: start.elapsed().as_micros().min(u128::from(u32::MAX)) as u32,
        }
    }
}

fn analyzer(stem: bool) -> TextAnalyzer {
    let base = TextAnalyzer::builder(SimpleTokenizer::default()).filter(LowerCaser);
    if stem {
        base.filter(Stemmer::new(Language::Russian)).build()
    } else {
        base.build()
    }
}

fn is_hit(word: &str, prefixes: &[String]) -> bool {
    let w = norm(word);
    prefixes.iter().any(|p| w.starts_with(p.as_str()))
}

/// Разбить текст на куски: слова, совпавшие с запросом, — `hit`.
fn highlight(text: &str, prefixes: &[String]) -> Vec<SnippetPart> {
    let mut parts: Vec<SnippetPart> = Vec::new();
    let mut push = |text: &str, hit: bool| match parts.last_mut() {
        Some(last) if last.hit == hit => last.text.push_str(text),
        _ => parts.push(SnippetPart {
            text: text.to_owned(),
            hit,
        }),
    };
    let mut word_start: Option<usize> = None;
    let mut last = 0;
    for (i, c) in text
        .char_indices()
        .chain(std::iter::once((text.len(), ' ')))
    {
        let alnum = i < text.len() && c.is_alphanumeric();
        match (alnum, word_start) {
            (true, None) => {
                if last < i {
                    push(&text[last..i], false);
                }
                word_start = Some(i);
            }
            (false, Some(s)) => {
                let w = &text[s..i];
                push(w, !prefixes.is_empty() && is_hit(w, prefixes));
                word_start = None;
                last = i;
            }
            _ => {}
        }
    }
    if last < text.len() && word_start.is_none() {
        push(&text[last..], false);
    }
    parts
}

/// Фрагмент текста вокруг первого совпадения.
fn snippet(text: &str, prefixes: &[String]) -> Vec<SnippetPart> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut first = None;
    let mut start = None;
    for (n, (_, c)) in chars.iter().enumerate() {
        if c.is_alphanumeric() {
            start.get_or_insert(n);
        } else if let Some(s) = start.take() {
            let w: String = chars[s..n].iter().map(|(_, c)| c).collect();
            if is_hit(&w, prefixes) {
                first = Some(s);
                break;
            }
        }
    }
    let Some(at) = first else {
        return Vec::new();
    };
    let from = at.saturating_sub(SNIPPET_BEFORE);
    let to = (from + SNIPPET_LEN).min(chars.len());
    // Не резать слова по краям.
    let from = (from..at)
        .find(|&i| i == 0 || !chars[i - 1].1.is_alphanumeric())
        .unwrap_or(at);
    let to = (to..chars.len())
        .find(|&i| !chars[i].1.is_alphanumeric())
        .unwrap_or(chars.len());
    let byte = |i: usize| chars.get(i).map_or(text.len(), |c| c.0);
    let mut parts = highlight(&text[byte(from)..byte(to)], prefixes);
    if from > 0 {
        parts.insert(
            0,
            SnippetPart {
                text: "…".into(),
                hit: false,
            },
        );
    }
    if to < chars.len() {
        parts.push(SnippetPart {
            text: "…".into(),
            hit: false,
        });
    }
    parts
}
