//! Конструктор магии: заклинание собирается из блоков «цель», «проверка»,
//! «эффекты», «время». Рецепты SRD лежат в `content/srd/magic.json`; хомбрю
//! мастера будет записываться тем же форматом.
//!
//! Блоки описывают, *что* делает заклинание; применяет их сервер
//! (`play::battle::recipe`). Бафф или дебафф хранится на токене как эффект с
//! id заклинания, а его числа берутся отсюда: КЗ, спасброски и атаки сами
//! их учитывают ([`mods`]).
use std::collections::BTreeMap;
use std::sync::{OnceLock, RwLock};

use serde::{Deserialize, Serialize};

use crate::srd::Ability;

/// Рецепт заклинания.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Recipe {
    /// Кого затрагивает.
    #[serde(default)]
    pub target: Target,
    /// Сколько существ на базовом круге (для [`Target::Many`]).
    #[serde(default)]
    pub count: u8,
    /// Сколько существ прибавляет каждый круг ячейки выше базового.
    #[serde(default)]
    pub per_circle: u8,
    /// На какие типы существ действует заклинание; пусто — на всех.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub only: Vec<crate::creature::CreatureType>,
    /// На какие типы не действует («Воскрешение» — не на нежить).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub except: Vec<crate::creature::CreatureType>,
    /// Что решает, сработало ли заклинание на цели.
    #[serde(default)]
    pub check: Check,
    /// Что происходит с целью.
    #[serde(default)]
    pub effects: Vec<Effect>,
    /// Сколько длится бафф или состояние в раундах; 0 — по длительности
    /// заклинания из SRD.
    #[serde(default)]
    pub rounds: u32,
    /// Область на карте: заклинание действует на всех в ней (сфера, конус,
    /// линия, куб, цилиндр), стоит стеной или кольцом, держится зоной.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<RecipeArea>,
    /// Призванное оружие («Духовное оружие»): пока держится концентрация,
    /// заклинатель повторяет заклинание бонусным действием без ячейки.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub repeat: bool,
    /// Можно сотворить реакцией вместо атаки по возможности. Действует при
    /// домашнем правиле мира; по SRD 5.2.1 это только рукопашный удар.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub opportunity: bool,
    /// Что получает цель при успешном спасброске («Луч слабости»: помеха на
    /// следующую атаку).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_save: Option<OnSave>,
    /// Урон даёт цели новый спасбросок с преимуществом («Безудержный смех»).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hurt_save: bool,
}

/// Состояние при успешном спасброске: до начала следующего хода заклинателя.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OnSave {
    pub id: String,
    /// Дольше: до конца следующего хода цели.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub own_end: bool,
}

/// Одно из действий заклинания на выбор заклинателя («Увеличение»).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Form {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub mods: Mods,
}

/// Область заклинания из конструктора.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RecipeArea {
    pub shape: rustforge_protocol::wiki::AreaShape,
    /// Радиус, длина или сторона в футах.
    pub feet: u16,
    /// Сколько областей ставит заклинатель (буря из кубов, метеоры).
    #[serde(default = "one")]
    pub count: u8,
    /// Радиус кольца на выбор вместо прямой стены (0 — без кольца).
    #[serde(default)]
    pub ring: u16,
    /// Стена: что она задерживает на карте, пока держится заклинание.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wall: Option<WallStop>,
    /// Зона остаётся на карте и действует снова: при входе, в начале или
    /// в конце хода существа внутри.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zone: Option<ZoneWhen>,
    /// Область — труднопроходимая местность.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub difficult: bool,
    /// Область сильно заслоняет обзор.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub obscures: bool,
    /// Эманация: круг идёт за заклинателем, пока он сосредоточен.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aura: Option<Aura>,
}

/// На кого действует аура.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Aura {
    #[serde(default)]
    pub who: AuraWho,
    /// И на самого заклинателя.
    #[serde(default)]
    pub caster: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AuraWho {
    #[default]
    All,
    Allies,
    Enemies,
}

/// Что задерживает стена заклинания.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WallStop {
    #[serde(default)]
    pub movement: bool,
    #[serde(default)]
    pub sight: bool,
}

/// Когда зона действует снова.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ZoneWhen {
    #[serde(default)]
    pub enter: bool,
    #[serde(default)]
    pub start: bool,
    #[serde(default)]
    pub end: bool,
}

