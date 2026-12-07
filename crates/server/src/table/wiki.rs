//! Вики за столом: оглавление, поиск, статьи; статьи мира пишет мастер.
//!
//! Скрытые статьи мира игрокам не уходят ни в оглавлении, ни в поиске,
//! ни при прямом запросе по id.

use rustforge_protocol::wiki::{Article, WikiDraft};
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
                let articles = self.lock().wiki.catalog(!is_master);
                self.send(Outbound::to(to_me(), ServerMsg::WikiCatalog { articles }));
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
                let article = self.visible_article(&id, is_master)?;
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
            ClientMsg::WikiShow { id } => {
                let article = self.visible_article(&id, true)?;
                self.send(Outbound::to(
                    Visibility::Players,
                    ServerMsg::WikiShown {
                        article: Box::new(article),
                    },
                ));
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn visible_article(&self, id: &str, is_master: bool) -> Result<Article, String> {
        self.lock()
            .wiki
            .get(id)
            .filter(|a| is_master || a.meta.visible)
            .cloned()
            .ok_or_else(|| "Такой статьи нет.".to_owned())
    }

    fn wiki_save(&self, id: Option<String>, mut draft: WikiDraft) -> R {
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
        let item = inner.system.clean_article(&inner.world, &id, &mut draft)?;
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
        let article = inner.system.world_article(&inner.items, &id, &saved.draft);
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
        let to = if meta.visible {
            Visibility::All
        } else {
            Visibility::Master
        };
        self.send(Outbound::to(to, ServerMsg::WikiChanged { meta }));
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
