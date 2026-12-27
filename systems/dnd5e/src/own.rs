//! Своё содержимое мастера: подклассы, виды, предыстории и черты с умениями
//! из готовых блоков.
//!
//! Записи хранятся в данных мира, а при загрузке и правке попадают в общий
//! справочник: [`crate::rules`] отдаёт их наравне с SRD. Умение, которым
//! пользуются в бою, превращается в запись конструктора магии
//! ([`crate::magic::Recipe`]), поэтому цели, спасброски, урон и состояния у него
//! общие с заклинаниями; заклинанием при этом оно не считается.

use std::collections::BTreeMap;
use std::sync::{OnceLock, RwLock};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::magic::{Check, Effect, Homebrew, Mods, Recipe, RecipeArea, Target};
use crate::rules;
use crate::sheet::{Derived, Sheet, SpellStats};
use crate::srd::{
    Ability, ArmorKind, Background, Class, Feat, FeatCategory, Feature, Kit, School, Size, Skill,
    Species, Spell, Subclass, Trait,
};

/// Начало id всех своих записей.
pub const PREFIX: &str = "own-";

/// Своё ли это: содержимое, умение или эффект умения.
pub fn is(id: &str) -> bool {
    id.starts_with(PREFIX)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub enum OwnKind {
    #[default]
    Subclass,
    Species,
    Background,
    Feat,
}

/// Подкласс, вид, предыстория или черта мастера.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, export_to = "dnd5e/")]
pub struct OwnContent {
    pub id: String,
    pub kind: OwnKind,
    pub name: String,
    pub text: String,
    /// Открыт игрокам; иначе черновик, который видит только мастер.
    pub open: bool,
    /// Подкласс: чей.
    pub class: String,
    /// Вид: размеры на выбор.
    pub sizes: Vec<Size>,
    pub speed: u8,
    pub darkvision: u16,
    /// Предыстория: три характеристики. Черта: что может увеличить.
    pub abilities: Vec<Ability>,
    /// Предыстория: два навыка, черта происхождения и инструмент.
    pub skills: Vec<Skill>,
    pub feat: String,
    /// Для «Посвящённого в магию»: чей список заклинаний.
    pub feat_list: String,
    pub tool: String,
    /// Черта: общая (с 4 уровня) или черта происхождения.
    pub general: bool,
    pub features: Vec<OwnFeature>,
}

/// Когда умение работает.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub enum OwnWhen {
    #[default]
    Action,
    Bonus,
    Reaction,
    Always,
}

/// Сколько раз умение можно применить до отдыха.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub enum OwnUses {
    /// Столько, каков бонус мастерства.
    #[default]
    Prof,
    One,
    Two,
    Free,
}

/// На кого действует умение.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub enum OwnAim {
    Caster,
    #[default]
    One,
    Three,
    /// Все в сфере.
    Sphere,
}

/// Умение из блоков.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, export_to = "dnd5e/")]
pub struct OwnFeature {
    /// Постоянный id внутри записи: по нему лист помнит потраченное.
    pub id: String,
    pub name: String,
    /// С какого уровня: класса у подкласса, героя у вида.
    pub level: u8,
    /// Что прочтёт игрок: собирает редактор из блоков.
    pub text: String,
    pub when: OwnWhen,
    pub uses: OwnUses,
    /// Запас возвращает и короткий отдых.
    pub short: bool,
    /// Характеристика умения: СЛ и прибавки. Пусто — по классу.
    pub ability: Option<Ability>,
    pub aim: OwnAim,
    /// Дальность в футах; 5 — касание.
    pub range: u16,
    /// Радиус сферы, фт.
    pub radius: u16,
    /// Сколько раундов держатся состояния и бонусы.
    pub rounds: u32,
    pub blocks: Vec<OwnBlock>,
}

/// Что делает умение.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", tag = "kind")]
#[ts(export, export_to = "dnd5e/")]
pub enum OwnBlock {
    Damage {
        count: u8,
        die: u8,
        /// Вид урона: «огн», «излучен»…
        #[serde(rename = "type")]
        damage: String,
        /// Прибавить модификатор характеристики умения.
        modifier: bool,
    },
    Heal {
        count: u8,
        die: u8,
        modifier: bool,
    },
    /// Спасбросок цели против СЛ умения; при успехе — половина урона или ничего.
    Save {
        ability: Ability,
        half: bool,
    },
    Condition {
        id: String,
        /// В конце каждого хода цель повторяет спасбросок.
        repeat: bool,
    },
    Bonus(OwnBonus),
    /// Заклинание подготовлено всегда.
    Spell {
        id: String,
    },
    Prof {
        what: OwnProf,
    },
    /// Словами: решает мастер.
    Text {
        text: String,
    },
}

