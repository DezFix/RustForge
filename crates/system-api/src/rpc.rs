//! Вызов полной игровой системы в WASM (ABI v2).
//!
//! Ядро передаёт модулю снимок мира ([`WorldData`]) и вызов ([`RpcCall`]).
//! Модуль выполняет тот же код [`GameSystem`](crate::GameSystem), что и
//! встроенная система, и возвращает мир после вызова, записи в хранилище
//! ([`StoreOp`]) и события для рассылки. Сохраняет и рассылает их ядро.

use std::collections::BTreeMap;

use rustforge_protocol::{
    ActorRecord, Campaign, ChatEntry, ItemRecord, Scene, SceneObject, Token, TokenTemplate,
    combat::HpChange,
    progress::{RestKind, RestTarget},
    vision::{Light, Wall},
    wiki::{Article, WikiDraft},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Changes, CombatState, Outbound};

/// Версия ABI полной системы (`rf_abi_version`).
pub const ABI_VERSION: u32 = 2;

/// Ключи настроек мира, которые принадлежат ядру: система их не читает
/// и не пишет (кроме активной сцены и боя, которые пишет общий `commit`).
pub const CORE_META: [&str; 7] = [
    "name",
    "system_id",
    "system_title",
    "system_version",
    crate::META_SESSION,
    crate::META_PLACED,
    crate::META_SPLIT,
];

/// Сцена в снимке: то, что читают правила.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneSnap {
    pub scene: Scene,
    #[serde(default)]
    pub tokens: Vec<Token>,
    #[serde(default)]
    pub objects: Vec<SceneObject>,
    #[serde(default)]
    pub walls: Vec<Wall>,
    #[serde(default)]
    pub lights: Vec<Light>,
    /// Заметки мастера (у D&D — правила ловушек).
    #[serde(default)]
    pub notes: Vec<rustforge_protocol::Note>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PlayerSnap {
    pub id: String,
    pub name: String,
    pub color: String,
}

/// Статья мира в хранилище.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArticleSnap {
    pub id: String,
    pub draft: WikiDraft,
}

/// Что система может прочитать из хранилища мира.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StoreSnap {
    #[serde(default)]
    pub meta: BTreeMap<String, String>,
    #[serde(default)]
    pub recipes: Vec<Value>,
    #[serde(default)]
    pub articles: Vec<ArticleSnap>,
    /// Имена файлов медиатеки (проверка картинок).
    #[serde(default)]
    pub assets: Vec<String>,
}

/// Снимок мира для вызова модуля и мир после вызова.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WorldData {
    pub world_name: String,
    pub campaigns: Vec<Campaign>,
    pub scenes: Vec<SceneSnap>,
    pub active: String,
    pub split: BTreeMap<String, String>,
    pub templates: Vec<TokenTemplate>,
    pub characters: Vec<ActorRecord>,
    pub items: Vec<ItemRecord>,
    /// Состояние системы в памяти мира (JSON системы).
    pub system_state: Value,
    pub combat: Option<CombatState>,
    pub players: Vec<PlayerSnap>,
    pub chat: Vec<ChatEntry>,
    pub next_chat: u32,
    /// Игра на паузе.
    pub paused: bool,
    /// Состояние генератора случайных чисел мира.
    pub rng: u64,
    /// Текущее время, мс.
    pub now: i64,
    /// Зерно для новых id.
    pub ids: u64,
    pub store: StoreSnap,
    /// Какие токены и объекты видят игроки на своих сценах.
    pub seen_tokens: Vec<String>,
    pub seen_objects: Vec<String>,
}

/// Запись в хранилище, сделанная системой.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum StoreOp {
    SetMeta {
        key: String,
        value: String,
    },
    SaveCharacter {
        id: String,
        value: Value,
    },
    DeleteCharacter {
        id: String,
    },
    SaveArticle {
        article: ArticleSnap,
    },
    SaveItem {
        item: Box<ItemRecord>,
    },
    SaveRecipe {
        id: String,
        value: Value,
    },
    DeleteRecipe {
        id: String,
    },
    SaveToken {
        scene: String,
        token: Box<Token>,
    },
    /// Убрать токен (призванное существо отпустили).
    DeleteToken {
        id: String,
    },
    SaveObject {
        scene: String,
        object: Box<SceneObject>,
    },
    SaveNote {
        scene: String,
        note: Box<rustforge_protocol::Note>,
    },
    SaveWall {
        scene: String,
        wall: Box<rustforge_protocol::vision::Wall>,
    },
    DeleteWall {
        id: String,
    },
    SaveScene {
        scene: Box<Scene>,
    },
    SaveCampaign {
        campaign: Box<Campaign>,
    },
    AppendChat {
        entry: Box<ChatEntry>,
    },
    UpdateChat {
        entry: Box<ChatEntry>,
    },
    /// Событие сессии для итогов мастера.
    LogSession {
        at: i64,
        event: rustforge_protocol::campaign::SessionEvent,
    },
}

