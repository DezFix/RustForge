//! Ведение кампании: показ картинки или статьи выбранным игрокам, сохранённые
//! встречи, задания, общие заметки группы и итоги сессии.
//!
//! Скрытое (чужие показы, закрытые цели, встречи, черновик итогов) игрокам не
//! отправляется вообще.

use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

use rustforge_protocol::campaign::{
    Encounter, EncounterDraft, FightEnd, Handout, NotesVersion, NotesWriter, PartyNotes, Quest,
    QuestDraft, SessionEvent, SessionRecap,
};
use rustforge_protocol::wiki::{Article, JournalPage, WikiDraft, WikiSection};
use rustforge_protocol::{
    Audience, ChatBody, ClientMsg, Disposition, MASTER_ID, ServerMsg, Token, TokenDraft,
};
use rustforge_storage::Store;
use rustforge_system_api::{CombatState, META_PLACED, META_SESSION, new_id, now_ms, tokens};
use rustforge_wiki::WORLD_PREFIX;
use serde::{Deserialize, Serialize};

use super::{Inner, Outbound, Table, Visibility};

type R<T = ()> = Result<T, String>;

const MAX_NAME: usize = 80;
const MAX_ENCOUNTERS: usize = 300;
const MAX_GROUP: usize = 60;
const MAX_QUESTS: usize = 300;
const MAX_GOALS: usize = 30;
const MAX_GOAL: usize = 200;
const MAX_HANDOUTS: usize = 300;
const MAX_NOTES: usize = 20_000;
/// Сколько прежних версий заметок помним.
const KEEP_NOTES: u32 = 50;
/// Сколько молчащий держит заметки за собой.
const PEN_IDLE: Duration = Duration::from_secs(120);
/// Перерыв, после которого начинается новая сессия, мс.
const SESSION_BREAK: i64 = 6 * 3_600_000;
/// Как часто отмечать, что мастер за столом, мс.
const SEEN_STEP: i64 = 60_000;

/// Идущая сессия (ключ мира [`META_SESSION`]).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Session {
    number: u32,
    since: i64,
    /// Когда мастер последний раз что-то делал.
    seen: i64,
    /// Правленый черновик; `None` — собирается из событий.
    #[serde(default)]
    text: Option<String>,
    /// Статья с опубликованными итогами.
    #[serde(default)]
    article: Option<String>,
    /// Прошлая сессия, оставшаяся без итогов: начало и правки.
    #[serde(default)]
    left: Option<(i64, Option<String>)>,
}

/// Показанная картинка.
#[derive(Default)]
struct Shown {
    /// Всем, в том числе тем, кто войдёт позже.
    all: Option<String>,
    /// Отдельным игрокам.
    only: BTreeMap<String, String>,
    /// Последний показ — для мастера.
    last: Option<(String, Vec<String>)>,
}

pub(super) struct CampaignDesk {
    shown: Shown,
    handouts: Vec<Handout>,
    encounters: Vec<Encounter>,
    quests: Vec<Quest>,
    notes: PartyNotes,
    /// Последняя версия заметок и версия, которую сейчас пишут.
    last_version: u32,
    writing: Option<u32>,
    pen: Instant,
    session: Session,
    /// Токены из сохранённых встреч: токен → встреча.
    placed: HashMap<String, String>,
}

impl CampaignDesk {
    pub(super) fn load(store: &Store) -> anyhow::Result<Self> {
        let json = |key: &str| store.meta(key).map(Option::unwrap_or_default);
        let last = store.notes_versions(1)?.pop();
        Ok(Self {
            shown: Shown::default(),
            handouts: store.handouts()?,
            encounters: store.encounters()?,
            quests: store.quests()?,
            last_version: last.as_ref().map_or(0, |v| v.id),
            notes: last.map_or_else(PartyNotes::default, |v| PartyNotes {
                text: v.text,
                by: v.by,
                at: v.at,
                writer: None,
            }),
            writing: None,
            pen: Instant::now(),
            session: serde_json::from_str(&json(META_SESSION)?).unwrap_or_default(),
            placed: serde_json::from_str(&json(META_PLACED)?).unwrap_or_default(),
        })
    }
}

/// Что было до намерения: по разнице видно, кончился ли бой и шло ли время.
pub(super) struct Before {
    combat: Option<CombatState>,
    minutes: HashMap<String, u32>,
}

