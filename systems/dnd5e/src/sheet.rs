//! Герой: что выбрал игрок ([`Sheet`]) и что из этого посчитал сервер ([`Derived`]).
//!
//! Клиент присылает только [`Sheet`]; сервер проверяет выбор по SRD, считает
//! КЗ, хиты, бонусы и рассылает [`Character`] целиком.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::srd::{Ability, Skill};
use rustforge_protocol::Portrait;

/// Герой целиком (видят владелец и мастер): общая запись ядра с данными D&D.
pub type Character = rustforge_protocol::Actor<HeroData>;

/// Тип записи персонажа для героев игроков.
pub const HERO_KIND: &str = "hero";

/// Данные героя D&D в общей записи персонажа.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct HeroData {
    /// Конструктор ещё не завершён.
    pub draft: bool,
    /// Мастер подтвердил героя для игры.
    #[serde(default = "approved_default")]
    pub approved: bool,
    pub sheet: Sheet,
    pub derived: Derived,
}

/// Старые миры не хранили подтверждение: их герои уже играли.
fn approved_default() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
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
#[ts(export, export_to = "dnd5e/")]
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
    /// «Оружейное мастерство»: id видов оружия, свойства которых освоены.
    pub masteries: Vec<String>,
    /// Языки кроме Общего: два стандартных на выбор (SRD 5.2.1).
    #[serde(default)]
    pub languages: Vec<String>,
    /// Выбор заклинаний для черты предыстории («Посвящённый в магию»).
    pub background_feat: FeatPick,
    /// Выбранные наборы снаряжения (индексы `equipment` класса и предыстории).
    pub class_kit: Option<u8>,
    pub background_kit: Option<u8>,
    /// Выбор «на выбор» в наборах: общий предмет → его вид
    /// («gaming-set» → «dice-set»).
    pub kit_picks: std::collections::BTreeMap<String, String>,
    pub inventory: Vec<InventoryItem>,
    pub coins: Coins,
    pub cantrips: Vec<String>,
    pub spells: Vec<String>,
    /// Дар мастера: заклинания вне списка класса и лимитов подготовки.
    /// Одно применение без ячейки, после него заклинание пропадает.
    pub granted: Vec<String>,
    /// Прибавка хитов за уровни 2+ (броски или среднее).
    pub hp_rolls: Vec<u8>,
    pub hp: HitPoints,
    /// Потраченные ячейки по кругам 1–9.
    pub slots_used: [u8; 9],
    pub inspiration: bool,
    pub xp: u32,
    /// Опыта хватает, но уровень повышается только после долгого отдыха.
    #[serde(default)]
    pub level_ready: bool,
    /// Уже брошенная кость хитов следующего уровня: перебросить или заменить
    /// её средним нельзя, даже закрыв окно прокачки.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub level_hp: Option<u8>,
    pub resources_spent: std::collections::BTreeMap<String, u8>,
    pub details: Details,
    /// Шаг конструктора, на котором остановились (1–9).
    pub step: u8,
    /// Формы, которые назначил мастер; меняет их только мастер.
    pub forms: Vec<HeroForm>,
    /// id текущей формы; пусто — свой облик.
    pub form: String,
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
            masteries: Vec::new(),
            languages: Vec::new(),
            background_feat: FeatPick::default(),
            class_kit: None,
            kit_picks: Default::default(),
            background_kit: None,
            inventory: Vec::new(),
            coins: Coins::default(),
            cantrips: Vec::new(),
            spells: Vec::new(),
            granted: Vec::new(),
            hp_rolls: Vec::new(),
            hp: HitPoints::default(),
            slots_used: [0; 9],
            inspiration: false,
            xp: 0,
            level_ready: false,
            level_hp: None,
            resources_spent: Default::default(),
            details: Details::default(),
            step: 1,
            forms: Vec::new(),
            form: String::new(),
        }
    }
}

/// Форма героя (облик зверя, превращение): её назначает мастер, выбирает владелец.
/// Личность, инвентарь, опыт, хиты и место в инициативе остаются героя.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, export_to = "dnd5e/")]
pub struct HeroForm {
    pub id: String,
    pub name: String,
    /// Существо бестиария, из которого взяты значения (`wolf`), или пусто.
    pub beast: String,
    /// Облик токена: иллюстрация существа или загруженная картинка.
    pub image: Option<Portrait>,
    /// Характеристики формы: Сил, Лвк, Тел, Инт, Мдр, Хар (0 — своя).
    pub scores: [u8; 6],
    pub ac: Option<u8>,
    pub speed: Option<u8>,
    pub darkvision: Option<u16>,
    /// Временные хиты при принятии формы.
    pub temp_hp: u16,
    /// Атаки формы.
    pub attacks: Vec<Attack>,
    /// Оставить и оружейные атаки героя.
    pub keep_weapons: bool,
}

/// Выбранная черта и что в ней выбрано.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, export_to = "dnd5e/")]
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
#[ts(export, export_to = "dnd5e/")]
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
#[ts(export, export_to = "dnd5e/")]
pub struct Coins {
    pub gp: u32,
    pub sp: u32,
    pub cp: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, export_to = "dnd5e/")]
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
#[ts(export, export_to = "dnd5e/")]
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
#[ts(export, export_to = "dnd5e/")]
pub enum Proficiency {
    #[default]
    None,
    Proficient,
    Expert,
}

