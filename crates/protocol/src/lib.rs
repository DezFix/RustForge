//! Протокол обмена между сервером мастера и клиентами.
//!
//! Все типы отсюда экспортируются в TypeScript (`web/src/lib/protocol`) командой
//! `cargo test -p rustforge-protocol` — руками на стороне фронта их не дублируем.
//!
//! Модель: клиент шлёт *намерения* ([`ClientMsg`]), сервер проверяет права,
//! меняет состояние и рассылает *события* ([`ServerMsg`]) — каждому только то,
//! что ему положено видеть.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub mod actor;
pub mod atmosphere;
pub mod campaign;
pub mod combat;
pub mod drawing;
pub mod hero;
pub mod mechanism;
pub mod media;
pub mod progress;
pub mod safety;
pub mod settings;
pub mod sheet;
pub mod tables;
pub mod travel;
pub mod vision;
pub mod wiki;
pub mod zone;

pub use actor::{Actor, ActorRecord, Item, ItemRecord, SystemData};
pub use hero::{HeroSummary, Portrait};

/// Максимальная длина имени игрока (в символах).
pub const MAX_NAME_LEN: usize = 32;

/// Идентификатор мастера как участника (автор сообщений, владелец действий).
pub const MASTER_ID: &str = "master";

// ---------------------------------------------------------------------------
// Сообщения
// ---------------------------------------------------------------------------

