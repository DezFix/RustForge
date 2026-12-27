//! Действия существ из бестиария: спасброски, области, урон и состояния
//! читаются из текста блока характеристик, чтобы за столом их считал сервер.

use rustforge_protocol::wiki::{Area, AreaShape};

use crate::content::{Monster, Named};
use crate::srd::Ability;

/// Фраза блока вместо числа: считается по листу призывателя.
pub const CASTER_ATTACK: &str = "бонус атаки заклинателя";
const CASTER_DC: &str = "СЛ заклинателя";

/// Состояние при провале спасброска.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inflicted {
    pub id: &'static str,
    /// Сколько раундов держится; `None` — пока не снимут.
    pub rounds: Option<u32>,
    pub term: Term,
}

/// Чьим ходом кончается состояние.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Term {
    /// Через `rounds` раундов, в начале хода существа.
    #[default]
    Rounds,
    /// До начала следующего хода цели.
    OwnStart,
    /// До конца следующего хода цели.
    OwnEnd,
    /// До конца следующего хода существа.
    SourceEnd,
}

/// Способность со спасброском: дыхание, паутина, взгляд.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveAbility {
    pub save: Ability,
    /// `None` — СЛ заклинаний призывателя.
    pub dc: Option<u8>,
    /// Область от существа или в точке; `None` — одна цель.
    pub area: Option<Area>,
    /// Дальность до цели или центра области; 0 — исходит от существа.
    pub range: u16,
    /// Только враги («каждый враг в эманации»).
    pub enemies: bool,
    /// Урон: формула и слово-тип.
    pub damage: Vec<(String, String)>,
    pub half: bool,
    pub conditions: Vec<Inflicted>,
    /// Повторный спасбросок в конце каждого хода цели.
    pub repeat: bool,
    /// Ширина линии, фт.
    pub width: u16,
    /// Кого не задевает («не являющееся нежитью»).
    pub spares: Option<crate::creature::CreatureType>,
    /// Уровни истощения при провале.
    pub exhaustion: u8,
    /// Отталкивание при провале, фт.
    pub push: u16,
    /// Что остаётся решить мастеру.
    pub note: String,
}

/// Последствия провала, у которых нет своего состояния.
const RIDERS: [(&str, &str); 3] = [
    ("скорость цели равна 0", "speed-zero"),
    ("скорость цели уменьшена вдвое", "speed-half"),
    ("штраф -2 к кд", "armor-minus"),
];

const STEMS: [(&str, &str); 17] = [
    ("ослепл", "blinded"),
    ("очаров", "charmed"),
    ("оглох", "deafened"),
    ("истощ", "exhaustion"),
    ("испуг", "frightened"),
    ("схвач", "grappled"),
    ("недееспособ", "incapacitated"),
    ("невидим", "invisible"),
    ("парализ", "paralyzed"),
    ("окамен", "petrified"),
    ("отравл", "poisoned"),
    ("лежащ", "prone"),
    ("опутан", "restrained"),
    ("ошеломл", "stunned"),
    ("без созн", "unconscious"),
    ("бессозн", "unconscious"),
    ("сбит", "prone"),
];

/// Есть ли у существа иммунитет к состоянию.
pub fn immune_to(m: &Monster, id: &str) -> bool {
    let text = m.immune.to_lowercase();
    STEMS
        .iter()
        .any(|(stem, known)| *known == id && text.contains(stem))
}

fn number(text: &str) -> Option<u16> {
    let start = text.find(|c: char| c.is_ascii_digit())?;
    text[start..]
        .split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()
}

/// Число перед словом: «30-футовом конусе», «30 футов».
fn number_before(text: &str, word: &str) -> Option<u16> {
    let head = &text[..text.find(word)?];
    let digits: Vec<char> = head
        .chars()
        .rev()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    digits.into_iter().rev().collect::<String>().parse().ok()
}

