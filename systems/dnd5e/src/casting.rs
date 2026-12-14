//! Заклинания и действия героя: формы областей, ячейки и общий список
//! действий для листа, хотбара и окна «Действия».

use rustforge_protocol::wiki::{Area, AreaShape};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::rules;
use crate::sheet::{Derived, Sheet};

/// Заклинание с автоматической областью.
pub(crate) struct AreaRule {
    pub shape: AreaShape,
    pub feet: u16,
    /// Дальность центра, футы; 0 — область от заклинателя.
    pub range: u16,
    pub half: bool,
    pub damage: &'static str,
    pub condition: Option<&'static str>,
    pub rounds: u32,
}

/// Заклинание по одной цели без броска атаки: урон со спасброском,
/// лечение или «Волшебная стрела». Решает сервер ([`crate::play`]).
pub fn targeted(sp: &crate::srd::Spell) -> bool {
    if group_limit(&sp.id, sp.level, 1).is_some() {
        return true;
    }
    if matches!(
        sp.id.as_str(),
        "power-word-heal" | "power-word-kill" | "spare-the-dying" | "heat-metal"
    ) {
        return true;
    }
    if deferred(&sp.id) {
        return false;
    }
    sp.damage.is_some()
        && !sp.attack
        && sp.range != "На себя"
        && area_rule(&sp.id).is_none()
        && (sp.save.is_some() || heals(sp) || sp.id == "magic-missile")
}

/// Максимум разных существ либо число независимо назначаемых попаданий.
pub fn group_limit(id: &str, circle: u8, level: u8) -> Option<u8> {
    Some(match id {
        "magic-missile" | "bless" | "bane" => circle + 2,
        "scorching-ray" => circle + 1,
        "eldritch-blast" => 1 + [5, 11, 17].iter().filter(|&&n| level >= n).count() as u8,
        "mass-healing-word" | "mass-cure-wounds" | "slow" => 6,
        "sleep" => 9,
        "hold-person" | "invisibility" => circle.saturating_sub(1),
        "hold-monster" => circle.saturating_sub(4),
        "longstrider" | "heroism" => circle,
        "polymorph"
        | "hunters-mark"
        | "hex"
        | "stoneskin"
        | "protection-from-poison"
        | "darkvision"
        | "shield-of-faith"
        | "haste"
        | "barkskin"
        | "greater-invisibility"
        | "power-word-stun" => 1,
        "chain-lightning" => circle.saturating_sub(2),
        _ => return None,
    })
}

/// Эти кости относятся к последующему событию или выбору варианта эффекта.
pub fn deferred(id: &str) -> bool {
    matches!(
        id,
        "flaming-sphere"
            | "delayed-blast-fireball"
            | "guardian-of-faith"
            | "glyph-of-warding"
            | "conjure-animals"
            | "conjure-elemental"
            | "conjure-minor-elementals"
            | "conjure-celestial"
            | "phantasmal-force"
            | "hunters-mark"
            | "fire-shield"
            | "spike-growth"
            | "faithful-hound"
            | "forbiddance"
            | "prismatic-spray"
            | "spirit-guardians"
            | "conjure-woodland-beings"
    )
}

pub fn target_range(sp: &crate::srd::Spell, level: u8) -> Option<u16> {
    match sp.id.as_str() {
        "spare-the-dying" => Some(match level {
            0..=4 => 15,
            5..=10 => 30,
            11..=16 => 60,
            _ => 120,
        }),
        _ if sp.range == "Касание" => Some(5),
        _ => None,
    }
}

/// Заклинание восстанавливает хиты.
pub fn heals(sp: &crate::srd::Spell) -> bool {
    matches!(
        sp.id.as_str(),
        "cure-wounds"
            | "healing-word"
            | "mass-cure-wounds"
            | "mass-healing-word"
            | "heal"
            | "mass-heal"
            | "regenerate"
            | "prayer-of-healing"
    )
}

pub(crate) fn chosen_slot(
    s: &Sheet,
    d: &Derived,
    base: u8,
    requested: Option<u8>,
) -> Result<Option<u8>, String> {
    let Some(level) = requested else {
        return slot_for(s, d, base);
    };
    if base == 0 || !(base..=9).contains(&level) || free_slots(s, d, level) == 0 {
        return Err("Выбранная ячейка недоступна для этого заклинания.".into());
    }
    Ok(Some(level))
}

