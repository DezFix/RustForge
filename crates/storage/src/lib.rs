//! Хранилище мира: один файл SQLite + папка `assets/` с картинками.
//!
//! Сущности хранятся как JSON в колонке `data` — схема протокола меняется
//! быстрее, чем хочется писать миграции на каждое поле.

mod archive;
mod backups;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OptionalExtension, params};
use rustforge_protocol::campaign::{Encounter, Handout, NotesVersion, Quest, SessionEvent};
use rustforge_protocol::drawing::Drawing;
use rustforge_protocol::mechanism::Mechanism;
use rustforge_protocol::tables::RollTable;
use rustforge_protocol::vision::{Light, Wall};
use rustforge_protocol::wiki::PackFile;
use rustforge_protocol::zone::Zone;
use rustforge_protocol::{
    Campaign, ChatEntry, ItemRecord, Note, Scene, SceneObject, Token, TokenTemplate,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};

pub use archive::{
    MAX_ARCHIVE_SIZE, export_campaign, export_shared_world, export_world, import_world,
};
pub use backups::{BACKUPS_DIR, Backup, KEEP, backup_to_world, backups};

const SCHEMA_VERSION: i32 = 13;
pub const DB_FILE: &str = "world.sqlite";
pub const ASSETS_DIR: &str = "assets";

/// Игрок, зарегистрированный в мире (живёт между запусками).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPlayer {
    pub id: String,
    pub name: String,
    pub token: String,
    pub color: String,
}

/// Статья мира в хранилище.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WorldArticle {
    pub id: String,
    pub draft: rustforge_protocol::wiki::WikiDraft,
}

/// Таблицы вида `(id, [scene_id,] data JSON)`.
#[derive(Debug, Clone, Copy)]
enum Kind {
    Scenes,
    Campaigns,
    Tokens,
    Objects,
    Notes,
    Templates,
    Characters,
    Articles,
    Walls,
    Lights,
    Fog,
    Recipes,
    Items,
    Drawings,
    Packs,
    RollTables,
    Mechanisms,
    Zones,
    Encounters,
    Quests,
    Handouts,
}

impl Kind {
    fn table(self) -> &'static str {
        match self {
            Self::Scenes => "scenes",
            Self::Campaigns => "campaigns",
            Self::Tokens => "tokens",
            Self::Objects => "objects",
            Self::Notes => "notes",
            Self::Templates => "templates",
            Self::Characters => "characters",
            Self::Articles => "articles",
            Self::Walls => "walls",
            Self::Lights => "lights",
            Self::Fog => "fog",
            Self::Recipes => "recipes",
            Self::Items => "items",
            Self::Drawings => "drawings",
            Self::Packs => "packs",
            Self::RollTables => "roll_tables",
            Self::Mechanisms => "mechanisms",
            Self::Zones => "zones",
            Self::Encounters => "encounters",
            Self::Quests => "quests",
            Self::Handouts => "handouts",
        }
    }
}

pub struct Store {
    conn: Connection,
    dir: PathBuf,
    assets: PathBuf,
    /// Делать ли копии базы при открытии и закрытии.
    backups: bool,
}

impl Drop for Store {
    /// Копия на выходе: сохраняем состояние сессии, даже если приложение закрыли.
    fn drop(&mut self) {
        if self.backups {
            let _ = self.backup_rotate(KEEP);
        }
    }
}

impl Store {
    /// Открыть (или создать) мир в папке `dir`.
    pub fn open(dir: &Path) -> Result<Self> {
        let mut store = Self::open_briefly(dir)?;
        store.backups = true;
        // Копия на входе: даже если следующий запуск что-то испортит, есть куда вернуться.
        let _ = store.backup_rotate(KEEP);
        Ok(store)
    }

    /// Открыть мир на минуту — для полки миров или архива. Копии базы не
    /// делаются, иначе такие открытия вытеснили бы копии настоящих игр.
    pub fn open_briefly(dir: &Path) -> Result<Self> {
        let assets = dir.join(ASSETS_DIR);
        std::fs::create_dir_all(&assets)
            .with_context(|| format!("не удалось создать {}", assets.display()))?;
        let conn = Connection::open(dir.join(DB_FILE))?;
        Self::init(conn, dir.to_owned(), assets)
    }