/// Цель заклинания.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Target {
    /// Сам заклинатель.
    Caster,
    /// Одно существо.
    #[default]
    One,
    /// Несколько существ: [`Recipe::count`] плюс [`Recipe::per_circle`].
    Many,
}

/// Проверка на цели.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Check {
    /// Действует всегда (союзникам — баффы, лечение).
    #[default]
    None,
    /// Спасбросок цели; характеристика — из заклинания или указанная.
    /// `half` — успех оставляет половину урона, остальное снимает.
    Save {
        #[serde(default)]
        ability: Option<Ability>,
        #[serde(default)]
        half: bool,
        /// Согласная цель (своя сторона) спасбросок не делает («Увеличение»).
        #[serde(default)]
        willing: bool,
    },
    /// Атака заклинанием против КЗ цели; промах — без эффекта.
    Attack,
}

/// Эффект на цели.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
#[allow(clippy::large_enum_variant)] // рецептов немного, и читаются они один раз
pub enum Effect {
    /// Урон: кости заклинания (с ростом по кругу) или свои.
    Damage {
        #[serde(default)]
        dice: Option<String>,
        /// Тип урона: «огн», «излучен», «психич»…
        #[serde(rename = "type")]
        kind: String,
        /// Прибавить модификатор заклинательной характеристики (оружие заклинания).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        modifier: bool,
        /// Вид урона на выбор заклинателя («Чародейская вспышка»).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        kinds: Vec<String>,
        /// Каждая выпавшая 8 добавляет кость, не больше модификатора.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        burst: bool,
    },
    /// Урон в начале каждого хода цели, пока на ней держится эффект.
    /// `end` — после урона спасбросок, успех снимает эффект.
    Ongoing {
        dice: String,
        #[serde(rename = "type")]
        kind: String,
        #[serde(default)]
        end: Option<Ability>,
    },
    /// Максимум и текущие хиты выше на `dice` («Подмога»): за каждый круг
    /// ячейки выше базового — ещё `per_circle`.
    #[serde(rename_all = "camelCase")]
    MaxHp {
        dice: String,
        #[serde(default)]
        per_circle: u16,
    },
    /// Цель висит в воздухе на этой высоте, пока держится эффект.
    Lift { feet: u16 },
    /// Одно действие из списка на выбор заклинателя.
    Forms { forms: Vec<Form> },
    /// Закончить заклинания на цели («Рассеивание магии»).
    Dispel,
    /// Снять проклятия («Снятие проклятия»).
    Uncurse,
    /// Лечение: кости заклинания или свои; `modifier` — прибавить
    /// модификатор заклинательной характеристики.
    Heal {
        #[serde(default)]
        dice: Option<String>,
        #[serde(default)]
        modifier: bool,
        /// Только существу с 0 хитов («Аура жизни»).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        downed: bool,
    },
    /// Временные хиты.
    TempHp {
        dice: String,
        #[serde(default)]
        modifier: bool,
    },
    /// Бафф или дебафф на время: числа — в [`Mods`].
    Buff(Mods),
    /// Состояние на время; `repeat` — повторный спасброск в конце хода цели.
    Condition {
        id: String,
        #[serde(default)]
        repeat: Option<Ability>,
        /// Другие состояния на выбор заклинателя («Слепота/глухота»).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        or: Vec<String>,
        /// Кончается от любого урона («Очарование личности»).
        #[serde(
            default,
            rename = "untilHurt",
            skip_serializing_if = "std::ops::Not::not"
        )]
        until_hurt: bool,
    },
    /// Снять первое найденное из перечисленных состояний.
    Cure { ids: Vec<String> },
    /// Призыв: заклинатель выбирает одно существо бестиария из списка,
    /// на карту встают `count` таких существ рядом с выбранной клеткой.
    Summon {
        creatures: Vec<String>,
        #[serde(default = "one")]
        count: u8,
    },
    /// Телепорт заклинателя в свободную клетку в пределах `feet`.
    Teleport { feet: u16 },
    /// Цель начинает светить: яркий и тусклый свет, фт («Свет», «Дневной
    /// свет»). Гасит свет мастер в настройках токена.
    Light { bright: u16, dim: u16 },
    /// Возвращение к жизни: хиты `hp` (0 — полный максимум), спасброски
    /// от смерти обнуляются («Возрождение», «Воскрешение»).
    Revive {
        #[serde(default)]
        hp: u16,
    },
}