impl Table {
    pub(super) fn campaign_act(&self, msg: ClientMsg) -> R {
        match msg {
            ClientMsg::ShowImage { asset, to, keep } => self.show_image(asset, to, keep),
            ClientMsg::DeleteHandout { id } => {
                let mut inner = self.lock();
                let desk = &mut inner.campaign;
                let at = position(&desk.handouts, |h| h.id == id, "Этого в журнале уже нет.")?;
                desk.handouts.remove(at);
                inner.persist(|s| s.delete_handout(&id));
                self.send_handouts(&inner);
                Ok(())
            }
            ClientMsg::SaveEncounter { id, encounter } => self.save_encounter(id, encounter),
            ClientMsg::DeleteEncounter { id } => {
                let mut inner = self.lock();
                let desk = &mut inner.campaign;
                let at = position(&desk.encounters, |e| e.id == id, "Такой встречи нет.")?;
                desk.encounters.remove(at);
                inner.persist(|s| s.delete_encounter(&id));
                self.send_encounters(&inner);
                Ok(())
            }
            ClientMsg::PlaceEncounter {
                id,
                scene_id,
                at,
                ids,
            } => self.place_encounter(&id, &scene_id, at, ids),
            ClientMsg::SaveQuest { id, quest } => self.save_quest(id, quest),
            ClientMsg::DeleteQuest { id } => {
                let mut inner = self.lock();
                let desk = &mut inner.campaign;
                let at = position(&desk.quests, |q| q.id == id, "Такого задания нет.")?;
                desk.quests.remove(at);
                inner.persist(|s| s.delete_quest(&id));
                self.send_quests(&inner);
                Ok(())
            }
            ClientMsg::FinishQuest { id, heroes } => self.finish_quest(&id, &heroes),
            ClientMsg::RecapOpen => {
                self.send_recap();
                Ok(())
            }
            ClientMsg::RecapSetup { number, since } => {
                if !(1..=9999).contains(&number) || since > now_ms().max(self.session_seen()) {
                    return Err("Проверьте номер и начало сессии.".into());
                }
                self.edit_session(|s| {
                    s.number = number;
                    s.since = since;
                    if let Some((_, text)) = s.left.take_if(|left| left.0 == since)
                        && s.text.is_none()
                    {
                        s.text = text;
                    }
                });
                Ok(())
            }
            ClientMsg::RecapFresh => {
                self.edit_session(|s| s.text = None);
                Ok(())
            }
            ClientMsg::RecapText { text } => {
                check_text(&text)?;
                self.edit_session(|s| s.text = Some(text));
                Ok(())
            }
            ClientMsg::RecapPublish { text } => self.publish_recap(text),
            _ => Ok(()),
        }
    }

    // --- показать не всем ---

