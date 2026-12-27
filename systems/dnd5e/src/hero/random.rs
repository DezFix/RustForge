//! Случайный герой: вид, класс, предыстория, характеристики, навыки,
//! снаряжение, заклинания, имя и характер — всё готово к игре.

use crate::sheet::Sheet;
use crate::sheet::{AbilityMethod, Details, FeatPick};
use crate::srd::{Ability, FeatCategory};
use rustforge_protocol::Portrait;

use super::{Ctx, STANDARD, apply_kits, sanitize};
use crate::rules;

const NAMES: &[&str] = &[
    "Арвен",
    "Лиран",
    "Торин",
    "Кай",
    "Мирель",
    "Эйра",
    "Бран",
    "Сольвейг",
    "Дарен",
    "Ильва",
    "Гаррет",
    "Нимуэ",
    "Ровен",
    "Тесса",
    "Алдрик",
    "Кира",
    "Ульф",
    "Вейла",
    "Корвин",
    "Ассель",
    "Брида",
    "Фенрик",
    "Ойра",
    "Сайлас",
    "Ирма",
    "Тирен",
    "Мэйв",
    "Хальвар",
    "Лисса",
    "Эдрин",
    "Зара",
    "Йорун",
    "Ксандр",
    "Риэль",
    "Гвен",
    "Бальдур",
    "Ниса",
    "Оден",
    "Шира",
    "Вальтер",
];
const COLORS: &[&str] = &[
    "#2f6a3e", "#2c4f8a", "#8a6a1f", "#7a2a1f", "#5a3a7a", "#2a6a6a", "#8a3a5a", "#4a5a2a",
];
const IDEALS: &[&str] = &[
    "Слово, данное однажды, нерушимо.",
    "Знание должно служить всем, а не немногим.",
    "Свобода дороже золота.",
    "Сильный обязан защищать слабого.",
    "Мир полон чудес — надо только идти дальше.",
    "Семья — это те, кто стоит рядом в бою.",
];
const BONDS: &[&str] = &[
    "Наставник, которому я обязан жизнью.",
    "Родная деревня, сожжённая налётчиками.",
    "Старая карта с пометкой, которую я ещё не разгадал.",
    "Сестра, пропавшая в горах.",
    "Храм, где меня вырастили.",
    "Клинок отца — всё, что от него осталось.",
];
const FLAWS: &[&str] = &[
    "Не умею вовремя промолчать.",
    "Слишком доверяю незнакомцам.",
    "Не могу пройти мимо блестящей вещицы.",
    "Не прощаю обид — никогда.",
    "Боюсь темноты, хоть и скрываю это.",
    "Азарт сильнее здравого смысла.",
];

fn pick<'a, T>(rng: &mut fastrand::Rng, items: &'a [T]) -> &'a T {
    &items[rng.usize(..items.len())]
}

/// 4d6 без меньшего, шесть раз.
pub fn roll_abilities(rng: &mut fastrand::Rng) -> Vec<u8> {
    (0..6)
        .map(|_| {
            let mut d: Vec<u8> = (0..4).map(|_| rng.u8(1..=6)).collect();
            d.sort_unstable();
            d[1..].iter().sum()
        })
        .collect()
}

