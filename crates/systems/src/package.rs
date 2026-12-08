//! Пакет игровой системы: папка или ZIP с `system.json`.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context as _, Result, anyhow, bail, ensure};
use rustforge_protocol::sheet::{SheetLayout, SheetOption};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Версия ядра, с которой сверяется поле `core` в `system.json`.
pub const CORE_VERSION: &str = env!("CARGO_PKG_VERSION");

const MANIFEST: &str = "system.json";
/// Самый большой файл пакета, который ядро станет читать.
const MAX_FILE: u64 = 32 * 1024 * 1024;

/// `system.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub id: String,
    pub title: String,
    pub version: String,
    /// С какими версиями ядра работает система (`>=0.1.0, <0.2.0`).
    pub core: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub description: String,
    /// Модуль правил внутри пакета.
    #[serde(default = "default_rules")]
    pub rules: String,
    #[serde(default)]
    pub schemas: Kinds,
    #[serde(default)]
    pub sheets: Kinds,
    #[serde(default)]
    pub packs: Vec<PackRef>,
    #[serde(default)]
    pub languages: Vec<LanguageRef>,
    #[serde(default)]
    pub conditions: Vec<ConditionRef>,
    /// Списки для выбора на листе: имя → файл.
    #[serde(default)]
    pub lists: BTreeMap<String, String>,
}

fn default_rules() -> String {
    "rules.wasm".into()
}

/// Файлы для персонажа и предмета.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Kinds {
    #[serde(default)]
    pub actor: Option<String>,
    #[serde(default)]
    pub item: Option<String>,
    /// Шаги конструктора персонажа (только у `sheets`).
    #[serde(default)]
    pub builder: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PackRef {
    pub id: String,
    pub title: String,
    /// `actor` или `item`.
    pub kind: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LanguageRef {
    pub lang: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConditionRef {
    pub id: String,
    pub name: String,
}

/// Поле схемы данных.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Field {
    /// `number`, `text`, `bool`, `list` или `object`.
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub default: Value,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
}

/// Схема данных персонажа или предмета.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Schema {
    #[serde(default)]
    pub fields: BTreeMap<String, Field>,
}

impl Schema {
    /// Данные нового персонажа или предмета: значения по умолчанию.
    pub fn defaults(&self) -> Value {
        Value::Object(
            self.fields
                .iter()
                .map(|(k, f)| (k.clone(), f.default.clone()))
                .collect(),
        )
    }
}

/// Компендиум системы.
#[derive(Debug, Clone, PartialEq)]
pub struct Pack {
    pub meta: PackRef,
    pub entries: Vec<Value>,
}

/// Загруженный пакет системы.
#[derive(Debug, Clone)]
pub struct SystemPackage {
    pub manifest: Manifest,
    pub actor_schema: Schema,
    pub item_schema: Schema,
    pub actor_sheet: Option<SheetLayout>,
    pub item_sheet: Option<SheetLayout>,
    pub builder: Option<rustforge_protocol::sheet::BuilderLayout>,
    pub packs: Vec<Pack>,
    /// Переводы: язык → ключ → строка.
    pub languages: BTreeMap<String, BTreeMap<String, String>>,
    /// Списки выбора для листа.
    pub lists: BTreeMap<String, Vec<SheetOption>>,
    /// Байты `rules.wasm`.
    pub rules: Vec<u8>,
    /// Откуда загружен пакет.
    pub source: PathBuf,
}

/// Файлы пакета, откуда бы он ни читался.
pub(crate) trait Files {
    fn read(&mut self, path: &str) -> Result<Vec<u8>>;
}

pub(crate) struct Dir(pub(crate) PathBuf);

impl Files for Dir {
    fn read(&mut self, path: &str) -> Result<Vec<u8>> {
        let full = self.0.join(safe_path(path)?);
        let len = std::fs::metadata(&full)
            .with_context(|| format!("нет файла {path}"))?
            .len();
        ensure!(len <= MAX_FILE, "файл {path} слишком большой");
        Ok(std::fs::read(full)?)
    }
}

pub(crate) struct Zip {
    archive: zip::ZipArchive<std::fs::File>,
    /// Папка внутри архива, где лежит `system.json` (пусто — корень).
    root: String,
}

impl Files for Zip {
    fn read(&mut self, path: &str) -> Result<Vec<u8>> {
        safe_path(path)?;
        let name = format!("{}{path}", self.root);
        let file = self
            .archive
            .by_name(&name)
            .with_context(|| format!("нет файла {path}"))?;
        ensure!(file.size() <= MAX_FILE, "файл {path} слишком большой");
        let mut out = Vec::with_capacity(file.size() as usize);
        file.take(MAX_FILE).read_to_end(&mut out)?;
        Ok(out)
    }
}