    fn show_image(&self, asset: Option<String>, to: Vec<String>, keep: bool) -> R {
        let mut inner = self.lock();
        let Some(asset) = asset else {
            inner.campaign.shown = Shown::default();
            let msg = ServerMsg::ImageShown {
                asset: None,
                to: Vec::new(),
            };
            self.send(Outbound::to(Visibility::All, msg));
            return Ok(());
        };
        if inner.store.asset_path(&asset).is_none() {
            return Err("Такой картинки нет в медиатеке мира.".into());
        }
        let to = inner.players_only(to)?;
        let shown = &mut inner.campaign.shown;
        if to.is_empty() {
            shown.only.clear();
            shown.all = Some(asset.clone());
        } else {
            let each = to.iter().map(|id| (id.clone(), asset.clone()));
            shown.only.extend(each);
        }
        shown.last = Some((asset.clone(), to.clone()));
        self.send(Outbound::to(
            audience(&to),
            ServerMsg::ImageShown {
                asset: Some(asset.clone()),
                to: Vec::new(),
            },
        ));
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::ImageShown {
                asset: Some(asset.clone()),
                to: to.clone(),
            },
        ));
        if keep {
            let files = inner.media().files;
            let title = files
                .into_iter()
                .find(|f| f.asset == asset)
                .map_or_else(|| "Картинка".to_owned(), |f| f.name);
            self.keep_handout(&mut inner, title, to, Some(asset), None)?;
        }
        Ok(())
    }

    /// Показать статью (или одну её страницу) выбранным игрокам.
    pub(super) fn show_article(
        &self,
        mut article: Article,
        page: Option<&str>,
        to: Vec<String>,
        keep: bool,
    ) -> R {
        let mut title = article.meta.title.clone();
        match page {
            // Секретную страницу мастер показывает только прямо, выбрав её.
            Some(id) => {
                let mut page = article
                    .pages
                    .iter()
                    .find(|p| p.id == id)
                    .cloned()
                    .ok_or("Такой страницы нет.")?;
                page.secret = false;
                if !page.title.is_empty() {
                    title = format!("{title} · {}", page.title);
                }
                article.body = page.body.clone();
                article.pages = vec![page];
            }
            None => article = super::wiki::for_players(article),
        }
        // Править показанное нельзя, пометка «скрыта от игроков» его выдала бы.
        article.editable = false;
        let mut inner = self.lock();
        let to = inner.players_only(to)?;
        self.send(Outbound::to(
            audience(&to),
            ServerMsg::WikiShown {
                article: Box::new(article.clone()),
            },
        ));
        if keep {
            self.keep_handout(&mut inner, title, to, None, Some(article))?;
        }
        Ok(())
    }

    /// Оставить показанное в журнале. То же самое ещё кому-то — та же запись;
    /// изменённое — новая, чтобы правка не раскрылась прежним адресатам.
    fn keep_handout(
        &self,
        inner: &mut Inner,
        title: String,
        to: Vec<String>,
        asset: Option<String>,
        article: Option<Article>,
    ) -> R {
        let article = article.map(Box::new);
        let list = &mut inner.campaign.handouts;
        let same = list
            .iter()
            .position(|h| h.title == title && h.asset == asset && h.article == article);
        let at = match same {
            Some(at) => {
                let old = &mut list[at].to;
                if to.is_empty() || old.is_empty() {
                    old.clear();
                } else {
                    let new: Vec<_> = to.into_iter().filter(|id| !old.contains(id)).collect();
                    old.extend(new);
                }
                at
            }
            None => {
                if list.len() >= MAX_HANDOUTS {
                    return Err(
                        "В журнале игроков слишком много показанного: уберите лишнее.".into(),
                    );
                }
                list.push(Handout {
                    id: new_id(),
                    title,
                    to,
                    asset,
                    article,
                });
                list.len() - 1
            }
        };
        let saved = list[at].clone();
        inner.persist(|s| s.save_handout(&saved));
        self.send_handouts(inner);
        Ok(())
    }

    fn send_handouts(&self, inner: &Inner) {
        let players = inner.players.iter().map(|p| p.stored.id.as_str());
        for viewer in players.chain([MASTER_ID]) {
            self.send(Outbound::to(
                Visibility::Only(vec![viewer.to_owned()]),
                ServerMsg::Handouts {
                    handouts: inner.handouts_for(viewer),
                },
            ));
        }
    }

    // --- сохранённые встречи ---

    fn save_encounter(&self, id: Option<String>, d: EncounterDraft) -> R {
        let name = named(&d.name, "У встречи должно быть название.")?;
        let mut group: Vec<TokenDraft> = d
            .tokens
            .into_iter()
            .filter(|t| t.character.is_none())
            .collect();
        if group.is_empty() || group.len() > MAX_GROUP {
            return Err(format!("Во встрече от 1 до {MAX_GROUP} существ."));
        }
        for t in &mut group {
            t.owner = None;
            t.hidden = true;
            // Встреча готовится целой: раны с карты в неё не переходят.
            for v in t.resources.values_mut() {
                v.current = v.max;
                v.temp = 0;
            }
        }
        let mut inner = self.lock();
        let desk = &inner.campaign;
        let id = match id {
            Some(id) if desk.encounters.iter().any(|e| e.id == id) => id,
            other => {
                if desk.encounters.len() >= MAX_ENCOUNTERS {
                    return Err(format!("Встреч в мире не больше {MAX_ENCOUNTERS}."));
                }
                inner.fresh_id(other)?
            }
        };
        let scene = d.scene.filter(|id| inner.scene(id).is_some());
        let encounter = Encounter {
            id,
            name,
            spots: d.spots && scene.is_some(),
            scene,
            tokens: group,
        };
        inner.persist(|s| s.save_encounter(&encounter));
        upsert(&mut inner.campaign.encounters, encounter, |e| &e.id);
        self.send_encounters(&inner);
        Ok(())
    }

    fn place_encounter(&self, id: &str, scene_id: &str, at: [i32; 2], ids: Vec<String>) -> R {
        let (name, group) = {
            let inner = self.lock();
            let desk = &inner.campaign;
            let e = desk
                .encounters
                .iter()
                .find(|e| e.id == id)
                .ok_or("Такой встречи нет.")?;
            let scene = &inner.scene(scene_id).ok_or("Такой сцены нет.")?.scene;
            if ids.len() != e.tokens.len() {
                return Err("Встречу изменили: откройте список заново.".into());
            }
            let mut group = e.tokens.clone();
            if !(e.spots && e.scene.as_deref() == Some(scene_id)) {
                gather(&mut group, at, &scene.grid);
            }
            // Сначала проверяем всех: встреча встаёт целиком или никак.
            for (id, t) in ids.iter().zip(&group) {
                let id = inner.fresh_id(Some(id.clone()))?;
                tokens::make_token(&inner, &*self.system, id, t.clone(), &scene.grid)?;
            }
            (e.name.clone(), group)
        };
        for (id, token) in ids.iter().zip(group) {
            self.create_token(scene_id, Some(id.clone()), token)?;
        }
        let mut inner = self.lock();
        let mut placed = std::mem::take(&mut inner.campaign.placed);
        placed.retain(|token, _| inner.token(token).is_some());
        placed.extend(ids.into_iter().map(|id| (id, name.clone())));
        inner.persist(|s| s.set_meta(META_PLACED, &serde_json::to_string(&placed)?));
        inner.campaign.placed = placed;
        Ok(())
    }

    fn send_encounters(&self, inner: &Inner) {
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::Encounters {
                encounters: inner.campaign.encounters.clone(),
            },
        ));
    }

    // --- задания ---

    fn save_quest(&self, id: Option<String>, d: QuestDraft) -> R {
        let name = named(&d.name, "У задания должно быть название.")?;
        let mut goals = d.goals;
        if goals.len() > MAX_GOALS {
            return Err(format!("В задании не больше {MAX_GOALS} целей."));
        }
        let mut seen = std::collections::HashSet::new();
        for g in &mut goals {
            g.text = g.text.trim().chars().take(MAX_GOAL).collect();
            if g.text.is_empty() {
                return Err("У цели должен быть текст.".into());
            }
            if !rustforge_core::is_simple_id(&g.id) || !seen.insert(g.id.clone()) {
                g.id = new_id();
            }
        }
        let (reward, reward_text) = self.system.quest_reward(&d.reward)?;
        let mut inner = self.lock();
        let old = id
            .as_ref()
            .and_then(|id| inner.campaign.quests.iter().find(|q| &q.id == id))
            .cloned();
        let id = match &old {
            Some(q) => q.id.clone(),
            None => {
                if inner.campaign.quests.len() >= MAX_QUESTS {
                    return Err(format!("Заданий в мире не больше {MAX_QUESTS}."));
                }
                inner.fresh_id(id)?
            }
        };
        let was = |goal: &str| {
            old.as_ref()
                .is_some_and(|q| q.goals.iter().any(|g| g.id == goal && g.open && g.done))
        };
        for g in goals.iter().filter(|g| g.open && g.done && !was(&g.id)) {
            inner.log(SessionEvent::Quest {
                quest: id.clone(),
                goal: Some(g.id.clone()),
                name: name.clone(),
                text: g.text.clone(),
            });
        }
        let quest = Quest {
            // Закрывает задание только награда; открыть снова можно правкой.
            done: d.done && old.is_some_and(|q| q.done),
            id,
            name,
            goals,
            reward,
            reward_text,
            reward_open: d.reward_open,
        };
        inner.persist(|s| s.save_quest(&quest));
        upsert(&mut inner.campaign.quests, quest, |q| &q.id);
        self.send_quests(&inner);
        Ok(())
    }

    fn finish_quest(&self, id: &str, heroes: &[String]) -> R {
        let mut inner = self.lock();
        let at = position(
            &inner.campaign.quests,
            |q| q.id == id,
            "Такого задания нет.",
        )?;
        let mut quest = inner.campaign.quests[at].clone();
        if quest.done {
            return Err("Задание уже выполнено.".into());
        }
        if !heroes.is_empty() && !quest.reward.is_null() {
            self.system
                .quest_done(self, &mut inner.world, &quest.name, &quest.reward, heroes)?;
        }
        quest.done = true;
        inner.persist(|s| s.save_quest(&quest));
        inner.log(SessionEvent::Quest {
            quest: quest.id.clone(),
            goal: None,
            name: quest.name.clone(),
            text: "выполнено".into(),
        });
        let to = match known(&quest) {
            true => Audience::Public,
            false => Audience::Master,
        };
        let body = ChatBody::Text {
            text: format!("Задание «{}» выполнено.", quest.name),
        };
        inner.campaign.quests[at] = quest;
        self.post_in(&mut inner, MASTER_ID, to, body, Vec::new());
        self.send_quests(&inner);
        Ok(())
    }

    fn send_quests(&self, inner: &Inner) {
        for (to, viewer) in [(Visibility::Master, MASTER_ID), (Visibility::Players, "")] {
            let quests = inner.quests_for(viewer);
            self.send(Outbound::to(to, ServerMsg::Quests { quests }));
        }
    }

    // --- заметки группы ---

    pub(super) fn notes_act(&self, actor: &str, msg: ClientMsg) -> R {
        let mut inner = self.lock();
        let name = inner.author(actor).name;
        let desk = &mut inner.campaign;
        let busy = desk
            .notes
            .writer
            .clone()
            .filter(|w| w.id != actor && desk.pen.elapsed() < PEN_IDLE);
        match msg {
            ClientMsg::NotesTake => {
                if let Some(w) = busy {
                    return Err(format!("Сейчас пишет {}.", w.name));
                }
                desk.notes.writer = Some(NotesWriter {
                    id: actor.into(),
                    name,
                });
                desk.writing = None;
                desk.pen = Instant::now();
            }
            ClientMsg::NotesSave { text } => {
                if desk.notes.writer.as_ref().is_none_or(|w| w.id != actor) {
                    return Err("Сначала нажмите «Писать».".into());
                }
                desk.pen = Instant::now();
                if text == desk.notes.text {
                    return Ok(());
                }
                let row = desk.writing;
                let row = inner.write_notes(row, name, text)?;
                inner.campaign.writing = Some(row);
            }
            ClientMsg::NotesRelease => {
                if desk.notes.writer.as_ref().is_none_or(|w| w.id != actor) {
                    return Ok(());
                }
                desk.notes.writer = None;
            }
            ClientMsg::NotesHistory => {
                let versions = inner.versions()?;
                self.send(Outbound::to(
                    Visibility::Only(vec![actor.into()]),
                    ServerMsg::NotesVersions { versions },
                ));
                return Ok(());
            }
            ClientMsg::NotesRestore { id } => {
                if let Some(w) = busy {
                    return Err(format!("Сейчас пишет {}.", w.name));
                }
                let mut versions = inner.versions()?;
                let at = position(&versions, |v| v.id == id, "Такой версии уже нет.")?;
                inner.write_notes(None, name, versions.swap_remove(at).text)?;
                inner.campaign.writing = None;
            }
            _ => return Ok(()),
        }
        self.send_notes(&inner);
        Ok(())
    }

    /// Участник ушёл: заметки свободны.
    pub(super) fn drop_pen(&self, id: &str) {
        let mut inner = self.lock();
        let notes = &mut inner.campaign.notes;
        if notes.writer.as_ref().is_some_and(|w| w.id == id) {
            notes.writer = None;
            self.send_notes(&inner);
        }
    }

    fn send_notes(&self, inner: &Inner) {
        let notes = inner.campaign.notes.clone();
        self.send(Outbound::to(
            Visibility::All,
            ServerMsg::PartyNotes { notes },
        ));
    }

    // --- итоги сессии ---

    fn session_seen(&self) -> i64 {
        self.lock().campaign.session.seen
    }

    fn edit_session(&self, edit: impl FnOnce(&mut Session)) {
        let mut inner = self.lock();
        edit(&mut inner.campaign.session);
        inner.save_session();
        drop(inner);
        self.send_recap();
    }

    fn send_recap(&self) {
        let recap = self.lock().recap();
        self.send(Outbound::to(Visibility::Master, ServerMsg::Recap { recap }));
    }

    fn publish_recap(&self, text: String) -> R {
        check_text(&text)?;
        if text.trim().is_empty() {
            return Err("Итоги пусты.".into());
        }
        let session = self.lock().campaign.session.clone();
        let id = session
            .article
            .unwrap_or_else(|| format!("{WORLD_PREFIX}{}", new_id()));
        let draft = WikiDraft {
            section: WikiSection::Plot,
            title: format!("Сессия {}", session.number),
            summary: String::new(),
            body: String::new(),
            visible: true,
            pages: vec![JournalPage {
                body: paragraphs(&text),
                ..JournalPage::default()
            }],
            system: Default::default(),
        };
        self.wiki_save(Some(id.clone()), draft)?;
        self.edit_session(|s| {
            s.text = Some(text);
            s.article = Some(id);
            s.left = None;
        });
        Ok(())
    }

    /// Запомнить бой и время до намерения.
    pub(super) fn before(&self) -> Before {
        let inner = self.lock();
        Before {
            combat: inner.combat.clone(),
            minutes: inner
                .campaigns
                .iter()
                .map(|c| (c.id.clone(), c.calendar.minute))
                .collect(),
        }
    }

    /// Записать для итогов, что бой кончился или прошло время кампании.
    pub(super) fn note_session(&self, before: Before) {
        let inner = self.lock();
        if let Some(c) = before.combat
            && inner.combat.as_ref().is_none_or(|now| now.id != c.id)
            && let Some(event) = inner.fought(&c)
        {
            inner.log(event);
        }
        for c in &inner.campaigns {
            let was = before.minutes.get(&c.id).copied();
            let minutes = c.calendar.minute.saturating_sub(was.unwrap_or(u32::MAX));
            if minutes > 0 {
                inner.log(SessionEvent::Time { minutes });
            }
        }
    }
}