/// Собрать случайного героя. `taken` — уже занятые портреты галереи.
pub fn random_sheet(rng: &mut fastrand::Rng, taken: &[String]) -> Sheet {
    let srd = rules::srd();
    let species = pick(rng, &srd.species);
    let class = pick(rng, &srd.classes);
    let background = pick(rng, &srd.backgrounds);
    let mut s = Sheet {
        name: pick(rng, NAMES).to_string(),
        color: pick(rng, COLORS).to_string(),
        species: species.id.clone(),
        lineage: if species.lineages.is_empty() {
            String::new()
        } else {
            pick(rng, &species.lineages).id.clone()
        },
        class: class.id.clone(),
        background: background.id.clone(),
        method: AbilityMethod::Standard,
        class_kit: Some(0),
        background_kit: Some(0),
        step: 9,
        ..Sheet::default()
    };
    // Языки и «Оружейное мастерство» — тоже на выбор.
    let mut langs = super::standard_languages().to_vec();
    rng.shuffle(&mut langs);
    s.languages = langs.into_iter().take(2).collect();
    let ctx = Ctx::new(&s);
    let mut weapons: Vec<String> = rules::items()
        .filter(|i| {
            i.variant_of.is_none() && i.weapon.as_ref().is_some_and(|w| ctx.mastery_allowed(w))
        })
        .map(|i| i.id.clone())
        .collect();
    rng.shuffle(&mut weapons);
    weapons.truncate(usize::from(ctx.mastery_picks()));
    s.masteries = weapons;
    // «На выбор» в наборах (игровой набор, инструменты) — случайный вид.
    for generic in ["gaming-set", "musical-instrument", "artisans-tools"] {
        let kinds: Vec<_> = rules::variants(generic).collect();
        if !kinds.is_empty() {
            s.kit_picks.insert(
                generic.to_owned(),
                kinds[rng.usize(..kinds.len())].id.clone(),
            );
        }
    }

    // Характеристики: главные для класса — лучшие значения, затем Телосложение.
    let mut order: Vec<Ability> = class.primary.clone();
    for a in [Ability::Con]
        .into_iter()
        .chain(class.saves.iter().copied())
    {
        if !order.contains(&a) {
            order.push(a);
        }
    }
    let mut rest: Vec<Ability> = Ability::ALL
        .into_iter()
        .filter(|a| !order.contains(a))
        .collect();
    rng.shuffle(&mut rest);
    order.extend(rest);
    for (a, v) in order.iter().zip(STANDARD) {
        s.base[a.index()] = v;
    }
    // Бонусы предыстории: +2 к самой важной из трёх, +1 к следующей.
    let mut bg = background.abilities.clone();
    bg.sort_by_key(|a| order.iter().position(|o| o == a));
    s.bonus[bg[0].index()] = 2;
    s.bonus[bg[1].index()] = 1;

    // Черты: вида (человек) и боевой стиль.
    if species.origin_feat {
        let origin: Vec<_> = srd
            .feats
            .iter()
            .filter(|f| f.category == FeatCategory::Origin && f.id != background.feat)
            .collect();
        let f = pick(rng, &origin);
        s.feats.push(FeatPick {
            feat: f.id.clone(),
            source: "species".into(),
            list: if f.id == "magic-initiate" {
                pick(rng, &["cleric", "druid", "wizard"]).to_string()
            } else {
                String::new()
            },
            ..FeatPick::default()
        });
    }
    if class.fighting_style == 1 {
        let style = if class.primary.contains(&Ability::Dex) {
            "archery"
        } else {
            *pick(rng, &["defense", "great-weapon-fighting"])
        };
        s.feats.push(FeatPick {
            feat: style.into(),
            source: "style".into(),
            ..FeatPick::default()
        });
    }

    // Навыки и компетентность.
    let ctx = Ctx::new(&s);
    let picks = usize::from(ctx.skill_picks());
    let bg_skills = &background.skills;
    let mut pool: Vec<_> = if class.skills.from.is_empty() {
        crate::srd::Skill::ALL.to_vec()
    } else {
        class.skills.from.clone()
    };
    pool.retain(|sk| !bg_skills.contains(sk));
    rng.shuffle(&mut pool);
    // Навык вида из короткого списка (эльф: Проницательность, Восприятие или
    // Выживание) выбирается первым, иначе класс может разобрать весь список.
    let species_from = species
        .skill_choice
        .as_ref()
        .map(|c| c.from.as_slice())
        .unwrap_or_default();
    let mut own: Vec<_> = species_from
        .iter()
        .copied()
        .filter(|sk| !bg_skills.contains(sk))
        .collect();
    rng.shuffle(&mut own);
    own.truncate(1);
    pool.retain(|sk| !own.contains(sk));
    let class_count = usize::from(class.skills.count).min(pool.len());
    s.skills = pool[..class_count].to_vec();
    s.skills.extend(own);
    let mut any: Vec<_> = crate::srd::Skill::ALL
        .into_iter()
        .filter(|sk| !bg_skills.contains(sk) && !s.skills.contains(sk))
        .collect();
    if !species_from.is_empty() {
        any.retain(|sk| species_from.contains(sk));
    }
    rng.shuffle(&mut any);
    while s.skills.len() < picks
        && let Some(sk) = any.pop()
    {
        s.skills.push(sk);
    }
    let ctx = Ctx::new(&s);
    let mut prof = ctx.proficient_skills();
    rng.shuffle(&mut prof);
    prof.truncate(usize::from(ctx.expertise_picks()));
    s.expertise = prof;

    // Снаряжение.
    apply_kits(&mut s);

    // Варианты умений — до заклинаний: «Чудотворец» даёт ещё один заговор.
    crate::options::fill(&mut s, |n| rng.usize(..n));

    // Заклинания класса и черт.
    let ctx = Ctx::new(&s);
    let max = ctx.max_spell_level(&class.id);
    let (cantrips_max, prepared_max) = (
        usize::from(ctx.cantrips_max(&class.id)),
        usize::from(ctx.prepared_max(&class.id)),
    );
    let list = |level: std::ops::RangeInclusive<u8>, class: &str| -> Vec<String> {
        srd.spells
            .iter()
            .filter(|sp| level.contains(&sp.level) && sp.classes.iter().any(|c| c == class))
            .map(|sp| sp.id.clone())
            .collect()
    };
    let take = |mut v: Vec<String>, n: usize, rng: &mut fastrand::Rng| {
        rng.shuffle(&mut v);
        v.truncate(n);
        v
    };
    if max > 0 || cantrips_max > 0 {
        s.cantrips = take(list(0..=0, &class.id), cantrips_max, rng);
        s.spells = take(list(1..=max.max(1), &class.id), prepared_max, rng);
    }
    let initiate = |list_id: &str, rng: &mut fastrand::Rng| {
        let mut v = take(list(0..=0, list_id), 2, rng);
        v.extend(take(list(1..=1, list_id), 1, rng));
        v
    };
    if let Some(l) = background.feat_list.as_deref() {
        s.background_feat.spells = initiate(l, rng);
    }
    for f in s.feats.iter_mut().filter(|f| f.feat == "magic-initiate") {
        f.spells = initiate(&f.list.clone(), rng);
    }

    // Облик и характер.
    s.details = Details {
        alignment: pick(rng, &srd.meta.alignments).clone(),
        ideal: pick(rng, IDEALS).to_string(),
        bond: pick(rng, BONDS).to_string(),
        flaw: pick(rng, FLAWS).to_string(),
        ..Details::default()
    };
    let free: Vec<_> = rules::gallery()
        .iter()
        .filter(|p| !taken.contains(&p.id))
        .collect();
    if !free.is_empty() {
        s.portrait = Some(Portrait::Gallery {
            id: pick(rng, &free).id.clone(),
        });
    }

    let base = Sheet {
        class_kit: s.class_kit,
        background_kit: s.background_kit,
        class: s.class.clone(),
        background: s.background.clone(),
        inventory: s.inventory.clone(),
        ..Sheet::default()
    };
    // Наборы те же, что в `base`, — инвентарь не пересобирается.
    sanitize(s, &base)
}
