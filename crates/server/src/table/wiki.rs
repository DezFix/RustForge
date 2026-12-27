//! Вики за столом: оглавление, поиск, статьи; статьи мира пишет мастер.
//!
//! Скрытые статьи мира игрокам не уходят ни в оглавлении, ни в поиске,
//! ни при прямом запросе по id.

use rustforge_protocol::wiki::{
    Article, ArticleMeta, CopyText, JournalPage, PackFile, PackSource, WikiDraft, WikiSection,
};
use rustforge_protocol::{ClientMsg, MASTER_ID, ServerMsg};
use rustforge_storage::WorldArticle;
use rustforge_wiki::WORLD_PREFIX;

use super::{Outbound, Table, Visibility, new_id};

type R = Result<(), String>;

const MAX_TITLE: usize = 80;
const MAX_SUMMARY: usize = 300;
const MAX_BODY: usize = 50_000;
const MAX_QUERY: usize = 200;

impl Table {
    pub(super) fn wiki_act(&self, actor: &str, msg: ClientMsg) -> R {
        let is_master = actor == MASTER_ID;
        let to_me = || Visibility::Only(vec![actor.to_owned()]);
        match msg {
            ClientMsg::WikiCatalog => {
                let inner = self.lock();
                let msg = ServerMsg::WikiCatalog {
                    articles: inner.wiki.catalog(!is_master),
                    packs: inner.wiki.packs(!is_master),
                };
                drop(inner);
                self.send(Outbound::to(to_me(), msg));
                Ok(())
            }
            ClientMsg::WikiSearch { req, query, filter } => {
                let query: String = query.chars().take(MAX_QUERY).collect();
                let r = self.lock().wiki.search(&query, &filter, !is_master);
                self.send(Outbound::to(
                    to_me(),
                    ServerMsg::WikiResults {
                        req,
                        hits: r.hits,
                        total: r.total,
                        micros: r.micros,
                    },
                ));
                Ok(())
            }
            ClientMsg::WikiOpen { id } => {
                let article = self.visible_article(&id, actor)?;
                self.send(Outbound::to(
                    to_me(),
                    ServerMsg::WikiArticle {
                        article: Box::new(article),
                    },
                ));
                Ok(())
            }
            _ if !is_master => Err("Это может только мастер.".into()),
            ClientMsg::WikiSave { id, draft } => self.wiki_save(id, draft),
            ClientMsg::WikiArtwork { id, asset } => self.wiki_artwork(&id, asset),
            ClientMsg::WikiDelete { id } => self.wiki_delete(&id),
            ClientMsg::WikiImport { id, text } => self.wiki_import(&id, text),
            ClientMsg::PackSave { pack } => self.pack_save(*pack),
            ClientMsg::PackDelete { id } => {
                let key = rustforge_wiki::pack_key(PackSource::World, &id);
                let mut inner = self.lock();
                if !inner.wiki.remove_pack(&key) {
                    return Err("Такого пакета мира нет.".into());
                }
                inner.persist(|s| s.delete_pack(&id));
                drop(inner);
                self.send_catalogs();
                Ok(())
            }
            ClientMsg::WikiShow { id, page, to, keep } => {
                let article = self.visible_article(&id, MASTER_ID)?;
                self.show_article(article, page.as_deref(), to, keep)
            }
            _ => Ok(()),
        }
    }

    fn visible_article(&self, id: &str, actor: &str) -> Result<Article, String> {
        let is_master = actor == MASTER_ID;
        let inner = self.lock();
        // Существо игрока (призванное или отданное мастером): без статьи
        // у игрока нет его атак, даже если бестиарий закрыт.
        let own = |id: &str| {
            id.strip_prefix("monster/").is_some_and(|stat| {
                inner.scene_for(actor).tokens.iter().any(|t| {
                    !t.hidden && t.stat.as_deref() == Some(stat) && inner.controls_token(actor, t)
                })
            })
        };
        let article = inner
            .wiki
            .get(id)
            .filter(|a| is_master || a.meta.player_visible() || own(id))
            .cloned()
            .ok_or_else(|| "Такой статьи нет.".to_owned())?;
        Ok(if is_master {
            article
        } else {
            for_players(article)
        })
    }