/// К чему прибавка.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub enum BonusTo {
    Ac,
    Saves,
    /// Кость к спасброскам.
    SaveDie,
    /// Преимущество на спасброски характеристики.
    SaveEdge,
    AttackEdge,
    CheckEdge,
    /// К атаке и урону оружием.
    Weapon,
    /// Лишняя кость урона оружием.
    WeaponDie,
    Speed,
    Skill,
    Resist,
    Initiative,
    /// Хиты за каждый уровень героя.
    Hp,
    Darkvision,
}

impl BonusTo {
    /// Работает как постоянное свойство листа.
    fn passive(self) -> bool {
        use BonusTo::*;
        matches!(
            self,
            Ac | Saves | Speed | Skill | Resist | Initiative | Hp | Darkvision
        )
    }

    /// Накладывается на время.
    fn active(self) -> bool {
        !matches!(
            self,
            BonusTo::Initiative | BonusTo::Hp | BonusTo::Darkvision
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct OwnBonus {
    pub to: BonusTo,
    /// Число: +2 к КЗ, +10 фт скорости.
    #[serde(default)]
    pub value: i8,
    /// Кость: 4 — «1к4».
    #[serde(default)]
    pub die: u8,
    #[serde(default)]
    pub ability: Option<Ability>,
    #[serde(default)]
    pub skill: Option<Skill>,
    /// Вид урона.
    #[serde(default, rename = "type")]
    pub damage: String,
}

/// Чем герой начинает владеть.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", tag = "kind")]
#[ts(export, export_to = "dnd5e/")]
pub enum OwnProf {
    Skill { skill: Skill },
    Save { ability: Ability },
    Armor { armor: ArmorKind },
    Martial,
    Tool { name: String },
}

// ---------------------------------------------------------------------------
// Справочник
// ---------------------------------------------------------------------------

#[derive(Default)]
struct Registry {
    content: BTreeMap<String, &'static OwnContent>,
    /// Классы SRD, к которым добавлены свои подклассы.
    classes: BTreeMap<String, &'static Class>,
    species: BTreeMap<String, &'static Species>,
    backgrounds: BTreeMap<String, &'static Background>,
    feats: BTreeMap<String, &'static Feat>,
}

fn registry() -> &'static RwLock<Registry> {
    static R: OnceLock<RwLock<Registry>> = OnceLock::new();
    R.get_or_init(Default::default)
}

fn read<T>(get: impl FnOnce(&Registry) -> Option<&'static T>) -> Option<&'static T> {
    get(&*registry().read().ok()?)
}

pub fn content(id: &str) -> Option<&'static OwnContent> {
    read(|r| r.content.get(id).copied()).filter(|_| is(id))
}

pub fn class(id: &str) -> Option<&'static Class> {
    read(|r| r.classes.get(id).copied())
}

pub fn species(id: &str) -> Option<&'static Species> {
    read(|r| r.species.get(id).copied()).filter(|_| is(id))
}

pub fn background(id: &str) -> Option<&'static Background> {
    read(|r| r.backgrounds.get(id).copied()).filter(|_| is(id))
}

pub fn feat(id: &str) -> Option<&'static Feat> {
    read(|r| r.feats.get(id).copied()).filter(|_| is(id))
}

fn leak<T>(v: T) -> &'static T {
    Box::leak(Box::new(v))
}

/// Запомнить запись: при загрузке мира и при каждой правке. Прежняя версия
/// остаётся в памяти до закрытия мира, как и у заклинаний мастера.
pub fn register(c: &OwnContent) {
    forget(&c.id);
    let c = leak(c.clone());
    for f in &c.features {
        if let Some(h) = f.compile(c) {
            crate::magic::register(&h);
        }
    }
    if let Ok(mut r) = registry().write() {
        r.content.insert(c.id.clone(), c);
        match c.kind {
            OwnKind::Subclass => gather(&mut r, &c.class),
            OwnKind::Species => {
                r.species.insert(c.id.clone(), leak(c.as_species()));
            }
            OwnKind::Background => {
                r.backgrounds.insert(c.id.clone(), leak(c.as_background()));
            }
            OwnKind::Feat => {
                r.feats.insert(c.id.clone(), leak(c.as_feat()));
            }
        }
    }
}

