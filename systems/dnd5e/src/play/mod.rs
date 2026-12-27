//! Обработчики намерений D&D: бой, герои, инвентарь, экономика, награды и отдых.
//!
//! Код работает с миром ядра через [`Host`]: берёт мир под замок, меняет его
//! через [`Changes`] и рассылает события.

pub(crate) mod battle;
mod economy;
mod forms;
mod heroes;
mod inventory;
mod locks;
mod own;
mod progress;
mod requests;
mod stash;
mod summons;
mod traps;
mod triggers;
pub(crate) use progress::quest_reward;
pub(crate) use triggers::zone_rule;

pub(crate) use battle::BattleChanges;
pub(crate) use battle::flight::move_speed;
pub(crate) use battle::{STANDARD, cunning, turn};
pub(crate) use economy::{
    EconomyWorld, META_ECONOMY, chest_up_close, merchant_shop, open_placed_merchants,
};
pub(crate) use heroes::HeroWorld;
pub(crate) use inventory::InventoryWorld;
pub(crate) use own::{META_OWN, own_for};
pub(crate) use progress::{META_LEVEL_AFTER_REST, META_SPELL_OPPORTUNITY};
pub(crate) use progress::{
    check_rest_clock, defeated_foe, remember_long_rest, rest_minutes, rest_targets, stage_rest,
};
pub(crate) use rustforge_system_api::grid::{cell_center, extent, segs};
pub(crate) use rustforge_system_api::{
    Changes, CombatState, Outbound, Visibility, World, character_vis, entry, new_id, now_ms,
};
pub(crate) use stash::{META_HOUSE, META_STASH};
pub(crate) use traps::trap_fires;

use crate::economy::{Chest, Recipe, Shop};
use crate::sheet::Character;
use rustforge_protocol::{
    ActorRecord, Audience, ChatBody, ChatEntry, HeroSummary, SceneObject, Token, combat::TokenHp,
};
use rustforge_system_api::{HeroCard, Host, R, WorldGuard};

/// Герои мира глазами D&D. Весь код системы читает и пишет героев только
/// здесь: когда ядро начнёт хранить записи как JSON, разбор и запись
/// поменяются в одном месте.
pub(crate) trait Heroes {
    /// Герой по номеру в списке мира.
    fn hero(&self, index: usize) -> Character;
    /// Номер героя по id.
    fn hero_index(&self, id: &str) -> Option<usize>;
    /// Герой по id.
    fn hero_by_id(&self, id: &str) -> Option<Character> {
        self.hero_index(id).map(|i| self.hero(i))
    }
    /// Герой, связанный с токеном.
    fn hero_on(&self, token: &rustforge_protocol::Token) -> Option<Character> {
        token
            .character
            .as_deref()
            .and_then(|id| self.hero_by_id(id))
    }
    /// Все герои мира.
    fn all_heroes(&self) -> Vec<Character>;
    /// Заменить героя (только в памяти; сохраняет вызывающий).
    fn set_hero(&mut self, index: usize, hero: Character);
    /// Изменить героя и вернуть его новую копию.
    fn edit_hero(&mut self, index: usize, f: impl FnOnce(&mut Character)) -> Character {
        let mut hero = self.hero(index);
        f(&mut hero);
        self.set_hero(index, hero.clone());
        hero
    }
    /// Добавить героя в конец списка.
    fn add_hero(&mut self, hero: Character);
    /// Убрать героя из списка.
    fn remove_hero(&mut self, index: usize) -> Character;
}

impl Heroes for World {
    fn hero(&self, index: usize) -> Character {
        parse_hero(&self.characters[index])
    }

    fn hero_index(&self, id: &str) -> Option<usize> {
        self.characters.iter().position(|c| c.id == id)
    }

    fn all_heroes(&self) -> Vec<Character> {
        self.characters.iter().map(parse_hero).collect()
    }

    fn set_hero(&mut self, index: usize, hero: Character) {
        self.characters[index] = hero_record(&hero);
    }

    fn add_hero(&mut self, hero: Character) {
        self.characters.push(hero_record(&hero));
    }

    fn remove_hero(&mut self, index: usize) -> Character {
        parse_hero(&self.characters.remove(index))
    }
}

/// Обновить у записей героев тип, имя и картинку из листа; вернуть изменённые.
pub(crate) fn normalize_heroes(world: &mut World) -> Vec<ActorRecord> {
    let mut changed = Vec::new();
    for i in 0..world.characters.len() {
        let fresh = hero_record(&world.hero(i));
        let old = &world.characters[i];
        if old.kind != fresh.kind || old.name != fresh.name || old.img != fresh.img {
            changed.push(fresh.clone());
            world.characters[i] = fresh;
        }
    }
    changed
}

