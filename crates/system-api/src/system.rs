//! Договор между ядром и игровой системой.
//!
//! Ядро даёт системе [`Host`]: доступ к миру под замком и рассылку. Система
//! реализует [`GameSystem`]: обрабатывает свои сообщения и отвечает на
//! вопросы ядра (скорость токена, отдых в пути, конец боя). Позже ту же
//! границу пересечёт WASM-модуль.

use std::ops::DerefMut;

use rustforge_protocol::{
    ActorRecord, Audience, Campaign, CardButton, ChatBody, ChatEntry, Grid, HeroSummary,
    ItemRecord, Note, SceneObject, SystemData, Token, TokenDraft,
    combat::{HpChange, ResourceDef, TokenHp, TurnResource},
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
    /// Видит сквозь магическую тьму, футы.
    #[serde(default)]
    pub pierces_darkness: u16,
    /// Труднопроходимая местность не стоит ему лишнего.
    #[serde(default)]
    pub sure_footed: bool,
    /// Ресурсы для полос токена (у D&D — хиты).
    #[serde(default)]
    pub resources: std::collections::BTreeMap<String, TokenHp>,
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
    /// Начать бой на сцене, если он ещё не идёт. Зовётся системой после
    /// атаки героя по НПЦ; мир уже не должен быть под замком. `first` — решение,
    /// которого начатый бой сразу ждёт.
    fn ensure_combat(&self, _scene_id: &str, _first: Option<crate::CombatWait>) -> R {
        Ok(())
    }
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

    /// Ход `ended` закончен, но ещё не передан. Если кто-то вмешивается между
    /// ходами, система ставит `CombatState::passing`, сама обрабатывает конец
    /// хода и спрашивает карточкой; `turn_changed` тогда придёт без `ended`.
    fn turn_ending(&self, _host: &dyn Host, _world: &mut World, _ended: &str) -> R {
        Ok(())
    }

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

    /// Срабатывает ли взведённая ловушка (заметка мастера) на этот токен.
    /// Ядро спрашивает до того, как остановить ход на ловушке.
    fn trap_fires(&self, _note: &Note, _token: &Token) -> bool {
        true
    }

    /// Данные пустого контейнера (сундука) для объекта на карте: такие
    /// сундуки ставит генератор подземелий. `None` — контейнеров у системы
    /// нет, сундук будет просто картинкой.
    fn empty_container(&self) -> Option<serde_json::Map<String, serde_json::Value>> {
        None
    }

    /// Ловушка сработала: ядро уже остановило токен и разрядило её. Система
    /// применяет свои правила (у 5e — спасбросок и урон).
    fn trap_sprung(
        &self,
        _host: &dyn Host,
        _world: &mut World,
        _scene: &str,
        _note: &str,
        _token: &str,
    ) -> R {
        Ok(())
    }

    /// Токен прошёл по клеткам `path` (от старта до конца) на сцене `scene`.
    /// У 5e — тихая проверка, замечает ли герой ловушку рядом.
    fn token_moved(
        &self,
        _host: &dyn Host,
        _world: &mut World,
        _scene: &str,
        _token: &str,
        _path: &[[i32; 2]],
    ) -> R {
        Ok(())
    }

    /// Проверить награду задания: исправленные данные (пустая — `null`) и
    /// награда словами («200 зм, 450 опыта»).
    fn quest_reward(
        &self,
        _reward: &serde_json::Value,
    ) -> Result<(serde_json::Value, String), String> {
        Ok((serde_json::Value::Null, String::new()))
    }

    /// Задание `title` выполнено: выдать награду героям `heroes`.
    fn quest_done(
        &self,
        _host: &dyn Host,
        _world: &mut World,
        _title: &str,
        _reward: &serde_json::Value,
        _heroes: &[String],
    ) -> R {
        Ok(())
    }

    /// Проверить действие зоны, которое исполняет система (у 5e — проверка или
    /// урон): исправленные данные и описание для мастера.
    fn zone_rule(&self, _rule: &serde_json::Value) -> Result<(serde_json::Value, String), String> {
        Err("Система этого мира не знает такого действия.".into())
    }

    /// Зона `title` сработала на токен: исполнить её действие.
    fn zone_fires(
        &self,
        _host: &dyn Host,
        _world: &mut World,
        _scene: &str,
        _token: &str,
        _title: &str,
        _rule: &serde_json::Value,
    ) -> R {
        Ok(())
    }

    /// Участник боя уходит со сцены через переход. `true` — система спросила
    /// тех, кто может ответить (бой ждёт, `CombatState::walk` назначен): ядро
    /// продолжит переход, когда все решат.
    fn leaving(&self, _host: &dyn Host, _world: &mut World, _token: &str) -> Result<bool, String> {
        Ok(false)
    }

    /// Токен вышел из перехода; `from` — где стоял, `far` — на другой сцене.
    fn arrived(
        &self,
        _host: &dyn Host,
        _world: &mut World,
        _token: &str,
        _from: [i32; 2],
        _far: bool,
    ) -> R {
        Ok(())
    }

    /// Поднять или опустить токен (`actor` им управляет — это ядро проверило).
    /// У 5e игроку нужна скорость полёта, а подъём в бою тратит движение.
    fn elevate(
        &self,
        host: &dyn Host,
        world: &mut World,
        _actor: &str,
        token: &str,
        feet: u16,
        flying: bool,
    ) -> R {
        let pos = world.find_token(token).ok_or("Такого токена нет.")?;
        let mut edits = Changes::default();
        let t = edits.token(world, pos);
        t.elevation = feet;
        t.flying = flying;
        world.commit(&|out| host.send(out), edits, &[], None, false)
    }

    /// Ядро поправило токен (состояние от мастера, окно токена): `before` —
    /// каким он был. У 5e сбитый с ног в воздухе падает.
    fn token_edited(&self, _host: &dyn Host, _world: &mut World, _before: &Token) -> R {
        Ok(())
    }

    /// Кнопки карточки для новой записи летописи (у 5e под уроном —
    /// «Применить», «Половину», «Вдвое»).
    fn card_buttons(&self, _body: &ChatBody) -> Vec<CardButton> {
        Vec::new()
    }

    /// Нажата кнопка карточки. Ядро уже проверило, что `actor` её видит и
    /// может нажать; `tokens` — выбранные цели, которые он видит.
    fn chat_button(
        &self,
        _host: &dyn Host,
        _actor: &str,
        _entry: &ChatEntry,
        _button: &str,
        _tokens: &[String],
    ) -> R {
        Err("Эта кнопка больше не работает.".into())
    }

    /// Участник решил, использовать ли реакцию (`CombatState::waiting`). Ядро
    /// уже проверило, что решает владелец или мастер; `pass` — отказ.
    fn answer_prompt(&self, _host: &dyn Host, _actor: &str, _option: &str) -> R {
        Err("Решать нечего.".into())
    }

    /// Изменить хиты токена с последствиями по правилам.
    fn change_hp(&self, host: &dyn Host, world: &mut World, token: &str, change: HpChange) -> R;

    /// Формула броска инициативы токена (`1d20+3`); бросает ядро.
    fn initiative_formula(&self, world: &World, token: &Token) -> String;

    /// Есть ли в системе состояние с таким id (оглушён, невидим и т. п.).
    fn is_condition(&self, id: &str) -> bool;

    /// Ресурсы, которые токен может показать полосой (хиты, мана…).
    fn resources(&self) -> Vec<ResourceDef> {
        Vec::new()
    }

    /// Токен выбит из боя (у 5e — 0 хитов). Ядро запоминает таких в начале боя.
    fn is_down(&self, _token: &Token) -> bool {
        false
    }

    /// Получает ли токен ход в бою (у 5e умирающий герой ходит ради
    /// спасброска, павший монстр — нет).
    fn can_act(&self, _token: &Token) -> bool {
        true
    }

    /// Ресурсы хода участника боя (действие, реакция, движение…). Ядро
    /// восстанавливает их в начале его хода. Пусто — система ход не ограничивает.
    fn turn_resources(&self, _world: &World, _token: &Token) -> Vec<TurnResource> {
        Vec::new()
    }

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

    /// Новый токен собран: система дополняет его своими данными (у D&D —
    /// лавка торговца из заготовки).
    fn new_token(&self, _world: &World, _token: &mut Token) {}

    /// Объект глазами игрока: `false` — игрок его не видит (у D&D — тайный сундук).
    fn mask_object(&self, object: &mut SceneObject) -> bool;

    /// Объект глазами игрока, чьи токены `tokens`, если вблизи он видит больше
    /// остальных (у D&D — содержимое открытого сундука). `None` — как все.
    fn object_up_close(
        &self,
        _object: &SceneObject,
        _tokens: &[Token],
        _grid: &rustforge_protocol::Grid,
    ) -> Option<SceneObject> {
        None
    }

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