/// Кости в скобках: «(2d6 + 4)» → «2d6+4».
pub fn dice(text: &str) -> Option<String> {
    let compact: String = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| if c == '−' || c == '–' { '-' } else { c })
        .collect();
    (compact.contains('d')
        && compact
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, 'd' | '+' | '-')))
    .then_some(compact)
}

/// Урон фразы: первая формула и все «плюс N (кости)» без условия «если».
pub fn damage(text: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut last = 0;
    for (i, _) in text.match_indices('(') {
        let Some(end) = text[i..].find(')').map(|n| i + n) else {
            break;
        };
        let Some(formula) = dice(&text[i + 1..end]) else {
            continue;
        };
        let rest = &text[end + 1..];
        let kind = rest
            .split(['.', ',', '(', ';'])
            .next()
            .unwrap_or_default()
            .split("плюс")
            .next()
            .unwrap_or_default()
            .to_lowercase();
        if !kind.contains("урон") {
            continue;
        }
        if !found.is_empty() {
            let sentence = rest.split('.').next().unwrap_or_default();
            let between = &text[last..i];
            if !between.contains("плюс") || between.contains('.') || sentence.contains("если")
            {
                continue;
            }
        }
        found.push((formula, kind.trim().to_owned()));
        last = end;
    }
    found
}

fn ability(word: &str) -> Option<Ability> {
    Some(match word {
        "Силы" => Ability::Str,
        "Ловкости" => Ability::Dex,
        "Телосложения" => Ability::Con,
        "Интеллекта" => Ability::Int,
        "Мудрости" => Ability::Wis,
        "Харизмы" => Ability::Cha,
        _ => return None,
    })
}

fn area(target: &str) -> Option<(Area, u16)> {
    let shape = |shape, feet, range| {
        Some((
            Area {
                shape,
                feet,
                count: None,
            },
            range,
        ))
    };
    if target.contains("конус") {
        return shape(AreaShape::Cone, number(target)?, 0);
    }
    if target.contains("лини") {
        return shape(AreaShape::Line, number(target)?, 0);
    }
    if target.contains("эманаци") {
        return shape(AreaShape::Sphere, number_before(target, "эманаци")?, 0);
    }
    if let Some((_, rest)) = target.split_once("сфере радиусом ") {
        let range = rest
            .rsplit_once("в пределах ")
            .and_then(|(_, r)| number(r))?;
        return shape(AreaShape::Sphere, number(rest)?, range);
    }
    // «В 20-футовой сфере с центром в точке … в пределах 90 футов».
    if target.contains("-футовой сфере с центром") {
        let range = target
            .rsplit_once("в пределах ")
            .and_then(|(_, r)| number(r))?;
        return shape(
            AreaShape::Sphere,
            number_before(target, "-футовой сфере")?,
            range,
        );
    }
    None
}

/// Чьим ходом кончается: «своего», «её следующего хода» — цели, «следующего
/// хода дьявола» — самого существа.
fn term(tail: &str) -> Term {
    let own = |rest: &str| {
        let word = rest.split_whitespace().next().unwrap_or_default();
        matches!(word, "своего" | "её" | "его")
    };
    if let Some((_, rest)) = tail.split_once("до начала ") {
        if own(rest) {
            Term::OwnStart
        } else {
            Term::Rounds
        }
    } else if let Some((_, rest)) = tail.split_once("до конца ") {
        if own(rest) {
            Term::OwnEnd
        } else {
            Term::SourceEnd
        }
    } else {
        Term::Rounds
    }
}

fn rounds(tail: &str) -> Option<u32> {
    if ["до начала", "до конца"].iter().any(|x| tail.contains(x)) && tail.contains("хода")
    {
        Some(1)
    } else {
        let count = |word: &str| number_before(tail, word).map(u32::from);
        count(" минут")
            .map(|n| n * 10)
            .or_else(|| count(" час").map(|n| n * 600))
    }
}