/// Числа баффа или дебаффа.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Mods {
    /// Прибавка к КЗ.
    #[serde(default)]
    pub ac: i8,
    /// Базовая КЗ без доспеха: «13» значит 13 + модификатор Ловкости.
    #[serde(default)]
    pub ac_base: u8,
    /// Прибавка ко всем спасброскам.
    #[serde(default)]
    pub saves: i8,
    /// Преимущество на спасброски этих характеристик; пусто и `all_saves` —
    /// на все.
    #[serde(default)]
    pub advantage_saves: Vec<Ability>,
    #[serde(default)]
    pub all_saves: bool,
    /// Преимущество на свои броски атаки.
    #[serde(default)]
    pub advantage_attacks: bool,
    /// Атаки по существу с помехой.
    #[serde(default)]
    pub attackers_disadvantage: bool,
    /// Прибавка к скорости, фт («Поспешное отступление»).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub speed: i8,
    /// Кость к спасброскам («Сопротивление»: «1d4»).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub save_dice: String,
    /// Хиты падают до 0 — вместо этого остаётся 1, эффект пропадает
    /// («Защита от смерти»).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub death_ward: bool,
    /// Свои броски атаки с помехой («Луч слабости»).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub disadvantage_attacks: bool,
    /// Атаки по существу с преимуществом.
    #[serde(default)]
    pub attackers_advantage: bool,
    /// Прибавка к броскам атаки оружием и к их урону (за круг — см.
    /// `weapon_steps`).
    #[serde(default)]
    pub weapon: i8,
    /// Сопротивление урону: типы или «all».
    #[serde(default)]
    pub resist: Vec<String>,
    /// Иммунитет к состояниям: эффекты этих состояний не действуют.
    #[serde(default)]
    pub immune: Vec<String>,
    /// Бонус оружия по кругу ячейки: `[круг, бонус]` — с этого круга бонус
    /// заменяет `weapon` («Магическое оружие»: +2 на 3–5, +3 на 6+).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub weapon_steps: Vec<[u8; 2]>,
    /// Иммунитет к урону этих видов («Сокрытие разума»: психическая энергия).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub immune_damage: Vec<String>,
    /// Сопротивление одному виду урона на выбор заклинателя («Защита от
    /// энергии»); выбранный вид пишется в эффект: `id:вид`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub resist_choice: Vec<String>,
    /// Помеха атакующим и иммунитет к состояниям — только против этих типов
    /// существ; пусто — против всех («Защита от добра и зла»).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub against: Vec<crate::creature::CreatureType>,
    /// Любое лечение даёт максимум хитов («Маяк надежды»).
    #[serde(default)]
    pub max_heal: bool,
    /// Преимущество на спасброски от смерти.
    #[serde(default)]
    pub death_saves: bool,
    /// Лишние кости урона при попадании оружием: «1d8».
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub weapon_dice: String,
    /// Тип этого лишнего урона: «силов», «излучен»…
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub weapon_kind: String,
    /// Преимущество на проверки этих характеристик.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub advantage_checks: Vec<Ability>,
    /// Помеха на проверки этих характеристик.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hinder_checks: Vec<Ability>,
    /// Помеха на спасброски этих характеристик.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hinder_saves: Vec<Ability>,
    /// Помеха на атаки Силой («Луч слабости»).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub weak_attacks: bool,
    /// Бонус к навыкам («Бесследное передвижение»: Скрытность +10).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub skills: BTreeMap<crate::srd::Skill, i8>,
    /// На проверках Харизмы выпавшее число не меньше этого («Бойкость»).
    #[serde(default, skip_serializing_if = "no_floor")]
    pub charisma_floor: u8,
    /// Столько вычитается из каждого броска урона существа: «1d8».
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub damage_minus: String,
    /// То же, но только из урона оружием, и урон не меньше 1.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub weapon_minus: String,
    /// `resist_choice` не делит урон пополам, а снимает 1к4 раз за ход
    /// («Сопротивление»).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub soften: bool,
    /// Истинное зрение, фт.
    #[serde(default, skip_serializing_if = "no_sight")]
    pub truesight: u16,
    /// Рывок бонусным действием («Поспешное отступление»).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub quick_dash: bool,
    /// Не действует, пока на существе надет доспех («Доспехи мага»).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bare: bool,
    /// Падение без урона («Падение пёрышком»).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub soft_fall: bool,
    /// Ни атак, ни заклинаний («Газообразная форма»).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub harmless: bool,
    /// Скорость полёта, фт.
    #[serde(default, skip_serializing_if = "no_sight")]
    pub fly: u16,
}