/// Сообщение от клиента к серверу.
///
/// Намерения из разделов «только мастер» от игроков отклоняются сервером.
/// Где есть `id: Option<String>` — это id, заранее выбранный клиентом
/// (нужен для отмены/повтора); `None` — id назначит сервер.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum ClientMsg {
    Travel {
        action: Box<travel::TravelAction>,
    },
    // --- вход (только игроки, первым сообщением) ---
    /// Первый вход в комнату.
    Join {
        name: String,
        password: String,
    },
    /// Повторный вход по токену сессии (перезагрузка вкладки, обрыв связи).
    Resume {
        token: String,
    },
    /// Ответ на [`ServerMsg::Ping`].
    Pong {
        nonce: u32,
    },

    // --- стол (все) ---
    /// Передвинуть токен в клетку. Игрок — только свой и только на активной сцене.
    MoveToken {
        id: String,
        col: i32,
        row: i32,
    },
    /// Передвинуть токен так, чтобы зоны промолчали (мастер, Alt при перетаскивании).
    QuietMove {
        id: String,
        col: i32,
        row: i32,
    },
    /// Предпросмотр маршрута, пока токен тянут: сервер отвечает `PathPreview`
    /// только спросившему. Права — как у `MoveToken`.
    PreviewPath {
        id: String,
        col: i32,
        row: i32,
    },
    /// Сообщение в летопись.
    Say {
        text: String,
        audience: Audience,
    },
    /// Бросок кубов по формуле (`2d20kh1+5`). Бросает сервер.
    Roll {
        formula: String,
        label: Option<String>,
        audience: Audience,
        /// Урон или лечение — тогда под броском кнопки «Применить», «½», «×2».
        #[serde(default)]
        #[ts(optional)]
        effect: Option<combat::RollEffect>,
    },
    /// Линейка: `points` = [x1, y1, x2, y2] в клетках; `None` — убрать.
    /// У игрока сцена всегда активная, что бы он ни прислал.
    Ruler {
        scene_id: String,
        points: Option<[f32; 4]>,
    },
    /// Отметить точку на карте (в клетках).
    MapPing {
        scene_id: String,
        x: f32,
        y: f32,
    },
    /// Нарисовать на сцене (игрок — только на активной).
    Draw {
        scene_id: String,
        id: Option<String>,
        drawing: drawing::DrawingDraft,
    },
    /// Стереть рисунок: свой — любой участник, чужой — только мастер.
    EraseDrawing {
        id: String,
    },
    /// Стереть свои рисунки сцены; мастер с `all` — все.
    ClearDrawings {
        scene_id: String,
        #[serde(default)]
        all: bool,
    },

    // --- только мастер: токены ---
    CreateToken {
        scene_id: String,
        id: Option<String>,
        token: TokenDraft,
    },
    /// Полная замена полей токена (кроме id).
    UpdateToken {
        id: String,
        token: TokenDraft,
    },
    DeleteToken {
        id: String,
    },

    // --- только мастер: объекты и заметки ---
    CreateObject {
        scene_id: String,
        id: Option<String>,
        object: ObjectDraft,
    },
    UpdateObject {
        id: String,
        object: ObjectDraft,
    },
    DeleteObject {
        id: String,
    },
    CreateNote {
        scene_id: String,
        id: Option<String>,
        note: NoteDraft,
    },
    UpdateNote {
        id: String,
        note: NoteDraft,
    },
    DeleteNote {
        id: String,
    },

    // --- только мастер: стены, двери, свет, туман ---
    CreateWall {
        scene_id: String,
        id: Option<String>,
        wall: vision::WallDraft,
    },
    /// Полная замена стены (так же открывают и закрывают двери).
    UpdateWall {
        id: String,
        wall: vision::WallDraft,
    },
    DeleteWall {
        id: String,
    },
    CreateLight {
        scene_id: String,
        id: Option<String>,
        light: vision::LightDraft,
    },
    UpdateLight {
        id: String,
        light: vision::LightDraft,
    },
    DeleteLight {
        id: String,
    },
    /// Туман, динамическое зрение и тьма сцены.
    SetLighting {
        scene_id: String,
        lighting: vision::Lighting,
    },
    /// Пауза игры (мастер): игроки не двигают токены и не действуют.
    SetPaused {
        paused: bool,
    },
    /// Макрос: намерения по порядку до первого отказа. Каждое проверяется
    /// как обычное нажатие.
    Macro {
        name: String,
        steps: Vec<ClientMsg>,
    },
    /// X-карта: попросить остановить сцену. Мастер не узнает, кто просит.
    XCard,
    /// «Границы и вуали»: добавить тему может каждый, без имени.
    Boundary {
        action: safety::BoundaryAction,
    },
    ToggleDoor {
        id: String,
    },
    /// Поставить механизм (мастер).
    CreateMechanism {
        scene_id: String,
        id: Option<String>,
        mechanism: mechanism::MechanismDraft,
    },
    UpdateMechanism {
        id: String,
        mechanism: mechanism::MechanismDraft,
    },
    DeleteMechanism {
        id: String,
    },
    /// Потянуть рычаг или нажать кнопку. Игрок — своим токеном рядом с
    /// механизмом; мастер — без токена.
    UseMechanism {
        id: String,
        #[serde(default)]
        token: Option<String>,
    },
    /// Проверить связи механизма до игры (мастер): что он откроет и зажжёт.
    CheckMechanism {
        id: String,
    },
    /// Поставить зону: переход или событие (мастер).
    CreateZone {
        scene_id: String,
        id: Option<String>,
        zone: zone::ZoneDraft,
    },
    /// Изменить зону; сработавшая «один раз» снова готова.
    UpdateZone {
        id: String,
        zone: zone::ZoneDraft,
    },
    DeleteZone {
        id: String,
    },
    /// Что сделает зона, ничего не меняя (мастер).
    CheckZone {
        id: String,
    },
    /// Пройти через переход токеном, который на нём стоит. `party` — вести всю
    /// группу или одного; выбирает только мастер.
    UsePassage {
        zone: String,
        token: String,
        #[serde(default)]
        party: Option<bool>,
    },
    /// Снова показать карточку перехода, на котором стоит токен.
    AskPassage {
        zone: String,
        token: String,
    },
    SetAtmosphere {
        scene_id: String,
        atmosphere: atmosphere::Atmosphere,
        darkness: f32,
    },
    Audio {
        scene_id: String,
        action: Box<atmosphere::AudioAction>,
    },
    PlaybackReport {
        scene_id: String,
        playback: atmosphere::Playback,
        status: atmosphere::PlaybackStatus,
    },
    /// Открыть (`reveal`) или закрыть туманом клетки `[col, row]`.
    Fog {
        scene_id: String,
        cells: Vec<[i32; 2]>,
        reveal: bool,
    },
    /// Открыть или закрыть всю сцену.
    FogAll {
        scene_id: String,
        reveal: bool,
    },
    /// Забыть память тумана сцены: игроки снова видят только то, что видят сейчас.
    ResetExplored {
        scene_id: String,
    },

    // --- только мастер: сцены и кампании ---
    SetGrid {
        scene_id: String,
        grid: Grid,
    },
    SetLayers {
        scene_id: String,
        layers: Layers,
    },
    RenameScene {
        scene_id: String,
        name: String,
    },
    /// Папка сцены в списке мастера (`None` — без папки).
    EditSceneFolder {
        campaign_id: String,
        previous: Option<String>,
        name: Option<String>,
    },
    SetSceneFolder {
        scene_id: String,
        folder: Option<String>,
    },
    /// Переставить сцену: перед сценой `before` (`None` — в конец) и в папку
    /// `folder` своей кампании.
    MoveScene {
        scene_id: String,
        before: Option<String>,
        folder: Option<String>,
    },
    /// Покрасить клетки поверхности (`None` — стереть).
    SetSurface {
        scene_id: String,
        cells: Vec<[i32; 2]>,
        kind: Option<SurfaceKind>,
    },
    CreateScene {
        campaign_id: String,
        id: Option<String>,
        name: String,
    },
    /// Изменить параметр мира (только мастер).
    SetSetting {
        scope: String,
        key: String,
        #[ts(type = "unknown")]
        value: serde_json::Value,
    },
    /// Правка медиатеки мира (только мастер).
    Media {
        action: media::MediaAction,
    },
    /// Генератор подземелий (только мастер): предпросмотр или новая сцена.
    Dungeon {
        args: settings::DungeonArgs,
        /// `true` — только предпросмотр для формы.
        preview: bool,
    },
    /// Удалить сцену со всем содержимым (последнюю сцену мира удалить нельзя).
    DeleteScene {
        scene_id: String,
    },
    /// «Сцена для всех»: игроки переключаются на эту сцену.
    SetActiveScene {
        scene_id: String,
    },
    /// Убрать из списка игроков всех, кто не в сети.
    ClearPlayers,
    /// Показать картинку из медиатеки мира (`None` — скрыть у всех).
    ShowImage {
        asset: Option<String>,
        /// Кому (пусто — всем).
        #[serde(default)]
        to: Vec<String>,
        /// Оставить в журнале игрока.
        #[serde(default)]
        keep: bool,
    },
    /// Убрать показанное из журнала игроков.
    DeleteHandout {
        id: String,
    },
    // --- только мастер: сохранённые встречи ---
    SaveEncounter {
        id: Option<String>,
        encounter: campaign::EncounterDraft,
    },
    DeleteEncounter {
        id: String,
    },
    /// Поставить встречу: токены скрыты от игроков. Без своих мест группа
    /// встаёт вокруг клетки `at`; `ids` — id токенов (для отмены).
    PlaceEncounter {
        id: String,
        scene_id: String,
        at: [i32; 2],
        ids: Vec<String>,
    },
    // --- только мастер: задания ---
    SaveQuest {
        id: Option<String>,
        quest: campaign::QuestDraft,
    },
    DeleteQuest {
        id: String,
    },
    /// Задание выполнено; награда — выбранным героям (пусто — без награды).
    FinishQuest {
        id: String,
        heroes: Vec<String>,
    },
    // --- только мастер: итоги сессии ---
    /// Прислать черновик итогов.
    RecapOpen,
    /// Номер и начало сессии.
    RecapSetup {
        number: u32,
        #[ts(type = "number")]
        since: i64,
    },
    /// Собрать черновик заново, забыв правки.
    RecapFresh,
    /// Правка черновика.
    RecapText {
        text: String,
    },
    /// Опубликовать итоги статьёй журнала.
    RecapPublish {
        text: String,
    },
    // --- заметки группы: пишут все, но по одному ---
    /// Начать писать: остальные видят, кто пишет.
    NotesTake,
    NotesSave {
        text: String,
    },
    /// Закончить писать.
    NotesRelease,
    /// Прислать прежние версии.
    NotesHistory,
    /// Вернуть прежнюю версию.
    NotesRestore {
        id: u32,
    },
    CreateCampaign {
        name: String,
    },
    RenameCampaign {
        id: String,
        name: String,
    },
    /// Удалить кампанию вместе с её сценами (последнюю удалить нельзя).
    DeleteCampaign {
        id: String,
    },
    RenameWorld {
        name: String,
    },
    /// Картинка мира на главной (ассет мира); `None` — карта первой сцены.
    /// Как мастера видят за столом; пусто — «Мастер».
    SetMasterName {
        name: String,
    },
    SetWorldPicture {
        asset: Option<String>,
    },

    // --- только мастер: каталоги ---
    /// Переложить запись каталога в папку; `None` или пустое имя — в корень.
    SetFolder {
        catalog: Catalog,
        id: String,
        folder: Option<String>,
    },

    // --- только мастер: таблицы случайных результатов ---
    /// Создать или изменить таблицу.
    SaveRollTable {
        id: Option<String>,
        table: tables::RollTableDraft,
    },
    DeleteRollTable {
        id: String,
    },
    /// Бросить таблицу: бросок и строка результата — в чат.
    RollOnTable {
        id: String,
        audience: Audience,
    },

    // --- только мастер: библиотека токенов ---
    SaveTemplate {
        id: Option<String>,
        template: TemplateDraft,
    },
    DeleteTemplate {
        id: String,
    },

    // --- вики (все; правка и показ — только мастер) ---
    /// Оглавление: все статьи, которые видит участник.
    WikiCatalog,
    /// Поиск; `req` возвращается в ответе, чтобы клиент отбросил устаревшие.
    WikiSearch {
        req: u32,
        query: String,
        filter: wiki::WikiFilter,
    },
    WikiOpen {
        id: String,
    },
    /// Создать или изменить статью мира (только мастер).
    WikiSave {
        id: Option<String>,
        draft: wiki::WikiDraft,
    },
    WikiArtwork {
        id: String,
        asset: Option<String>,
    },
    WikiDelete {
        id: String,
    },
    /// «Показать…»: статья открывается у выбранных игроков.
    WikiShow {
        id: String,
        /// Одна страница записи журнала (`None` — все открытые страницы).
        #[serde(default)]
        page: Option<String>,
        /// Кому (пусто — всем).
        #[serde(default)]
        to: Vec<String>,
        /// Оставить в журнале игрока.
        #[serde(default)]
        keep: bool,
    },
    /// Скопировать запись компендиума в мир (только мастер).
    WikiImport {
        id: String,
        /// Текст на языке мастера; нет — как в компендиуме.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        text: Option<wiki::CopyText>,
    },
    /// Загрузить пакет компендиума в мир или заменить его (только мастер).
    PackSave {
        pack: Box<wiki::PackFile>,
    },
    /// Удалить пакет мира (только мастер).
    PackDelete {
        id: String,
    },

    // --- бой ---
    /// Начать бой на сцене: в него входят все токены сцены, инициатива бросается сама.
    StartCombat {
        scene_id: String,
        /// Одинаковые существа («Гоблин-воин 1», «… 2») ходят на одной
        /// инициативе (правилами допустимо).
        #[serde(default)]
        group: bool,
        /// Кто застигнут врасплох (id токенов): инициатива с помехой.
        #[serde(default)]
        surprised: Vec<String>,
    },
    EndCombat,
    /// Бросить инициативу за всех заново.
    RollInitiative,
    /// Следующий ход: мастер или тот, чей сейчас ход («Конец хода»).
    NextTurn,
    SetInitiative {
        token: String,
        value: i32,
    },
    JoinCombat {
        token: String,
    },
    LeaveCombat {
        token: String,
    },
    /// Мастер смотрит на активную сцену глазами героя (без вселения):
    /// туман, свет, скрытое — как у игрока; `None` — обычный обзор.
    PeekEyes {
        hero: Option<String>,
    },
    /// Мастер отменяет последнее действие в бою.
    UndoCombat,
    /// Изменить хиты токена (у токена героя — хиты в листе героя).
    ChangeHp {
        id: String,
        change: combat::HpChange,
    },
    /// Включить или снять состояние на токене.
    SetCondition {
        id: String,
        condition: String,
        on: bool,
    },
    /// Поднять или опустить токен. Кому это можно и чего стоит, решает система.
    SetElevation {
        id: String,
        feet: u16,
        flying: bool,
    },
    /// Повернуть токен (градусы от «вверх» по часовой стрелке). Только вид.
    TurnToken {
        id: String,
        facing: u16,
    },
    /// Кнопка под записью летописи: ядро проверяет, кому она доступна, и
    /// передаёт системе вместе с выбранными целями.
    ChatButton {
        entry: u32,
        button: String,
        #[serde(default)]
        tokens: Vec<String>,
    },
    /// Решить, использовать ли реакцию; `option` — id кнопки или `pass`.
    AnswerPrompt {
        id: String,
        option: String,
    },
    /// Шаблон области заклинания на карте (видят все на сцене); `None` — убрать.
    AreaTemplate {
        scene_id: String,
        template: Option<combat::PlacedArea>,
    },

    /// Намерение игровой системы: сервер передаёт его системе мира как есть.
    /// Формат задаёт система (для D&D — `Dnd5eMsg` в крейте `rustforge-dnd5e`).
    #[serde(untagged)]
    #[ts(type = "never")]
    System(serde_json::Value),
}