/// [`Changes`] в виде, пригодном для JSON.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChangesData {
    pub walls: Vec<(usize, usize, rustforge_protocol::vision::Wall)>,
    pub added_walls: Vec<(usize, rustforge_protocol::vision::Wall)>,
    pub removed_walls: Vec<(usize, String)>,
    pub removed_tokens: Vec<(usize, String)>,
    pub objects: Vec<(usize, SceneObject)>,
    pub tokens: Vec<(usize, usize, Token)>,
    pub heroes: Vec<(usize, ActorRecord)>,
    pub scene: Option<(usize, Scene)>,
    pub campaign: Option<(usize, Campaign)>,
    pub active: Option<String>,
    pub combat: Option<CombatState>,
    #[serde(default)]
    pub meta: Vec<(String, String)>,
}

impl From<Changes> for ChangesData {
    fn from(c: Changes) -> Self {
        let mut tokens: Vec<_> = c
            .tokens
            .into_iter()
            .map(|((s, t), token)| (s, t, token))
            .collect();
        tokens.sort_by_key(|(s, t, _)| (*s, *t));
        let mut heroes: Vec<_> = c.heroes.into_iter().collect();
        heroes.sort_by_key(|(i, _)| *i);
        Self {
            tokens,
            walls: c
                .walls
                .into_iter()
                .map(|((s, i), wall)| (s, i, wall))
                .collect(),
            added_walls: c.added_walls,
            removed_walls: c.removed_walls,
            removed_tokens: c.removed_tokens,
            meta: c.meta,
            objects: c.objects,
            heroes,
            scene: c.scene,
            campaign: c.campaign,
            active: c.active,
            combat: c.combat,
        }
    }
}

impl From<ChangesData> for Changes {
    fn from(c: ChangesData) -> Self {
        Self {
            tokens: c
                .tokens
                .into_iter()
                .map(|(s, t, token)| ((s, t), token))
                .collect(),
            walls: c
                .walls
                .into_iter()
                .map(|(s, i, wall)| ((s, i), wall))
                .collect(),
            added_walls: c.added_walls,
            removed_walls: c.removed_walls,
            removed_tokens: c.removed_tokens,
            meta: c.meta,
            objects: c.objects,
            heroes: c.heroes.into_iter().collect(),
            scene: c.scene,
            campaign: c.campaign,
            active: c.active,
            combat: c.combat,
        }
    }
}

/// Вызов метода системы.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "call", rename_all = "snake_case")]
pub enum RpcCall {
    /// id, название и версия системы.
    Info,
    Prepare,
    Act {
        actor: String,
        msg: Value,
    },
    EndCombat,
    QuestReward {
        reward: serde_json::Value,
    },
    QuestDone {
        title: String,
        reward: serde_json::Value,
        heroes: Vec<String>,
    },
    ZoneRule {
        rule: Value,
    },
    ZoneFires {
        scene: String,
        token: String,
        title: String,
        rule: Value,
    },
    Leaving {
        token: String,
    },
    Arrived {
        token: String,
        from: [i32; 2],
        far: bool,
    },
    NewRound {
        scene: String,
        round: u32,
    },
    TurnEnding {
        ended: String,
    },
    TurnChanged {
        ended: Option<String>,
        started: Option<String>,
    },
    TrapFires {
        note: Box<rustforge_protocol::Note>,
        token: Box<Token>,
    },
    EmptyContainer,
    TrapSprung {
        scene: String,
        note: String,
        token: String,
    },
    TokenMoved {
        scene: String,
        token: String,
        path: Vec<[i32; 2]>,
    },
    ChangeHp {
        token: String,
        change: HpChange,
    },
    Elevate {
        actor: String,
        token: String,
        feet: u16,
        flying: bool,
    },
    TokenEdited {
        before: Box<Token>,
    },
    InitiativeFormula {
        token: Box<Token>,
    },
    IsCondition {
        id: String,
    },
    Speed {
        token: Box<Token>,
    },
    TurnResources {
        token: Box<Token>,
    },
    Resources,
    IsDown {
        token: Box<Token>,
    },
    CanAct {
        token: Box<Token>,
    },
    CardButtons {
        body: Box<rustforge_protocol::ChatBody>,
    },
    ChatButton {
        actor: String,
        entry: Box<ChatEntry>,
        button: String,
        tokens: Vec<String>,
    },
    AnswerPrompt {
        actor: String,
        option: String,
    },
    HeroCard {
        hero: Box<ActorRecord>,
    },
    CharactersFor {
        viewer: String,
    },
    ViewFor {
        viewer: String,
    },
    MaskToken {
        token: Box<Token>,
    },
    /// Новый токен собран: система дополняет его своими данными.
    NewToken {
        token: Box<Token>,
    },
    MaskObject {
        object: Box<SceneObject>,
    },
    /// Объект глазами игрока, который стоит рядом.
    ObjectUpClose {
        object: Box<SceneObject>,
        tokens: Vec<Token>,
        grid: rustforge_protocol::Grid,
    },
    CheckToken {
        token: Box<Token>,
    },
    ArticleInEconomy {
        id: String,
    },
    /// Статьи системы с фильтрами поиска.
    Articles,
    Facets {
        article: Box<Article>,
    },
    WorldArticle {
        items: Vec<ItemRecord>,
        id: String,
        draft: WikiDraft,
    },
    CleanArticle {
        id: String,
        draft: WikiDraft,
    },
    DefeatedFoe {
        combat: Box<CombatState>,
        token: Box<Token>,
    },
    PlanRest {
        campaign: Box<Campaign>,
        kind: RestKind,
        heroes: Vec<RestTarget>,
    },
    FinishRest {
        campaign: Box<Campaign>,
        kind: RestKind,
        heroes: Vec<RestTarget>,
        edits: Box<ChangesData>,
        /// Записи летописи, уже собранные ядром в этой транзакции.
        records: Vec<ChatEntry>,
    },
}