fn no_floor(v: &u8) -> bool {
    *v == 0
}

fn no_sight(v: &u16) -> bool {
    *v == 0
}

/// Рецепт только помогает цели: без спасброска и атаки, и каждый эффект —
/// во благо.
pub fn helps(r: &Recipe) -> bool {
    let kind = |m: &Mods| {
        !m.attackers_advantage
            && !m.disadvantage_attacks
            && !m.weak_attacks
            && m.hinder_checks.is_empty()
            && m.ac >= 0
            && m.saves >= 0
            && m.speed >= 0
    };
    let good = |e: &Effect| match e {
        Effect::Heal { .. }
        | Effect::TempHp { .. }
        | Effect::Cure { .. }
        | Effect::Light { .. }
        | Effect::MaxHp { .. }
        | Effect::Uncurse
        | Effect::Revive { .. } => true,
        Effect::Buff(m) => kind(m),
        Effect::Forms { forms } => forms.iter().all(|f| kind(&f.mods)),
        Effect::Condition { id, .. } => matches!(id.as_str(), "invisible" | "see-invisibility"),
        Effect::Damage { .. }
        | Effect::Ongoing { .. }
        | Effect::Lift { .. }
        | Effect::Dispel
        | Effect::Summon { .. }
        | Effect::Teleport { .. } => false,
    };
    r.check == Check::None && !r.effects.is_empty() && r.effects.iter().all(good)
}

fn table() -> &'static BTreeMap<String, Recipe> {
    static T: OnceLock<BTreeMap<String, Recipe>> = OnceLock::new();
    T.get_or_init(|| {
        serde_json::from_str(include_str!("../content/srd/magic.json"))
            .expect("content/srd/magic.json: рецепты магии")
    })
}

/// Заклинание мастера из конструктора: карточка и рецепт. Хранится в
/// данных статьи мира под ключом [`HOMEBREW`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Homebrew {
    pub spell: crate::srd::Spell,
    pub recipe: Recipe,
}

/// Ключ заклинания мастера в данных статьи мира.
pub const HOMEBREW: &str = "homebrewSpell";

fn one() -> u8 {
    1
}

type Registry = BTreeMap<String, (&'static crate::srd::Spell, &'static Recipe)>;

fn homebrew() -> &'static RwLock<Registry> {
    static H: OnceLock<RwLock<Registry>> = OnceLock::new();
    H.get_or_init(Default::default)
}

/// Запомнить заклинание мастера (при открытии мира и при сохранении статьи).
/// Правка оставляет старую версию в памяти: их немного, и ссылки на них
/// живут всё время работы системы.
pub fn register(h: &Homebrew) {
    let spell: &'static crate::srd::Spell = Box::leak(Box::new(h.spell.clone()));
    let recipe: &'static Recipe = Box::leak(Box::new(h.recipe.clone()));
    if let Ok(mut map) = homebrew().write() {
        map.insert(h.spell.id.clone(), (spell, recipe));
    }
    let rule = recipe.effects.iter().find_map(|e| match e {
        Effect::Summon { creatures, count } => Some((creatures, *count)),
        _ => None,
    });
    if let Ok(mut map) = summons().write() {
        match rule {
            Some((creatures, count)) => {
                let creatures: Vec<&'static str> = creatures
                    .iter()
                    .map(|c| &*Box::leak(c.clone().into_boxed_str()))
                    .collect();
                let feet: u16 = spell
                    .range
                    .split(|c: char| !c.is_ascii_digit())
                    .find(|s| !s.is_empty())
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(5);
                let rounds = duration_rounds(&spell.duration);
                let rule = crate::summons::SummonRule {
                    spell: Box::leak(spell.id.clone().into_boxed_str()),
                    creatures: Box::leak(creatures.into_boxed_slice()),
                    range: feet.max(5),
                    minutes: (rounds > 0).then(|| rounds.div_ceil(10)),
                    ritual: false,
                    count: count.clamp(1, 8),
                };
                map.insert(spell.id.clone(), &*Box::leak(Box::new(rule)));
            }
            None => {
                map.remove(&spell.id);
            }
        }
    }
}

