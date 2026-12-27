//! Формы героя: облик зверя или превращение. Мастер назначает формы, владелец
//! выбирает «Сменить форму». В форме меняются характеристики, КЗ, скорость,
//! тёмное зрение, атаки и облик токена; личность, инвентарь, опыт, хиты и место
//! в инициативе остаются героя (как «Дикий облик» SRD 5.2: хиты, Инт, Мдр, Хар,
//! владения и бонус мастерства — свои; спасбросок или навык из блока зверя —
//! только если он выше своего).

use crate::content::{self, Monster};
use crate::sheet::{Attack, DamagePart, Derived, Explain, HeroForm, Sheet};
use crate::srd::Skill;
use rustforge_protocol::Portrait;

/// Больше форм у одного героя не бывает.
pub const MAX_FORMS: usize = 20;
const MAX_ATTACKS: usize = 6;
const MAX_TEXT: usize = 40;
const MAX_EXTRA: usize = 3;

/// Текущая форма героя.
pub fn active(sheet: &Sheet) -> Option<&HeroForm> {
    if sheet.form.is_empty() {
        return None;
    }
    sheet.forms.iter().find(|f| f.id == sheet.form)
}

/// Характеристики в форме: заданные формой заменяют свои.
pub fn scores(form: Option<&HeroForm>, own: [u8; 6]) -> [u8; 6] {
    let Some(form) = form else { return own };
    std::array::from_fn(|i| match form.scores[i] {
        0 => own[i],
        v => v,
    })
}

/// Применить форму к посчитанному листу (до списка действий).
pub fn apply(form: Option<&HeroForm>, d: &mut Derived) {
    let Some(form) = form else { return };
    d.line = format!("{} · в форме «{}»", d.line, form.name);
    if let Some(ac) = form.ac {
        d.ac = ac;
        d.explain.retain(|e| e.label != "КЗ");
        d.explain.push(Explain {
            label: "КЗ".into(),
            value: ac.to_string(),
            formula: format!("форма «{}»", form.name),
        });
    }
    if let Some(speed) = form.speed {
        d.speed = speed;
    }
    if let Some(dv) = form.darkvision {
        d.darkvision = d.darkvision.max(dv);
    }
    if !form.keep_weapons {
        d.attacks.clear();
    }
    let mut attacks = form.attacks.clone();
    if let Some(m) = beast(&form.beast) {
        for save in &mut d.saves {
            save.bonus = save.bonus.max(m.save(save.ability) as i8);
        }
        for line in &mut d.skills {
            line.bonus = line.bonus.max(m.skill(line.skill) as i8);
        }
        let passive = |d: &Derived| {
            let line = d.skills.iter().find(|s| s.skill == Skill::Perception);
            line.map_or(0, |s| i32::from(s.bonus))
        };
        d.passive_perception = d.passive_perception.max((10 + passive(d)) as _);
        // Формы, сохранённые до появления второго урона.
        let own = from_beast(String::new(), m).attacks;
        for a in attacks.iter_mut().filter(|a| a.extra.is_empty()) {
            if let Some(b) = own
                .iter()
                .find(|b| (&b.name, &b.damage) == (&a.name, &a.damage))
            {
                a.extra = b.extra.clone();
            }
        }
    }
    d.attacks.splice(0..0, attacks);
}

/// Облик токена в форме.
pub fn look(form: &HeroForm) -> Option<Portrait> {
    form.image.clone().or_else(|| {
        (!form.beast.is_empty()).then(|| Portrait::Art {
            article: format!("monster/{}", form.beast),
        })
    })
}

/// Форма из блока характеристик бестиария: Сил, Лвк и Тел существа, его КЗ,
/// скорость, тёмное зрение и атаки с броском попадания.
pub fn from_beast(id: String, m: &Monster) -> HeroForm {
    let attacks = m
        .actions
        .iter()
        .filter_map(|a| {
            let parsed = crate::articles::attack_of(a)?;
            Some(Attack {
                name: cut(&a.name),
                to_hit: parsed.bonus?,
                damage: parsed.damage.or_else(|| fixed_damage(&a.text))?,
                damage_type: damage_type(&a.text),
                note: if a.text.contains("Дальнобойная") {
                    reach(&a.text).map_or_else(String::new, |r| format!("дист. {r}"))
                } else {
                    reach(&a.text).map_or_else(String::new, |r| format!("досягаемость {r} фт"))
                },
                ranged: a.text.contains("Дальнобойная"),
                arm: None,
                mastery: None,
                extra: extra_damage(&a.text),
                ability_mod: 0,
                mastery_dc: 0,
                offhand: None,
                cleave: None,
                loading: false,
                strength: false,
                finesse: false,
                two_handed: false,
                monk: false,
                pact: false,
                ammo: None,
                shots: None,
                load: None,
                loads: Vec::new(),
                signal: false,
            })
        })
        .take(MAX_ATTACKS)
        .collect();
    HeroForm {
        id,
        name: m.name.clone(),
        beast: m.id.clone(),
        image: None,
        scores: [m.abilities[0], m.abilities[1], m.abilities[2], 0, 0, 0],
        ac: Some(m.ac),
        speed: first_number(&m.speed).map(|v| v.min(255) as u8),
        darkvision: m
            .senses
            .find("тёмное зрение")
            .and_then(|i| first_number(&m.senses[i..]))
            .map(|v| v.min(u32::from(u16::MAX)) as u16),
        temp_hp: 0,
        attacks,
        keep_weapons: false,
    }
}