/// Прочитать записи мира и вернуть в справочник те, которых там нет.
pub fn restore<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<OwnContent>, D::Error> {
    let all = Vec::<OwnContent>::deserialize(d)?;
    for c in all.iter().filter(|c| content(&c.id) != Some(c)) {
        register(c);
    }
    Ok(all)
}

/// Убрать запись из справочника.
pub fn forget(id: &str) {
    if let Ok(mut r) = registry().write()
        && let Some(old) = r.content.remove(id)
    {
        r.species.remove(id);
        r.backgrounds.remove(id);
        r.feats.remove(id);
        if old.kind == OwnKind::Subclass {
            gather(&mut r, &old.class);
        }
    }
}

/// Собрать класс SRD со всеми своими подклассами.
fn gather(r: &mut Registry, class: &str) {
    let Some(srd) = rules::srd().classes.iter().find(|c| c.id == class) else {
        return;
    };
    let own = r.content.values();
    let own = own.filter(|c| c.kind == OwnKind::Subclass && c.class == class);
    let own: Vec<Subclass> = own.map(|c| c.as_subclass()).collect();
    if own.is_empty() {
        r.classes.remove(class);
        return;
    }
    let mut all = srd.clone();
    all.subclasses.extend(own);
    r.classes.insert(class.to_owned(), leak(all));
}

/// Уровни, на которых класс даёт умения подкласса.
pub fn levels(class: &str) -> Vec<u8> {
    let srd = rules::srd().classes.iter().find(|c| c.id == class);
    let features = srd.and_then(|c| c.subclasses.first()).map(|s| &s.features);
    let mut out: Vec<u8> = features.into_iter().flatten().map(|f| f.level).collect();
    out.sort_unstable();
    out.dedup();
    out
}

impl OwnContent {
    fn features(&self) -> impl Iterator<Item = Feature> + '_ {
        self.features.iter().map(|f| Feature {
            level: f.level,
            name: f.name.clone(),
            text: f.text.clone(),
        })
    }

    fn as_subclass(&self) -> Subclass {
        Subclass {
            id: self.id.clone(),
            name: self.name.clone(),
            summary: self.text.clone(),
            features: self.features().collect(),
            unarmored: None,
            hp_per_level: 0,
            skills: 0,
        }
    }

    fn as_species(&self) -> Species {
        let own = self.features().map(|f| Trait {
            name: f.name,
            text: match f.level {
                0 | 1 => f.text,
                n => format!("С {n} уровня. {}", f.text),
            },
            resist: Vec::new(),
        });
        Species {
            id: self.id.clone(),
            name: self.name.clone(),
            summary: self.text.clone(),
            text: String::new(),
            sizes: match self.sizes.is_empty() {
                true => vec![Size::Medium],
                false => self.sizes.clone(),
            },
            speed: self.speed,
            darkvision: self.darkvision,
            traits: own.collect(),
            lineage_label: String::new(),
            lineages: Vec::new(),
            skill_choice: None,
            origin_feat: false,
            hp_per_level: 0,
        }
    }

    fn as_background(&self) -> Background {
        Background {
            id: self.id.clone(),
            name: self.name.clone(),
            summary: self.text.clone(),
            text: String::new(),
            abilities: self.abilities.clone(),
            feat: self.feat.clone(),
            feat_list: (!self.feat_list.is_empty()).then(|| self.feat_list.clone()),
            skills: self.skills.clone(),
            tool: self.tool.clone(),
            // SRD всегда даёт выбор «набор или 50 зм»; своя — только деньги.
            equipment: vec![Kit {
                label: "А".into(),
                items: Vec::new(),
                gold: 50,
            }],
        }
    }

    fn as_feat(&self) -> Feat {
        let own = self.features().map(|f| format!("{}. {}", f.name, f.text));
        let text = self.text.clone();
        let all: Vec<String> = std::iter::once(text).chain(own).collect();
        Feat {
            id: self.id.clone(),
            name: self.name.clone(),
            category: match self.general {
                true => FeatCategory::General,
                false => FeatCategory::Origin,
            },
            summary: all.join(" ").trim().to_owned(),
            text: String::new(),
            level: if self.general { 4 } else { 0 },
            repeatable: false,
            abilities: self.abilities.clone(),
            ability_points: u8::from(!self.abilities.is_empty()),
            ability_max: 20,
        }
    }

    /// Характеристика умения, если мастер её не выбрал: заклинательная или
    /// основная у класса.
    fn ability(&self, f: &OwnFeature) -> Ability {
        let class = rules::srd().classes.iter().find(|c| c.id == self.class);
        f.ability.unwrap_or_else(|| {
            class.map_or(Ability::Con, |c| match &c.spellcasting {
                Some(s) => s.ability,
                None => c.primary[0],
            })
        })
    }
}