/// Формула одного попадания. Дополнительные лучи требуют отдельных атак.
pub(crate) fn spell_formula(sp: &crate::srd::Spell, level: u8, slot: Option<u8>) -> Option<String> {
    let base = sp.damage.as_ref()?;
    let extra = slot.unwrap_or(sp.level).saturating_sub(sp.level);
    let dice = match sp.id.as_str() {
        "eldritch-blast" => 0,
        _ if sp.level == 0 => [5, 11, 17]
            .iter()
            .filter(|&&threshold| level >= threshold)
            .count() as u8,
        "magic-missile" => return Some(format!("{}d4+{}", 3 + extra, 3 + extra)),
        "heal" => return Some((70 + 10 * extra).to_string()),
        "false-life" => return Some(format!("2d4+{}", 4 + 5 * extra)),
        "disintegrate" => extra * 3,
        "arcane-hand" | "circle-of-death" | "cure-wounds" | "healing-word" | "flame-strike"
        | "wall-of-ice" | "vitriolic-sphere" => extra * 2,
        "spiritual-weapon" | "chromatic-orb" | "mind-spike" | "freezing-sphere"
        | "searing-smite" | "shining-smite" => extra,
        "acid-arrow"
        | "blight"
        | "burning-hands"
        | "call-lightning"
        | "cloudkill"
        | "cone-of-cold"
        | "conjure-animals"
        | "conjure-celestial"
        | "conjure-elemental"
        | "conjure-fey"
        | "conjure-minor-elementals"
        | "conjure-woodland-beings"
        | "delayed-blast-fireball"
        | "divine-smite"
        | "fireball"
        | "flame-blade"
        | "glyph-of-warding"
        | "guiding-bolt"
        | "heat-metal"
        | "hellish-rebuke"
        | "ice-storm"
        | "inflict-wounds"
        | "insect-plague"
        | "lightning-bolt"
        | "mass-cure-wounds"
        | "mass-healing-word"
        | "moonbeam"
        | "phantasmal-killer"
        | "prayer-of-healing"
        | "ray-of-sickness"
        | "shatter"
        | "spirit-guardians"
        | "thunderwave"
        | "vampiric-touch"
        | "wall-of-fire"
        | "wall-of-thorns" => extra,
        _ => 0,
    };
    if dice > 0
        && let Some((count, rest)) = base.split_once('d')
        && let Ok(n) = count.parse::<u8>()
    {
        return Some(format!("{}d{rest}", n + dice));
    }
    Some(base.clone())
}

/// SRD 5.2.1: половина начального урона при успешном спасброске.
pub(crate) fn half_on_save(id: &str) -> bool {
    matches!(
        id,
        "befuddlement"
            | "blade-barrier"
            | "blight"
            | "burning-hands"
            | "call-lightning"
            | "chain-lightning"
            | "circle-of-death"
            | "cloudkill"
            | "cone-of-cold"
            | "conjure-celestial"
            | "conjure-woodland-beings"
            | "delayed-blast-fireball"
            | "dissonant-whispers"
            | "finger-of-death"
            | "fire-storm"
            | "fireball"
            | "flame-strike"
            | "flaming-sphere"
            | "freezing-sphere"
            | "glyph-of-warding"
            | "guardian-of-faith"
            | "harm"
            | "hellish-rebuke"
            | "ice-storm"
            | "incendiary-cloud"
            | "inflict-wounds"
            | "insect-plague"
            | "lightning-bolt"
            | "meteor-swarm"
            | "mind-spike"
            | "moonbeam"
            | "phantasmal-killer"
            | "prismatic-spray"
            | "shatter"
            | "spirit-guardians"
            | "sunbeam"
            | "sunburst"
            | "thunderwave"
            | "tsunami"
            | "vitriolic-sphere"
            | "wall-of-fire"
            | "wall-of-ice"
            | "wall-of-thorns"
            | "weird"
            | "wind-wall"
    )
}