impl RpcCall {
    /// Меняет ли вызов мир (тогда модуль возвращает мир после вызова).
    pub fn changes_world(&self) -> bool {
        matches!(
            self,
            Self::Prepare
                | Self::Act { .. }
                | Self::EndCombat
                | Self::NewRound { .. }
                | Self::TurnEnding { .. }
                | Self::TurnChanged { .. }
                | Self::TrapSprung { .. }
                | Self::ZoneFires { .. }
                | Self::QuestDone { .. }
                | Self::Leaving { .. }
                | Self::Arrived { .. }
                | Self::TokenMoved { .. }
                | Self::ChangeHp { .. }
                | Self::Elevate { .. }
                | Self::TokenEdited { .. }
                | Self::ChatButton { .. }
                | Self::AnswerPrompt { .. }
                | Self::FinishRest { .. }
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcRequest {
    pub call: RpcCall,
    #[serde(default)]
    pub world: Option<Box<WorldData>>,
}

/// Ответ модуля.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RpcReply {
    /// Результат метода (JSON) или отказ с причиной.
    pub ok: Option<Value>,
    pub err: Option<String>,
    pub world: Option<Box<WorldData>>,
    pub ops: Vec<StoreOp>,
    pub outbound: Vec<Outbound>,
    pub send_combat: bool,
    pub send_library: bool,
    /// Сцену, где нужно начать бой после вызова (атака героя по НПЦ).
    pub start_combat: Option<(String, Option<crate::CombatWait>)>,
}

/// id, название и версия системы.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SystemInfo {
    pub id: String,
    pub title: String,
    pub version: String,
}

/// Статья системы и её фильтры поиска.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FacetedArticle {
    pub article: Article,
    pub filters: rustforge_wiki::Filters,
}

/// Ответ `finish_rest`: кампания, изменения и все записи летописи после отдыха.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestDone {
    pub campaign: Campaign,
    pub edits: ChangesData,
    pub records: Vec<ChatEntry>,
}

#[cfg(not(target_arch = "wasm32"))]
mod host {
    use super::*;
    use crate::World;