impl Inner {
    /// Только игроки этого мира, без повторов.
    fn players_only(&self, mut to: Vec<String>) -> R<Vec<String>> {
        to.sort();
        to.dedup();
        let known = |id: &String| self.players.iter().any(|p| &p.stored.id == id);
        if !to.iter().all(known) {
            return Err("Нет такого игрока.".into());
        }
        Ok(to)
    }

    /// Картинка поверх стола глазами `viewer`.
    pub(super) fn shown_to(&self, viewer: &str) -> Option<String> {
        let shown = &self.campaign.shown;
        if viewer == MASTER_ID {
            return shown.last.as_ref().map(|(asset, _)| asset.clone());
        }
        shown.only.get(viewer).or(shown.all.as_ref()).cloned()
    }

    pub(super) fn handouts_for(&self, viewer: &str) -> Vec<Handout> {
        let all = self.campaign.handouts.iter();
        if viewer == MASTER_ID {
            return all.cloned().collect();
        }
        all.filter(|h| h.to.is_empty() || h.to.iter().any(|id| id == viewer))
            .map(|h| Handout {
                to: Vec::new(),
                ..h.clone()
            })
            .collect()
    }

    pub(super) fn encounters_for(&self, viewer: &str) -> Vec<Encounter> {
        if viewer != MASTER_ID {
            return Vec::new();
        }
        self.campaign.encounters.clone()
    }