/// Каталог боковой панели, где у записей есть папки.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Catalog {
    /// Персонажи мира.
    Actors,
    /// Предметы мира (статьи вики с предметом).
    Items,
    /// Заготовки токенов.
    Templates,
    /// Таблицы случайных результатов.
    RollTables,
}

/// Сообщение от сервера клиенту.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum ServerMsg {
    TrapTriggered {
        token: String,
    },
    /// Найденные ловушки сцены (игрокам — после обнаружения или срабатывания).
    TrapMarks {
        scene_id: String,
        traps: Vec<TrapMark>,
    },
    Calendar {
        campaign_id: String,
        calendar: travel::Calendar,
    },
    TravelSwitch {
        scene_id: String,
    },
    SoundMix {
        scene_id: String,
        tracks: Vec<atmosphere::AudibleTrack>,
    },
    PlaybackReport {
        scene_id: String,
        player: String,
        playback: atmosphere::Playback,
        status: atmosphere::PlaybackStatus,
    },
    // --- вход ---
    /// Вход принят. `token` клиент хранит у себя для повторного входа.
    Welcome {
        player: PlayerInfo,
        token: String,
        room: RoomInfo,
    },
    /// Вход отклонён; после этого сервер закрывает соединение.
    Rejected {
        reason: RejectReason,
    },
    /// Проверка связи; клиент отвечает [`ClientMsg::Pong`] с тем же `nonce`.
    Ping {
        nonce: u32,
    },

    // --- стол ---
    /// Картинка, показанная получателю (`None` — скрыть). Кому ещё она
    /// показана, знает только мастер.
    ImageShown {
        asset: Option<String>,
        #[serde(default)]
        to: Vec<String>,
    },
    /// Показанное и оставленное в журнале (игроку — только своё).
    Handouts {
        handouts: Vec<campaign::Handout>,
    },
    /// Сохранённые встречи (только мастеру).
    Encounters {
        encounters: Vec<campaign::Encounter>,
    },
    /// Задания (игрокам — только открытое).
    Quests {
        quests: Vec<campaign::Quest>,
    },
    /// Заметки группы.
    PartyNotes {
        notes: campaign::PartyNotes,
    },
    /// Прежние версии заметок группы, новые — первыми.
    NotesVersions {
        versions: Vec<campaign::NotesVersion>,
    },
    /// Черновик итогов сессии (только мастеру).
    Recap {
        recap: campaign::SessionRecap,
    },
    /// Полное состояние стола глазами получателя (после входа).
    Snapshot {
        table: Box<TableView>,
    },
    /// Активная сцена глазами героя, в которого вселился мастер (только мастеру);
    /// `None` — мастер вышел из героя или токена героя на сцене нет.
    Eyes {
        content: Option<Box<SceneContent>>,
    },
    /// Мастер назвался иначе.
    MasterName {
        name: String,
    },
    /// Игроков перевели на другую сцену: её содержимое целиком.
    SceneSwitch {
        content: Box<SceneContent>,
    },
    Scene {
        scene: Scene,
    },
    TokenUpsert {
        scene_id: String,
        token: Token,
    },
    /// Маршрут, по которому токен пойдёт в клетку `to` (с исходной клеткой).
    /// `reachable: false` — туда не пройти (стены, нет движения, не его ход).
    PathPreview {
        token: String,
        to: [i32; 2],
        path: Vec<[i32; 2]>,
        feet: u32,
        reachable: bool,
    },
    /// Маршрут с исходной клеткой и назначением. Пустой путь скрывает точки за туманом.
    TokenWalk {
        scene_id: String,
        token: Token,
        path: Vec<[i32; 2]>,
    },
    TokenRemove {
        scene_id: String,
        id: String,
    },
    ObjectUpsert {
        scene_id: String,
        object: SceneObject,
    },
    ObjectRemove {
        scene_id: String,
        id: String,
    },
    NoteUpsert {
        scene_id: String,
        note: Note,
    },
    NoteRemove {
        scene_id: String,
        id: String,
    },
    /// Рисунок на сцене появился или изменился.
    DrawingUpsert {
        scene_id: String,
        drawing: drawing::Drawing,
    },
    /// Рисунки стёрты.
    DrawingRemove {
        scene_id: String,
        ids: Vec<String>,
    },
    /// Сцена удалена (только мастеру; игроков до этого переводят на другую).
    SceneRemove {
        scene_id: String,
    },
    /// Кампании, сцены, активная сцена (только мастеру).
    Library {
        library: Library,
    },
    /// Библиотека токенов (только мастеру).
    Templates {
        templates: Vec<TokenTemplate>,
    },
    /// Таблицы случайных результатов (только мастеру).
    RollTables {
        tables: Vec<tables::RollTable>,
    },
    Roster {
        players: Vec<PlayerPublic>,
    },
    /// Список всех героев (видят все).
    Heroes {
        heroes: Vec<HeroSummary>,
    },
    /// Герой целиком (владельцу и мастеру).
    CharacterUpsert {
        character: Box<ActorRecord>,
    },
    CharacterRemove {
        id: String,
    },
    Chat {
        entry: ChatEntry,
    },
    Ruler {
        by: String,
        color: String,
        scene_id: String,
        points: Option<[f32; 4]>,
    },
    MapPing {
        by: String,
        color: String,
        scene_id: String,
        x: f32,
        y: f32,
    },
    /// Оглавление вики (ответ на `WikiCatalog`).
    WikiCatalog {
        articles: Vec<wiki::ArticleMeta>,
        /// Пакеты компендиумов.
        packs: Vec<wiki::CompendiumPack>,
    },
    WikiResults {
        req: u32,
        hits: Vec<wiki::WikiHit>,
        total: u32,
        /// Время поиска на сервере, мкс.
        micros: u32,
    },
    WikiArticle {
        article: Box<wiki::Article>,
    },
    /// Статья появилась или изменилась (в оглавлении получателя).
    WikiChanged {
        meta: wiki::ArticleMeta,
    },
    /// Статья исчезла из оглавления получателя (удалена или скрыта).
    WikiRemoved {
        id: String,
    },
    /// Мастер показывает статью игрокам.
    WikiShown {
        article: Box<wiki::Article>,
    },
    /// Состояние боя (`None` — боя нет). Игрокам — без скрытых токенов.
    Combat {
        combat: Option<combat::CombatView>,
    },
    /// Мастеру: что отменит кнопка «Отменить» в бою (`None` — нечего).
    CombatUndo {
        label: Option<String>,
    },
    Movement {
        movement: Option<combat::MovementView>,
    },
    /// Нужно решить, использовать ли реакцию (`None` — решение принято).
    CombatPrompt {
        prompt: Option<combat::CombatPrompt>,
    },
    /// Шаблон области заклинания другого участника.
    AreaTemplate {
        by: String,
        color: String,
        scene_id: String,
        template: Option<combat::PlacedArea>,
    },
    /// Стена или дверь (только мастеру).
    WallUpsert {
        scene_id: String,
        wall: vision::Wall,
    },
    WallRemove {
        scene_id: String,
        id: String,
    },
    /// Источник света (только мастеру).
    LightUpsert {
        scene_id: String,
        light: vision::Light,
    },
    LightRemove {
        scene_id: String,
        id: String,
    },
    /// Механизм (мастеру — со связями, игрокам — видимый и без связей).
    MechanismUpsert {
        scene_id: String,
        mechanism: mechanism::Mechanism,
    },
    MechanismRemove {
        scene_id: String,
        id: String,
    },
    /// Итог проверки связей механизма (мастеру).
    MechanismCheck {
        check: mechanism::MechanismCheck,
    },
    /// Зона (мастеру — целиком, игрокам — видимая и без действий).
    ZoneUpsert {
        scene_id: String,
        zone: zone::Zone,
    },
    ZoneRemove {
        scene_id: String,
        id: String,
    },
    /// Итог проверки зоны (мастеру).
    ZoneCheck {
        check: zone::ZoneCheck,
    },
    /// Токен дошёл до перехода: спросить того, кто его двигал.
    Passage {
        card: zone::PassageCard,
    },
    /// Разовый звук зоны.
    SoundCue {
        asset: String,
        /// Громкость, 0–100.
        volume: u8,
    },
    /// Что видят игроки: туман, глаза токенов, свет. Игрокам — без того, что под туманом.
    Vision {
        scene_id: String,
        vision: vision::VisionView,
    },
    /// Мастер поставил игру на паузу или снял её.
    Paused {
        paused: bool,
    },
    /// Кто-то из игроков просит остановить сцену (мастеру, без имени).
    XCard,
    /// «Границы и вуали» изменились.
    Boundaries {
        boundaries: Vec<safety::Boundary>,
    },
    /// Намерение отклонено (нет прав, ошибка в формуле…).
    Denied {
        reason: String,
    },
    /// Значения параметров мира.
    Settings {
        settings: settings::SettingValues,
    },
    /// Медиатека мира (только мастеру).
    Media {
        media: media::MediaLibrary,
    },
    /// Предпросмотр подземелья (только мастеру).
    DungeonPreview {
        preview: settings::DungeonPreview,
    },

    /// Событие игровой системы: ядро пересылает его как есть.
    /// Формат задаёт система (для D&D — `Dnd5eEvent` в крейте `rustforge-dnd5e`).
    #[serde(untagged)]
    #[ts(type = "never")]
    System(serde_json::Value),
}