fn summons() -> &'static RwLock<BTreeMap<String, &'static crate::summons::SummonRule>> {
    static S: OnceLock<RwLock<BTreeMap<String, &'static crate::summons::SummonRule>>> =
        OnceLock::new();
    S.get_or_init(Default::default)
}

/// Правило призыва заклинания мастера.
pub fn summon_rule(id: &str) -> Option<&'static crate::summons::SummonRule> {
    summons().read().ok()?.get(id).copied()
}

/// Заклинание мастера по id.
pub fn homebrew_spell(id: &str) -> Option<&'static crate::srd::Spell> {
    homebrew().read().ok()?.get(id).map(|(s, _)| *s)
}

/// Все заклинания мастера: для клиента (списки заклинаний героя).
pub fn homebrew_list() -> Vec<Homebrew> {
    homebrew().read().map_or_else(
        |_| Vec::new(),
        |map| {
            map.values()
                .filter(|(s, _)| !crate::own::is(&s.id))
                .map(|(s, r)| Homebrew {
                    spell: (*s).clone(),
                    recipe: (*r).clone(),
                })
                .collect()
        },
    )
}

/// Проверить и привести в порядок заклинание мастера перед сохранением.
pub fn clean(id: &str, title: &str, h: &mut Homebrew) -> Result<(), String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("Дайте заклинанию название.".into());
    }
    if h.spell.level > 9 {
        return Err("Круг заклинания — от заговора до 9.".into());
    }
    if h.recipe.effects.is_empty() {
        return Err("Добавьте заклинанию хотя бы один эффект.".into());
    }
    if h.recipe.effects.len() > 8 || h.recipe.count > 12 || h.recipe.per_circle > 6 {
        return Err("Слишком много эффектов или целей.".into());
    }
    for e in &h.recipe.effects {
        if let Effect::Summon { creatures, count } = e {
            if creatures.is_empty() {
                return Err("Выберите, кого призывает заклинание.".into());
            }
            if *count == 0 || *count > 8 {
                return Err("Призвать можно от 1 до 8 существ.".into());
            }
            if let Some(c) = creatures
                .iter()
                .find(|c| crate::summons::creature(c).is_none())
            {
                return Err(format!("В бестиарии нет существа «{c}»."));
            }
        }
    }
    for e in &h.recipe.effects {
        let dice = match e {
            Effect::Damage { dice, .. } | Effect::Heal { dice, .. } => dice.clone(),
            Effect::TempHp { dice, .. } => Some(dice.clone()),
            Effect::Buff(m) => (!m.weapon_dice.is_empty()).then(|| m.weapon_dice.clone()),
            _ => None,
        };
        if let Some(d) = dice
            && rustforge_core::dice::Formula::parse(&d).is_err()
        {
            return Err(format!("Не понял кости «{d}»: пишите как 2d6 или 1d8+2."));
        }
    }
    if h.recipe
        .effects
        .iter()
        .any(|e| matches!(e, Effect::Teleport { feet } if !(5..=1000).contains(feet)))
    {
        return Err("Телепорт: от 5 до 1000 фт.".into());
    }
    if let Some(a) = &h.recipe.area {
        if !(5..=500).contains(&a.feet) || !(1..=10).contains(&a.count) || a.ring > 100 {
            return Err("Область: размер от 5 до 500 фт, до 10 областей, кольцо до 100 фт.".into());
        }
        if a.count > 1 && a.wall.is_some() {
            return Err("Стена ставится одна.".into());
        }
    }
    if h.recipe.aura().is_some() {
        clean_aura(h)?;
    }
    if h.recipe.opportunity {
        let other = |e: &Effect| matches!(e, Effect::Summon { .. } | Effect::Teleport { .. });
        if h.spell.time != "Действие"
            || h.spell.range == "На себя"
            || h.recipe.target != Target::One
            || h.recipe.area.is_some()
            || h.recipe.effects.iter().any(other)
        {
            return Err(
                "Вместо атаки по возможности годится заклинание с временем «Действие» и одной целью."
                    .into(),
            );
        }
    }
    if matches!(h.recipe.check, Check::Save { ability: None, .. }) && h.spell.save.is_none() {
        return Err("Выберите характеристику спасброска.".into());
    }
    h.spell.id = id.to_owned();
    h.spell.name = title.to_owned();
    if h.spell.summary.trim().is_empty() {
        h.spell.summary = h.spell.text.chars().take(160).collect();
    }
    h.spell.attack = false;
    if h.spell.damage.is_none() {
        h.spell.damage = h.recipe.effects.iter().find_map(|e| match e {
            Effect::Damage { dice, .. } | Effect::Heal { dice, .. } => dice.clone(),
            _ => None,
        });
    }
    Ok(())
}