    /// Задания: мастеру — все, игрокам — только открытая часть.
    pub(super) fn quests_for(&self, viewer: &str) -> Vec<Quest> {
        let all = self.campaign.quests.iter();
        if viewer == MASTER_ID {
            return all.cloned().collect();
        }
        all.filter(|q| known(q))
            .map(|q| Quest {
                goals: q.goals.iter().filter(|g| g.open).cloned().collect(),
                reward: serde_json::Value::Null,
                reward_text: match q.reward_open {
                    true => q.reward_text.clone(),
                    false => String::new(),
                },
                ..q.clone()
            })
            .collect()
    }

    pub(super) fn party_notes(&self) -> PartyNotes {
        self.campaign.notes.clone()
    }

    /// Записать текст заметок: новой версией или поверх начатой.
    fn write_notes(&mut self, row: Option<u32>, by: String, text: String) -> R<u32> {
        if text.chars().count() > MAX_NOTES {
            return Err(format!("Заметки длиннее {MAX_NOTES} символов."));
        }
        let version = NotesVersion {
            id: row.unwrap_or(self.campaign.last_version + 1),
            text,
            by,
            at: now_ms(),
        };
        self.store.save_notes(&version, KEEP_NOTES).map_err(|e| {
            tracing::error!("не удалось сохранить заметки: {e:#}");
            "Не удалось сохранить заметки.".to_owned()
        })?;
        let desk = &mut self.campaign;
        desk.last_version = version.id;
        desk.notes.text = version.text;
        desk.notes.by = version.by;
        desk.notes.at = version.at;
        Ok(version.id)
    }

