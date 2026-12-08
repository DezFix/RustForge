//! Договор между ядром и игровой системой.
//!
//! Ядро даёт системе [`Host`]: доступ к миру под замком и рассылку. Система
//! реализует [`GameSystem`]: обрабатывает свои сообщения и отвечает на
//! вопросы ядра (скорость токена, отдых в пути, конец боя). Позже ту же
//! границу пересечёт WASM-модуль.

use std::ops::DerefMut;

use rustforge_protocol::{
    ActorRecord, Audience, Campaign, ChatBody, ChatEntry, Grid, HeroSummary, ItemRecord,
    SceneObject, SystemData, Token, TokenDraft,
    combat::{HpChange, TokenHp},
    progress::{DefeatedFoe, RestKind, RestTarget},
    wiki::{Article, WikiDraft},
};

use crate::{Changes, CombatState, Outbound, R, World};

/// Что ядро знает о герое. Лист читает только система, ядру хватает этого.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HeroCard {
    /// Строка героя в общем списке (видят все).
    pub summary: HeroSummary,
    /// Тёмное зрение, футы.
    pub darkvision: u16,
    /// Хиты для полоски токена.
    pub hp: Option<TokenHp>,
    /// Состояние для подписи токена («Без сознания», «Мёртв»).
    pub health: Option<String>,
    /// Может ли герой бросить спасбросок от смерти в свой ход.
    pub death_save: bool,
}

/// Мир под замком ядра.
pub type WorldGuard<'a> = Box<dyn DerefMut<Target = World> + 'a>;

/// Что ядро даёт системе.
pub trait Host: Sync {
    /// Взять мир под замок. Пока замок держится, второй раз брать нельзя.
    fn lock(&self) -> WorldGuard<'_>;
    /// Разослать событие (каждый получатель отфильтрует его сам).
    fn send(&self, out: Outbound);
    /// Записать сообщение в летопись и разослать. Мир не должен быть под замком.
    fn post(&self, actor: &str, audience: Audience, body: ChatBody) -> R;
    /// Разослать мастеру текущий бой.
    fn send_combat(&self);
    /// Разослать мастеру библиотеку сцен.
    fn send_library(&self);
    /// Собрать токен по черновику с проверками ядра.
    fn make_token(&self, world: &World, id: String, draft: TokenDraft, grid: &Grid) -> R<Token>;
}

/// Игровая система: всё, что относится к правилам конкретной игры.
pub trait GameSystem: Send + Sync {
    /// Короткий id системы (`dnd5e`).
    fn id(&self) -> &str;

    /// Название для людей («D&D 5e»).
    fn title(&self) -> &str {
        self.id()
    }

    /// Версия системы (semver), её запоминает мир.
    fn version(&self) -> &str {
        "0.0.0"
    }

    /// Подготовить загруженный мир: пересчитать листы, подтянуть хиты токенов.
    fn prepare(&self, world: &mut World) -> anyhow::Result<()>;

    /// Обработать намерение системы (`ClientMsg::System`): формат задаёт сама система.
    fn act(&self, host: &dyn Host, actor: &str, msg: serde_json::Value) -> R;

    /// Бой завершается ядром (мастер нажал «Закончить»).
    fn end_combat(&self, host: &dyn Host, world: &mut World) -> R;

    /// Начался новый раунд на сцене: истекают эффекты.
    fn new_round(&self, host: &dyn Host, world: &mut World, scene: &str, round: u32) -> R;

    /// Сменился ход в бою: `ended` закончил, `started` начинает (id токенов).
    fn turn_changed(
        &self,
        _host: &dyn Host,
        _world: &mut World,
        _ended: Option<&str>,
        _started: Option<&str>,
    ) -> R {
        Ok(())
    }

    /// Изменить хиты токена с последствиями по правилам.
    fn change_hp(&self, host: &dyn Host, world: &mut World, token: &str, change: HpChange) -> R;

    /// Бонус к броску инициативы токена.
    fn initiative_bonus(&self, world: &World, token: &Token) -> i32;

    /// Есть ли в системе состояние с таким id (оглушён, невидим и т. п.).
    fn is_condition(&self, id: &str) -> bool;

    /// Скорость передвижения токена в футах за ход.
    fn speed(&self, world: &World, token: &Token) -> u16;

    /// Что ядро знает о герое: строка в списке героев, зрение, хиты для токена.
    fn hero_card(&self, hero: &ActorRecord) -> HeroCard;

    /// Компендиумы из пакета системы (у «Простой к6» — противники).
    fn packs(&self) -> Vec<rustforge_protocol::wiki::PackFile> {
        Vec::new()
    }

    /// Разметка листов и переводы подписей для клиента (из пакета системы).
    fn sheets(&self) -> Option<rustforge_protocol::sheet::SystemSheets> {
        None
    }

    /// Листы героев, которые видит `viewer`.
    fn characters_for(&self, world: &World, viewer: &str) -> Vec<ActorRecord>;

    /// Данные системы в снимке стола для `viewer` (у D&D — рецепты и экономика).
    fn view_for(&self, world: &World, viewer: &str) -> SystemData;

    /// Данные системы на токене глазами игрока (у D&D — запас магазина).
    fn mask_token(&self, token: &mut Token);

    /// Объект глазами игрока: `false` — игрок его не видит (у D&D — тайный сундук).
    fn mask_object(&self, object: &mut SceneObject) -> bool;

    /// Проверить данные системы на токене после правки мастером.
    fn check_token(&self, token: &Token) -> R;

    /// Используется ли статья вики в экономике (тогда её нельзя удалить).
    fn article_in_economy(&self, world: &World, id: &str) -> bool;

    /// Статьи системы для вики (у D&D — SRD).
    fn articles(&self) -> Vec<Article>;

    /// Как система считает фильтры поиска по статье.
    fn search_facets(&self) -> rustforge_wiki::Facets;

    /// Статья мира из черновика мастера: система дополняет её своими данными
    /// и предметом мира с тем же id (`items`).
    fn world_article(&self, items: &[ItemRecord], id: &str, draft: &WikiDraft) -> Article;

    /// Проверить данные системы в статье мира перед сохранением и вынести их
    /// в запись предмета с id статьи (`None` — статья без предмета).
    fn clean_article(
        &self,
        world: &World,
        id: &str,
        draft: &mut WikiDraft,
    ) -> R<Option<ItemRecord>>;

    /// Побеждённый враг, которого нужно запомнить при удалении токена из боя.
    fn defeated_foe(&self, combat: &CombatState, token: &Token) -> Option<DefeatedFoe>;

    /// Проверить отдых в пути и вернуть его длительность в минутах.
    fn plan_rest(
        &self,
        world: &World,
        campaign: &Campaign,
        kind: RestKind,
        heroes: &[RestTarget],
    ) -> R<u32>;

    /// Завершить отдых в пути: восстановление в `edits`, записи в `records`.
    fn finish_rest(
        &self,
        world: &mut World,
        campaign: &mut Campaign,
        kind: RestKind,
        heroes: &[RestTarget],
        edits: &mut Changes,
        records: &mut Vec<ChatEntry>,
    ) -> R;
}