    pub(super) fn wiki_save(&self, id: Option<String>, mut draft: WikiDraft) -> R {
        if !draft.section.is_world() {
            return Err("Свои статьи — только в разделах «Мой мир».".into());
        }
        draft.title = draft.title.trim().chars().take(MAX_TITLE).collect();
        if draft.title.is_empty() {
            return Err("У статьи должно быть название.".into());
        }
        draft.summary = draft.summary.trim().chars().take(MAX_SUMMARY).collect();
        if draft.body.chars().count() > MAX_BODY {
            return Err(format!("Текст длиннее {MAX_BODY} символов."));
        }
        journal_draft(&mut draft)?;
        let mut inner = self.lock();
        let id = match id {
            Some(id) if id.starts_with(WORLD_PREFIX) && inner.wiki.get(&id).is_some() => id,
            Some(id) => {
                let bare = id.strip_prefix(WORLD_PREFIX).unwrap_or(&id);
                if !rustforge_core::is_simple_id(bare) || inner.wiki.get(&id).is_some() {
                    return Err("Некорректный id статьи.".into());
                }
                format!("{WORLD_PREFIX}{bare}")
            }
            None => format!("{WORLD_PREFIX}{}", new_id()),
        };
        let mut item = inner.system.clean_article(&inner.world, &id, &mut draft)?;
        // Правка статьи не выкладывает предмет из папки каталога.
        if let Some(item) = &mut item {
            item.folder = inner
                .items
                .iter()
                .find(|i| i.id == id)
                .and_then(|i| i.folder.clone());
        }
        let was_visible = inner.wiki.get(&id).is_some_and(|a| a.meta.visible);
        let saved = WorldArticle {
            id: id.clone(),
            draft,
        };
        inner
            .store
            .transaction(|store| {
                store.save_article(&saved)?;
                match &item {
                    Some(item) => store.save_item(item),
                    None => store.delete_item(&id),
                }
            })
            .map_err(|e| {
                tracing::error!("не удалось сохранить статью: {e:#}");
                "Не удалось сохранить статью.".to_owned()
            })?;
        inner.items.retain(|i| i.id != id);
        inner.items.extend(item);
        let article = super::world_entry(&inner, &id, &saved.draft);
        inner.wiki.put_world(article);
        let article = inner.wiki.get(&id).expect("just inserted").clone();
        drop(inner);
        let meta = article.meta.clone();
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::WikiChanged { meta: meta.clone() },
        ));
        if meta.visible {
            self.send(Outbound::to(
                Visibility::Players,
                ServerMsg::WikiChanged { meta },
            ));
        } else if was_visible {
            // Мастер скрыл статью — у игроков она исчезает.
            self.send(Outbound::to(
                Visibility::Players,
                ServerMsg::WikiRemoved { id: id.clone() },
            ));
        }
        // Мастеру — статья целиком (сразу открыть после сохранения).
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::WikiArticle {
                article: Box::new(article),
            },
        ));
        Ok(())
    }

    fn wiki_artwork(&self, id: &str, asset: Option<String>) -> R {
        let mut inner = self.lock();
        if inner.wiki.get(id).is_none() {
            return Err("Такой статьи нет.".into());
        }
        if asset
            .as_deref()
            .is_some_and(|name| inner.store.asset_path(name).is_none())
        {
            return Err("Иллюстрации нет в медиатеке мира.".into());
        }
        inner
            .store
            .save_wiki_art(id, asset.as_deref())
            .map_err(|e| {
                tracing::error!("не удалось сохранить иллюстрацию: {e:#}");
                "Не удалось сохранить иллюстрацию.".to_owned()
            })?;
        let meta = inner
            .wiki
            .set_art(id, asset)
            .expect("article checked under lock");
        // Статья существа игрокам закрыта, но его картинка стоит на токене:
        // игроки получают её без названия и сведений.
        if !meta.visible && meta.section == WikiSection::Monsters {
            let art = ArticleMeta {
                title: String::new(),
                subtitle: String::new(),
                summary: String::new(),
                folder: None,
                ..meta.clone()
            };
            self.send(Outbound::to(
                Visibility::Players,
                ServerMsg::WikiChanged { meta: art },
            ));
        }
        let to = if meta.visible {
            Visibility::All
        } else {
            Visibility::Master
        };
        self.send(Outbound::to(to, ServerMsg::WikiChanged { meta }));
        Ok(())
    }

    /// Пакет мира от мастера: проверить, сохранить, разослать оглавления.
    fn pack_save(&self, mut pack: PackFile) -> R {
        pack.label = pack.label.trim().to_owned();
        rustforge_wiki::check_pack(&pack)?;
        let mut inner = self.lock();
        inner.store.save_pack(&pack).map_err(|e| {
            tracing::error!("не удалось сохранить пакет: {e:#}");
            "Не удалось сохранить пакет.".to_owned()
        })?;
        let info = inner.wiki.put_pack(PackSource::World, &pack);
        drop(inner);
        self.send_catalogs();
        self.post(
            MASTER_ID,
            rustforge_protocol::Audience::Master,
            rustforge_protocol::ChatBody::Text {
                text: format!("Пакет «{}» загружен: записей — {}.", info.label, info.count),
            },
        )
    }

    /// Оглавление вики заново всем: пакеты изменились.
    fn send_catalogs(&self) {
        let inner = self.lock();
        let master = ServerMsg::WikiCatalog {
            articles: inner.wiki.catalog(false),
            packs: inner.wiki.packs(false),
        };
        let players = ServerMsg::WikiCatalog {
            articles: inner.wiki.catalog(true),
            packs: inner.wiki.packs(true),
        };
        drop(inner);
        self.send(Outbound::to(Visibility::Master, master));
        self.send(Outbound::to(Visibility::Players, players));
    }

    /// Запись компендиума — в «Мой мир»: текст, сведения и источник переходят
    /// в статью мира, данные системы (предмет) — как есть, монстр даёт заготовку.
    fn wiki_import(&self, id: &str, text: Option<CopyText>) -> R {
        let article = self.visible_article(id, MASTER_ID)?;
        if article.editable {
            return Err("Это уже статья мира.".into());
        }
        let mut body = article.body.trim().to_owned();
        if !article.facts.is_empty() {
            let facts: Vec<String> = article
                .facts
                .iter()
                .map(|f| format!("- **{}:** {}", f.label, f.value))
                .collect();
            body = format!(
                "{}

{body}",
                facts.join(
                    "
"
                )
            );
        }
        if let Some(source) = article.source.as_deref().filter(|s| !s.trim().is_empty()) {
            body.push_str(&format!(
                "

*Источник: {}*",
                source.trim()
            ));
        }
        let section = if article.meta.section.is_world() {
            article.meta.section
        } else {
            WikiSection::Homebrew
        };
        let (title, summary, body) = match text {
            Some(t) => (t.title, t.summary, t.body),
            None => (
                article.meta.title.clone(),
                article.meta.summary.clone(),
                body,
            ),
        };
        let draft = WikiDraft {
            section,
            title,
            summary: summary.chars().take(MAX_SUMMARY).collect(),
            body: body.chars().take(MAX_BODY).collect(),
            visible: false,
            pages: Vec::new(),
            system: article.usage.system.clone(),
        };
        self.wiki_save(None, draft)?;
        // Запись персонажа из пакета системы — заготовкой токена.
        if article.usage.token.is_none()
            && article
                .usage
                .system
                .get::<serde_json::Value>("actor")
                .is_some()
        {
            self.save_template(
                None,
                rustforge_protocol::TemplateDraft {
                    name: article.meta.title.chars().take(40).collect(),
                    size: 1,
                    color: "#5a3a2a".into(),
                    note: article.meta.subtitle.chars().take(60).collect(),
                    ..Default::default()
                },
            )?;
        }
        if let Some(t) = &article.usage.token {
            self.save_template(
                None,
                rustforge_protocol::TemplateDraft {
                    name: t.name.clone(),
                    size: t.size,
                    color: t.color.clone(),
                    note: t.note.clone(),
                    npc: rustforge_protocol::TemplateNpc {
                        stat: Some(t.stat.clone()),
                        ..Default::default()
                    },
                    ..Default::default()
                },
            )?;
        }
        Ok(())
    }

    fn wiki_delete(&self, id: &str) -> R {
        let mut inner = self.lock();
        if inner.system.article_in_economy(&inner.world, id) {
            return Err("Сначала уберите предмет из магазинов, сундуков и рецептов.".into());
        }
        let article = inner
            .wiki
            .get(id)
            .filter(|a| a.editable)
            .ok_or("Такой статьи мира нет.")?;
        let visible = article.meta.visible;
        inner.store.delete_article(id).map_err(|e| {
            tracing::error!("не удалось удалить статью: {e:#}");
            "Не удалось удалить статью.".to_owned()
        })?;
        inner.items.retain(|i| i.id != id);
        inner.wiki.remove_world(id);
        drop(inner);
        let to = if visible {
            Visibility::All
        } else {
            Visibility::Master
        };
        self.send(Outbound::to(
            to,
            ServerMsg::WikiRemoved { id: id.to_owned() },
        ));
        Ok(())
    }
}