/// Основной тип урона. Не угадываем его по словам в переведённой аннотации.
pub(crate) fn damage_type(id: &str) -> &'static str {
    match id {
        "acid-arrow" | "acid-splash" | "vitriolic-sphere" => "кислот",
        "arcane-hand"
        | "arcane-sword"
        | "blade-barrier"
        | "conjure-woodland-beings"
        | "disintegrate"
        | "eldritch-blast"
        | "faithful-hound"
        | "hunters-mark"
        | "magic-missile"
        | "spiritual-weapon" => "силов",
        "befuddlement" | "conjure-fey" | "dissonant-whispers" | "mind-spike"
        | "phantasmal-force" | "phantasmal-killer" | "power-word-kill" | "vicious-mockery"
        | "weird" => "псих",
        "black-tentacles" | "ice-storm" | "tsunami" | "wind-wall" => "дробящ",
        "blight" | "chill-touch" | "circle-of-death" | "contagion" | "finger-of-death" | "harm"
        | "inflict-wounds" | "vampiric-touch" => "некрот",
        "burning-hands"
        | "delayed-blast-fireball"
        | "fire-bolt"
        | "fire-storm"
        | "fireball"
        | "flame-blade"
        | "flame-strike"
        | "flaming-sphere"
        | "heat-metal"
        | "hellish-rebuke"
        | "incendiary-cloud"
        | "meteor-swarm"
        | "produce-flame"
        | "scorching-ray"
        | "searing-smite"
        | "wall-of-fire" => "огн",
        "call-lightning" | "chain-lightning" | "lightning-bolt" | "shocking-grasp" => "электр",
        "cloudkill" | "poison-spray" | "ray-of-sickness" => "яд",
        "cone-of-cold" | "freezing-sphere" | "ray-of-frost" | "wall-of-ice" => "холод",
        "conjure-animals" => "рубящ",
        "conjure-celestial" | "divine-smite" | "guardian-of-faith" | "guiding-bolt"
        | "moonbeam" | "sacred-flame" | "shining-smite" | "starry-wisp" | "sunbeam"
        | "sunburst" => "излучен",
        "ice-knife" | "insect-plague" | "spike-growth" | "wall-of-thorns" => "колющ",
        "shatter" | "thunderwave" => "зву",
        _ => "",
    }
}

pub(crate) fn area_rule(id: &str) -> Option<AreaRule> {
    use AreaShape::*;
    let (shape, feet, range, damage) = match id {
        "acid-splash" => (Sphere, 5, 60, "кислот"),
        "circle-of-death" => (Sphere, 60, 150, "некрот"),
        "freezing-sphere" => (Sphere, 60, 300, "холод"),
        "vitriolic-sphere" => (Sphere, 20, 150, "кислот"),
        "sunburst" => (Sphere, 60, 150, "излучен"),
        "ice-storm" => (Cylinder, 20, 300, "холод"),
        "flame-strike" => (Cylinder, 10, 60, "огн"),
        "fireball" => (Sphere, 20, 150, "огн"),
        "burning-hands" => (Cone, 15, 0, "огн"),
        "cone-of-cold" => (Cone, 60, 0, "холод"),
        "lightning-bolt" => (Line, 100, 0, "электр"),
        "shatter" => (Sphere, 10, 60, "зву"),
        "minor-illusion" | "silent-image" | "major-image" => {
            let (feet, range, rounds) = match id {
                "minor-illusion" => (5, 30, 10),
                "silent-image" => (15, 60, 100),
                _ => (20, 120, 100),
            };
            return Some(AreaRule {
                shape: Cube,
                feet,
                range,
                rounds,
                half: false,
                damage: "",
                condition: None,
            });
        }
        "darkness" | "silence" | "fog-cloud" | "spike-growth" => {
            let (feet, range, rounds) = match id {
                "darkness" => (15, 60, 100),
                "silence" => (20, 120, 100),
                "fog-cloud" => (20, 120, 600),
                _ => (20, 150, 100),
            };
            return Some(AreaRule {
                shape: Sphere,
                feet,
                range,
                half: false,
                damage: "",
                condition: None,
                rounds,
            });
        }
        "web" => {
            return Some(AreaRule {
                shape: Cube,
                feet: 20,
                range: 60,
                half: false,
                damage: "",
                condition: Some("restrained"),
                rounds: 600,
            });
        }
        _ => return None,
    };
    Some(AreaRule {
        shape,
        feet,
        range,
        half: half_on_save(id),
        damage,
        condition: None,
        rounds: 0,
    })
}

/// «Посвящённый в магию» даёт одно бесплатное применение до долгого отдыха.
pub(crate) fn free_initiate(s: &Sheet, sp: &crate::srd::Spell) -> bool {
    sp.level == 1
        && (s.background_feat.spells.contains(&sp.id)
            || s.feats
                .iter()
                .any(|f| f.feat == "magic-initiate" && f.spells.contains(&sp.id)))
        && !s
            .resources_spent
            .contains_key(&format!("initiate:{}", sp.id))
}