/// Почему сервер не пустил клиента.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum RejectReason {
    WrongPassword,
    NameEmpty,
    NameTooLong,
    NameTaken,
    /// Токен неизвестен — нужен обычный вход.
    UnknownToken,
    /// Первое сообщение не было `join`/`resume` или не пришло вовремя.
    Protocol,
}

// ---------------------------------------------------------------------------
// Участники
// ---------------------------------------------------------------------------

/// Игрок за столом (для панели «Врата» у мастера).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlayerInfo {
    pub id: String,
    pub name: String,
    /// Краткое описание клиента: «Chrome · Windows», «Safari · iPad».
    pub client: String,
    /// Последняя измеренная задержка, мс.
    pub ping_ms: Option<u32>,
}

/// Участник стола, каким его видят все (включая офлайн-игроков).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlayerPublic {
    pub id: String,
    pub name: String,
    /// Цвет игрока (линейка, пинг, рамка в летописи), `#rrggbb`.
    pub color: String,
    pub online: bool,
}

/// Кто я за этим столом.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Me {
    pub id: String,
    pub name: String,
    pub color: String,
    pub is_master: bool,
}

/// Сведения о комнате, которые видит игрок.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RoomInfo {
    pub title: String,
    pub has_password: bool,
    /// Игровая система мира (метка на экране входа).
    #[serde(default)]
    pub system: String,
    /// Сцена, на которой сейчас игроки.
    #[serde(default)]
    pub scene: String,
}