const MAX_PAGES: usize = 50;
const MAX_PAGE_TITLE: usize = 80;
const MAX_JOURNAL: usize = 200_000;

/// Черновик записи журнала: текст до журнала — первой страницей, страницам —
/// id, проверка размеров.
pub(super) fn journal_draft(draft: &mut WikiDraft) -> R {
    if draft.pages.is_empty() && !draft.body.trim().is_empty() {
        draft.pages.push(JournalPage {
            body: std::mem::take(&mut draft.body),
            ..JournalPage::default()
        });
    }
    draft.body.clear();
    if draft.pages.len() > MAX_PAGES {
        return Err(format!("В записи не больше {MAX_PAGES} страниц."));
    }
    let mut total = 0;
    let mut ids = std::collections::HashSet::new();
    for (i, page) in draft.pages.iter_mut().enumerate() {
        page.title = page.title.trim().chars().take(MAX_PAGE_TITLE).collect();
        let size = page.body.chars().count();
        if size > MAX_BODY {
            return Err(format!("Страница длиннее {MAX_BODY} символов."));
        }
        total += size;
        if !rustforge_core::is_simple_id(&page.id) || !ids.insert(page.id.clone()) {
            let mut n = i + 1;
            while ids.contains(&format!("p{n}")) {
                n += 1;
            }
            page.id = format!("p{n}");
            ids.insert(page.id.clone());
        }
    }
    if total > MAX_JOURNAL {
        return Err(format!("Текст записи длиннее {MAX_JOURNAL} символов."));
    }
    Ok(())
}

/// Статья мира из записи журнала: страницы целиком (для мастера), а текст для
/// поиска и подсказок — только открытые страницы.
pub(super) fn journal_article(article: &mut Article, draft: &WikiDraft) {
    article.pages = draft.pages.clone();
    article.body = draft
        .pages
        .iter()
        .filter(|p| !p.secret)
        .map(|p| {
            if p.title.is_empty() {
                p.body.trim().to_owned()
            } else {
                format!("## {}\n\n{}", p.title, p.body.trim())
            }
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    if draft.summary.trim().is_empty() {
        let text = rustforge_wiki::plain_text(&article.body);
        let first: String = text.chars().take(160).collect();
        article.meta.summary = match first.find(". ") {
            Some(i) => first[..=i].to_owned(),
            None => first,
        };
    }
}

/// Статья глазами игрока: без секретных страниц.
pub(super) fn for_players(mut article: Article) -> Article {
    article.pages.retain(|p| !p.secret);
    article
}