pub(crate) fn spell_slot(
    s: &Sheet,
    d: &Derived,
    sp: &crate::srd::Spell,
    requested: Option<u8>,
) -> Result<Option<u8>, String> {
    if requested.unwrap_or(0) == 0 && free_initiate(s, sp) {
        return Ok(None);
    }
    chosen_slot(s, d, sp.level, requested)
}

/// Все заклинания героя: класс, предыстория, черты, народ.
pub fn known_spells(s: &Sheet) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let lineage = rules::species(&s.species)
        .and_then(|sp| sp.lineages.iter().find(|l| l.id == s.lineage))
        .map(|l| l.cantrips.clone())
        .unwrap_or_default();
    for id in s
        .cantrips
        .iter()
        .chain(&s.spells)
        .chain(&s.background_feat.spells)
        .chain(s.feats.iter().flat_map(|f| &f.spells))
        .chain(&lineage)
    {
        if !out.contains(id) {
            out.push(id.clone());
        }
    }
    out
}

/// Свободные ячейки круга `level` (1–9).
pub fn free_slots(s: &Sheet, d: &Derived, level: u8) -> u8 {
    let Some(sc) = &d.spellcasting else {
        return 0;
    };
    let i = usize::from(level.clamp(1, 9) - 1);
    sc.slots[i].saturating_sub(s.slots_used[i])
}

/// Ячейка для заклинания круга `level`: самая низкая свободная того же
/// или большего круга. Заговор ячейку не тратит (`None`).
pub fn slot_for(s: &Sheet, d: &Derived, level: u8) -> Result<Option<u8>, String> {
    if level == 0 {
        return Ok(None);
    }
    (level..=9)
        .find(|&l| free_slots(s, d, l) > 0)
        .map(Some)
        .ok_or_else(|| format!("Нет свободной ячейки {level} круга или выше."))
}

/// Потратить ячейку круга `level`.
pub fn spend_slot(s: &mut Sheet, level: u8) {
    let i = usize::from(level.clamp(1, 9) - 1);
    s.slots_used[i] = s.slots_used[i].saturating_add(1);
}

/// Раздел списка действий.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub enum ActionGroup {
    Attack,
    Spell,
    Item,
}

/// На что направлено действие.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub enum ActionAim {
    /// Без цели: эффект на себя или бросок.
    None,
    /// Выбранный токен.
    Token,
    /// Шаблон области на карте.
    Area,
    /// Клетка на карте и выбор из `choices` (призыв существа).
    Cell,
}

/// Вариант выбора для действия (существо призыва).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct ActionChoice {
    pub id: String,
    pub name: String,
}

/// Действие героя из общего списка системы.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "dnd5e/")]
pub struct HeroAction {
    /// `weapon:0`, `spell:fireball`, `item:<id в инвентаре>`.
    pub id: String,
    pub group: ActionGroup,
    pub name: String,
    /// «+5 · 1d8+3 рубящий», «3 круг · ячеек 2 · 8d6».
    pub detail: String,
    pub aim: ActionAim,
    /// Форма шаблона для `aim: area`.
    #[serde(default)]
    pub area: Option<Area>,
    #[serde(default)]
    pub ranged: bool,
    /// Круг заклинания (0 — заговор или не заклинание).
    #[serde(default)]
    pub level: u8,
    /// Почему действие сейчас недоступно.
    #[serde(default)]
    pub unavailable: Option<String>,
    /// Ресурс хода, который тратит действие в бою: `action`, `bonus`, `reaction`.
    #[serde(default)]
    pub cost: String,
    /// Из чего выбирать для `aim: cell` (существа призыва).
    #[serde(default)]
    pub choices: Vec<ActionChoice>,
    /// Подпись кнопки, если общая («Атаковать», «Сотворить») не подходит.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub verb: Option<String>,
}

/// Ресурсы хода D&D 5e.
pub const ACTION: &str = "action";
pub const BONUS: &str = "bonus";
pub const REACTION: &str = "reaction";
pub const MOVEMENT: &str = "movement";

/// Чем платит заклинание: по времени накладывания из SRD.
pub fn spell_cost(sp: &crate::srd::Spell) -> &'static str {
    let time = sp.time.to_lowercase();
    if time.starts_with("бонусное") {
        BONUS
    } else if time.starts_with("реакция") {
        REACTION
    } else {
        ACTION
    }
}

/// Чем платит предмет: зелье пьют бонусным действием, остальное — действие.
pub fn item_cost(t: &crate::inventory::ItemTemplate, item: &str) -> &'static str {
    if t.kind.to_lowercase() == "зелье" || item.contains("potion") {
        BONUS
    } else {
        ACTION
    }
}