/// Аура: одна сфера вокруг заклинателя на время концентрации.
fn clean_aura(h: &mut Homebrew) -> Result<(), String> {
    if !h.spell.concentration || duration_rounds(&h.spell.duration) == 0 {
        return Err("Аура держится концентрацией: выберите длительность.".into());
    }
    if h.recipe.check == Check::Attack {
        return Err("Аура не бросает атаку: выберите спасбросок или «Нет».".into());
    }
    let allowed = |e: &Effect| {
        matches!(
            e,
            Effect::Damage { .. }
                | Effect::Heal { .. }
                | Effect::TempHp { .. }
                | Effect::Buff(_)
                | Effect::Condition { .. }
                | Effect::Cure { .. }
        )
    };
    if !h.recipe.effects.iter().all(allowed) {
        return Err("Призыв, телепорт, свет и воскрешение аурой не действуют.".into());
    }
    let constant = h.recipe.constant();
    let waits = |e: &Effect| !(constant && matches!(e, Effect::Buff(_)));
    let needs = h.recipe.effects.iter().any(waits);
    h.recipe.target = Target::Caster;
    h.recipe.repeat = false;
    let Some(a) = h.recipe.area.as_mut() else {
        return Ok(());
    };
    let when = a.zone.unwrap_or_default();
    if needs && !(when.enter || when.start || when.end) {
        return Err("Выберите, когда аура действует: при входе, в начале или в конце хода.".into());
    }
    a.shape = rustforge_protocol::wiki::AreaShape::Sphere;
    (a.count, a.ring, a.wall) = (1, 0, None);
    (a.difficult, a.obscures) = (false, false);
    Ok(())
}

/// Варианты состояния на выбор при сотворении: `[основное, другие…]`.
pub fn variants(id: &str) -> Vec<String> {
    recipe(id)
        .and_then(|r| {
            r.effects
                .iter()
                .find_map(|e| match e {
                    Effect::Condition { id, or, .. } if !or.is_empty() => Some(
                        std::iter::once(id.clone())
                            .chain(or.iter().cloned())
                            .collect(),
                    ),
                    Effect::Buff(m) if !m.resist_choice.is_empty() => Some(m.resist_choice.clone()),
                    Effect::Forms { forms } => Some(forms.iter().map(|f| f.id.clone()).collect()),
                    Effect::Damage { kinds, .. } if !kinds.is_empty() => Some(kinds.clone()),
                    _ => None,
                })
                .or_else(|| {
                    let a = r.area.as_ref().filter(|a| a.ring > 0)?;
                    Some(vec!["line".into(), format!("ring:{}", a.ring)])
                })
        })
        .unwrap_or_default()
}

/// Название варианта: состояние или вид урона.
pub fn variant_title(id: &str) -> String {
    let damage = match id {
        "кислот" => "Кислота",
        "холод" => "Холод",
        "огн" => "Огонь",
        "электр" => "Электричество",
        "зву" => "Звук",
        "силов" => "Силовое поле",
        "излучен" => "Излучение",
        "некрот" => "Некротическая энергия",
        "псих" => "Психическая энергия",
        "яд" => "Яд",
        "колющ" => "Колющий",
        "дробящ" => "Дробящий",
        "рубящ" => "Рубящий",
        "line" => "Прямая стена",
        _ if id.starts_with("ring:") => return format!("Кольцо радиусом {} фт", &id[5..]),
        _ => {
            let mut forms = table().values().flat_map(|r| &r.effects).flat_map(|e| {
                let Effect::Forms { forms } = e else {
                    return &[][..];
                };
                forms
            });
            return forms
                .find(|f| f.id == id)
                .map_or_else(|| condition_title(id), |f| f.title.clone());
        }
    };
    damage.to_owned()
}