pub fn beast(id: &str) -> Option<&'static Monster> {
    content::monsters().iter().find(|m| m.id == id)
}

/// Проверить формы, присланные мастером или пришедшие с импортом героя.
pub fn clean(forms: Vec<HeroForm>) -> Vec<HeroForm> {
    let mut seen = Vec::new();
    forms
        .into_iter()
        .filter(|f| {
            let fresh = !f.id.is_empty() && f.id.len() <= 64 && !seen.contains(&f.id);
            if fresh {
                seen.push(f.id.clone());
            }
            fresh
        })
        .take(MAX_FORMS)
        .map(|mut f| {
            f.name = cut(&f.name);
            if f.name.trim().is_empty() {
                f.name = "Форма".into();
            }
            if !f.beast.is_empty() && beast(&f.beast).is_none() {
                f.beast.clear();
            }
            if matches!(f.image, Some(Portrait::Gallery { .. })) {
                f.image = None;
            }
            if let Some(Portrait::Art { article }) = &f.image
                && !article.starts_with("monster/")
            {
                f.image = None;
            }
            f.scores = f.scores.map(|v| v.min(30));
            f.ac = f.ac.map(|v| v.min(40));
            f.temp_hp = f.temp_hp.min(999);
            f.attacks.truncate(MAX_ATTACKS);
            f.attacks.retain(|a| valid_damage(&a.damage));
            for a in &mut f.attacks {
                a.extra.truncate(MAX_EXTRA);
                a.extra.retain(|part| valid_damage(&part.damage));
                for part in &mut a.extra {
                    part.damage_type = cut(&part.damage_type);
                }
                a.name = cut(&a.name);
                a.to_hit = a.to_hit.clamp(-5, 30);
                a.damage_type = cut(&a.damage_type);
                a.note = cut(&a.note);
            }
            f
        })
        .collect()
}

/// Урон формы — формула костей ядра («1d6+2»).
fn valid_damage(damage: &str) -> bool {
    !damage.is_empty() && damage.len() <= 30 && rustforge_core::dice::Formula::parse(damage).is_ok()
}

fn cut(s: &str) -> String {
    s.trim().chars().take(MAX_TEXT).collect()
}

fn first_number(s: &str) -> Option<u32> {
    let digits: String = s
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

/// «досягаемость 5 футов» → 5, «дистанция 80/320 футов» → «80/320».
fn reach(text: &str) -> Option<String> {
    let i = text
        .find("досягаемость")
        .or_else(|| text.find("дистанция"))?;
    let rest = &text[i..];
    let value: String = rest
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit() || *c == '/')
        .collect();
    (!value.is_empty()).then_some(value)
}

/// «… (1d6 + 2) Колющего урона» → «колющий».
/// «… 1 Рубящего урона» (урон без костей) → «1».
fn fixed_damage(text: &str) -> Option<String> {
    let i = text.find(" урона")?;
    let before: Vec<&str> = text[..i].split_whitespace().collect();
    let [.., n, _] = before.as_slice() else {
        return None;
    };
    (n.parse::<u16>().ok()? > 0).then(|| (*n).to_owned())
}

/// «… плюс 7 (2d6) урона Ядом» → второй урон атаки.
fn extra_damage(text: &str) -> Vec<DamagePart> {
    let parts = crate::abilities::damage(text).into_iter().skip(1);
    parts
        .map(|(damage, kind)| DamagePart {
            damage,
            damage_type: if kind.contains("яд") {
                "яд".into()
            } else {
                damage_type(&kind)
            },
        })
        .collect()
}