fn dice(count: u8, die: u8) -> String {
    format!("{count}d{die}")
}

impl OwnFeature {
    /// Id умения в бою: им же назван и его запас.
    fn key(&self, c: &OwnContent) -> String {
        format!("{}-{}", c.id, self.id)
    }

    /// Умение, которым пользуются, — запись конструктора магии.
    fn compile(&self, c: &OwnContent) -> Option<Homebrew> {
        if self.when == OwnWhen::Always {
            return None;
        }
        let mut save = None;
        let mut effects = Vec::new();
        let mut buff = Mods::default();
        for b in &self.blocks {
            match b {
                OwnBlock::Save { ability, half } => save = Some((*ability, *half)),
                OwnBlock::Damage {
                    count,
                    die,
                    damage,
                    modifier,
                } => effects.push(Effect::Damage {
                    dice: Some(dice(*count, *die)),
                    kind: damage.clone(),
                    modifier: *modifier,
                    kinds: Vec::new(),
                    burst: false,
                }),
                OwnBlock::Heal {
                    count,
                    die,
                    modifier,
                } => effects.push(Effect::Heal {
                    dice: Some(dice(*count, *die)),
                    modifier: *modifier,
                    downed: false,
                }),
                OwnBlock::Condition { id, repeat } => effects.push(Effect::Condition {
                    id: id.clone(),
                    repeat: self.save().filter(|_| *repeat),
                    or: Vec::new(),
                    until_hurt: false,
                }),
                OwnBlock::Bonus(b) => b.apply(&mut buff),
                OwnBlock::Spell { .. } | OwnBlock::Prof { .. } | OwnBlock::Text { .. } => {}
            }
        }
        // Бонусы одного умения — один эффект на токене.
        if buff != Mods::default() {
            effects.push(Effect::Buff(buff));
        }
        let lone = self.aim == OwnAim::Caster || effects.is_empty();
        let area = (self.aim == OwnAim::Sphere && !lone).then(|| RecipeArea {
            shape: rustforge_protocol::wiki::AreaShape::Sphere,
            feet: self.radius.max(5),
            count: 1,
            ring: 0,
            wall: None,
            zone: None,
            difficult: false,
            obscures: false,
            aura: None,
        });
        Some(Homebrew {
            spell: Spell {
                id: self.key(c),
                name: self.name.clone(),
                level: 0,
                school: School::Evocation,
                classes: Vec::new(),
                time: match self.when {
                    OwnWhen::Bonus => "Бонусное действие",
                    OwnWhen::Reaction => "Реакция",
                    _ => "Действие",
                }
                .into(),
                range: match self.range {
                    _ if lone => "На себя".into(),
                    ..=5 => "Касание".into(),
                    n => format!("{n} футов"),
                },
                components: String::new(),
                duration: "Мгновенная".into(),
                concentration: false,
                ritual: false,
                summary: self.text.clone(),
                text: self.text.clone(),
                attack: false,
                save: save.map(|(a, _)| a),
                damage: None,
            },
            recipe: Recipe {
                target: match self.aim {
                    _ if lone => Target::Caster,
                    OwnAim::Three => Target::Many,
                    _ => Target::One,
                },
                count: if self.aim == OwnAim::Three { 3 } else { 1 },
                check: save.map_or(Check::None, |(ability, half)| Check::Save {
                    ability: Some(ability),
                    half,
                    willing: false,
                }),
                effects,
                rounds: self.rounds.max(1),
                area,
                ..Recipe::default()
            },
        })
    }

    fn save(&self) -> Option<Ability> {
        self.blocks.iter().find_map(|b| match b {
            OwnBlock::Save { ability, .. } => Some(*ability),
            _ => None,
        })
    }

    fn max_uses(&self, level: u8) -> Option<u8> {
        match self.uses {
            _ if self.when == OwnWhen::Always => None,
            OwnUses::Prof => Some(crate::hero::prof_bonus(level)),
            OwnUses::One => Some(1),
            OwnUses::Two => Some(2),
            OwnUses::Free => None,
        }
    }
}