    impl WorldData {
        /// Снимок мира для модуля. `full` — со всем, что нужно намерениям
        /// (хранилище, видимость); без него — только данные для чтения правил.
        pub fn capture(world: &World, full: bool) -> anyhow::Result<Self> {
            let state = world
                .system_state
                .downcast_ref::<Value>()
                .cloned()
                .unwrap_or(Value::Null);
            let store = if full {
                StoreSnap {
                    meta: world
                        .store
                        .metas()?
                        .into_iter()
                        .filter(|(k, _)| !CORE_META.contains(&k.as_str()))
                        .collect(),
                    recipes: world.store.recipes()?,
                    articles: world
                        .store
                        .articles()?
                        .into_iter()
                        .map(|a| ArticleSnap {
                            id: a.id,
                            draft: a.draft,
                        })
                        .collect(),
                    assets: world.store.asset_names()?,
                }
            } else {
                StoreSnap::default()
            };
            let (seen_tokens, seen_objects) = if full {
                (
                    world
                        .watched_scenes()
                        .flat_map(|sd| &sd.tokens)
                        .filter(|t| world.player_sees(&t.id))
                        .map(|t| t.id.clone())
                        .collect(),
                    world
                        .watched_scenes()
                        .flat_map(|sd| &sd.objects)
                        .filter(|o| world.player_sees_object(o))
                        .map(|o| o.id.clone())
                        .collect(),
                )
            } else {
                (Vec::new(), Vec::new())
            };
            Ok(Self {
                world_name: world.world_name.clone(),
                campaigns: world.campaigns.clone(),
                scenes: world
                    .scenes
                    .iter()
                    .map(|s| SceneSnap {
                        scene: s.scene.clone(),
                        tokens: s.tokens.clone(),
                        objects: s.objects.clone(),
                        walls: s.walls.clone(),
                        lights: s.lights.clone(),
                        notes: s.notes.clone(),
                    })
                    .collect(),
                active: world.active.clone(),
                split: world.split.clone(),
                templates: world.templates.clone(),
                characters: world.characters.clone(),
                items: world.items.clone(),
                system_state: state,
                combat: world.combat.clone(),
                players: world
                    .players
                    .iter()
                    .map(|p| PlayerSnap {
                        id: p.stored.id.clone(),
                        name: p.stored.name.clone(),
                        color: p.stored.color.clone(),
                    })
                    .collect(),
                chat: world.chat.iter().cloned().collect(),
                next_chat: world.next_chat,
                paused: world.paused,
                rng: world.rng.get_seed(),
                now: crate::now_ms(),
                ids: fastrand::u64(..),
                store,
                seen_tokens,
                seen_objects,
            })
        }

        /// Перенести в мир то, что модуль вернул после вызова.
        pub fn apply(self, world: &mut World) {
            world.campaigns = self.campaigns;
            for snap in self.scenes {
                if let Some(sd) = world.scene_mut(&snap.scene.id) {
                    sd.scene = snap.scene;
                    sd.tokens = snap.tokens;
                    sd.objects = snap.objects;
                    sd.walls = snap.walls;
                    sd.lights = snap.lights;
                    sd.notes = snap.notes;
                }
            }
            if self.active != world.active && world.scene(&self.active).is_some() {
                world.active = self.active;
                world.split.clear();
            }
            world.templates = self.templates;
            world.characters = self.characters;
            world.items = self.items;
            world.system_state = Box::new(self.system_state);
            world.combat = self.combat;
            world.chat = self.chat.into();
            world.next_chat = self.next_chat;
            world.rng.seed(self.rng);
        }
    }

    impl StoreOp {
        /// Записать в хранилище ядра. Ключи ядра система не меняет.
        pub fn replay(&self, store: &crate::Store) -> anyhow::Result<()> {
            match self {
                Self::SetMeta { key, value } => {
                    anyhow::ensure!(
                        !CORE_META.contains(&key.as_str()),
                        "система не может менять настройку ядра «{key}»"
                    );
                    store.set_meta(key, value)
                }
                Self::SaveCharacter { id, value } => store.save_character(id, value),
                Self::DeleteCharacter { id } => store.delete_character(id),
                Self::SaveArticle { article } => {
                    store.save_article(&rustforge_storage::WorldArticle {
                        id: article.id.clone(),
                        draft: article.draft.clone(),
                    })
                }
                Self::SaveItem { item } => store.save_item(item),
                Self::SaveRecipe { id, value } => store.save_recipe(id, value),
                Self::DeleteRecipe { id } => store.delete_recipe(id),
                Self::SaveToken { scene, token } => store.save_token(scene, token),
                Self::DeleteToken { id } => store.delete_token(id),
                Self::SaveObject { scene, object } => store.save_object(scene, object),
                Self::SaveNote { scene, note } => store.save_note(scene, note),
                Self::SaveWall { scene, wall } => store.save_wall(scene, wall),
                Self::DeleteWall { id } => store.delete_wall(id),
                Self::SaveScene { scene } => store.save_scene(scene),
                Self::SaveCampaign { campaign } => store.save_campaign(campaign),
                Self::AppendChat { entry } => store.append_chat(entry),
                Self::UpdateChat { entry } => store.update_chat(entry),
                Self::LogSession { at, event } => store.log_session(*at, event),
            }
        }
    }
}
