//! Заглушка для мира, чья система не установлена или несовместима.
//!
//! Мир открывается только для чтения: данные системы лежат в записях как
//! есть и не меняются, а любое намерение системы отклоняется с причиной.

use rustforge_protocol::{
    ActorRecord, Campaign, ChatEntry, HeroSummary, ItemRecord, SceneObject, SystemData, Token,
    combat::HpChange,
    progress::{DefeatedFoe, RestKind, RestTarget},
    wiki::{Article, WikiDraft},
};
use rustforge_system_api::{Changes, CombatState, GameSystem, HeroCard, Host, R, World};

pub struct MissingSystem {
    id: String,
    title: String,
    version: String,
    reason: String,
}

impl MissingSystem {
    pub fn new(id: &str, title: &str, version: &str, reason: &str) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            version: version.into(),
            reason: reason.into(),
        }
    }

    fn refuse<T>(&self) -> R<T> {
        Err(self.reason.clone())
    }
}

fn no_facets(_: &Article) -> rustforge_wiki::Filters {
    rustforge_wiki::Filters::default()
}

impl GameSystem for MissingSystem {
    fn id(&self) -> &str {
        &self.id
    }

    fn title(&self) -> &str {
        &self.title
    }

    fn version(&self) -> &str {
        &self.version
    }

    fn prepare(&self, _world: &mut World) -> anyhow::Result<()> {
        Ok(())
    }

    fn act(&self, _host: &dyn Host, _actor: &str, _msg: serde_json::Value) -> R {
        self.refuse()
    }

    fn end_combat(&self, _host: &dyn Host, _world: &mut World) -> R {
        Ok(())
    }

    fn new_round(&self, _host: &dyn Host, _world: &mut World, _scene: &str, _round: u32) -> R {
        Ok(())
    }

    fn change_hp(&self, _host: &dyn Host, _world: &mut World, _token: &str, _c: HpChange) -> R {
        self.refuse()
    }

    fn initiative_formula(&self, _world: &World, _token: &Token) -> String {
        "1d20".into()
    }

    fn is_condition(&self, _id: &str) -> bool {
        false
    }

    fn speed(&self, _world: &World, _token: &Token) -> u16 {
        30
    }

    fn hero_card(&self, hero: &ActorRecord) -> HeroCard {
        HeroCard {
            summary: HeroSummary {
                id: hero.id.clone(),
                name: hero.name.clone(),
                color: "#888888".into(),
                portrait: None,
                line: String::new(),
                level: 0,
                owner: hero.owner.clone(),
                draft: false,
                approved: true,
                folder: None,
                look: None,
                aura: 0,
            },
            darkvision: 0,
            pierces_darkness: 0,
            sure_footed: false,
            resources: Default::default(),
            health: None,
            death_save: false,
        }
    }

    fn characters_for(&self, world: &World, viewer: &str) -> Vec<ActorRecord> {
        world
            .characters
            .iter()
            .filter(|c| {
                viewer == rustforge_protocol::MASTER_ID || c.owner.as_deref() == Some(viewer)
            })
            .cloned()
            .collect()
    }

    fn view_for(&self, _world: &World, _viewer: &str) -> SystemData {
        SystemData::default()
    }

    fn mask_token(&self, _token: &mut Token) {}

    fn mask_object(&self, _object: &mut SceneObject) -> bool {
        true
    }

    fn check_token(&self, _token: &Token) -> R {
        self.refuse()
    }

    fn article_in_economy(&self, _world: &World, _id: &str) -> bool {
        true
    }

    fn articles(&self) -> Vec<Article> {
        Vec::new()
    }

    fn search_facets(&self) -> rustforge_wiki::Facets {
        std::sync::Arc::new(no_facets)
    }

    fn world_article(&self, _items: &[ItemRecord], id: &str, draft: &WikiDraft) -> Article {
        rustforge_wiki::world_article(id, draft)
    }

    fn clean_article(&self, _w: &World, _id: &str, _d: &mut WikiDraft) -> R<Option<ItemRecord>> {
        self.refuse()
    }

    fn defeated_foe(&self, _combat: &CombatState, _token: &Token) -> Option<DefeatedFoe> {
        None
    }

    fn plan_rest(&self, _w: &World, _c: &Campaign, _k: RestKind, _h: &[RestTarget]) -> R<u32> {
        self.refuse()
    }

    fn finish_rest(
        &self,
        _world: &mut World,
        _campaign: &mut Campaign,
        _kind: RestKind,
        _heroes: &[RestTarget],
        _edits: &mut Changes,
        _records: &mut Vec<ChatEntry>,
    ) -> R {
        self.refuse()
    }
}