/// Название состояния для чата.
pub fn condition_title(id: &str) -> String {
    match id {
        "blinded" => "Ослеплённый",
        "charmed" => "Очарованный",
        "deafened" => "Оглохший",
        "exhaustion" => "Истощение",
        "frightened" => "Испуганный",
        "grappled" => "Схваченный",
        "incapacitated" => "Недееспособный",
        "invisible" => "Невидимый",
        "paralyzed" => "Парализованный",
        "petrified" => "Окаменевший",
        "poisoned" => "Отравленный",
        "prone" => "Лежащий",
        "restrained" => "Опутанный",
        "stunned" => "Ошеломлённый",
        "unconscious" => "Без сознания",
        "see-invisibility" => "Истинное зрение",
        "speed-zero" => "Скорость 0",
        "speed-half" => "Скорость вдвое меньше",
        "armor-minus" => "−2 к КЗ",
        "confused" => "Смятение",
        "sealed" => "В упругой сфере",
        "legend-ward" => "Мерцающий щит",
        "command:approach" => "Подойди",
        "command:drop" => "Брось",
        "command:flee" => "Беги",
        "command:grovel" => "Падай",
        "command:halt" => "Стой",
        other => other,
    }
    .to_owned()
}

/// Рецепт заклинания SRD или мастера, если оно собрано в конструкторе.
pub fn recipe(id: &str) -> Option<&'static Recipe> {
    table()
        .get(id)
        .or_else(|| homebrew().read().ok()?.get(id).map(|(_, r)| *r))
}

/// Сколько существ затрагивает рецепт на этом круге.
pub fn targets(r: &Recipe, base: u8, circle: u8) -> u8 {
    match r.target {
        Target::Caster | Target::One => 1 + r.per_circle * circle.saturating_sub(base),
        Target::Many => r.count + r.per_circle * circle.saturating_sub(base),
    }
}

/// Числа баффа, который висит на токене эффектом с этим id.
pub fn mods(effect: &str) -> Option<&'static Mods> {
    // `protection-from-energy:огн` — рецепт тот же, вид урона после двоеточия.
    let (id, form) = effect
        .split_once(':')
        .map_or((effect, ""), |(id, form)| (id, form));
    recipe(id)?.effects.iter().find_map(|e| match e {
        Effect::Buff(m) => Some(m),
        Effect::Forms { forms } => forms.iter().find(|f| f.id == form).map(|f| &f.mods),
        _ => None,
    })
}

/// Все баффы и дебаффы на токене.
pub fn active<'a>(
    effects: impl IntoIterator<Item = &'a str>,
) -> impl Iterator<Item = &'static Mods> {
    effects.into_iter().filter_map(mods)
}

/// Длительность заклинания SRD в раундах: «1 минута» — 10, «8 часов» —
/// 4800; мгновенное — 0.
pub fn duration_rounds(text: &str) -> u32 {
    let n: u32 = text
        .split(|c: char| !c.is_ascii_digit())
        .find(|s| !s.is_empty())
        .and_then(|s| s.parse().ok())
        .unwrap_or(1);
    if text.contains("раунд") {
        n
    } else if text.contains("минут") {
        10 * n
    } else if text.contains("час") {
        600 * n
    } else if text.contains("дн") || text.contains("день") {
        14400 * n
    } else {
        0
    }
}

impl Recipe {
    /// Эманация вокруг заклинателя, если заклинание — аура.
    pub fn aura(&self) -> Option<(&RecipeArea, Aura)> {
        let area = self.area.as_ref()?;
        Some((area, area.aura?))
    }

    /// Заклинание держит цель в воздухе.
    pub fn lifts(&self) -> bool {
        self.effects
            .iter()
            .any(|e| matches!(e, Effect::Lift { .. }))
    }

    /// Бафф держится всё время внутри ауры, без проверки и без повода.
    pub fn constant(&self) -> bool {
        self.check == Check::None && self.effects.iter().any(|e| matches!(e, Effect::Buff(_)))
    }