/// Разобрать запись ядра в героя D&D. Испорченные данные дают пустой лист
/// (запись в журнал), чтобы один герой не ломал весь мир.
pub(crate) fn parse_hero(record: &ActorRecord) -> Character {
    record.parse().unwrap_or_else(|e| {
        tracing::error!("лист героя {} не разобран: {e}", record.id);
        record.with_system(Default::default())
    })
}

/// Запись ядра для героя D&D.
/// Поля записи ядра (тип, имя, картинка) берутся из листа.
pub(crate) fn hero_record(hero: &Character) -> ActorRecord {
    let mut record = hero
        .to_record()
        .expect("лист героя всегда сериализуется в объект");
    record.kind = crate::sheet::HERO_KIND.into();
    record.name = hero_name(hero);
    record.img = match &hero.sheet.portrait {
        Some(rustforge_protocol::Portrait::Upload { asset }) => Some(asset.clone()),
        _ => None,
    };
    record
}

/// Состояние D&D в памяти мира ([`World::system_state`]).
#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Dnd5eState {
    /// Рецепты мира (SRD добавляется при выдаче).
    pub(crate) recipes: Vec<Recipe>,
    /// Экономика включена: игроки покупают и создают предметы по правилам.
    pub(crate) economy_active: bool,
    /// Домашнее правило: уровень повышается только после долгого отдыха.
    pub(crate) level_after_rest: bool,
    /// Домашнее правило: заклинания вместо атаки по возможности.
    #[serde(default)]
    pub(crate) spell_opportunity: bool,
    /// Короткий отдых группы, открытый мастером: герои, которые ещё могут
    /// сами потратить кости хитов (до следующего отдыха или боя).
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub(crate) rest_open: std::collections::BTreeSet<String>,
    /// Общая сумка группы.
    #[serde(default)]
    pub(crate) stash: crate::economy::Stash,
    #[serde(default)]
    pub(crate) house: crate::house::HouseRules,
    /// Своё содержимое мастера. Приходя в модуль, попадает в справочник:
    /// после сбоя модуль начинает с пустой памятью.
    #[serde(default, deserialize_with = "crate::own::restore")]
    pub(crate) own: Vec<crate::own::OwnContent>,
}

/// Сохранённое в мире значение; нет — обычное.
pub(crate) fn saved<T: serde::de::DeserializeOwned + Default>(
    world: &World,
    key: &str,
) -> anyhow::Result<T> {
    Ok(match world.store.meta(key)? {
        Some(json) => serde_json::from_str(&json)?,
        None => T::default(),
    })
}

/// Доступ к состоянию D&D и к данным системы на токенах и объектах.
pub(crate) trait DndWorld {
    fn dnd(&self) -> &Dnd5eState;
    fn dnd_mut(&mut self) -> &mut Dnd5eState;
}

impl DndWorld for World {
    fn dnd(&self) -> &Dnd5eState {
        self.system_state
            .downcast_ref()
            .expect("мир подготовлен системой D&D")
    }

    fn dnd_mut(&mut self) -> &mut Dnd5eState {
        self.system_state
            .downcast_mut()
            .expect("мир подготовлен системой D&D")
    }
}

/// Ключ магазина в данных системы на токене.
const SHOP: &str = "shop";
/// Ключ сундука в данных системы на объекте.
pub(crate) const CHEST: &str = "chest";

/// Магазин на токене.
pub(crate) fn shop_of(token: &Token) -> Option<Shop> {
    token.system.get(SHOP)
}

pub(crate) fn set_shop(token: &mut Token, shop: Option<&Shop>) {
    token.system.set(SHOP, shop);
}

/// Сундук на объекте.
pub(crate) fn chest_of(object: &SceneObject) -> Option<Chest> {
    object.system.get(CHEST)
}

pub(crate) fn set_chest(object: &mut SceneObject, chest: Option<&Chest>) {
    object.system.set(CHEST, chest);
}

/// Имя героя для летописи и списка героев.
pub(crate) fn hero_name(c: &Character) -> String {
    if c.sheet.name.is_empty() {
        "Безымянный герой".into()
    } else {
        c.sheet.name.clone()
    }
}