/// Подпись траты для строки действия (обычное действие не подписывается).
fn cost_note(cost: &str) -> Option<&'static str> {
    match cost {
        BONUS => Some("бонусное"),
        REACTION => Some("реакция"),
        _ => None,
    }
}

/// Список действий героя: оружие, заклинания, расходники.
pub fn hero_actions(s: &Sheet, d: &Derived) -> Vec<HeroAction> {
    let mut out = Vec::new();
    for (i, a) in d.attacks.iter().enumerate() {
        out.push(HeroAction {
            id: format!("weapon:{i}"),
            group: ActionGroup::Attack,
            name: a.name.clone(),
            detail: format!("{:+} · {} {}", a.to_hit, a.damage, a.damage_type),
            aim: ActionAim::Token,
            area: None,
            ranged: a.ranged,
            level: 0,
            unavailable: None,
            cost: ACTION.into(),
            choices: Vec::new(),
            verb: None,
        });
    }
    out.push(HeroAction {
        id: "dash:".into(),
        group: ActionGroup::Attack,
        name: "Рывок".into(),
        detail: format!("+{} фт движения", d.speed),
        aim: ActionAim::None,
        area: None,
        ranged: false,
        level: 0,
        unavailable: None,
        cost: ACTION.into(),
        choices: Vec::new(),
        verb: Some("Выполнить".into()),
    });
    out.push(HeroAction {
        id: "wake:".into(),
        group: ActionGroup::Attack,
        name: "Растолкать".into(),
        detail: "разбудить усыплённого «Сном» в 5 фт".into(),
        aim: ActionAim::Token,
        area: None,
        ranged: false,
        level: 0,
        unavailable: None,
        cost: ACTION.into(),
        choices: Vec::new(),
        verb: Some("Растолкать".into()),
    });
    let mut spells: Vec<_> = known_spells(s)
        .iter()
        .filter_map(|id| rules::spell(id))
        .collect();
    spells.sort_by(|a, b| a.level.cmp(&b.level).then_with(|| a.name.cmp(&b.name)));
    for sp in spells {
        let area = area_rule(&sp.id);
        let summon = crate::summons::rule(&sp.id);
        let mut detail = vec![if sp.level == 0 {
            "заговор".to_owned()
        } else {
            let free: u8 = (sp.level..=9).map(|l| free_slots(s, d, l)).sum();
            format!("{} круг · ячеек {free}", sp.level)
        }];
        detail.extend(spell_formula(
            sp,
            s.level,
            spell_slot(s, d, sp, None).ok().flatten(),
        ));
        detail.push(if sp.id == "spare-the-dying" {
            format!("{} фт", target_range(sp, s.level).unwrap())
        } else {
            sp.range.clone()
        });
        if sp.concentration {
            detail.push("концентрация".into());
        }
        if area.is_some() {
            detail.push("область".into());
        }
        let cost = spell_cost(sp);
        detail.extend(cost_note(cost).map(str::to_owned));
        out.push(HeroAction {
            id: format!("spell:{}", sp.id),
            group: ActionGroup::Spell,
            name: sp.name.clone(),
            detail: detail.join(" · "),
            aim: if summon.is_some()
                || matches!(sp.id.as_str(), "misty-step" | "mage-hand" | "knock")
            {
                ActionAim::Cell
            } else if area.is_some() {
                ActionAim::Area
            } else if sp.attack && sp.damage.is_some() || targeted(sp) {
                ActionAim::Token
            } else {
                ActionAim::None
            },
            area: area.as_ref().map(|r| Area {
                shape: r.shape,
                feet: r.feet,
            }),
            ranged: sp.range != "Касание",
            level: sp.level,
            unavailable: if sp.ritual {
                None
            } else {
                spell_slot(s, d, sp, None).err()
            },
            cost: cost.into(),
            choices: if let Some(rule) = summon {
                crate::summons::choices(rule)
            } else if sp.level > 0 {
                let free = free_initiate(s, sp);
                (0..=9)
                    .filter(|&l| (l == 0 && free) || (l >= sp.level && free_slots(s, d, l) > 0))
                    .map(|l| ActionChoice {
                        id: l.to_string(),
                        name: if l == 0 {
                            "Без ячейки".into()
                        } else {
                            format!("{l} круг · {}", free_slots(s, d, l))
                        },
                    })
                    .chain(sp.ritual.then(|| ActionChoice {
                        id: "ritual".into(),
                        name: "Ритуал · +10 мин".into(),
                    }))
                    .collect()
            } else {
                Vec::new()
            },
            verb: None,
        });
    }
    for it in &s.inventory {
        let Some(inst) = &it.instance else { continue };
        let t = &inst.template;
        if !(t.consumable || t.max_charges > 0 || t.formula.is_some()) {
            continue;
        }
        let scroll = it.item == crate::inventory::SPELL_SCROLL;
        let scroll_spell = inst.spell.as_deref().and_then(rules::spell);
        let mut detail = Vec::new();
        if it.qty > 1 {
            detail.push(format!("×{}", it.qty));
        }
        if t.max_charges > 0 {
            detail.push(format!("зарядов {}", inst.charges));
        }
        if let Some(sp) = scroll_spell {
            detail.extend(sp.damage.clone());
        } else if let Some(f) = &t.formula {
            detail.push(f.clone());
        }
        let cost = item_cost(t, &it.item);
        detail.extend(cost_note(cost).map(str::to_owned));
        let unavailable = if t.attunement && !inst.attuned {
            Some("Сначала настройтесь на предмет.".to_owned())
        } else if t.max_charges > 0 && inst.charges == 0 {
            Some("Нет зарядов.".to_owned())
        } else if scroll && scroll_spell.is_none() {
            Some("Мастер ещё не вписал заклинание в свиток.".to_owned())
        } else {
            None
        };
        out.push(HeroAction {
            id: format!("item:{}", it.id),
            group: ActionGroup::Item,
            name: it.name.clone(),
            detail: detail.join(" · "),
            aim: ActionAim::None,
            area: None,
            ranged: false,
            level: 0,
            unavailable,
            cost: cost.into(),
            choices: Vec::new(),
            verb: None,
        });
    }
    out
}