/// Прочитать способность со спасброском. `None` — текст не разобран,
/// и действие остаётся за мастером.
pub fn save_ability(n: &Named) -> Option<SaveAbility> {
    let text = n.text.replace('*', "");
    let at = text.find("Спасбросок ")?;
    // Сначала бросок атаки — спасбросок относится к её последствиям.
    if text[..at].contains("атака:") {
        return None;
    }
    let rest = &text[at + "Спасбросок ".len()..];
    let save = ability(rest.split(|c: char| !c.is_alphabetic()).next()?)?;
    let dc_at = rest.find("СЛ ")?;
    let dc = if rest[dc_at..].starts_with(CASTER_DC) {
        None
    } else {
        Some(u8::try_from(number(&rest[dc_at..])?).ok()?)
    };
    // После запятой — кого задевает: само число СЛ с размером не спутать.
    let (_, target) = rest[dc_at..].split('.').next()?.split_once(',')?;
    let (area, range) = match area(target) {
        Some((area, range)) => (Some(area), range),
        None if target.contains("одно ") || target.contains("один ") => {
            (None, number(target.split_once("в пределах ")?.1)?)
        }
        None => return None,
    };
    let (_, fail) = rest
        .split_once("Провал:")
        .or_else(|| rest.split_once("ервый провал:"))?;
    let end = ["Успех:", "Провал или успех:", "Второй провал"]
        .iter()
        .filter_map(|mark| fail.find(mark))
        .min()
        .unwrap_or(fail.len());
    let later = fail[end..].find("Второй провал").map(|i| &fail[end + i..]);
    let half = rest
        .split_once("Успех:")
        .is_some_and(|(_, ok)| ok.to_lowercase().contains("половина урона"));
    let fail = fail[..end].trim();
    let mut found = SaveAbility {
        save,
        dc,
        area,
        range,
        enemies: target.contains("каждый враг"),
        damage: damage(fail),
        half,
        conditions: Vec::new(),
        repeat: fail.contains("повторяет спасбросок в конце каждого"),
        width: target
            .split_once("шириной ")
            .and_then(|(_, r)| number(r))
            .unwrap_or(5),
        spares: target
            .contains("не являющееся нежитью")
            .then_some(crate::creature::CreatureType::Undead),
        exhaustion: 0,
        push: 0,
        note: String::new(),
    };
    let mut notes: Vec<&str> = Vec::new();
    for sentence in fail.split('.').map(str::trim).filter(|s| !s.is_empty()) {
        let mut handled = !damage(sentence).is_empty() || sentence.contains("повторяет спасбросок");
        let lower = sentence.to_lowercase();
        if lower.contains("если ") {
            notes.push(sentence);
            continue;
        }
        if lower.contains("отталкива") && lower.contains("фут") {
            found.push = number_before(&lower, " фут").unwrap_or(0);
            handled = true;
        }
        if let Some(n) = number_before(&lower, "уровень истощения") {
            found.exhaustion = n as u8;
            handled = true;
        }
        for (phrase, id) in RIDERS {
            if let Some(i) = lower.find(phrase) {
                found.conditions.push(Inflicted {
                    id,
                    rounds: rounds(&lower[i..]),
                    term: term(&lower[i..]),
                });
                handled = true;
            }
        }
        // Остаток фразы с уроном: переселяет, мешает концентрации.
        if ["демиплан", "с помехой спасброски"]
            .iter()
            .any(|x| lower.contains(x))
        {
            notes.push(sentence);
        }
        for (i, _) in sentence.match_indices('«') {
            let name = sentence[i..].split('»').next().unwrap_or_default();
            let name = name.to_lowercase();
            let before = &sentence[..i];
            if !before.contains("состояни") {
                continue;
            }
            if let Some((_, id)) = STEMS.iter().find(|(stem, _)| name.contains(stem))
                && !found.conditions.iter().any(|c| c.id == *id)
            {
                found.conditions.push(Inflicted {
                    id,
                    rounds: rounds(&sentence[i..]),
                    term: term(&sentence[i..]),
                });
                handled = true;
            }
        }
        if !handled {
            notes.push(sentence);
        }
    }
    notes.extend(later.map(str::trim));
    found.note = notes.join(". ");
    Some(found)
}