/// Открыть пакет — папку или ZIP-архив, где `manifest` лежит в корне или в
/// единственной верхней папке.
pub(crate) fn open_files(path: &Path, manifest: &str) -> Result<Box<dyn Files>> {
    if path.is_dir() {
        return Ok(Box::new(Dir(path.to_path_buf())));
    }
    let file = std::fs::File::open(path)?;
    let archive = zip::ZipArchive::new(file).context("это не ZIP-архив")?;
    let root = archive
        .file_names()
        .filter_map(|n| n.ok()?.strip_suffix(manifest).map(str::to_owned))
        .filter(|r| r.is_empty() || (r.ends_with('/') && r.matches('/').count() == 1))
        .min_by_key(|r| r.len())
        .ok_or_else(|| anyhow!("в архиве нет {manifest}"))?
        .to_owned();
    Ok(Box::new(Zip { archive, root }))
}

/// Путь внутри пакета: только вниз, без `..` и абсолютных путей.
pub(crate) fn safe_path(path: &str) -> Result<PathBuf> {
    let p = Path::new(path);
    ensure!(
        !path.is_empty() && p.components().all(|c| matches!(c, Component::Normal(_))),
        "недопустимый путь в пакете: {path}"
    );
    Ok(p.to_path_buf())
}

pub(crate) fn json<T: serde::de::DeserializeOwned>(files: &mut dyn Files, path: &str) -> Result<T> {
    let bytes = files.read(path)?;
    serde_json::from_slice(&bytes).with_context(|| format!("ошибка в {path}"))
}

impl SystemPackage {
    /// Загрузить систему из папки или ZIP-архива.
    pub fn load(path: &Path) -> Result<Self> {
        open_files(path, MANIFEST)
            .and_then(|mut files| Self::from_files(&mut *files, path))
            .with_context(|| format!("система {}", path.display()))
    }

    fn from_files(files: &mut dyn Files, source: &Path) -> Result<Self> {
        let manifest: Manifest = json(files, MANIFEST)?;
        check_manifest(&manifest)?;
        let schema = |files: &mut dyn Files, path: &Option<String>| -> Result<Schema> {
            path.as_deref()
                .map_or(Ok(Schema::default()), |p| json(files, p))
        };
        let sheet = |files: &mut dyn Files, path: &Option<String>| -> Result<Option<SheetLayout>> {
            path.as_deref().map(|p| json(files, p)).transpose()
        };
        let actor_schema = schema(files, &manifest.schemas.actor)?;
        let item_schema = schema(files, &manifest.schemas.item)?;
        let actor_sheet = sheet(files, &manifest.sheets.actor)?;
        let item_sheet = sheet(files, &manifest.sheets.item)?;
        check_sheet(actor_sheet.as_ref(), &actor_schema).context("лист персонажа")?;
        check_sheet(item_sheet.as_ref(), &item_schema).context("лист предмета")?;
        let builder: Option<rustforge_protocol::sheet::BuilderLayout> =
            match &manifest.sheets.builder {
                Some(path) => Some(json(files, path).context("шаги конструктора")?),
                None => None,
            };
        if let Some(b) = &builder {
            let mut ids = std::collections::HashSet::new();
            ensure!(
                !b.steps.is_empty() && b.steps.iter().all(|s| ids.insert(s.id.as_str())),
                "у конструктора должны быть шаги с разными id"
            );
        }
        let mut packs = Vec::new();
        for meta in &manifest.packs {
            ensure!(
                meta.kind == "actor" || meta.kind == "item",
                "компендиум {}: вид должен быть actor или item",
                meta.id
            );
            let entries: Vec<Value> = json(files, &meta.path)?;
            for e in &entries {
                ensure!(
                    e.get("id").and_then(Value::as_str).is_some()
                        && e.get("name").and_then(Value::as_str).is_some(),
                    "компендиум {}: у записи нет id или name",
                    meta.id
                );
            }
            packs.push(Pack {
                meta: meta.clone(),
                entries,
            });
        }
        let mut languages = BTreeMap::new();
        for lang in &manifest.languages {
            languages.insert(lang.lang.clone(), json(files, &lang.path)?);
        }
        let mut lists = BTreeMap::new();
        for (name, path) in &manifest.lists {
            lists.insert(name.clone(), json(files, path)?);
        }
        let rules = files.read(&manifest.rules)?;
        Ok(Self {
            manifest,
            actor_schema,
            item_schema,
            actor_sheet,
            item_sheet,
            builder,
            packs,
            languages,
            lists,
            rules,
            source: source.to_path_buf(),
        })
    }