#[cfg(test)]
mod cost_tests {
    #[test]
    fn successful_saves_use_the_spell_rule() {
        assert!(super::half_on_save("hellish-rebuke"));
        assert!(super::half_on_save("inflict-wounds"));
        assert!(super::area_rule("vitriolic-sphere").unwrap().half);
        assert!(!super::area_rule("acid-splash").unwrap().half);
        assert!(!super::half_on_save("disintegrate"));
    }

    use super::*;

    #[test]
    fn spell_dice_and_slots_follow_casting_level() {
        let roll =
            |id: &str, level, slot| spell_formula(rules::spell(id).unwrap(), level, slot).unwrap();
        assert_eq!(roll("fire-bolt", 11, None), "3d10");
        assert_eq!(roll("fireball", 12, Some(5)), "10d6");
        assert_eq!(roll("healing-word", 5, Some(3)), "6d4");
        assert_eq!(roll("magic-missile", 5, Some(3)), "5d4+5");
        let s = Sheet {
            class: "wizard".into(),
            level: 5,
            ..Default::default()
        };
        let d = crate::hero::derive(&s);
        assert_eq!(chosen_slot(&s, &d, 1, Some(3)), Ok(Some(3)));
        assert!(chosen_slot(&s, &d, 2, Some(1)).is_err());
        assert!(chosen_slot(&s, &d, 0, Some(1)).is_err());
        assert!(chosen_slot(&s, &d, 1, Some(4)).is_err());
        for sp in &rules::srd().spells {
            for circle in sp.level..=9 {
                if let Some(formula) = spell_formula(sp, 17, Some(circle)) {
                    assert!(
                        rustforge_core::dice::Formula::parse(&formula).is_ok(),
                        "{} {formula}",
                        sp.id
                    );
                }
            }
        }
    }

    #[test]
    fn spells_and_items_pay_with_the_right_turn_resource() {
        let cost = |id: &str| spell_cost(rules::spell(id).expect("заклинание SRD"));
        assert_eq!(cost("shield"), REACTION, "Щит — реакция");
        assert_eq!(cost("healing-word"), BONUS, "Лечащее слово — бонусное");
        assert_eq!(cost("fire-bolt"), ACTION);
        let potion = crate::inventory::ItemTemplate {
            kind: "Зелье".into(),
            ..Default::default()
        };
        assert_eq!(
            item_cost(&potion, "potion-of-healing"),
            BONUS,
            "зелье — бонусное"
        );
        let rope = crate::inventory::ItemTemplate::default();
        assert_eq!(item_cost(&rope, "rope"), ACTION);
    }
}