/// Что ядро знает о герое: берётся из листа и расчётов.
pub(crate) fn hero_card(c: &Character) -> HeroCard {
    let status = c.sheet.hp.life_status();
    HeroCard {
        summary: HeroSummary {
            id: c.id.clone(),
            name: hero_name(c),
            color: c.sheet.color.clone(),
            portrait: c.sheet.portrait.clone(),
            line: c.derived.line.clone(),
            level: c.sheet.level,
            owner: c.owner.clone(),
            draft: c.draft,
            approved: c.approved,
            folder: None,
            look: crate::hero::forms::active(&c.sheet).and_then(crate::hero::forms::look),
            aura: battle::class::auras::radius(&c.system),
        },
        darkvision: c.derived.darkvision,
        pierces_darkness: match crate::options::invocation(&c.sheet, "devils-sight") {
            true => crate::options::DEVILS_SIGHT,
            false => 0,
        }
        .max(crate::worn::total(&c.sheet).truesight),
        sure_footed: crate::worn::total(&c.sheet).easy_terrain,
        resources: [(HP.to_owned(), token_hp(c))].into(),
        health: status.map(str::to_owned),
        death_save: status == Some("Без сознания"),
    }
}

/// Хиты героя для полоски токена.
pub(crate) fn token_hp(c: &Character) -> TokenHp {
    TokenHp {
        current: c.derived.hp,
        max: c.derived.hp_max,
        temp: c.sheet.hp.temp,
    }
}

/// Сохранить героев и запись летописи одной транзакцией
/// (передача и расход предмета публикуются только после общей записи).
pub(crate) fn save_heroes(
    store: &rustforge_system_api::Store,
    heroes: &[crate::sheet::Character],
    chat: Option<&ChatEntry>,
) -> anyhow::Result<()> {
    store.transaction(|store| {
        for hero in heroes {
            store.save_character(&hero.id, hero)?;
        }
        if let Some(entry) = chat {
            store.append_chat(entry)?;
        }
        Ok(())
    })
}

/// Хиты — ресурс D&D 5e на токене.
pub(crate) const HP: &str = "hp";

/// Хиты токена как ресурс системы.
pub(crate) trait TokenHpExt {
    fn hp(&self) -> Option<rustforge_protocol::combat::TokenHp>;
    fn set_hp(&mut self, hp: Option<rustforge_protocol::combat::TokenHp>);
}

impl TokenHpExt for rustforge_protocol::Token {
    fn hp(&self) -> Option<rustforge_protocol::combat::TokenHp> {
        self.resource(HP)
    }

    /// Хиты появились впервые и полос нет — показать их полосой. Полосы,
    /// которые мастер снял, урон и лечение не возвращают.
    fn set_hp(&mut self, hp: Option<rustforge_protocol::combat::TokenHp>) {
        let new = self.hp().is_none();
        self.set_resource(HP, hp);
        if new && hp.is_some() && self.bars.is_empty() {
            self.bars.push(HP.into());
        }
    }
}

/// Обработчик одного вызова: ссылка на ядро.
pub(crate) struct Ctx<'h> {
    pub(crate) host: &'h dyn Host,
    /// Решено ли уже, сорвут ли заклинание этого вызова.
    pub(crate) counter: std::cell::Cell<battle::Counter>,
    /// Кого спросить о заклинании, которое пришлось приостановить.
    pub(crate) interrupted: std::cell::RefCell<Vec<rustforge_system_api::CombatWait>>,
    /// Заклинание творится вместо атаки по возможности: действие — реакцией.
    pub(crate) reacting: std::cell::Cell<bool>,
    /// Действие началось вне боя: ресурсы хода за него не тратятся.
    pub(crate) free: std::cell::Cell<bool>,
    /// Приписка к карточке удара: «Легендарное действие: Удар хвостом».
    pub(crate) remark: std::cell::RefCell<Option<String>>,
}

impl<'h> Ctx<'h> {
    pub(crate) fn new(host: &'h dyn Host) -> Self {
        Self {
            host,
            counter: Default::default(),
            interrupted: Default::default(),
            reacting: Default::default(),
            free: Default::default(),
            remark: Default::default(),
        }
    }
}

impl Ctx<'_> {
    pub(crate) fn lock(&self) -> WorldGuard<'_> {
        self.host.lock()
    }

    pub(crate) fn send(&self, out: Outbound) {
        self.host.send(out);
    }

    pub(crate) fn post(&self, actor: &str, audience: Audience, body: ChatBody) -> R {
        self.host.post(actor, audience, body)
    }

    pub(crate) fn send_combat(&self) {
        self.host.send_combat();
    }

    pub(crate) fn send_library(&self) {
        self.host.send_library();
    }

    /// Сохранить изменения одной транзакцией, применить и разослать.
    pub(crate) fn commit_changes(
        &self,
        world: &mut World,
        mut edits: Changes,
        records: &[ChatEntry],
        updated: Option<ChatEntry>,
        end_combat: bool,
    ) -> R {
        // Концентрация могла и просто истечь: её свет гаснет вместе с ней.
        battle::douse_ended(world, &mut edits);
        world.commit(
            &|out| self.host.send(out),
            edits,
            records,
            updated,
            end_combat,
        )
    }
}