    /// Компендиумы пакета для вики: запись персонажа или предмета целиком
    /// лежит в данных системы под ключом `actor` или `item`.
    pub fn pack_files(&self) -> Vec<rustforge_protocol::wiki::PackFile> {
        use rustforge_protocol::wiki::{PackEntry, PackFile, WikiSection};
        let lang = self.languages.get("ru");
        let label = |key: &str| {
            lang.and_then(|l| l.get(key))
                .cloned()
                .unwrap_or_else(|| key.to_owned())
        };
        self.packs
            .iter()
            .map(|pack| PackFile {
                id: pack.meta.id.clone(),
                label: pack.meta.title.clone(),
                source: format!(
                    "{} {} · {}",
                    self.manifest.title, self.manifest.version, self.manifest.license
                ),
                entries: pack
                    .entries
                    .iter()
                    .map(|e| {
                        let text = |k: &str| e.get(k).and_then(Value::as_str).unwrap_or_default();
                        let fields = e
                            .get("data")
                            .and_then(Value::as_object)
                            .map(|data| {
                                data.iter()
                                    .filter(|(_, v)| v.is_number() || v.is_string())
                                    .map(|(k, v)| {
                                        let v =
                                            v.as_str().map_or_else(|| v.to_string(), str::to_owned);
                                        format!("- **{}:** {v}", label(k))
                                    })
                                    .collect::<Vec<_>>()
                                    .join(
                                        "
",
                                    )
                            })
                            .unwrap_or_default();
                        let mut system = rustforge_protocol::SystemData::default();
                        system.set(&pack.meta.kind, Some(e));
                        PackEntry {
                            id: text("id").to_owned(),
                            section: if pack.meta.kind == "actor" {
                                WikiSection::Monsters
                            } else {
                                WikiSection::Equipment
                            },
                            title: text("name").to_owned(),
                            summary: String::new(),
                            body: fields,
                            system,
                        }
                    })
                    .collect(),
            })
            .collect()
    }

    /// Листы и русские переводы для клиента.
    pub fn sheets(&self) -> rustforge_protocol::sheet::SystemSheets {
        rustforge_protocol::sheet::SystemSheets {
            actor: self.actor_sheet.clone(),
            item: self.item_sheet.clone(),
            builder: self.builder.clone(),
            lang: self.languages.get("ru").cloned().unwrap_or_default(),
            lists: self.lists.clone(),
        }
    }

    /// Строка перевода (русский, затем ключ как есть).
    pub fn text<'a>(&'a self, key: &'a str) -> &'a str {
        self.languages
            .get("ru")
            .and_then(|l| l.get(key))
            .map_or(key, String::as_str)
    }
}

fn check_manifest(m: &Manifest) -> Result<()> {
    ensure!(
        !m.id.is_empty()
            && m.id.len() <= 64
            && m.id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
        "id системы — строчные латинские буквы, цифры и дефис"
    );
    ensure!(!m.title.trim().is_empty(), "у системы нет названия");
    semver::Version::parse(&m.version).context("версия системы не в формате 1.2.3")?;
    let req = semver::VersionReq::parse(&m.core).context("поле core не в формате >=0.1.0")?;
    let core = semver::Version::parse(CORE_VERSION).expect("версия ядра");
    if !req.matches(&core) {
        bail!(
            "система рассчитана на ядро {}, а установлено {CORE_VERSION}",
            m.core
        );
    }
    let mut ids: Vec<_> = m.conditions.iter().map(|c| c.id.as_str()).collect();
    ids.sort_unstable();
    ensure!(
        ids.windows(2).all(|w| w[0] != w[1]),
        "состояния повторяются"
    );
    Ok(())
}

/// Поля листа ссылаются на поля схемы (`derived.*` — на производные значения).
fn check_sheet(sheet: Option<&SheetLayout>, schema: &Schema) -> Result<()> {
    let Some(sheet) = sheet else { return Ok(()) };
    // Без схемы данные описывает сама система (D&D 5e): проверять не по чему.
    if schema.fields.is_empty() {
        return Ok(());
    }
    for path in sheet.edit_paths() {
        ensure!(
            schema.fields.contains_key(path),
            "поле листа {path} нет в схеме"
        );
    }
    Ok(())
}