/// Сколько атак и способностей даёт «Мультиатака» за одно действие.
/// `circle` — круг ячейки, если существо призвано заклинанием.
pub fn attacks_per_action(m: &Monster, circle: u8) -> u16 {
    if m.id == "draconic-spirit" {
        return u16::from(circle / 2) + 1;
    }
    let Some(text) = m
        .actions
        .iter()
        .find(|a| a.name.starts_with("Мультиатака"))
        .map(|a| a.text.to_lowercase())
    else {
        return 1;
    };
    // Замены («может заменить одну атаку») числа не меняют.
    let text = text
        .split("заменить")
        .next()
        .unwrap_or_default()
        .split(", или ")
        .next()
        .unwrap_or_default();
    let words: Vec<&str> = text.split(|c: char| !c.is_alphabetic()).collect();
    let attacks: u16 = words
        .windows(2)
        .filter(|w| w[1].starts_with("атак"))
        .map(|w| match w[0] {
            "одну" => 1,
            "две" => 2,
            "три" => 3,
            "четыре" => 4,
            "пять" => 5,
            "шесть" => 6,
            _ => 0,
        })
        .sum();
    (attacks + u16::from(words.contains(&"использует"))).max(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action(monster: &str, name: &str) -> Named {
        crate::content::monsters()
            .iter()
            .find(|m| m.id == monster)
            .unwrap()
            .actions
            .iter()
            .find(|a| a.name.starts_with(name))
            .unwrap()
            .clone()
    }

    #[test]
    fn breath_reads_shape_damage_and_half() {
        let a = save_ability(&action("young-red-dragon", "Огненное дыхание")).unwrap();
        assert_eq!((a.save, a.dc, a.half), (Ability::Dex, Some(17), true));
        assert_eq!(a.area.unwrap().shape, AreaShape::Cone);
        assert_eq!(a.area.unwrap().feet, 30);
        assert_eq!(a.damage[0].0, "16d6");
        assert!(a.damage[0].1.contains("огн"));
        assert_eq!(a.note, "");
    }

    #[test]
    fn summoned_dragon_uses_the_caster_numbers() {
        let a = save_ability(&action("draconic-spirit", "Дыхание")).unwrap();
        assert_eq!((a.dc, a.area.unwrap().feet, a.half), (None, 30, true));
        assert_eq!(a.damage[0].0, "2d6");
    }

    #[test]
    fn web_takes_one_target_and_restrains() {
        let a = save_ability(&action("giant-spider", "Паутина")).unwrap();
        assert_eq!((a.area, a.range), (None, 60));
        assert_eq!(a.conditions[0].id, "restrained");
        assert_eq!(a.conditions[0].rounds, None);
    }

    #[test]
    fn second_damage_is_kept_and_conditional_is_not() {
        let bite = damage(&action("giant-spider", "Укус").text);
        assert_eq!(bite.len(), 2);
        assert!(bite[0].1.contains("колющ") && bite[1].1.contains("яд"));
        let text =
            "7 (2d6) Колющего урона плюс 3 (1d6) Колющего урона, если бросок был с преимуществом.";
        assert_eq!(damage(text).len(), 1);
    }

    #[test]
    fn most_area_saves_of_the_bestiary_are_read() {
        let (mut read, mut all) = (0, 0);
        for a in crate::content::monsters().iter().flat_map(|m| &m.actions) {
            if !a.text.contains("конусе") || !a.text.contains("Спасбросок") {
                continue;
            }
            all += 1;
            read += usize::from(save_ability(a).is_some_and(|s| s.area.is_some()));
        }
        assert!(read * 10 >= all * 9, "{read} из {all}");
    }
}