    fn versions(&self) -> R<Vec<NotesVersion>> {
        self.store.notes_versions(KEEP_NOTES).map_err(|e| {
            tracing::error!("не удалось прочитать заметки: {e:#}");
            "Не удалось прочитать прежние версии.".to_owned()
        })
    }

    fn log(&self, event: SessionEvent) {
        self.persist(|s| s.log_session(now_ms(), &event));
    }

    fn save_session(&self) {
        let session = &self.campaign.session;
        self.persist(|s| s.set_meta(META_SESSION, &serde_json::to_string(session)?));
    }

    /// Мастер за столом. После долгого перерыва начинается новая сессия.
    pub(super) fn touch_session(&mut self, now: i64) {
        let s = &self.campaign.session;
        if s.number > 0 && now - s.seen < SEEN_STEP {
            return;
        }
        if now - s.seen >= SESSION_BREAK {
            let old = s.clone();
            let played = old.text.is_some()
                || self
                    .store
                    .session_events(old.since)
                    .is_ok_and(|e| !e.is_empty());
            let published = old.article.is_some();
            self.campaign.session = Session {
                number: old.number.max(1) + u32::from(published),
                since: now,
                left: match () {
                    () if published || old.number == 0 => None,
                    () if played => Some((old.since, old.text)),
                    // Мастер только заглянул: ждёт итогов та, что была раньше.
                    () => old.left,
                },
                ..Session::default()
            };
        }
        self.campaign.session.seen = now;
        self.save_session();
    }

    fn recap(&self) -> SessionRecap {
        let s = &self.campaign.session;
        SessionRecap {
            number: s.number,
            since: s.since,
            edited: s.text.is_some(),
            text: s.text.clone().unwrap_or_else(|| {
                let events = self.store.session_events(s.since).unwrap_or_else(|e| {
                    tracing::error!("не удалось прочитать события сессии: {e:#}");
                    Vec::new()
                });
                compose(&events, &self.campaign.quests)
            }),
            article: s.article.clone(),
            unpublished: s.left.as_ref().map(|(since, _)| *since),
        }
    }

