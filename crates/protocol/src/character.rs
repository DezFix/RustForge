//! Герой: что выбрал игрок ([`Sheet`]) и что из этого посчитал сервер ([`Derived`]).
//!
//! Клиент присылает только [`Sheet`]; сервер проверяет выбор по SRD, считает
//! КЗ, хиты, бонусы и рассылает [`Character`] целиком.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::srd::{Ability, Skill};

/// Герой целиком (видят владелец и мастер).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Character {
    pub id: String,
    /// id игрока, который играет героем; `None` — свободен (герой мастера).
    pub owner: Option<String>,
    /// Мастер временно управляет героем игрока.
    #[serde(default)]
    pub master_controlled: bool,
    /// Конструктор ещё не завершён.
    pub draft: bool,
    pub sheet: Sheet,
    pub derived: Derived,
}

/// Герой в общем списке (видят все): для выбора при входе и занятых портретов.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HeroSummary {
    pub id: String,
    pub name: String,
    pub color: String,
    pub portrait: Option<Portrait>,
    /// «Эльф · Следопыт 5».
    pub line: String,
    pub level: u8,
    pub owner: Option<String>,
    pub draft: bool,
}

/// Портрет героя.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum Portrait {
    /// Из встроенной галереи (`content/portraits.json`); закрепляется за героем.
    Gallery { id: String },
    /// Своя картинка, уже обрезанная в круг (ассет мира).
    Upload { asset: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum AbilityMethod {
    /// 15, 14, 13, 12, 10, 8.
    #[default]
    Standard,
    /// 27 очков, значения 8–15.
    PointBuy,
    /// 4d6 без меньшего, шесть раз (бросает сервер).
    Roll,
    /// Любые значения 3–20.
    Manual,
}

/// Лист героя: всё, что выбирает игрок. Пустые строки — «ещё не выбрано».
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct Sheet {
    pub name: String,
    pub color: String,
    pub portrait: Option<Portrait>,
    pub species: String,
    pub lineage: String,
    pub class: String,
    pub subclass: String,
    pub level: u8,
    pub background: String,
    pub method: AbilityMethod,
    /// Значения характеристик до бонусов (0 — не распределено).
    pub base: [u8; 6],
    /// Результаты бросков 4d6 (для способа «Броски»).
    pub rolled: Vec<u8>,
    /// Бонусы предыстории: +2/+1 или +1/+1/+1.
    pub bonus: [u8; 6],
    /// Навыки на выбор (класс, вид, черты); навыки предыстории добавляются сами.
    pub skills: Vec<Skill>,
    pub expertise: Vec<Skill>,
    /// Черты кроме черты предыстории: вида, уровней, боевой стиль.
    pub feats: Vec<FeatPick>,
    /// Выбор заклинаний для черты предыстории («Посвящённый в магию»).
    pub background_feat: FeatPick,
    /// Выбранные наборы снаряжения (индексы `equipment` класса и предыстории).
    pub class_kit: Option<u8>,
    pub background_kit: Option<u8>,
    pub inventory: Vec<InventoryItem>,
    pub coins: Coins,
    pub cantrips: Vec<String>,
    pub spells: Vec<String>,
    /// Прибавка хитов за уровни 2+ (броски или среднее).
    pub hp_rolls: Vec<u8>,
    pub hp: HitPoints,
    /// Потраченные ячейки по кругам 1–9.
    pub slots_used: [u8; 9],
    pub inspiration: bool,
    pub xp: u32,
    pub resources_spent: std::collections::BTreeMap<String, u8>,
    pub details: Details,
    /// Шаг конструктора, на котором остановились (1–9).
    pub step: u8,
}

impl Default for Sheet {
    fn default() -> Self {
        Self {
            name: String::new(),
            color: "#8a6a38".into(),
            portrait: None,
            species: String::new(),
            lineage: String::new(),
            class: String::new(),
            subclass: String::new(),
            level: 1,
            background: String::new(),
            method: AbilityMethod::Standard,
            base: [0; 6],
            rolled: Vec::new(),
            bonus: [0; 6],
            skills: Vec::new(),
            expertise: Vec::new(),
            feats: Vec::new(),
            background_feat: FeatPick::default(),
            class_kit: None,
            background_kit: None,
            inventory: Vec::new(),
            coins: Coins::default(),
            cantrips: Vec::new(),
            spells: Vec::new(),
            hp_rolls: Vec::new(),
            hp: HitPoints::default(),
            slots_used: [0; 9],
            inspiration: false,
            xp: 0,
            resources_spent: Default::default(),
            details: Details::default(),
            step: 1,
        }
    }
}

/// Выбранная черта и что в ней выбрано.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct FeatPick {
    pub feat: String,
    /// Откуда черта: «species», «style», «level4»…
    pub source: String,
    /// Прибавки к характеристикам.
    pub abilities: [u8; 6],
    /// Заговоры и заклинания черты («Посвящённый в магию»).
    pub spells: Vec<String>,
    /// Навыки черты («Одарённый»).
    pub skills: Vec<Skill>,
    /// Список заклинаний черты (id класса).
    pub list: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct InventoryItem {
    /// id экземпляра в инвентаре героя; выдаёт сервер.
    #[serde(default)]
    pub id: String,
    /// id предмета SRD или пусто для своего предмета.
    #[serde(default)]
    pub item: String,
    pub name: String,
    pub qty: u16,
    #[serde(default)]
    pub equipped: bool,
    /// Вес одной штуки, фнт. У предметов SRD берётся из справочника.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub weight: Option<f32>,
    /// «Оружие», «Доспех», «Зелье»… — для своего предмета и иконки.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub kind: Option<String>,
    /// Урон своего оружия, «1d8+2».
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub damage: Option<String>,
    /// КЗ своего доспеха.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub armor: Option<u8>,
    /// Цена своего предмета, «15 зм».
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cost: Option<String>,
    /// Картинка (имя ассета мира) или пусто — иконка категории.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub image: Option<String>,
    /// Свойства чудесного предмета и состояние его заряда/настройки.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub instance: Option<crate::inventory::ItemInstance>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct Coins {
    pub gp: u32,
    pub sp: u32,
    pub cp: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct HitPoints {
    /// Текущие хиты; `None` — полные.
    pub current: Option<u16>,
    pub temp: u16,
    pub dice_used: u8,
    pub death_successes: u8,
    pub death_failures: u8,
}

impl HitPoints {
    pub fn resolve_death_save(&mut self, result: u8) {
        match result {
            20 => {
                self.current = Some(1);
                self.death_successes = 0;
                self.death_failures = 0;
            }
            10..=19 => self.death_successes = (self.death_successes + 1).min(3),
            _ => {
                self.death_failures = (self.death_failures + if result == 1 { 2 } else { 1 }).min(3)
            }
        }
    }

    pub fn life_status(&self) -> Option<&'static str> {
        (self.current == Some(0)).then_some(if self.death_failures >= 3 {
            "Мёртв"
        } else if self.death_successes >= 3 {
            "Стабилен"
        } else {
            "Без сознания"
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct Details {
    pub alignment: String,
    pub appearance: String,
    pub ideal: String,
    pub bond: String,
    pub flaw: String,
    pub backstory: String,
    pub notes: String,
}

// ---------------------------------------------------------------------------
// Расчёты сервера
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Proficiency {
    #[default]
    None,
    Proficient,
    Expert,
}

/// Посчитанные значения листа.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Derived {
    #[serde(default)]
    pub resources: Vec<crate::progress::ResourcePool>,
    /// «Эльф · Следопыт 1 · Солдат».
    pub line: String,
    pub scores: [u8; 6],
    pub mods: [i8; 6],
    pub prof: u8,
    pub ac: u8,
    pub hp_max: u16,
    pub hp: u16,
    pub hit_die: u8,
    pub initiative: i8,
    pub speed: u8,
    pub darkvision: u16,
    pub passive_perception: u8,
    /// Общий вес инвентаря, фнт. `default` — миры, сохранённые до этого поля.
    #[serde(default)]
    pub carried: f32,
    /// Переносимый вес: Сила × 15, фнт.
    #[serde(default)]
    pub capacity: u16,
    pub saves: Vec<SaveLine>,
    pub skills: Vec<SkillLine>,
    pub attacks: Vec<Attack>,
    pub spellcasting: Option<SpellStats>,
    pub features: Vec<FeatureLine>,
    pub armor_prof: String,
    pub weapon_prof: String,
    pub tool_prof: String,
    /// «Откуда цифры»: как получено каждое важное число.
    pub explain: Vec<Explain>,
    /// Сколько всего навыков на выбор и компетентностей.
    pub skill_picks: u8,
    pub expertise_picks: u8,
    /// Что ещё не выбрано или выбрано неверно — по шагам конструктора.
    pub issues: Vec<Issue>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SaveLine {
    pub ability: Ability,
    pub proficient: bool,
    pub bonus: i8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SkillLine {
    pub skill: Skill,
    pub prof: Proficiency,
    pub bonus: i8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Attack {
    pub name: String,
    pub to_hit: i8,
    /// Формула урона: «1d8+3».
    pub damage: String,
    pub damage_type: String,
    /// «дальнобойное 150/600», «фехтовальное».
    pub note: String,
    pub ranged: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SpellStats {
    pub ability: Ability,
    pub dc: u8,
    pub attack: i8,
    /// Ячейки по кругам 1–9.
    pub slots: [u8; 9],
    /// Ячейки договора колдуна: сколько и какого круга.
    pub pact_level: u8,
    pub cantrips_max: u8,
    pub prepared_max: u8,
    /// Самый высокий доступный круг.
    pub max_level: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FeatureLine {
    pub name: String,
    pub text: String,
    /// Откуда: «Следопыт 2», «Эльф», «Черта».
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Explain {
    pub label: String,
    pub value: String,
    /// «11 кожаный доспех + 3 Лвк».
    pub formula: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Issue {
    /// Шаг конструктора 1–9.
    pub step: u8,
    pub text: String,
}

/// Что бросить с листа героя (формулу считает сервер).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum SheetRoll {
    Ability {
        ability: Ability,
    },
    Save {
        ability: Ability,
    },
    Skill {
        skill: Skill,
    },
    Initiative,
    /// Попадание оружием (индекс в `derived.attacks`).
    Attack {
        index: u8,
    },
    Damage {
        index: u8,
    },
    SpellAttack,
    /// Урон или лечение заклинания (базовый круг).
    SpellEffect {
        spell: String,
    },
    DeathSave,
    HitDie,
}