impl OwnBonus {
    fn apply(&self, m: &mut Mods) {
        match self.to {
            BonusTo::Ac => m.ac += self.value,
            BonusTo::Saves => m.saves += self.value,
            BonusTo::SaveDie => m.save_dice = dice(1, self.die),
            BonusTo::SaveEdge => match self.ability {
                Some(a) => m.advantage_saves.push(a),
                None => m.all_saves = true,
            },
            BonusTo::AttackEdge => m.advantage_attacks = true,
            BonusTo::CheckEdge => match self.ability {
                Some(a) => m.advantage_checks.push(a),
                None => m.advantage_checks = Ability::ALL.to_vec(),
            },
            BonusTo::Weapon => m.weapon += self.value,
            BonusTo::WeaponDie => {
                m.weapon_dice = dice(1, self.die);
                m.weapon_kind.clone_from(&self.damage);
            }
            BonusTo::Speed => m.speed += self.value,
            BonusTo::Skill => {
                if let Some(s) = self.skill {
                    *m.skills.entry(s).or_default() += self.value;
                }
            }
            BonusTo::Resist => m.resist.push(self.damage.clone()),
            BonusTo::Initiative | BonusTo::Hp | BonusTo::Darkvision => {}
        }
    }

    fn check(&self, always: bool) -> Result<(), String> {
        let fits = match always {
            true => self.to.passive(),
            false => self.to.active(),
        };
        if !fits {
            return Err("такой бонус работает только в умении другого вида".into());
        }
        let ok = match self.to {
            BonusTo::Ac | BonusTo::Saves | BonusTo::Weapon | BonusTo::Initiative => {
                self.value != 0 && self.value.abs() <= 10
            }
            BonusTo::Skill => self.skill.is_some() && self.value != 0 && self.value.abs() <= 10,
            BonusTo::Hp => (1..=5).contains(&self.value),
            BonusTo::Speed => self.value != 0 && self.value.abs() <= 60,
            BonusTo::Darkvision => (10..=120).contains(&self.value),
            BonusTo::SaveDie => DICE.contains(&self.die),
            BonusTo::WeaponDie => DICE.contains(&self.die) && known_damage(&self.damage),
            BonusTo::Resist => known_damage(&self.damage),
            BonusTo::SaveEdge | BonusTo::AttackEdge | BonusTo::CheckEdge => true,
        };
        ok.then_some(())
            .ok_or_else(|| "проверьте число и что выбрано в бонусе".into())
    }
}

const DICE: [u8; 5] = [4, 6, 8, 10, 12];

fn known_damage(kind: &str) -> bool {
    !crate::magic::damage_kind(kind).is_empty()
}

// ---------------------------------------------------------------------------
// Умения героя
// ---------------------------------------------------------------------------

/// Умение вместе с записью, которая его даёт.
#[derive(Clone, Copy)]
pub struct Owned {
    pub content: &'static OwnContent,
    pub feature: &'static OwnFeature,
}

impl Owned {
    pub fn key(&self) -> String {
        self.feature.key(self.content)
    }

    /// Сколько раз до отдыха; `None` — без ограничений.
    pub fn max_uses(&self, s: &Sheet) -> Option<u8> {
        self.feature.max_uses(s.level)
    }

    /// Запас пуст: что его вернёт.
    pub fn exhausted(&self) -> &'static str {
        match self.feature.short {
            true => "Запас умения исчерпан: нужен короткий отдых.",
            false => "Запас умения исчерпан: нужен долгий отдых.",
        }
    }
}

/// Все свои умения героя, до которых он дорос.
pub fn features(s: &Sheet) -> Vec<Owned> {
    let mut out = Vec::new();
    let mut take = |id: &str, kind: OwnKind, level: u8| {
        if let Some(c) = content(id).filter(|c| c.kind == kind) {
            let ready = c.features.iter().filter(|f| f.level <= level);
            out.extend(ready.map(|feature| Owned {
                content: c,
                feature,
            }));
        }
    };
    for c in s.classes().filter(|c| c.level >= 3) {
        take(c.subclass, OwnKind::Subclass, c.level);
    }
    take(&s.species, OwnKind::Species, s.level);
    if let Some(b) = rules::background(&s.background) {
        take(&b.feat, OwnKind::Feat, s.level);
    }
    for f in &s.feats {
        take(&f.feat, OwnKind::Feat, s.level);
    }
    out
}