    /// Аура лечит в начале хода: упавшему союзнику нужен ход.
    pub fn raises(&self) -> bool {
        self.aura()
            .and_then(|(a, _)| a.zone)
            .is_some_and(|z| z.start)
            && self
                .effects
                .iter()
                .any(|e| matches!(e, Effect::Heal { .. }))
    }
}

/// Рецепт ауры по id заклинания.
pub fn aura(id: &str) -> Option<&'static Recipe> {
    recipe(id).filter(|r| r.aura().is_some())
}

/// Заклинания-ауры с этим названием: концентрация помнит только его, а своя
/// версия мастера может называться так же, как заклинание SRD.
pub fn auras_named(name: &str) -> Vec<(&'static crate::srd::Spell, &'static Recipe)> {
    let own = homebrew().read().map_or_else(
        |_| Vec::new(),
        |map| map.values().copied().collect::<Vec<_>>(),
    );
    table()
        .iter()
        .filter_map(|(id, r)| Some((crate::rules::spell(id)?, r)))
        .chain(own)
        .filter(|(s, r)| s.name == name && r.aura().is_some())
        .collect()
}

/// Заклинания мастера с галочкой «Можно вместо атаки по возможности».
pub fn opportunity_spells() -> Vec<&'static crate::srd::Spell> {
    homebrew().read().map_or_else(
        |_| Vec::new(),
        |map| {
            map.values()
                .filter(|(_, r)| r.opportunity)
                .map(|(s, _)| *s)
                .collect()
        },
    )
}

/// Заклинание-зона из рецептов по названию (область на карте подписана им).
pub fn zone_spell(name: &str) -> Option<&'static crate::srd::Spell> {
    let hit = |id: &str, r: &Recipe| {
        r.area.as_ref().is_some_and(|a| a.zone.is_some())
            && crate::rules::spell(id).is_some_and(|s| s.name == name)
    };
    if let Some((id, _)) = table().iter().find(|(id, r)| hit(id, r)) {
        return crate::rules::spell(id);
    }
    let map = homebrew().read().ok()?;
    map.values()
        .find(|(s, r)| s.name == name && r.area.as_ref().is_some_and(|a| a.zone.is_some()))
        .map(|(s, _)| *s)
}

/// Дальность телепорта заклинания («Туманный шаг» — 30 фт, «Переносящая
/// дверь» — 500 фт, свои телепорты мастера).
pub fn teleport(id: &str) -> Option<u16> {
    if id == "misty-step" {
        return Some(30);
    }
    recipe(id)?.effects.iter().find_map(|e| match e {
        Effect::Teleport { feet } => Some(*feet),
        _ => None,
    })
}

/// Вид урона как постоянная строка (для правил областей).
pub fn damage_kind(kind: &str) -> &'static str {
    const KINDS: [&str; 13] = [
        "огн",
        "холод",
        "электр",
        "зву",
        "кислот",
        "яд",
        "силов",
        "излучен",
        "некрот",
        "псих",
        "колющ",
        "дробящ",
        "рубящ",
    ];
    KINDS.into_iter().find(|k| *k == kind).unwrap_or("")
}

/// Дальность заклинания в футах: «60 футов» → 60, «1 миля» → 5280,
/// «На себя» и «Касание» → 0.
pub fn range_feet(text: &str) -> u16 {
    let n: u32 = text
        .split(|c: char| !c.is_ascii_digit())
        .find(|s| !s.is_empty())
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let feet = if text.contains("мил") {
        n.max(1) * 5280
    } else {
        n
    };
    feet.min(u32::from(u16::MAX)) as u16
}

fn is_zero(v: &i8) -> bool {
    *v == 0
}

#[cfg(test)]
mod tests {
    #[test]
    fn durations_follow_srd_text() {
        use super::duration_rounds as d;
        assert_eq!(d("Концентрация, вплоть до 1 минуты"), 10);
        assert_eq!(d("8 часов"), 4800);
        assert_eq!(d("24 часа"), 14400);
        assert_eq!(d("Мгновенная"), 0);
    }

    #[test]
    fn every_recipe_names_a_real_spell() {
        for id in super::table().keys() {
            assert!(crate::rules::spell(id).is_some(), "{id}");
        }
    }
}