// ---------------------------------------------------------------------------
// Мир, сцены, токены
// ---------------------------------------------------------------------------

/// Состояние стола, отфильтрованное для конкретного получателя.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TableView {
    pub me: Me,
    /// Игра на паузе: игроки не двигают токены и не действуют.
    #[serde(default)]
    pub paused: bool,
    /// Сцена, которую показывает клиент (у игрока — всегда активная).
    pub content: SceneContent,
    /// Активная сцена глазами героя, в которого вселился мастер (игрокам — `None`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub eyes: Option<Box<SceneContent>>,
    /// Заметки мастера на этой сцене (игрокам — всегда пусто).
    pub notes: Vec<Note>,
    /// Как зовут мастера за столом.
    #[serde(default)]
    pub master_name: String,
    /// Кампании и сцены (игрокам — `None`).
    pub library: Option<Library>,
    /// Библиотека токенов (игрокам — пусто).
    pub templates: Vec<TokenTemplate>,
    /// Таблицы случайных результатов (игрокам — пусто).
    #[serde(default)]
    pub roll_tables: Vec<tables::RollTable>,
    /// Сохранённые встречи (игрокам — пусто).
    #[serde(default)]
    pub encounters: Vec<campaign::Encounter>,
    /// Задания (игрокам — только открытое).
    #[serde(default)]
    pub quests: Vec<campaign::Quest>,
    /// Показанное и оставленное в журнале (игроку — только своё).
    #[serde(default)]
    pub handouts: Vec<campaign::Handout>,
    #[serde(default)]
    pub party_notes: campaign::PartyNotes,
    pub roster: Vec<PlayerPublic>,
    /// Все герои мира кратко.
    pub heroes: Vec<HeroSummary>,
    /// Герои целиком: игроку — свои, мастеру — все.
    pub characters: Vec<ActorRecord>,
    /// Бой на столе (игрокам — без скрытых токенов).
    pub combat: Option<combat::CombatView>,
    pub movement: Option<combat::MovementView>,
    /// Реакция, которую сейчас решает получатель.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub prompt: Option<combat::CombatPrompt>,
    /// Иллюстрации монстров из медиатеки мира, по id существа.
    #[serde(default)]
    #[ts(type = "Record<string, string>")]
    pub monster_art: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub sound_mix: Vec<atmosphere::AudibleTrack>,
    /// Данные игровой системы для получателя (у D&D — рецепты и экономика).
    /// В JSON лежат на одном уровне с полями ядра.
    #[serde(flatten)]
    #[ts(skip)]
    pub system: SystemData,
    /// Последние сообщения летописи, видимые получателю (старые — первыми).
    pub chat: Vec<ChatEntry>,
    /// Игровая система мира.
    pub game_system: GameSystemInfo,
    /// Картинка, показанная получателю.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub shown_image: Option<String>,
    /// Параметры мира.
    #[serde(default)]
    pub settings: settings::SettingValues,
    /// «Границы и вуали» стола.
    #[serde(default)]
    pub boundaries: Vec<safety::Boundary>,
    /// Медиатека мира (игрокам — `None`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub media: Option<media::MediaLibrary>,
}

/// Игровая система, в которой открыт мир.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GameSystemInfo {
    pub id: String,
    pub title: String,
    pub version: String,
    /// Почему мир открыт только для чтения: система не установлена или
    /// несовместима. `None` — можно играть.
    #[serde(default)]
    #[ts(optional)]
    pub read_only: Option<String>,
    /// Разметка листов и переводы подписей системы.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub sheets: Option<sheet::SystemSheets>,
    /// Ресурсы, которые можно показать полосой на токене.
    #[serde(default)]
    pub resources: Vec<combat::ResourceDef>,
}

/// Содержимое одной сцены глазами получателя.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SceneContent {
    pub scene: Scene,
    #[serde(default)]
    pub calendar: travel::Calendar,
    pub tokens: Vec<Token>,
    pub objects: Vec<SceneObject>,
    /// Стены и двери (игрокам — пусто).
    #[serde(default)]
    pub walls: Vec<vision::Wall>,
    /// Источники света (игрокам — пусто).
    #[serde(default)]
    pub lights: Vec<vision::Light>,
    /// Туман и зрение глазами получателя.
    #[serde(default)]
    pub vision: vision::VisionView,
    /// Рисунки участников (видят все на сцене).
    #[serde(default)]
    pub drawings: Vec<drawing::Drawing>,
    /// Механизмы (игрокам — видимые и без связей).
    #[serde(default)]
    pub mechanisms: Vec<mechanism::Mechanism>,
    /// Зоны (игрокам — видимые и без действий).
    #[serde(default)]
    pub zones: Vec<zone::Zone>,
    /// Найденные ловушки (место без описания).
    #[serde(default)]
    pub traps: Vec<TrapMark>,
}

/// Структура мира для мастера.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Library {
    pub world_name: String,
    /// Картинка мира, выбранная мастером.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub world_picture: Option<String>,
    pub campaigns: Vec<Campaign>,
    pub scenes: Vec<SceneSummary>,
    pub active_scene_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Campaign {
    #[serde(default)]
    pub scene_folders: Vec<String>,
    /// Порядок сцен в списке мастера (id); сцены не из списка — в конце.
    #[serde(default)]
    pub scene_order: Vec<String>,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub calendar: travel::Calendar,
    #[serde(default)]
    pub detour: Option<travel::TravelDetour>,
    #[serde(default)]
    pub long_rests: std::collections::BTreeMap<String, u32>,
}

/// Сцена в списке (для галереи и миниатюр).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SceneSummary {
    pub id: String,
    pub campaign_id: String,
    pub name: String,
    pub map: Option<MapImage>,
    pub grid: Grid,
    pub tokens: u32,
    #[serde(default)]
    pub map_kind: travel::MapKind,
    /// Папка сцены в списке мастера.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub folder: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Scene {
    pub id: String,
    #[serde(default)]
    pub campaign_id: String,
    pub name: String,
    pub map: Option<MapImage>,
    pub grid: Grid,
    #[serde(default)]
    pub layers: Layers,
    #[serde(default)]
    pub lighting: vision::Lighting,
    #[serde(default)]
    pub atmosphere: atmosphere::Atmosphere,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub audio: Option<atmosphere::SceneAudio>,
    #[serde(default)]
    pub map_kind: travel::MapKind,
    #[serde(default)]
    pub world_map: Option<Box<travel::WorldMap>>,
    /// Папка сцены в списке мастера.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub folder: Option<String>,
    /// Поверхности клеток: трудная местность и лёд.
    #[serde(default)]
    pub surfaces: Vec<Surface>,
}