/// Умение по id действия.
pub fn feature(s: &Sheet, key: &str) -> Option<Owned> {
    if !is(key) {
        return None;
    }
    features(s).into_iter().find(|o| o.key() == key)
}

/// Действия своих умений: их id стоят в одном ряду с заклинаниями.
pub fn deeds(s: &Sheet) -> impl Iterator<Item = Owned> {
    let all = features(s).into_iter();
    all.filter(|o| o.feature.when != OwnWhen::Always)
}

fn granted(s: &Sheet) -> impl Iterator<Item = (Owned, &'static str)> {
    features(s).into_iter().flat_map(|o| {
        o.feature.blocks.iter().filter_map(move |b| match b {
            OwnBlock::Spell { id } => Some((o, id.as_str())),
            _ => None,
        })
    })
}

/// Заклинания, подготовленные всегда.
pub fn spells(s: &Sheet) -> Vec<String> {
    granted(s).map(|(_, id)| id.to_owned()).collect()
}

/// Класс, подкласс которого подготовил заклинание.
pub fn source(s: &Sheet, spell: &str) -> Option<&'static str> {
    let mut all = granted(s).filter(|(_, id)| *id == spell);
    all.find_map(|(o, _)| {
        let class = rules::class(&o.content.class)?;
        class.spellcasting.as_ref()?;
        Some(o.content.class.as_str())
    })
}

/// Характеристика заклинаний героя, который сам их не творит.
pub fn casting(s: &Sheet) -> Option<Ability> {
    let (o, _) = granted(s).next()?;
    Some(o.content.ability(o.feature))
}

/// Заклинания, которые раз в долгий отдых творятся без ячейки: от вида,
/// черты и подкласса, который сам ячеек не даёт.
pub fn free_spells(s: &Sheet) -> Vec<&'static str> {
    granted(s)
        .filter(|(o, _)| {
            let class = rules::class(&o.content.class);
            o.content.kind != OwnKind::Subclass || class.is_some_and(|c| c.spellcasting.is_none())
        })
        .map(|(_, id)| id)
        .collect()
}

/// СЛ, атака и характеристика умения или подаренного им заклинания.
pub fn stats(s: &Sheet, d: &Derived, id: &str) -> Option<SpellStats> {
    let o = feature(s, id).or_else(|| granted(s).find(|(_, sp)| *sp == id).map(|(o, _)| o))?;
    let ability = o.content.ability(o.feature);
    let bonus = i32::from(d.prof) + i32::from(d.mods[ability.index()]);
    let own = d.spellcasting.as_ref();
    Some(SpellStats {
        ability,
        dc: (8 + bonus).max(0) as u8,
        attack: bonus as i8,
        slots: own.map_or([0; 9], |s| s.slots),
        pact_level: own.map_or(0, |s| s.pact_level),
        pact: own.map_or(0, |s| s.pact),
        cantrips_max: 0,
        prepared_max: 0,
        max_level: own.map_or(0, |s| s.max_level),
    })
}