    /// Папка мира.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn init(conn: Connection, dir: PathBuf, assets: PathBuf) -> Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        let version: i32 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version > SCHEMA_VERSION {
            bail!("мир создан более новой версией приложения");
        }
        if version < 1 {
            conn.execute_batch(
                "CREATE TABLE players (
                     id TEXT PRIMARY KEY, name TEXT NOT NULL, token TEXT NOT NULL UNIQUE,
                     color TEXT NOT NULL, created INTEGER NOT NULL);
                 CREATE TABLE scenes (id TEXT PRIMARY KEY, data TEXT NOT NULL);
                 CREATE TABLE tokens (
                     id TEXT PRIMARY KEY, scene_id TEXT NOT NULL, data TEXT NOT NULL);
                 CREATE INDEX tokens_scene ON tokens(scene_id);
                 CREATE TABLE chat (id INTEGER PRIMARY KEY, data TEXT NOT NULL);
                 PRAGMA user_version = 1;",
            )?;
        }
        if version < 2 {
            conn.execute_batch(
                "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 CREATE TABLE campaigns (id TEXT PRIMARY KEY, data TEXT NOT NULL);
                 CREATE TABLE objects (
                     id TEXT PRIMARY KEY, scene_id TEXT NOT NULL, data TEXT NOT NULL);
                 CREATE INDEX objects_scene ON objects(scene_id);
                 CREATE TABLE notes (
                     id TEXT PRIMARY KEY, scene_id TEXT NOT NULL, data TEXT NOT NULL);
                 CREATE INDEX notes_scene ON notes(scene_id);
                 CREATE TABLE templates (id TEXT PRIMARY KEY, data TEXT NOT NULL);
                 PRAGMA user_version = 2;",
            )?;
        }
        if version < 3 {
            conn.execute_batch(
                "CREATE TABLE characters (id TEXT PRIMARY KEY, data TEXT NOT NULL);
                 PRAGMA user_version = 3;",
            )?;
        }
        if version < 4 {
            conn.execute_batch(
                "CREATE TABLE articles (id TEXT PRIMARY KEY, data TEXT NOT NULL);
                 PRAGMA user_version = 4;",
            )?;
        }
        if version < 5 {
            conn.execute_batch(
                "CREATE TABLE walls (
                     id TEXT PRIMARY KEY, scene_id TEXT NOT NULL, data TEXT NOT NULL);
                 CREATE INDEX walls_scene ON walls(scene_id);
                 CREATE TABLE lights (
                     id TEXT PRIMARY KEY, scene_id TEXT NOT NULL, data TEXT NOT NULL);
                 CREATE INDEX lights_scene ON lights(scene_id);
                 CREATE TABLE fog (id TEXT PRIMARY KEY, data TEXT NOT NULL);
                 PRAGMA user_version = 5;",
            )?;
        }
        if version < 6 {
            conn.execute_batch(
                "CREATE TABLE wiki_art (id TEXT PRIMARY KEY, asset TEXT NOT NULL);
                 PRAGMA user_version = 6;",
            )?;
        }
        if version < 7 {
            conn.execute_batch(
                "CREATE TABLE recipes (id TEXT PRIMARY KEY, data TEXT NOT NULL);
                 PRAGMA user_version = 7;",
            )?;
        }
        if version < 8 {
            // Общие записи ядра: у персонажей появился тип (герой игрока или
            // заготовка мастера), предметы мира лежат отдельно.
            conn.execute_batch(
                "CREATE TABLE items (id TEXT PRIMARY KEY, data TEXT NOT NULL);
                 UPDATE characters SET data = json_set(data, '$.type', 'hero')
                     WHERE json_extract(data, '$.type') IS NULL;
                 UPDATE templates SET data = json_set(data, '$.type', 'npc')
                     WHERE json_extract(data, '$.type') IS NULL;
                 PRAGMA user_version = 8;",
            )?;
        }
        if version < 9 {
            // Рисунки участников на сценах.
            conn.execute_batch(
                "CREATE TABLE drawings (
                     id TEXT PRIMARY KEY, scene_id TEXT NOT NULL, data TEXT NOT NULL);
                 CREATE INDEX drawings_scene ON drawings(scene_id);
                 PRAGMA user_version = 9;",
            )?;
        }
        if version < 10 {
            // Пакеты компендиумов мира и таблицы случайных результатов.
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS packs (id TEXT PRIMARY KEY, data TEXT NOT NULL);
                 CREATE TABLE IF NOT EXISTS roll_tables (id TEXT PRIMARY KEY, data TEXT NOT NULL);
                 PRAGMA user_version = 10;",
            )?;
        }
        if version < 11 {
            // Механизмы на сценах: рычаги, кнопки, нажимные плиты.
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS mechanisms (
                     id TEXT PRIMARY KEY, scene_id TEXT NOT NULL, data TEXT NOT NULL);
                 CREATE INDEX IF NOT EXISTS mechanisms_scene ON mechanisms(scene_id);
                 PRAGMA user_version = 11;",
            )?;
        }
        if version < 12 {
            // Зоны на сценах: переходы и события.
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS zones (
                     id TEXT PRIMARY KEY, scene_id TEXT NOT NULL, data TEXT NOT NULL);
                 CREATE INDEX IF NOT EXISTS zones_scene ON zones(scene_id);
                 PRAGMA user_version = 12;",
            )?;
        }
        if version < 13 {
            // Ведение кампании: встречи, задания, показанное игрокам,
            // события сессии для итогов и версии заметок группы.
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS encounters (id TEXT PRIMARY KEY, data TEXT NOT NULL);
                 CREATE TABLE IF NOT EXISTS quests (id TEXT PRIMARY KEY, data TEXT NOT NULL);
                 CREATE TABLE IF NOT EXISTS handouts (id TEXT PRIMARY KEY, data TEXT NOT NULL);
                 CREATE TABLE IF NOT EXISTS session_log (
                     id INTEGER PRIMARY KEY, at INTEGER NOT NULL, data TEXT NOT NULL);
                 CREATE TABLE IF NOT EXISTS party_notes (id INTEGER PRIMARY KEY, data TEXT NOT NULL);
                 PRAGMA user_version = 13;",
            )?;
        }
        Ok(Self {
            conn,
            dir,
            assets,
            backups: false,
        })
    }

    // --- настройки мира ---

    pub fn meta(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    }

    /// Все настройки мира: (ключ, значение).
    pub fn metas(&self) -> Result<Vec<(String, String)>> {
        let mut st = self
            .conn
            .prepare("SELECT key, value FROM meta ORDER BY key")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [key, value],
        )?;
        Ok(())
    }

    // --- игроки ---

    pub fn players(&self) -> Result<Vec<StoredPlayer>> {
        let mut st = self
            .conn
            .prepare("SELECT id, name, token, color FROM players ORDER BY created, rowid")?;
        let rows = st.query_map([], |r| {
            Ok(StoredPlayer {
                id: r.get(0)?,
                name: r.get(1)?,
                token: r.get(2)?,
                color: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn delete_player(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM players WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn add_player(&self, p: &StoredPlayer, created_ms: i64) -> Result<()> {
        self.conn.execute(
            "INSERT INTO players (id, name, token, color, created) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![p.id, p.name, p.token, p.color, created_ms],
        )?;
        Ok(())
    }

    // --- кампании, сцены, шаблоны ---

    pub fn campaigns(&self) -> Result<Vec<Campaign>> {
        self.all(Kind::Campaigns)
    }
    pub fn save_campaign(&self, c: &Campaign) -> Result<()> {
        self.put(Kind::Campaigns, &c.id, None, c)
    }
    pub fn delete_campaign(&self, id: &str) -> Result<()> {
        self.remove(Kind::Campaigns, id)
    }

    pub fn scenes(&self) -> Result<Vec<Scene>> {
        self.all(Kind::Scenes)
    }
    pub fn save_scene(&self, scene: &Scene) -> Result<()> {
        self.put(Kind::Scenes, &scene.id, None, scene)
    }

    /// Удалить сцену вместе с токенами, объектами и заметками.
    pub fn delete_scene(&self, id: &str) -> Result<()> {
        self.delete_scene_and_update(id, |_| Ok(()))
    }

    pub fn delete_scene_and_update(
        &self,
        id: &str,
        update: impl FnOnce(&Self) -> Result<()>,
    ) -> Result<()> {
        self.transaction(|store| {
            for t in [
                "tokens",
                "objects",
                "notes",
                "walls",
                "lights",
                "drawings",
                "mechanisms",
                "zones",
            ] {
                store
                    .conn
                    .execute(&format!("DELETE FROM {t} WHERE scene_id = ?1"), [id])?;
            }
            store.conn.execute("DELETE FROM fog WHERE id = ?1", [id])?;
            store
                .conn
                .execute("DELETE FROM fog WHERE id = ?1", [explored_key(id)])?;
            store
                .conn
                .execute("DELETE FROM scenes WHERE id = ?1", [id])?;
            update(store)
        })
    }

    pub fn templates(&self) -> Result<Vec<TokenTemplate>> {
        self.all(Kind::Templates)
    }
    pub fn save_template(&self, t: &TokenTemplate) -> Result<()> {
        self.put(Kind::Templates, &t.id, None, t)
    }
    pub fn delete_template(&self, id: &str) -> Result<()> {
        self.remove(Kind::Templates, id)
    }

    // --- герои ---

    /// Герои. Их содержимое задаёт игровая система; хранилище его не разбирает.
    pub fn characters<T: DeserializeOwned>(&self) -> Result<Vec<T>> {
        self.all(Kind::Characters)
    }
    pub fn save_character<T: Serialize>(&self, id: &str, c: &T) -> Result<()> {
        self.put(Kind::Characters, id, None, c)
    }
    pub fn delete_character(&self, id: &str) -> Result<()> {
        self.remove(Kind::Characters, id)
    }

    /// Рецепты игровой системы (содержимое хранилище не разбирает).
    pub fn recipes<T: DeserializeOwned>(&self) -> Result<Vec<T>> {
        self.all(Kind::Recipes)
    }

    pub fn save_recipe<T: Serialize>(&self, id: &str, recipe: &T) -> Result<()> {
        self.put(Kind::Recipes, id, None, recipe)
    }

    pub fn delete_recipe(&self, id: &str) -> Result<()> {
        self.remove(Kind::Recipes, id)
    }

    // --- предметы мира ---

    /// Предметы мира. Их данные задаёт игровая система; хранилище их не разбирает.
    pub fn items(&self) -> Result<Vec<ItemRecord>> {
        self.all(Kind::Items)
    }

    pub fn save_item(&self, item: &ItemRecord) -> Result<()> {
        self.put(Kind::Items, &item.id, None, item)
    }

    pub fn delete_item(&self, id: &str) -> Result<()> {
        self.remove(Kind::Items, id)
    }

    // --- пакеты компендиумов мира ---

    pub fn packs(&self) -> Result<Vec<PackFile>> {
        self.all(Kind::Packs)
    }

    pub fn save_pack(&self, pack: &PackFile) -> Result<()> {
        self.put(Kind::Packs, &pack.id, None, pack)
    }

    pub fn delete_pack(&self, id: &str) -> Result<()> {
        self.remove(Kind::Packs, id)
    }

    // --- таблицы случайных результатов ---

    pub fn roll_tables(&self) -> Result<Vec<RollTable>> {
        self.all(Kind::RollTables)
    }

    pub fn save_roll_table(&self, table: &RollTable) -> Result<()> {
        self.put(Kind::RollTables, &table.id, None, table)
    }

    pub fn delete_roll_table(&self, id: &str) -> Result<()> {
        self.remove(Kind::RollTables, id)
    }

    // --- ведение кампании ---

    pub fn encounters(&self) -> Result<Vec<Encounter>> {
        self.all(Kind::Encounters)
    }
    pub fn save_encounter(&self, e: &Encounter) -> Result<()> {
        self.put(Kind::Encounters, &e.id, None, e)
    }
    pub fn delete_encounter(&self, id: &str) -> Result<()> {
        self.remove(Kind::Encounters, id)
    }

    pub fn quests(&self) -> Result<Vec<Quest>> {
        self.all(Kind::Quests)
    }
    pub fn save_quest(&self, q: &Quest) -> Result<()> {
        self.put(Kind::Quests, &q.id, None, q)
    }
    pub fn delete_quest(&self, id: &str) -> Result<()> {
        self.remove(Kind::Quests, id)
    }

    pub fn handouts(&self) -> Result<Vec<Handout>> {
        self.all(Kind::Handouts)
    }
    pub fn save_handout(&self, h: &Handout) -> Result<()> {
        self.put(Kind::Handouts, &h.id, None, h)
    }
    pub fn delete_handout(&self, id: &str) -> Result<()> {
        self.remove(Kind::Handouts, id)
    }

    /// Записать событие сессии (для итогов).
    pub fn log_session(&self, at: i64, event: &SessionEvent) -> Result<()> {
        self.conn.execute(
            "INSERT INTO session_log (at, data) VALUES (?1, ?2)",
            params![at, serde_json::to_string(event)?],
        )?;
        Ok(())
    }

    /// События с момента `since`, старые — первыми.
    pub fn session_events(&self, since: i64) -> Result<Vec<SessionEvent>> {
        self.load(
            "SELECT data FROM session_log WHERE at >= ?1 ORDER BY id",
            [since],
        )
    }

    /// Последние `limit` версий заметок группы, новые — первыми.
    pub fn notes_versions(&self, limit: u32) -> Result<Vec<NotesVersion>> {
        self.load(
            "SELECT data FROM party_notes ORDER BY id DESC LIMIT ?1",
            [limit],
        )
    }

    /// Сохранить версию заметок (та же `id` — переписать) и забыть старые сверх `keep`.
    pub fn save_notes(&self, v: &NotesVersion, keep: u32) -> Result<()> {
        self.conn.execute(
            "INSERT INTO party_notes (id, data) VALUES (?1, ?2)
             ON CONFLICT(id) DO UPDATE SET data = excluded.data",
            params![v.id, serde_json::to_string(v)?],
        )?;
        self.conn.execute(
            "DELETE FROM party_notes WHERE id <= ?1",
            [i64::from(v.id) - i64::from(keep)],
        )?;
        Ok(())
    }

    pub fn transaction(&self, save: impl FnOnce(&Self) -> Result<()>) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        save(self)?;
        tx.commit()?;
        Ok(())
    }

    // --- статьи вики «Мой мир» ---

    pub fn articles(&self) -> Result<Vec<WorldArticle>> {
        self.all(Kind::Articles)
    }
    pub fn save_article(&self, a: &WorldArticle) -> Result<()> {
        self.put(Kind::Articles, &a.id, None, a)
    }
    /// Удалить статью вместе с её иллюстрацией и предметом мира с тем же id.
    pub fn delete_article(&self, id: &str) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM articles WHERE id = ?1", [id])?;
        tx.execute("DELETE FROM wiki_art WHERE id = ?1", [id])?;
        tx.execute("DELETE FROM items WHERE id = ?1", [id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn wiki_art(&self) -> Result<Vec<(String, String)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, asset FROM wiki_art ORDER BY id")?;
        Ok(stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn save_wiki_art(&self, id: &str, asset: Option<&str>) -> Result<()> {
        if let Some(asset) = asset {
            self.conn.execute(
                "INSERT INTO wiki_art (id, asset) VALUES (?1, ?2)
                 ON CONFLICT(id) DO UPDATE SET asset = excluded.asset",
                [id, asset],
            )?;
        } else {
            self.conn
                .execute("DELETE FROM wiki_art WHERE id = ?1", [id])?;
        }
        Ok(())
    }

    // --- содержимое сцен ---

    pub fn tokens(&self, scene_id: &str) -> Result<Vec<Token>> {
        self.in_scene(Kind::Tokens, scene_id)
    }
    pub fn save_token(&self, scene_id: &str, token: &Token) -> Result<()> {
        self.put(Kind::Tokens, &token.id, Some(scene_id), token)
    }

    pub fn delete_token(&self, id: &str) -> Result<()> {
        self.remove(Kind::Tokens, id)
    }

    pub fn objects(&self, scene_id: &str) -> Result<Vec<SceneObject>> {
        self.in_scene(Kind::Objects, scene_id)
    }
    pub fn save_object(&self, scene_id: &str, o: &SceneObject) -> Result<()> {
        self.put(Kind::Objects, &o.id, Some(scene_id), o)
    }
    pub fn delete_object(&self, id: &str) -> Result<()> {
        self.remove(Kind::Objects, id)
    }

    pub fn notes(&self, scene_id: &str) -> Result<Vec<Note>> {
        self.in_scene(Kind::Notes, scene_id)
    }
    pub fn save_note(&self, scene_id: &str, n: &Note) -> Result<()> {
        self.put(Kind::Notes, &n.id, Some(scene_id), n)
    }
    pub fn delete_note(&self, id: &str) -> Result<()> {
        self.remove(Kind::Notes, id)
    }

    pub fn walls(&self, scene_id: &str) -> Result<Vec<Wall>> {
        self.in_scene(Kind::Walls, scene_id)
    }
    pub fn save_wall(&self, scene_id: &str, w: &Wall) -> Result<()> {
        self.put(Kind::Walls, &w.id, Some(scene_id), w)
    }
    pub fn delete_wall(&self, id: &str) -> Result<()> {
        self.remove(Kind::Walls, id)
    }

    pub fn lights(&self, scene_id: &str) -> Result<Vec<Light>> {
        self.in_scene(Kind::Lights, scene_id)
    }
    pub fn save_light(&self, scene_id: &str, l: &Light) -> Result<()> {
        self.put(Kind::Lights, &l.id, Some(scene_id), l)
    }
    pub fn delete_light(&self, id: &str) -> Result<()> {
        self.remove(Kind::Lights, id)
    }

    pub fn mechanisms(&self, scene_id: &str) -> Result<Vec<Mechanism>> {
        self.in_scene(Kind::Mechanisms, scene_id)
    }
    pub fn save_mechanism(&self, scene_id: &str, m: &Mechanism) -> Result<()> {
        self.put(Kind::Mechanisms, &m.id, Some(scene_id), m)
    }
    pub fn delete_mechanism(&self, id: &str) -> Result<()> {
        self.remove(Kind::Mechanisms, id)
    }

    pub fn zones(&self, scene_id: &str) -> Result<Vec<Zone>> {
        self.in_scene(Kind::Zones, scene_id)
    }
    pub fn save_zone(&self, scene_id: &str, zone: &Zone) -> Result<()> {
        self.put(Kind::Zones, &zone.id, Some(scene_id), zone)
    }
    pub fn delete_zone(&self, id: &str) -> Result<()> {
        self.remove(Kind::Zones, id)
    }

    pub fn drawings(&self, scene_id: &str) -> Result<Vec<Drawing>> {
        self.in_scene(Kind::Drawings, scene_id)
    }
    pub fn save_drawing(&self, scene_id: &str, d: &Drawing) -> Result<()> {
        self.put(Kind::Drawings, &d.id, Some(scene_id), d)
    }
    /// Стереть рисунки по id одной транзакцией.
    pub fn delete_drawings(&self, ids: &[String]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        for id in ids {
            self.remove(Kind::Drawings, id)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Открытые клетки тумана сцены `[col, row]`.
    pub fn fog(&self, scene_id: &str) -> Result<Vec<[i32; 2]>> {
        let rows: Vec<Vec<[i32; 2]>> =
            self.load("SELECT data FROM fog WHERE id = ?1", [scene_id])?;
        Ok(rows.into_iter().next().unwrap_or_default())
    }
    pub fn save_fog(&self, scene_id: &str, cells: &[[i32; 2]]) -> Result<()> {
        self.put(Kind::Fog, scene_id, None, &cells)
    }
    /// Память тумана сцены: клетки, которые уже видели токены игроков.
    pub fn explored(&self, scene_id: &str) -> Result<Vec<[i32; 2]>> {
        self.fog(&explored_key(scene_id))
    }
    pub fn save_explored(&self, scene_id: &str, cells: &[[i32; 2]]) -> Result<()> {
        self.save_fog(&explored_key(scene_id), cells)
    }

    // --- летопись ---

    /// Последние `limit` записей, старые — первыми.
    pub fn chat_tail(&self, limit: u32) -> Result<Vec<ChatEntry>> {
        let mut entries: Vec<ChatEntry> =
            self.load("SELECT data FROM chat ORDER BY id DESC LIMIT ?1", [limit])?;
        entries.reverse();
        Ok(entries)
    }

    pub fn last_chat_id(&self) -> Result<u32> {
        let id: Option<u32> = self
            .conn
            .query_row("SELECT MAX(id) FROM chat", [], |r| r.get(0))
            .optional()?
            .flatten();
        Ok(id.unwrap_or(0))
    }

    pub fn append_chat(&self, entry: &ChatEntry) -> Result<()> {
        self.conn.execute(
            "INSERT INTO chat (id, data) VALUES (?1, ?2)",
            params![entry.id, serde_json::to_string(entry)?],
        )?;
        Ok(())
    }

    pub fn update_chat(&self, entry: &ChatEntry) -> Result<()> {
        self.conn.execute(
            "UPDATE chat SET data = ?2 WHERE id = ?1",
            params![entry.id, serde_json::to_string(entry)?],
        )?;
        Ok(())
    }

    // --- ассеты ---

    /// Сохранить файл; имя — хэш содержимого + расширение (одинаковые файлы не дублируются).
    pub fn put_asset(&self, bytes: &[u8], ext: &str) -> Result<String> {
        let ext = ext.to_ascii_lowercase();
        if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif") {
            bail!("неподдерживаемый формат картинки: {ext}");
        }
        self.write_asset(bytes, &ext)
    }

    /// Видео для анимированной карты: WebM или MP4.
    pub fn put_video(&self, bytes: &[u8]) -> Result<String> {
        if bytes.len() as u64 > MEDIA_MAX {
            bail!("видео больше 100 МБ");
        }
        let ext = video_format(bytes).context("поддерживаются WebM и MP4")?;
        self.write_asset(bytes, ext)
    }

    pub fn put_sound(&self, bytes: &[u8]) -> Result<String> {
        if bytes.len() > 12 * 1024 * 1024 {
            bail!("звук больше 12 МБ");
        }
        let ext = if bytes.starts_with(b"OggS") {
            "ogg"
        } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WAVE") {
            "wav"
        } else if bytes.starts_with(b"ID3")
            || bytes
                .get(..2)
                .is_some_and(|h| h[0] == 0xff && h[1] & 0xe0 == 0xe0)
        {
            "mp3"
        } else {
            bail!("поддерживаются WAV, MP3 и Ogg");
        };
        self.write_asset(bytes, ext)
    }

    fn write_asset(&self, bytes: &[u8], ext: &str) -> Result<String> {
        let name = hashed_name(bytes, ext);
        let path = self.assets.join(&name);
        if !path.exists() {
            std::fs::write(&path, bytes)?;
        }
        Ok(name)
    }

    /// Путь к ассету; `None`, если имя некорректно или файла нет.
    pub fn asset_path(&self, name: &str) -> Option<PathBuf> {
        let path = self.assets.join(name);
        (is_safe_asset_name(name) && path.is_file()).then_some(path)
    }

    /// Имена всех файлов медиатеки.
    pub fn asset_names(&self) -> Result<Vec<String>> {
        let mut names = Vec::new();
        for entry in std::fs::read_dir(&self.assets)? {
            let entry = entry?;
            if entry.file_type()?.is_file()
                && let Some(name) = entry.file_name().to_str()
                && is_safe_asset_name(name)
            {
                names.push(name.to_owned());
            }
        }
        names.sort();
        Ok(names)
    }

    /// Принять файлы, которые мастер положил в папку медиатеки сам: с именем
    /// не из латиницы или во вложенной папке. Файл получает имя ассета, а
    /// прежнее имя и папка возвращаются подписью. `false` — что-то ещё
    /// копируется, стоит зайти позже.
    pub fn adopt_files(&self) -> Result<(Vec<Adopted>, bool)> {
        let mut out = Vec::new();
        let mut done = true;
        for rel in media_listing(&self.assets).into_keys() {
            let ext = extension(&rel);
            let sound = SOUND_EXT.contains(&ext.as_str());
            let inner = rel.components().count() > 1;
            let safe = rel.to_str().is_some_and(is_safe_asset_name) && ext != "oga";
            if safe && !inner {
                continue;
            }
            let from = self.assets.join(&rel);
            let Ok(bytes) = std::fs::read(&from) else {
                done = false;
                continue;
            };
            if !(sound || looks_like_image(&bytes) || video_format(&bytes).is_some()) {
                continue;
            }
            let ext = if ext == "oga" { "ogg".to_owned() } else { ext };
            let asset = hashed_name(&bytes, &ext);
            let to = self.assets.join(&asset);
            // Тот же файл в медиатеке уже есть — лишняя копия не нужна.
            let moved = if to.exists() {
                std::fs::remove_file(&from)
            } else {
                std::fs::rename(&from, &to)
            };
            if moved.is_err() {
                done = false;
                continue;
            }
            let text = |s: Option<&std::ffi::OsStr>| {
                s.map(|s| s.to_string_lossy().trim().to_owned())
                    .unwrap_or_default()
            };
            out.push(Adopted {
                asset,
                name: text(rel.file_stem()),
                folder: rel
                    .parent()
                    .into_iter()
                    .flat_map(Path::components)
                    .map(|c| c.as_os_str().to_string_lossy().trim().to_owned())
                    .collect::<Vec<_>>()
                    .join("/"),
            });
        }
        Ok((out, done))
    }

    /// Целостная копия базы в файл (для архива), без журнала WAL.
    pub fn backup_to(&self, dest: &Path) -> Result<()> {
        if dest.exists() {
            std::fs::remove_file(dest)?;
        }
        let dest = dest
            .to_str()
            .context("путь к копии базы должен быть в UTF-8")?;
        self.conn.execute("VACUUM INTO ?1", [dest])?;
        Ok(())
    }

    // --- общее ---

    fn put<T: Serialize>(&self, kind: Kind, id: &str, scene: Option<&str>, v: &T) -> Result<()> {
        let data = serde_json::to_string(v)?;
        let t = kind.table();
        match scene {
            Some(scene) => self.conn.execute(
                &format!(
                    "INSERT INTO {t} (id, scene_id, data) VALUES (?1, ?2, ?3)
                     ON CONFLICT(id) DO UPDATE SET data = excluded.data, scene_id = excluded.scene_id"
                ),
                params![id, scene, data],
            )?,
            None => self.conn.execute(
                &format!(
                    "INSERT INTO {t} (id, data) VALUES (?1, ?2)
                     ON CONFLICT(id) DO UPDATE SET data = excluded.data"
                ),
                params![id, data],
            )?,
        };
        Ok(())
    }

    fn remove(&self, kind: Kind, id: &str) -> Result<()> {
        self.conn
            .execute(&format!("DELETE FROM {} WHERE id = ?1", kind.table()), [id])?;
        Ok(())
    }

    fn all<T: DeserializeOwned>(&self, kind: Kind) -> Result<Vec<T>> {
        self.load(
            &format!("SELECT data FROM {} ORDER BY rowid", kind.table()),
            [],
        )
    }

    fn in_scene<T: DeserializeOwned>(&self, kind: Kind, scene_id: &str) -> Result<Vec<T>> {
        self.load(
            &format!(
                "SELECT data FROM {} WHERE scene_id = ?1 ORDER BY rowid",
                kind.table()
            ),
            [scene_id],
        )
    }

    fn load<T: DeserializeOwned, P: rusqlite::Params>(&self, sql: &str, p: P) -> Result<Vec<T>> {
        let mut st = self.conn.prepare(sql)?;
        let rows = st.query_map(p, |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for data in rows {
            out.push(serde_json::from_str(&data?)?);
        }
        Ok(out)
    }
}

/// Файл, принятый из папки медиатеки.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adopted {
    pub asset: String,
    /// Имя файла без расширения.
    pub name: String,
    /// Вложенная папка («Карты/Леса») или пусто.
    pub folder: String,
}

const IMAGE_EXT: [&str; 5] = ["png", "jpg", "jpeg", "webp", "gif"];
const VIDEO_EXT: [&str; 2] = ["webm", "mp4"];
const SOUND_EXT: [&str; 4] = ["wav", "mp3", "ogg", "oga"];
/// Глубина вложенных папок и предел размера файла, который берёт медиатека.
const MEDIA_DEPTH: usize = 6;
const MEDIA_MAX: u64 = 100 * 1024 * 1024;

fn extension(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

fn hashed_name(bytes: &[u8], ext: &str) -> String {
    let hash = Sha256::digest(bytes);
    let hex: String = hash[..16].iter().map(|b| format!("{b:02x}")).collect();
    format!("{hex}.{ext}")
}

fn looks_like_image(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG")
        || bytes.starts_with(&[0xff, 0xd8, 0xff])
        || bytes.starts_with(b"GIF8")
        || bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP")
}

fn video_format(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
        Some("webm")
    } else if bytes.get(4..8) == Some(b"ftyp") {
        Some("mp4")
    } else {
        None
    }
}

pub fn is_video_asset(name: &str) -> bool {
    is_safe_asset_name(name) && VIDEO_EXT.contains(&extension(Path::new(name)).as_str())
}

/// Картинка, видео или звук по расширению: остальное в папке медиатеку не касается.
pub fn is_media_file(name: &str) -> bool {
    let ext = extension(Path::new(name));
    IMAGE_EXT.contains(&ext.as_str())
        || VIDEO_EXT.contains(&ext.as_str())
        || SOUND_EXT.contains(&ext.as_str())
}

/// Содержимое папки медиатеки: путь внутри неё → размер и время правки.
pub type MediaListing = std::collections::BTreeMap<PathBuf, (u64, Option<std::time::SystemTime>)>;

/// Картинки, видео и звуки в папке медиатеки и её подпапках.
pub fn media_listing(assets: &Path) -> MediaListing {
    fn walk(dir: &Path, rel: &Path, depth: usize, out: &mut MediaListing) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = entry.file_name();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = rel.join(&name);
            if kind.is_dir() && depth < MEDIA_DEPTH {
                walk(&entry.path(), &path, depth + 1, out);
            } else if kind.is_file()
                && is_media_file(&name.to_string_lossy())
                && let Ok(meta) = entry.metadata()
                && meta.len() <= MEDIA_MAX
            {
                out.insert(path, (meta.len(), meta.modified().ok()));
            }
        }
    }
    let mut out = MediaListing::new();
    walk(assets, Path::new(""), 0, &mut out);
    out
}

/// Имя ассета: только латиница, цифры и точка, без путей.
pub fn is_safe_asset_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() < 80
        && !name.starts_with('.')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '.')
}

pub fn is_sound_asset(name: &str) -> bool {
    is_safe_asset_name(name)
        && name
            .trim_end_matches('.')
            .rsplit_once('.')
            .is_some_and(|(_, ext)| {
                ["wav", "mp3", "ogg"]
                    .iter()
                    .any(|allowed| ext.eq_ignore_ascii_case(allowed))
            })
}

/// Ключ памяти тумана сцены в таблице тумана.
fn explored_key(scene_id: &str) -> String {
    format!("{scene_id}#explored")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_put_into_the_folder_are_adopted() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open_briefly(dir.path()).unwrap();
        let assets = dir.path().join(ASSETS_DIR);
        let png = b"\x89PNG\r\n\x1a\n...";
        std::fs::create_dir_all(assets.join("Карты/Леса")).unwrap();
        std::fs::write(assets.join("Карты/Леса/Опушка.png"), png).unwrap();
        std::fs::write(assets.join("tavern.png"), b"\x89PNG other").unwrap();
        std::fs::write(assets.join("Заметки.txt"), b"text").unwrap();
        std::fs::write(assets.join("Обман.png"), b"not an image").unwrap();

        let (adopted, done) = store.adopt_files().unwrap();
        assert!(done);
        assert_eq!(adopted.len(), 1);
        assert_eq!(adopted[0].name, "Опушка");
        assert_eq!(adopted[0].folder, "Карты/Леса");
        assert!(store.asset_path(&adopted[0].asset).is_some());
        assert!(!assets.join("Карты/Леса/Опушка.png").exists());
        // Простое имя остаётся как есть, чужие файлы не тронуты.
        assert!(store.asset_path("tavern.png").is_some());
        assert!(assets.join("Заметки.txt").exists());
        assert!(assets.join("Обман.png").exists());

        // Та же картинка ещё раз — второй копии не будет.
        std::fs::write(assets.join("Ещё раз.png"), png).unwrap();
        let (again, _) = store.adopt_files().unwrap();
        assert_eq!(again[0].asset, adopted[0].asset);
        assert!(!assets.join("Ещё раз.png").exists());
    }
    use rustforge_protocol::{Audience, Author, ChatBody, Grid, Layers};

    pub(crate) fn token(id: &str, col: i32) -> Token {
        Token {
            id: id.into(),
            name: "Гоблин".into(),
            col,
            row: 2,
            size: 1,
            color: "#7a2a1f".into(),
            owner: None,
            hidden: false,
            character: None,
            resources: Default::default(),
            bars: Vec::new(),
            legacy_hp: None,
            conditions: Vec::new(),
            stat: None,
            template: None,
            elevation: 0,
            flying: false,
            aura: None,
            facing: None,
            disposition: None,
            health: None,
            system: Default::default(),
            effects: Vec::new(),
            concentration: None,
            image: None,
            vision: None,
        }
    }

    pub(crate) fn scene(id: &str) -> Scene {
        Scene {
            id: id.into(),
            campaign_id: "c1".into(),
            name: "Склеп".into(),
            map: None,
            grid: Grid::default(),
            layers: Layers::default(),
            lighting: Default::default(),
            atmosphere: Default::default(),
            audio: None,
            map_kind: Default::default(),
            world_map: None,
            folder: None,
            surfaces: Vec::new(),
        }
    }

    #[test]
    fn survives_reopen() {
        let dir = tempfile::tempdir().unwrap();
        {
            let s = Store::open(dir.path()).unwrap();
            s.add_player(
                &StoredPlayer {
                    id: "p1".into(),
                    name: "Аня".into(),
                    token: "t1".into(),
                    color: "#2f6a3e".into(),
                },
                1,
            )
            .unwrap();
            s.set_meta("name", "Тени").unwrap();
            s.save_scene(&scene("s1")).unwrap();
            s.save_token("s1", &token("a", 1)).unwrap();
            s.save_token("s1", &token("b", 2)).unwrap();
            s.save_token("s1", &token("a", 5)).unwrap();
            s.delete_token("b").unwrap();
            for id in 1..=3 {
                s.append_chat(&ChatEntry {
                    id,
                    at: 0,
                    author: Author {
                        id: "p1".into(),
                        name: "Аня".into(),
                        color: "#fff".into(),
                    },
                    audience: Audience::Public,
                    buttons: Vec::new(),
                    body: ChatBody::Text {
                        text: format!("#{id}"),
                    },
                    said: false,
                })
                .unwrap();
            }
        }
        let s = Store::open(dir.path()).unwrap();
        assert_eq!(s.meta("name").unwrap().as_deref(), Some("Тени"));
        assert_eq!(s.players().unwrap()[0].name, "Аня");
        assert_eq!(s.scenes().unwrap()[0].name, "Склеп");
        let tokens = s.tokens("s1").unwrap();
        assert_eq!(tokens.len(), 1);
        assert_eq!(tokens[0].col, 5);
        let tail = s.chat_tail(2).unwrap();
        assert_eq!(tail.iter().map(|e| e.id).collect::<Vec<_>>(), [2, 3]);
        assert_eq!(s.last_chat_id().unwrap(), 3);
    }

    #[test]
    fn backups_rotate_on_open_and_close() {
        let dir = tempfile::tempdir().unwrap();
        for _ in 0..8 {
            let s = Store::open(dir.path()).unwrap();
            s.set_meta("name", "Тени").unwrap();
        }
        let backups = dir.path().join("backups");
        let files: Vec<_> = std::fs::read_dir(&backups)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().is_some_and(|x| x == "sqlite"))
            .collect();
        assert!(!files.is_empty(), "копии должны создаваться");
        assert!(files.len() <= 5, "храним не больше пяти копий");
    }

    #[test]
    fn brief_opening_keeps_backups_untouched() {
        let dir = tempfile::tempdir().unwrap();
        drop(Store::open(dir.path()).unwrap());
        let names = || {
            let mut names: Vec<_> = std::fs::read_dir(dir.path().join("backups"))
                .unwrap()
                .map(|e| e.unwrap().file_name())
                .collect();
            names.sort();
            names
        };
        let before = names();
        for _ in 0..8 {
            drop(Store::open_briefly(dir.path()).unwrap());
        }
        assert_eq!(names(), before);
    }

    #[test]
    fn delete_scene_cascades() {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::open(dir.path()).unwrap();
        s.save_scene(&scene("s1")).unwrap();
        s.save_scene(&scene("s2")).unwrap();
        s.save_token("s1", &token("a", 1)).unwrap();
        s.save_token("s2", &token("b", 1)).unwrap();
        s.save_note(
            "s1",
            &Note {
                mechanism: None,
                id: "n".into(),
                x: 0.0,
                y: 0.0,
                title: "т".into(),
                text: String::new(),
                system: Default::default(),
            },
        )
        .unwrap();
        let wall = Wall {
            id: "w".into(),
            x1: 0.0,
            y1: 0.0,
            x2: 10.0,
            y2: 0.0,
            blocks: Default::default(),
            door: None,
            system: Default::default(),
        };
        s.save_wall("s1", &wall).unwrap();
        s.save_fog("s1", &[[1, 2], [3, 4]]).unwrap();
        assert_eq!(s.walls("s1").unwrap(), vec![wall]);
        assert_eq!(s.fog("s1").unwrap(), vec![[1, 2], [3, 4]]);
        assert!(s.fog("s2").unwrap().is_empty());
        s.delete_scene("s1").unwrap();
        assert!(s.walls("s1").unwrap().is_empty());
        assert!(s.fog("s1").unwrap().is_empty());
        assert_eq!(s.scenes().unwrap().len(), 1);
        assert!(s.tokens("s1").unwrap().is_empty());
        assert!(s.notes("s1").unwrap().is_empty());
        assert_eq!(s.tokens("s2").unwrap().len(), 1);
    }

    /// Мир до общих записей (v7): героям и заготовкам добавляется тип записи.
    #[test]
    fn migrates_v7_records() {
        let dir = tempfile::tempdir().unwrap();
        Store::open(dir.path()).unwrap();
        {
            let c = Connection::open(dir.path().join(DB_FILE)).unwrap();
            c.execute_batch(
                "DROP TABLE items;
                 DROP TABLE drawings;
                 INSERT INTO characters VALUES ('h1', '{\"id\":\"h1\",\"owner\":null,\"draft\":false}');
                 INSERT INTO templates VALUES ('t1', '{\"id\":\"t1\",\"name\":\"Страж\",\"size\":1,\"color\":\"#fff\",\"note\":\"\"}');
                 PRAGMA user_version = 7;",
            )
            .unwrap();
        }
        let s = Store::open(dir.path()).unwrap();
        let heroes = s.characters::<rustforge_protocol::ActorRecord>().unwrap();
        assert_eq!(heroes[0].kind, "hero");
        assert_eq!(heroes[0].system.0["draft"], false);
        let templates = s.templates().unwrap();
        assert_eq!(templates[0].kind, "npc");
        assert_eq!(templates[0].name, "Страж");
        assert_eq!(templates[0].size, 1);
        assert!(s.items().unwrap().is_empty());
    }

    #[test]
    fn migrates_v1_world() {
        let dir = tempfile::tempdir().unwrap();
        {
            // Мир, созданный этапом 1 (схема v1).
            let c = Connection::open(dir.path().join(DB_FILE)).unwrap();
            c.execute_batch(
                "CREATE TABLE players (id TEXT PRIMARY KEY, name TEXT NOT NULL, token TEXT NOT NULL UNIQUE, color TEXT NOT NULL, created INTEGER NOT NULL);
                 CREATE TABLE scenes (id TEXT PRIMARY KEY, data TEXT NOT NULL);
                 CREATE TABLE tokens (id TEXT PRIMARY KEY, scene_id TEXT NOT NULL, data TEXT NOT NULL);
                 CREATE TABLE chat (id INTEGER PRIMARY KEY, data TEXT NOT NULL);
                 INSERT INTO scenes VALUES ('main', '{\"id\":\"main\",\"name\":\"Старая\",\"map\":null,\"grid\":{\"size\":70,\"offsetX\":0,\"offsetY\":0,\"feet\":5,\"cols\":30,\"rows\":20}}');
                 PRAGMA user_version = 1;",
            )
            .unwrap();
        }
        let s = Store::open(dir.path()).unwrap();
        assert_eq!(s.scenes().unwrap()[0].name, "Старая");
        assert!(s.campaigns().unwrap().is_empty());
        assert!(s.meta("name").unwrap().is_none());
    }

    #[test]
    fn assets_are_content_addressed_and_safe() {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::open(dir.path()).unwrap();
        let a = s.put_asset(b"png-bytes", "PNG").unwrap();
        assert_eq!(a, s.put_asset(b"png-bytes", "png").unwrap());
        assert!(a.ends_with(".png"));
        assert!(s.asset_path(&a).is_some());
        assert!(s.asset_path("../world.sqlite").is_none());
        assert!(s.asset_path("nope.png").is_none());
        assert!(s.put_asset(b"x", "exe").is_err());
    }
}