    /// Итог закончившегося боя; начатый по ошибке в летопись не идёт.
    fn fought(&self, c: &CombatState) -> Option<SessionEvent> {
        let ours = |t: &Token| {
            t.character.is_some()
                || t.owner.is_some()
                || t.disposition == Some(Disposition::Friendly)
        };
        let here = c.order.iter().filter_map(|x| self.token(&x.token));
        let (party, foes): (Vec<&Token>, Vec<&Token>) = here.partition(|t| ours(t));
        let down = |t: &&Token| self.system.is_down(t);
        let gone = c
            .archived_foes
            .keys()
            .filter(|id| self.token(id).is_none())
            .count();
        let end = if foes.len() + gone > 0 && foes.iter().all(down) {
            FightEnd::Won
        } else if !party.is_empty() && party.iter().all(down) {
            FightEnd::Lost
        } else {
            FightEnd::Stopped
        };
        let hurt = gone > 0 || party.iter().chain(&foes).any(down);
        if c.round <= 1 && !hurt {
            return None;
        }
        let mut names: Vec<&str> = Vec::new();
        let tokens = c.order.iter().map(|x| &x.token);
        for id in tokens.chain(c.archived_foes.keys()) {
            if let Some(name) = self.campaign.placed.get(id)
                && !names.contains(&name.as_str())
            {
                names.push(name);
            }
        }
        let name = match names.is_empty() {
            false => names.join(" и "),
            true => self.scene(&c.scene_id)?.scene.name.clone(),
        };
        Some(SessionEvent::Fight {
            name,
            rounds: c.round,
            end,
        })
    }
}

/// Знают ли игроки о задании.
fn known(q: &Quest) -> bool {
    q.reward_open || q.goals.iter().any(|g| g.open)
}

/// Черновик итогов: по строке на то, что было.
fn compose(events: &[SessionEvent], quests: &[Quest]) -> String {
    let mut fights: Vec<String> = Vec::new();
    let mut xp: Vec<(&str, u32)> = Vec::new();
    let mut loot: Vec<(&str, u32, bool)> = Vec::new();
    let mut levels: Vec<(&str, u8)> = Vec::new();
    let mut deeds: Vec<(&str, &str, Vec<&str>)> = Vec::new();
    let mut minutes = 0u32;
    for event in events {
        match event {
            SessionEvent::Fight { name, rounds, end } => {
                let end = match end {
                    FightEnd::Won => "победа",
                    FightEnd::Lost => "поражение",
                    FightEnd::Stopped => "прерван",
                };
                let n = plural(*rounds, ["раунд", "раунда", "раундов"]);
                fights.push(format!("{name} ({end}, {rounds} {n})"));
            }
            SessionEvent::Xp { hero, amount } => match xp.iter_mut().find(|x| x.0 == hero) {
                Some(x) => x.1 = x.1.saturating_add(*amount),
                None => xp.push((hero, *amount)),
            },
            SessionEvent::Loot { name, count, coin } => {
                match loot.iter_mut().find(|x| x.0 == name && x.2 == *coin) {
                    Some(x) => x.1 = x.1.saturating_add(*count),
                    None => loot.push((name, *count, *coin)),
                }
            }
            SessionEvent::Level { hero, level } => match levels.iter_mut().find(|x| x.0 == hero) {
                Some(x) => x.1 = x.1.max(*level),
                None => levels.push((hero, *level)),
            },
            SessionEvent::Quest {
                quest,
                goal,
                name,
                text,
            } => {
                // Снова закрытое или отменённое мастером в итоги не идёт.
                if let Some(q) = quests.iter().find(|q| &q.id == quest) {
                    let stands = match goal {
                        Some(id) => q.goals.iter().any(|g| &g.id == id && g.open && g.done),
                        None => q.done && known(q),
                    };
                    if !stands {
                        continue;
                    }
                }
                let at = match deeds.iter().position(|x| x.0 == quest) {
                    Some(at) => at,
                    None => {
                        deeds.push((quest, name, Vec::new()));
                        deeds.len() - 1
                    }
                };
                if !deeds[at].2.contains(&text.as_str()) {
                    deeds[at].2.push(text);
                }
            }
            SessionEvent::Time { minutes: m } => minutes = minutes.saturating_add(*m),
        }
    }
    let mut lines = Vec::new();
    if !fights.is_empty() {
        lines.push(format!("Бои: {}.", fights.join(", ")));
    }
    if !xp.is_empty() {
        let total: u32 = xp.iter().map(|x| x.1).sum();
        let each = xp[0].1;
        let how = if xp.len() == 1 {
            String::new()
        } else if xp.iter().all(|x| x.1 == each) {
            format!(", по {each} каждому")
        } else {
            let parts: Vec<_> = xp.iter().map(|(h, n)| format!("{h} — {n}")).collect();
            format!(" ({})", parts.join(", "))
        };
        lines.push(format!("Опыт: {total}{how}."));
    }
    if !loot.is_empty() {
        // Вещи — вперёд, монеты — в конце.
        loot.sort_by_key(|x| x.2);
        let parts: Vec<_> = loot
            .iter()
            .map(|(name, n, coin)| match (coin, n) {
                (true, n) => format!("{n} {name}"),
                (false, 1) => (*name).to_owned(),
                (false, n) => format!("{name} ×{n}"),
            })
            .collect();
        lines.push(format!("Добыча: {}.", parts.join(", ")));
    }
    if !levels.is_empty() {
        let parts: Vec<_> = levels.iter().map(|(h, n)| format!("{h} — {n}-й")).collect();
        lines.push(format!("Уровни: {}.", parts.join(", ")));
    }
    if !deeds.is_empty() {
        let parts: Vec<_> = deeds
            .iter()
            .map(|(_, name, texts)| format!("«{name}» — {}", texts.join(", ")))
            .collect();
        lines.push(format!("Задания: {}.", parts.join("; ")));
    }
    if minutes > 0 {
        let (days, hours, rest) = (minutes / 1440, minutes / 60 % 24, minutes % 60);
        let parts: Vec<_> = [
            (days, ["день", "дня", "дней"]),
            (hours, ["час", "часа", "часов"]),
            (rest, ["минута", "минуты", "минут"]),
        ]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, words)| format!("{n} {}", plural(n, words)))
        .collect();
        lines.push(format!("Прошло времени: {}.", parts.join(" ")));
    }
    lines.join("\n")
}