/// «… (1d6 + 2) Колющего урона» или «… 1 Колющего урона» → «колющий».
fn damage_type(text: &str) -> String {
    let Some(i) = text.find(" урона") else {
        return String::new();
    };
    let word = text[..i]
        .split_whitespace()
        .last()
        .unwrap_or_default()
        .to_lowercase();
    if let Some(stem) = word.strip_suffix("его") {
        format!("{stem}ий")
    } else if let Some(stem) = word.strip_suffix("ого") {
        format!("{stem}ый")
    } else {
        word
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wolf_form_from_bestiary() {
        let f = from_beast("f1".into(), beast("wolf").unwrap());
        assert_eq!(f.name, "Волк");
        assert_eq!(f.scores[..3], beast("wolf").unwrap().abilities[..3]);
        assert_eq!(f.scores[3..], [0, 0, 0]);
        assert_eq!(f.speed, Some(40));
        assert_eq!(f.darkvision, Some(60));
        let bite = &f.attacks[0];
        assert_eq!((bite.to_hit, bite.damage.as_str()), (4, "1d6+2"));
        assert_eq!(bite.damage_type, "колющий");
        assert!(!bite.ranged);
        assert_eq!(
            look(&f),
            Some(Portrait::Art {
                article: "monster/wolf".into()
            })
        );
    }

    #[test]
    fn beast_attacks_keep_the_second_damage() {
        let f = from_beast("s".into(), beast("giant-spider").unwrap());
        let bite = &f.attacks[0];
        assert_eq!(bite.extra.len(), 1, "{bite:?}");
        assert_eq!(bite.damage_line(), "1d8+3 колющий + 2d6 яд");
        for m in content::monsters() {
            for a in from_beast("x".into(), m).attacks {
                for part in a.extra {
                    assert!(valid_damage(&part.damage), "{}: {part:?}", m.id);
                    assert!(!part.damage_type.contains("урон"), "{}: {part:?}", m.id);
                }
            }
        }
    }

    /// Дикий облик (2024): спасбросок и навык — лучшее из своего и блока зверя.
    #[test]
    fn wild_shape_takes_the_better_of_hero_and_beast() {
        let wolf = beast("wolf").unwrap();
        let form = from_beast("w".into(), wolf);
        let sheet = Sheet {
            base: [8, 10, 12, 10, 18, 10],
            forms: vec![form],
            form: "w".into(),
            ..Default::default()
        };
        let own = crate::hero::derive(&Sheet {
            form: String::new(),
            ..sheet.clone()
        });
        let d = crate::hero::derive(&sheet);
        for (i, a) in crate::srd::Ability::ALL.into_iter().enumerate() {
            assert!(i32::from(d.saves[i].bonus) >= wolf.save(a));
            if i > 2 {
                assert!(d.saves[i].bonus >= own.saves[i].bonus);
            }
        }
        let stealth = |d: &Derived| {
            let line = d.skills.iter().find(|s| s.skill == Skill::Stealth);
            i32::from(line.unwrap().bonus)
        };
        assert_eq!(stealth(&d), wolf.skill(Skill::Stealth));
    }

    #[test]
    fn every_bundled_beast_gives_a_usable_form() {
        for id in ["brown-bear", "giant-eagle", "cat", "owl", "warhorse"] {
            let f = from_beast(id.into(), beast(id).unwrap());
            assert!(!f.attacks.is_empty(), "{id}: нет атак");
            assert_eq!(clean(vec![f.clone()]), vec![f], "{id}");
        }
    }

    #[test]
    fn clean_drops_bad_forms_and_values() {
        let good = HeroForm {
            id: "a".into(),
            name: "  ".into(),
            image: Some(Portrait::Gallery { id: "drow".into() }),
            scores: [99, 0, 0, 0, 0, 0],
            attacks: vec![
                Attack {
                    name: "Коготь".into(),
                    to_hit: 5,
                    damage: "1d6+3".into(),
                    damage_type: "рубящий".into(),
                    note: String::new(),
                    ranged: false,
                    arm: None,
                    mastery: None,
                    extra: Vec::new(),
                    ability_mod: 0,
                    mastery_dc: 0,
                    offhand: None,
                    cleave: None,
                    loading: false,
                    strength: false,
                    finesse: false,
                    two_handed: false,
                    monk: false,
                    pact: false,
                    ammo: None,
                    shots: None,
                    load: None,
                    loads: Vec::new(),
                    signal: false,
                },
                Attack {
                    name: "Плохая".into(),
                    to_hit: 5,
                    damage: "много".into(),
                    damage_type: String::new(),
                    note: String::new(),
                    ranged: false,
                    arm: None,
                    mastery: None,
                    extra: Vec::new(),
                    ability_mod: 0,
                    mastery_dc: 0,
                    offhand: None,
                    cleave: None,
                    loading: false,
                    strength: false,
                    finesse: false,
                    two_handed: false,
                    monk: false,
                    pact: false,
                    ammo: None,
                    shots: None,
                    load: None,
                    loads: Vec::new(),
                    signal: false,
                },
            ],
            ..Default::default()
        };
        let forms = clean(vec![good.clone(), good, HeroForm::default()]);
        assert_eq!(forms.len(), 1);
        assert_eq!(forms[0].name, "Форма");
        assert_eq!(forms[0].image, None);
        assert_eq!(forms[0].scores[0], 30);
        assert_eq!(forms[0].attacks.len(), 1);
    }
}