/// Поверхность клетки.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SurfaceKind {
    /// Трудная местность: шаг стоит вдвое.
    Slow,
    /// Лёд: проверка Ловкости (Акробатика) СЛ 10, при провале герой падает.
    Ice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Surface {
    pub col: i32,
    pub row: i32,
    pub kind: SurfaceKind,
}

/// Картинка: имя файла ассета (`/media/<asset>`) и размер в пикселях.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MapImage {
    pub asset: String,
    pub width: u32,
    pub height: u32,
    /// Неподвижный кадр видеокарты: под туманом игроки видят его.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub still: Option<String>,
}

impl MapImage {
    /// Картинка карты: у видео — его кадр.
    pub fn picture(&self) -> &str {
        self.still.as_deref().unwrap_or(&self.asset)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum GridKind {
    #[default]
    Square,
    /// Гексы рядами (вершиной вверх), нечётные ряды сдвинуты вправо.
    HexRows,
    /// Гексы колонками (гранью вверх), нечётные колонки сдвинуты вниз.
    HexCols,
    /// Без сетки: клетки есть для привязки, но не рисуются.
    None,
}

/// Сетка поверх карты (координаты — пиксели картинки).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Grid {
    #[serde(default)]
    pub kind: GridKind,
    /// Расстояние между центрами соседних клеток, в пикселях картинки.
    pub size: u32,
    pub offset_x: f32,
    pub offset_y: f32,
    /// Сколько футов в одной клетке.
    pub feet: u32,
    /// Размер сцены в клетках (когда карты нет — рисуем пустое поле).
    pub cols: u32,
    pub rows: u32,
}

impl Default for Grid {
    fn default() -> Self {
        Self {
            kind: GridKind::Square,
            size: 70,
            offset_x: 0.0,
            offset_y: 0.0,
            feet: 5,
            cols: 30,
            rows: 20,
        }
    }
}

/// Видимость и блокировка слоя в редакторе мастера.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LayerState {
    pub visible: bool,
    pub locked: bool,
}