/// Предмет сумки, как его рисует сетка инвентаря.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct BagItem {
    pub id: String,
    pub name: String,
    pub qty: u16,
    pub equipped: bool,
    /// Картинка мира, если задана.
    #[serde(default)]
    pub image: String,
    /// Ключ иллюстрации по умолчанию (`item/dagger`).
    pub art: String,
    /// `weapon`, `armor`, `consumable`, `other` — для фильтров.
    pub group: String,
    /// Куда надевается: `armor`, `hand`, `shield`, `ring`, `neck`, `cloak` или пусто.
    pub slot: String,
    /// «Оружие · обычное».
    pub kind: String,
    pub info: String,
    /// «0,5 фнт · 50 зм».
    pub meta: String,
    /// Заряды «2 / 3» или пусто.
    pub charges: String,
    pub usable: bool,
    pub attuned: bool,
    pub attunement: bool,
    /// Надетое в правой и левой руке (двуручное занимает обе).
    #[serde(default)]
    pub main: bool,
    #[serde(default)]
    pub off: bool,
    /// Набор снаряжения: его можно распаковать на отдельные предметы.
    #[serde(default)]
    pub kit: bool,
}

/// Посчитанные значения листа.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct Derived {
    #[serde(default)]
    pub resources: Vec<ResourcePool>,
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
    /// Сумка для сетки инвентаря: те же предметы с разделом, местом и подписями.
    #[serde(default)]
    pub bag: Vec<BagItem>,
    /// На сколько магических предметов герой настроен (не больше трёх).
    #[serde(default)]
    pub attuned: u8,
    pub saves: Vec<SaveLine>,
    pub skills: Vec<SkillLine>,
    pub attacks: Vec<Attack>,
    /// Все действия героя одним списком: оружие, заклинания, расходники.
    #[serde(default)]
    pub actions: Vec<crate::casting::HeroAction>,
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
    /// Сколько видов оружия герой осваивает «Оружейным мастерством».
    #[serde(default)]
    pub mastery_picks: u8,
    /// Что ещё не выбрано или выбрано неверно — по шагам конструктора.
    pub issues: Vec<Issue>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct SaveLine {
    pub ability: Ability,
    pub proficient: bool,
    pub bonus: i8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct SkillLine {
    pub skill: Skill,
    pub prof: Proficiency,
    pub bonus: i8,
}

/// Часть урона атаки со своим видом.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct DamagePart {
    pub damage: String,
    pub damage_type: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct Attack {
    pub name: String,
    pub to_hit: i8,
    /// Формула урона: «1d8+3».
    pub damage: String,
    pub damage_type: String,
    /// Второй урон атаки: «плюс 2d6 яд» у зверя.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<DamagePart>>", optional)]
    pub extra: Vec<DamagePart>,
    /// «дальнобойное 150/600», «фехтовальное».
    pub note: String,
    pub ranged: bool,
    /// Статья магического оружия, урон которого зависит от типа цели.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub arm: Option<String>,
    /// Освоенное свойство мастерства этого оружия («Задевание»).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub mastery: Option<String>,
    /// Модификатор характеристики атаки (урон «Задевания»).
    #[serde(default)]
    pub ability_mod: i8,
    /// СЛ спасброска от свойства мастерства: 8 + модификатор + мастерство.
    #[serde(default)]
    pub mastery_dc: u8,
}

impl Attack {
    /// Весь урон для подписи: «1d8+4 колющий + 2d6 яд».
    pub fn damage_line(&self) -> String {
        let mut line = format!("{} {}", self.damage, self.damage_type);
        for part in &self.extra {
            line.push_str(&format!(" + {} {}", part.damage, part.damage_type));
        }
        line
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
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
#[ts(export, export_to = "dnd5e/")]
pub struct FeatureLine {
    pub name: String,
    pub text: String,
    /// Откуда: «Следопыт 2», «Эльф», «Черта».
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct Explain {
    pub label: String,
    pub value: String,
    /// «11 кожаный доспех + 3 Лвк».
    pub formula: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct Issue {
    /// Шаг конструктора 1–9.
    pub step: u8,
    pub text: String,
}

/// Ресурс класса (второе дыхание, ки и т. п.).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct ResourcePool {
    pub id: String,
    pub name: String,
    pub max: u8,
    pub remaining: u8,
    pub recover_short: u8,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn death_save_thresholds_and_natural_rolls() {
        let mut hp = HitPoints {
            current: Some(0),
            ..Default::default()
        };
        hp.resolve_death_save(1);
        assert_eq!(hp.death_failures, 2);
        hp.resolve_death_save(9);
        assert_eq!(hp.life_status(), Some("Мёртв"));
        hp.death_failures = 0;
        for die in [10, 12, 19] {
            hp.resolve_death_save(die);
        }
        assert_eq!(hp.life_status(), Some("Стабилен"));
        hp.death_successes = 1;
        hp.death_failures = 1;
        hp.resolve_death_save(20);
        assert_eq!(
            (hp.current, hp.death_successes, hp.death_failures),
            (Some(1), 0, 0)
        );
    }

    /// Герой, сохранённый до общей записи, читается и пишется тем же JSON.
    #[test]
    fn hero_keeps_flat_json() {
        let hero = Character {
            id: "h1".into(),
            owner: Some("p1".into()),
            master_controlled: true,
            system: HeroData {
                draft: false,
                approved: true,
                sheet: Default::default(),
                derived: Default::default(),
            },
            ..Default::default()
        };
        let json = serde_json::to_value(&hero).unwrap();
        let keys: Vec<&str> = json
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        for key in [
            "id",
            "owner",
            "masterControlled",
            "draft",
            "sheet",
            "derived",
        ] {
            assert!(keys.contains(&key), "нет поля {key}");
        }
        assert!(!keys.contains(&"system"));
        let back: Character = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(back, hero);
        // Запись ядра хранит тот же JSON и разбирается обратно.
        let record: rustforge_protocol::ActorRecord = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(serde_json::to_value(&record).unwrap(), json);
        assert_eq!(record.parse::<HeroData>().unwrap(), hero);
        assert_eq!(hero.to_record().unwrap(), record);
    }
}