/// Строки итогов — абзацами статьи; списки, таблицы и заголовки не трогаем.
fn paragraphs(text: &str) -> String {
    let marked = |line: &str| line.trim_start().starts_with(['-', '*', '|', '#', '>']);
    let mut body = String::new();
    let mut before = "";
    for line in text.lines() {
        if !before.trim().is_empty() && !line.trim().is_empty() && !(marked(before) && marked(line))
        {
            body.push('\n');
        }
        body.push_str(line);
        body.push('\n');
        before = line;
    }
    body.trim_end().to_owned()
}

fn plural(n: u32, [one, few, many]: [&'static str; 3]) -> &'static str {
    match (n % 100, n % 10) {
        (11..=14, _) => many,
        (_, 1) => one,
        (_, 2..=4) => few,
        _ => many,
    }
}

/// Сдвинуть группу так, чтобы её середина встала на `at`, не выходя за карту.
fn gather(group: &mut [TokenDraft], at: [i32; 2], grid: &rustforge_protocol::Grid) {
    let size = |t: &TokenDraft| i32::from(t.size);
    let shift = |low: i32, high: i32, far: i32, at: i32, cells: u32| {
        let by = at - (low + (high - low) / 2);
        by.min(cells as i32 - far).max(-low)
    };
    let col = |f: fn(i32, i32) -> i32| group.iter().map(|t| t.col).reduce(f).unwrap_or(0);
    let row = |f: fn(i32, i32) -> i32| group.iter().map(|t| t.row).reduce(f).unwrap_or(0);
    let right = group.iter().map(|t| t.col + size(t)).max().unwrap_or(0);
    let below = group.iter().map(|t| t.row + size(t)).max().unwrap_or(0);
    let by = [
        shift(col(i32::min), col(i32::max), right, at[0], grid.cols),
        shift(row(i32::min), row(i32::max), below, at[1], grid.rows),
    ];
    for t in group {
        t.col += by[0];
        t.row += by[1];
    }
}

/// Кому из игроков (пусто — всем).
fn audience(to: &[String]) -> Visibility {
    match to.is_empty() {
        true => Visibility::Players,
        false => Visibility::Only(to.to_vec()),
    }
}

fn check_text(text: &str) -> R {
    if text.chars().count() > MAX_NOTES {
        return Err(format!("Итоги длиннее {MAX_NOTES} символов."));
    }
    Ok(())
}

fn named(name: &str, empty: &str) -> R<String> {
    let name: String = name.trim().chars().take(MAX_NAME).collect();
    match name.is_empty() {
        true => Err(empty.into()),
        false => Ok(name),
    }
}

fn position<T>(list: &[T], is: impl FnMut(&T) -> bool, missing: &str) -> R<usize> {
    list.iter().position(is).ok_or_else(|| missing.to_owned())
}

fn upsert<T>(list: &mut Vec<T>, item: T, id: impl Fn(&T) -> &String) {
    match list.iter().position(|x| id(x) == id(&item)) {
        Some(at) => list[at] = item,
        None => list.push(item),
    }
}