impl Default for LayerState {
    fn default() -> Self {
        Self {
            visible: true,
            locked: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Layers {
    pub background: LayerState,
    pub objects: LayerState,
    pub tokens: LayerState,
    pub notes: LayerState,
    #[serde(default)]
    pub walls: LayerState,
    #[serde(default)]
    pub lights: LayerState,
}

impl Default for Layers {
    fn default() -> Self {
        Self {
            // Карту по умолчанию не трогаем случайным кликом.
            background: LayerState {
                visible: true,
                locked: true,
            },
            objects: LayerState::default(),
            tokens: LayerState::default(),
            notes: LayerState::default(),
            walls: LayerState::default(),
            lights: LayerState::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Token {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub image: Option<String>,
    pub id: String,
    pub name: String,
    /// Клетка, которую занимает токен (для больших — левая верхняя).
    pub col: i32,
    pub row: i32,
    /// Размер в клетках: 1 — средний, 2 — большой и т.д.
    pub size: u8,
    pub color: String,
    /// id игрока-владельца; `None` — токен мастера.
    pub owner: Option<String>,
    /// Скрытый токен игрокам не отправляется вообще.
    pub hidden: bool,
    /// Привязанный герой (портрет, имя, владелец берутся у него).
    #[serde(default)]
    pub character: Option<String>,
    /// Ресурсы системы на токене (id ресурса → значение). У токена героя
    /// их ведёт система по листу героя.
    #[serde(default)]
    pub resources: std::collections::BTreeMap<String, combat::ResourceValue>,
    /// Какие ресурсы показывают полосы (до двух), выбирает мастер.
    #[serde(default)]
    pub bars: Vec<String>,
    /// Хиты из миров до полос; система переносит их в `resources`.
    #[serde(default, rename = "hp", skip_serializing_if = "Option::is_none")]
    #[ts(skip)]
    pub legacy_hp: Option<combat::ResourceValue>,
    /// Состояния SRD (id: `prone`, `poisoned`…).
    #[serde(default)]
    pub conditions: Vec<String>,
    /// Монстр бестиария (id) — для карточки с атаками.
    #[serde(default)]
    pub stat: Option<String>,
    /// Заготовка (НПЦ мастера), из которой поставлен токен: по ней система
    /// берёт КЗ и атаки. Сама заготовка игрокам не уходит.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub template: Option<String>,
    /// Хиты словом для игроков, которым точные хиты не положены («ранен»).
    #[serde(default)]
    pub health: Option<String>,
    /// Данные игровой системы на токене (у D&D — магазин). Ядро хранит и
    /// пересылает их как есть; в JSON они лежат на одном уровне с полями ядра.
    #[serde(flatten)]
    #[ts(skip)]
    pub system: SystemData,
    #[serde(default)]
    pub effects: Vec<combat::TimedEffect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub concentration: Option<combat::Concentration>,
    /// Тёмное зрение и свет, который несёт токен.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub vision: Option<vision::TokenVision>,
    /// Высота над полом, футы.
    #[serde(default, skip_serializing_if = "is_ground")]
    #[ts(optional, as = "Option<u16>")]
    pub elevation: u16,
    /// Держится в воздухе сам (а не стоит на крыше или балконе).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub flying: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub aura: Option<TokenAura>,
    /// Куда смотрит токен, градусы по часовой стрелке от «вверх»;
    /// `None` — направление не показывается.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub facing: Option<u16>,
    /// Отношение к героям: цвет обводки на карте. `None` — по умолчанию
    /// (герои и их существа — свои, остальные — враги).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub disposition: Option<Disposition>,
}

fn is_ground(feet: &u16) -> bool {
    *feet == 0
}

/// Отношение токена к героям: цвет обводки; система может не считать врагом
/// того, кто отмечен союзником или нейтральным.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Disposition {
    Friendly,
    Neutral,
    Hostile,
}

/// Самая большая высота токена, футы.
pub const MAX_ELEVATION: u16 = 1000;

impl Token {
    /// Значение ресурса системы на токене.
    pub fn resource(&self, id: &str) -> Option<combat::ResourceValue> {
        self.resources.get(id).copied()
    }

    /// Поставить или убрать ресурс.
    pub fn set_resource(&mut self, id: &str, value: Option<combat::ResourceValue>) {
        match value {
            Some(v) => {
                self.resources.insert(id.to_owned(), v);
            }
            None => {
                self.resources.remove(id);
            }
        }
    }
}

/// Круг вокруг токена: аура, радиус света героя, зона угрозы.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TokenAura {
    /// Радиус от края токена, футы.
    pub feet: u16,
    pub color: String,
    /// Видят все; иначе только мастер, игрокам аура не отправляется.
    pub public: bool,
}

/// Поля токена, которые задаёт мастер при создании и правке.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TokenDraft {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub image: Option<String>,
    pub name: String,
    pub col: i32,
    pub row: i32,
    pub size: u8,
    pub color: String,
    pub owner: Option<String>,
    pub hidden: bool,
    #[serde(default)]
    pub character: Option<String>,
    #[serde(default)]
    pub resources: std::collections::BTreeMap<String, combat::ResourceValue>,
    #[serde(default)]
    pub bars: Vec<String>,
    /// Хиты из заготовок до полос.
    #[serde(default, rename = "hp", skip_serializing_if = "Option::is_none")]
    #[ts(skip)]
    pub legacy_hp: Option<combat::ResourceValue>,
    #[serde(default)]
    pub conditions: Vec<String>,
    #[serde(default)]
    pub stat: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub vision: Option<vision::TokenVision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub template: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub aura: Option<TokenAura>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub facing: Option<u16>,
    /// Отношение к героям: цвет обводки на карте. `None` — по умолчанию
    /// (герои и их существа — свои, остальные — враги).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub disposition: Option<Disposition>,
}

/// Картинка-объект на сцене (мебель, декор); координаты — пиксели сцены.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SceneObject {
    pub id: String,
    pub asset: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Поворот вокруг середины, градусы по часовой стрелке.
    #[serde(default, skip_serializing_if = "no_turn")]
    #[ts(as = "Option<u16>", optional)]
    pub rotation: u16,
    /// Скрыт от игроков: им не отправляется.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub hidden: bool,
    /// Крыша или крона: над токенами, исчезает для игрока, чей герой внутри.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub roof: bool,
    /// Порядок рисования: больше — выше.
    #[serde(default, skip_serializing_if = "no_order")]
    #[ts(as = "Option<i32>", optional)]
    pub order: i32,
    /// Данные игровой системы на объекте (у D&D — сундук), как у токена.
    #[serde(flatten)]
    #[ts(skip)]
    pub system: SystemData,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ObjectDraft {
    pub asset: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Поворот вокруг середины, градусы по часовой стрелке.
    #[serde(default, skip_serializing_if = "no_turn")]
    #[ts(as = "Option<u16>", optional)]
    pub rotation: u16,
    /// Скрыт от игроков: им не отправляется.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub hidden: bool,
    /// Крыша или крона: над токенами, исчезает для игрока, чей герой внутри.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub roof: bool,
    /// Порядок рисования: больше — выше.
    #[serde(default, skip_serializing_if = "no_order")]
    #[ts(as = "Option<i32>", optional)]
    pub order: i32,
}

fn no_turn(v: &u16) -> bool {
    *v == 0
}

fn no_order(v: &i32) -> bool {
    *v == 0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum NoteMechanism {
    Lever {
        door: String,
    },
    Trap {
        armed: bool,
        /// Ловушку обнаружили или она сработала: игроки видят её метку.
        #[serde(default)]
        #[ts(optional)]
        found: Option<bool>,
    },
}

/// Найденная ловушка глазами игрока: только место и взведена ли.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TrapMark {
    pub id: String,
    pub x: f32,
    pub y: f32,
    pub armed: bool,
}

impl Note {
    /// Метка ловушки для игроков, если ловушку уже нашли.
    pub fn trap_mark(&self) -> Option<TrapMark> {
        match self.mechanism {
            Some(NoteMechanism::Trap {
                armed,
                found: Some(true),
            }) => Some(TrapMark {
                id: self.id.clone(),
                x: self.x,
                y: self.y,
                armed,
            }),
            _ => None,
        }
    }
}

/// Заметка мастера на карте (игрокам не отправляется никогда); координаты — пиксели сцены.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Note {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub mechanism: Option<NoteMechanism>,
    pub id: String,
    pub x: f32,
    pub y: f32,
    pub title: String,
    pub text: String,
    /// Данные игровой системы на заметке (у D&D — правила ловушки).
    #[serde(flatten)]
    #[ts(skip)]
    pub system: SystemData,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NoteDraft {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub mechanism: Option<NoteMechanism>,
    pub x: f32,
    pub y: f32,
    pub title: String,
    pub text: String,
}

/// Заготовка токена в библиотеке мира: персонаж мастера (тип `npc`).
pub type TokenTemplate = Actor<TemplateData>;

/// Тип записи персонажа для заготовок токенов.
pub const NPC_KIND: &str = "npc";

/// Как выглядит токен заготовки. НПЦ — та же заготовка с неполным листом:
/// хиты, заметки, существо бестиария и данные системы (у D&D — КЗ и атаки).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TemplateData {
    pub size: u8,
    pub color: String,
    /// Подпись в списке: «ПО ¼ · маленький», «NPC мира».
    pub note: String,
    #[serde(default, skip_serializing_if = "TemplateNpc::is_empty")]
    #[ts(optional, as = "Option<_>")]
    pub npc: TemplateNpc,
}

/// Неполный лист НПЦ в заготовке; токену при постановке переходят хиты и бестиарий.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TemplateNpc {
    /// Существо бестиария, из которого сделан НПЦ (иллюстрация, скорость, спасброски).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub stat: Option<String>,
    /// Ресурсы токена (у D&D — `hp`).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    #[ts(optional, as = "Option<_>")]
    pub resources: std::collections::BTreeMap<String, combat::ResourceValue>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<_>")]
    pub bars: Vec<String>,
    /// Заметки мастера: кто это, что знает, чего хочет.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(optional, as = "Option<_>")]
    pub notes: String,
    /// Данные системы (у D&D — `{ ac, attacks }`); ядро их не разбирает.
    #[serde(default, skip_serializing_if = "SystemData::is_empty")]
    #[ts(optional, as = "Option<_>")]
    pub data: SystemData,
}

impl TemplateNpc {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TemplateDraft {
    pub name: String,
    pub size: u8,
    pub color: String,
    pub note: String,
    /// Портрет НПЦ (загруженная картинка мира) — им же рисуется токен.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub img: Option<String>,
    #[serde(default, skip_serializing_if = "TemplateNpc::is_empty")]
    #[ts(optional, as = "Option<_>")]
    pub npc: TemplateNpc,
}

// ---------------------------------------------------------------------------
// Летопись и кубы
// ---------------------------------------------------------------------------

/// Кому адресовано сообщение или бросок.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum Audience {
    /// Видят все.
    Public,
    /// Видят автор и мастер. Тайный бросок мастера игроки видят как «???».
    Master,
    /// Видят автор, адресаты и мастер.
    Whisper { to: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChatEntry {
    pub id: u32,
    /// Время, мс с начала эпохи.
    #[ts(type = "number")]
    pub at: i64,
    pub author: Author,
    pub audience: Audience,
    pub body: ChatBody,
    /// Кнопки карточки, которые объявила система («Применить урон»,
    /// «Половину»). Нажатие — намерение [`ClientMsg::ChatButton`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buttons: Vec<CardButton>,
    /// Текст набран человеком: клиент не переводит его на язык интерфейса.
    #[serde(default)]
    pub said: bool,
}

/// Кнопка под записью летописи.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CardButton {
    /// Что сделать — решает система.
    pub id: String,
    pub label: String,
    /// Кто может нажать.
    #[serde(default)]
    pub who: ButtonWho,
    /// Нужны выбранные на карте токены (цели).
    #[serde(default)]
    pub targets: bool,
}

/// Кому доступна кнопка карточки.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ButtonWho {
    /// Только мастеру.
    #[default]
    Master,
    /// Мастеру и автору записи.
    Author,
    /// Всем, кто видит запись.
    Everyone,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Author {
    pub id: String,
    pub name: String,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum ChatBody {
    Strike {
        outcome: Box<combat::StrikeOutcome>,
    },
    Text {
        text: String,
    },
    Roll {
        label: Option<String>,
        roll: RollResult,
        /// Урон или лечение: такой бросок можно «Применить» к токенам.
        #[serde(default)]
        #[ts(optional)]
        effect: Option<combat::RollEffect>,
    },
    /// Тайный бросок мастера глазами игрока: результат скрыт.
    SecretRoll {
        label: Option<String>,
    },
    /// Мастер просит героев бросить (проверку, спасбросок). Что бросать,
    /// задаёт игровая система в `roll`; ядро только хранит и показывает ответы.
    Request {
        label: String,
        /// Сложность; игроки её не видят, если `hide_dc`.
        #[serde(default)]
        #[ts(optional)]
        dc: Option<i32>,
        #[serde(default, rename = "hideDc")]
        #[ts(rename = "hideDc")]
        hide_dc: bool,
        roll: actor::SystemData,
        answers: Vec<RequestAnswer>,
    },
}

/// Ответ героя на запрос броска.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RequestAnswer {
    pub hero: String,
    pub name: String,
    /// Итог броска; `None` — ещё не бросал.
    pub total: Option<i32>,
    /// Прошёл ли СЛ (если она задана).
    pub success: Option<bool>,
    /// Чем ещё можно исправить неудачу.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<RollFix>>", optional)]
    pub fixes: Vec<RollFix>,
    /// Что для этого уже потрачено.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub used: Vec<String>,
    /// Бросок, пока его можно исправить.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub roll: Option<RollResult>,
}

/// Умение, которым герой исправит неудачный бросок.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RollFix {
    pub id: String,
    pub label: String,
}

/// Результат броска (считает сервер).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RollResult {
    /// Формула в нормализованном виде: `2d20kh1+5`.
    pub formula: String,
    pub total: i32,
    pub terms: Vec<RollTerm>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum RollTerm {
    Dice {
        negative: bool,
        count: u32,
        sides: u32,
        /// `kh1`, `dl1`… или `None`.
        keep: Option<String>,
        dice: Vec<DieRoll>,
        subtotal: i32,
    },
    Flat {
        negative: bool,
        value: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DieRoll {
    pub value: u32,
    pub kept: bool,
}

// ---------------------------------------------------------------------------
// Окно мастера (Tauri)
// ---------------------------------------------------------------------------

/// Сетевой интерфейс ПК мастера, по которому игроки могут подключиться.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NetInterface {
    pub name: String,
    pub ip: String,
    /// Подпись для мастера: «Локальная сеть», «Radmin VPN», «ZeroTier», «Hamachi»…
    pub label: String,
}

/// Мир в списке библиотеки (окно мастера).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WorldInfo {
    pub id: String,
    pub name: String,
    pub campaigns: u32,
    pub scenes: u32,
    /// Время последнего изменения, мс с начала эпохи.
    #[ts(type = "number")]
    pub modified: i64,
    pub open: bool,
    /// Игровая система мира: id и название.
    pub system_id: String,
    pub system: String,
    /// Картинка для карточки: выбранная мастером или карта первой сцены.
    pub picture: Option<String>,
}

/// Игровая система в окне «Игровые системы».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SystemEntry {
    /// Для пакета, который не загрузился, — имя файла или папки.
    pub id: String,
    pub title: String,
    pub version: String,
    pub description: String,
    pub author: String,
    /// Пришла с приложением (удалить нельзя).
    pub builtin: bool,
    /// Почему система не работает (`None` — исправна).
    pub problem: Option<String>,
}