/// Постоянные прибавки листа от умений «Всегда».
#[derive(Default)]
pub struct Passive {
    pub ac: Vec<(i32, &'static str)>,
    pub saves: i32,
    pub speed: i32,
    pub initiative: i32,
    pub hp: Vec<(i32, &'static str)>,
    pub darkvision: u16,
    pub skills: Vec<(Skill, i32)>,
    pub resist: Vec<String>,
    pub prof: Vec<&'static OwnProf>,
}

impl Passive {
    pub fn of(s: &Sheet) -> Self {
        let mut p = Self::default();
        for o in features(s) {
            let (f, name) = (o.feature, o.feature.name.as_str());
            for b in &f.blocks {
                match b {
                    OwnBlock::Prof { what } => p.prof.push(what),
                    OwnBlock::Bonus(b) if f.when == OwnWhen::Always => p.add(b, name),
                    _ => {}
                }
            }
        }
        p
    }

    fn add(&mut self, b: &OwnBonus, name: &'static str) {
        let n = i32::from(b.value);
        match b.to {
            BonusTo::Ac => self.ac.push((n, name)),
            BonusTo::Saves => self.saves += n,
            BonusTo::Speed => self.speed += n,
            BonusTo::Initiative => self.initiative += n,
            BonusTo::Hp => self.hp.push((n, name)),
            BonusTo::Darkvision => {
                self.darkvision = self.darkvision.max(b.value.unsigned_abs().into())
            }
            BonusTo::Skill => self.skills.extend(b.skill.map(|s| (s, n))),
            BonusTo::Resist => self.resist.push(b.damage.clone()),
            _ => {}
        }
    }

    pub fn skill(&self, skill: Skill) -> i32 {
        let own = self.skills.iter().filter(|(s, _)| *s == skill);
        own.map(|(_, n)| n).sum()
    }

    /// Спасброски, которыми герой владеет.
    pub fn saves_known(&self) -> impl Iterator<Item = Ability> {
        self.prof.iter().filter_map(|p| match p {
            OwnProf::Save { ability } => Some(*ability),
            _ => None,
        })
    }

    pub fn armor(&self) -> impl Iterator<Item = ArmorKind> {
        self.prof.iter().filter_map(|p| match p {
            OwnProf::Armor { armor } => Some(*armor),
            _ => None,
        })
    }

    pub fn tools(&self) -> impl Iterator<Item = &'static str> {
        self.prof.iter().filter_map(|p| match p {
            OwnProf::Tool { name } => Some(name.as_str()),
            _ => None,
        })
    }
}

/// Владение воинским оружием от своего умения.
pub fn martial(s: &Sheet) -> bool {
    let all = Passive::of(s).prof;
    all.iter().any(|p| matches!(p, OwnProf::Martial))
}

/// Навыки, которыми герой владеет благодаря своим умениям.
pub fn skills(s: &Sheet) -> Vec<Skill> {
    let all = features(s).into_iter().flat_map(|o| &o.feature.blocks);
    all.filter_map(|b| match b {
        OwnBlock::Prof {
            what: OwnProf::Skill { skill },
        } => Some(*skill),
        _ => None,
    })
    .collect()
}

// ---------------------------------------------------------------------------
// Проверки
// ---------------------------------------------------------------------------

/// Свои записи, на которые ссылается лист.
pub fn used(s: &Sheet) -> Vec<&str> {
    let classes = s.classes().map(|c| c.subclass);
    let feats = s.feats.iter().map(|f| f.feat.as_str());
    let own = rules::background(&s.background).map(|b| b.feat.as_str());
    classes
        .chain([s.species.as_str(), s.background.as_str()])
        .chain(feats)
        .chain(own)
        .filter(|id| is(id))
        .collect()
}

fn between(what: &str, n: usize, max: usize) -> Result<(), String> {
    (n <= max)
        .then_some(())
        .ok_or_else(|| format!("{what}: не больше {max}."))
}

/// Проверить и привести в порядок запись мастера. Черновик может быть
/// неполным, открытая игрокам — нет.
pub fn clean(mut c: OwnContent) -> Result<OwnContent, String> {
    if !is(&c.id) || !rustforge_core::is_simple_id(&c.id) || c.id.len() > 40 {
        return Err("Неверный id записи.".into());
    }
    c.name = c.name.trim().to_owned();
    c.text = c.text.trim().to_owned();
    if c.name.is_empty() {
        return Err("Дайте название.".into());
    }
    between("Букв в названии", c.name.chars().count(), 60)?;
    between("Букв в описании", c.text.chars().count(), 2000)?;
    between("Умений", c.features.len(), 20)?;
    let levels = match c.kind {
        OwnKind::Subclass => levels(&c.class),
        OwnKind::Species => vec![1, 3, 5],
        OwnKind::Background | OwnKind::Feat => vec![0],
    };
    // Без класса характеристика по умолчанию не выводится: пусть её видно.
    if c.kind != OwnKind::Subclass {
        for f in &mut c.features {
            f.ability.get_or_insert(Ability::Con);
        }
    }
    match c.kind {
        OwnKind::Subclass if levels.is_empty() => return Err("Выберите класс.".into()),
        OwnKind::Species => {
            c.speed = c.speed.clamp(5, 60);
            c.darkvision = c.darkvision.min(120);
            c.sizes.dedup();
        }
        OwnKind::Background => {
            // У предысторий 2024 умений нет: их даёт черта.
            c.features.clear();
            if c.open {
                full_background(&c)?;
            }
        }
        _ => {}
    }
    let mut ids: Vec<String> = Vec::new();
    for f in &mut c.features {
        f.name = f.name.trim().to_owned();
        if f.name.is_empty() {
            return Err("Дайте название каждому умению.".into());
        }
        if f.id.is_empty() || ids.contains(&f.id) || !rustforge_core::is_simple_id(&f.id) {
            let mut free = (1..).map(|n| format!("f{n}"));
            let unused = |id: &String| !ids.contains(id);
            f.id = free.find(unused).expect("чисел хватит");
        }
        ids.push(f.id.clone());
        if !levels.contains(&f.level) {
            f.level = levels[0];
        }
        let name = f.name.clone();
        f.clean(c.open).map_err(|e| format!("«{name}»: {e}."))?;
    }
    c.features.sort_by_key(|f| f.level);
    if c.open && c.kind != OwnKind::Background && c.features.is_empty() {
        return Err("Добавьте хотя бы одно умение или сохраните черновиком.".into());
    }
    Ok(c)
}

fn full_background(c: &OwnContent) -> Result<(), String> {
    let mut abilities = c.abilities.clone();
    abilities.sort_by_key(|a| a.index());
    abilities.dedup();
    if abilities.len() != 3 || c.abilities.len() != 3 {
        return Err("Предыстория: выберите три разные характеристики.".into());
    }
    if c.skills.len() != 2 || c.skills[0] == c.skills[1] {
        return Err("Предыстория: выберите два разных навыка.".into());
    }
    let feat = rules::feat(&c.feat).filter(|f| f.category == FeatCategory::Origin);
    let feat = feat.ok_or("Предыстория: выберите черту происхождения.")?;
    if content(&feat.id).is_some_and(|f| !f.open) {
        return Err(format!("Черта «{}» ещё черновик.", feat.name));
    }
    if feat.id == "magic-initiate" && !["cleric", "druid", "wizard"].contains(&&*c.feat_list) {
        return Err("Предыстория: выберите список заклинаний для черты.".into());
    }
    if c.tool.trim().is_empty() {
        return Err("Предыстория: выберите инструмент.".into());
    }
    Ok(())
}

impl OwnFeature {
    fn clean(&mut self, open: bool) -> Result<(), String> {
        let always = self.when == OwnWhen::Always;
        if self.blocks.is_empty() && open {
            return Err("ничего не делает, добавьте блок".into());
        }
        between("блоков", self.blocks.len(), 8)?;
        between("букв в тексте", self.text.chars().count(), 2000)?;
        self.range = self.range.clamp(5, 300);
        self.radius = self.radius.clamp(5, 60);
        self.rounds = self.rounds.clamp(1, 600);
        let count = |f: fn(&OwnBlock) -> bool| self.blocks.iter().filter(|b| f(b)).count();
        if count(|b| matches!(b, OwnBlock::Save { .. })) > 1 {
            return Err("спасбросок в умении один".into());
        }
        for b in &self.blocks {
            b.check(always)?;
        }
        Ok(())
    }
}

impl OwnBlock {
    fn check(&self, always: bool) -> Result<(), String> {
        let cubes = |count: u8, die: u8| {
            ((1..=20).contains(&count) && DICE.contains(&die))
                .then_some(())
                .ok_or("кубов — от 1 до 20, от к4 до к12")
        };
        match self {
            OwnBlock::Damage { .. }
            | OwnBlock::Heal { .. }
            | OwnBlock::Save { .. }
            | OwnBlock::Condition { .. }
                if always =>
            {
                Err("урон, лечение, спасброски и состояния бывают только у действия".into())
            }
            OwnBlock::Damage {
                count, die, damage, ..
            } => {
                cubes(*count, *die)?;
                match known_damage(damage) {
                    true => Ok(()),
                    false => Err("выберите вид урона".into()),
                }
            }
            OwnBlock::Heal { count, die, .. } => Ok(cubes(*count, *die)?),
            OwnBlock::Save { .. } => Ok(()),
            OwnBlock::Condition { id, .. } => crate::articles::condition_ids()
                .any(|c| c == id)
                .then_some(())
                .ok_or_else(|| "выберите состояние".into()),
            OwnBlock::Bonus(b) => b.check(always),
            OwnBlock::Spell { id } => rules::spell(id)
                .filter(|_| !is(id))
                .map(|_| ())
                .ok_or_else(|| "выберите заклинание".into()),
            OwnBlock::Prof {
                what: OwnProf::Tool { name },
            } if name.trim().is_empty() || name.chars().count() > 60 => {
                Err("выберите инструмент".into())
            }
            OwnBlock::Prof { .. } => Ok(()),
            OwnBlock::Text { text } => {
                let text = text.trim();
                (!text.is_empty() && text.chars().count() <= 2000)
                    .then_some(())
                    .ok_or_else(|| "напишите текст".into())
            }
        }
    }
}

#[cfg(test)]
#[path = "own_tests.rs"]
mod tests;