/// Мир или кампания, открытые мастером для обмена по локальной сети.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LanOffer {
    pub id: String,
    pub name: String,
    pub campaign: bool,
    pub host: String,
    pub port: u16,
}

/// Состояние «Врат» (локального сервера) для окна мастера.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GateStatus {
    pub running: bool,
    pub port: u16,
    pub password: String,
    pub interfaces: Vec<NetInterface>,
    pub players: Vec<PlayerInfo>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_msg_json_shape() {
        let m: ClientMsg =
            serde_json::from_str(r#"{"type":"join","name":"Аня","password":"x"}"#).unwrap();
        assert_eq!(
            m,
            ClientMsg::Join {
                name: "Аня".into(),
                password: "x".into()
            }
        );
        let m: ClientMsg = serde_json::from_str(
            r#"{"type":"roll","formula":"1d20","label":null,"audience":{"kind":"whisper","to":["a"]}}"#,
        )
        .unwrap();
        assert!(matches!(
            m,
            ClientMsg::Roll {
                audience: Audience::Whisper { .. },
                ..
            }
        ));
        // Поля вариантов — в camelCase, как и у структур.
        let m: ClientMsg =
            serde_json::from_str(r#"{"type":"setActiveScene","sceneId":"s1"}"#).unwrap();
        assert_eq!(
            m,
            ClientMsg::SetActiveScene {
                scene_id: "s1".into()
            }
        );
    }

    #[test]
    fn server_msg_json_shape() {
        let s = serde_json::to_string(&ServerMsg::Rejected {
            reason: RejectReason::WrongPassword,
        })
        .unwrap();
        assert_eq!(s, r#"{"type":"rejected","reason":"wrongPassword"}"#);
        let s = serde_json::to_string(&ServerMsg::TokenRemove {
            scene_id: "s".into(),
            id: "t".into(),
        })
        .unwrap();
        assert_eq!(s, r#"{"type":"tokenRemove","sceneId":"s","id":"t"}"#);
    }

    #[test]
    fn old_scene_json_still_loads() {
        // Сцены, сохранённые этапом 1, — без кампании, слоёв и вида сетки.
        let s: Scene = serde_json::from_str(
            r#"{"id":"main","name":"Сцена","map":null,"grid":{"size":70,"offsetX":0,"offsetY":0,"feet":5,"cols":30,"rows":20}}"#,
        )
        .unwrap();
        assert_eq!(s.grid.kind, GridKind::Square);
        assert!(s.layers.background.locked);
        assert!(s.campaign_id.is_empty());
    }

    #[test]
    fn old_scene_loads_and_drops_obsolete_combat_switches() {
        let scene: Scene = serde_json::from_str(
            r#"{"id":"s","name":"Бой","map":null,"manualCombat":true,"shotInterception":true,"grid":{"size":70,"offsetX":0,"offsetY":0,"feet":5,"cols":30,"rows":20}}"#,
        ).unwrap();
        let saved = serde_json::to_value(scene).unwrap();
        assert!(saved.get("shotInterception").is_none());
        assert!(saved.get("manualCombat").is_none());
    }
}
