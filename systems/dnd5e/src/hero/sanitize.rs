//! Проверка присланного листа: всё недопустимое отбрасывается.
//!
//! Уровень, прибавки хитов и броски характеристик меняет только сервер —
//! их значения берутся из прежнего листа.

use crate::sheet::Sheet;
use crate::sheet::{AbilityMethod, FeatPick, InventoryItem};
use crate::srd::{Ability, FeatCategory, ItemKind, Skill};

use super::{Ctx, POINT_BUY, STANDARD, point_cost};
use crate::rules;

const MAX_NAME: usize = 40;
const MAX_TEXT: usize = 2000;
pub const MAX_INVENTORY_ITEMS: usize = 100;

fn cut(s: &str, max: usize) -> String {
    s.trim().chars().take(max).collect()
}

fn is_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

/// Значения, которые есть в `pool` (с учётом повторов); остальные — 0.
fn take_from_pool(values: [u8; 6], pool: &[u8]) -> [u8; 6] {
    let mut pool = pool.to_vec();
    values.map(|v| {
        if v == 0 {
            return 0;
        }
        match pool.iter().position(|p| *p == v) {
            Some(i) => {
                pool.swap_remove(i);
                v
            }
            None => 0,
        }
    })
}

/// Сколько заговоров и заклинаний 1 круга выбрано для «Посвящённого в магию».
pub(crate) fn initiate_counts(spells: &[String]) -> (usize, usize) {
    let lvl = |l: u8| {
        spells
            .iter()
            .filter(|s| rules::spell(s).is_some_and(|sp| sp.level == l))
            .count()
    };
    (lvl(0), lvl(1))
}

/// Оставить только 2 заговора и 1 заклинание 1 круга из списка `list`.
fn clean_initiate(spells: &[String], list: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let (mut c, mut l) = (0, 0);
    for id in spells {
        let Some(sp) = rules::spell(id) else {
            continue;
        };
        if !sp.classes.iter().any(|k| k == list) || out.contains(id) {
            continue;
        }
        match sp.level {
            0 if c < 2 => c += 1,
            1 if l < 1 => l += 1,
            _ => continue,
        }
        out.push(id.clone());
    }
    out
}

/// Заполнить снаряжение и золото по выбранным наборам класса и предыстории.
pub fn apply_kits(sheet: &mut Sheet) {
    let mut items: Vec<InventoryItem> = Vec::new();
    let mut gold = 0;
    let kits = [
        rules::class(&sheet.class).and_then(|c| {
            sheet
                .class_kit
                .and_then(|k| c.equipment.get(usize::from(k)))
        }),
        rules::background(&sheet.background).and_then(|b| {
            sheet
                .background_kit
                .and_then(|k| b.equipment.get(usize::from(k)))
        }),
    ];
    let mut armor_on = false;
    let mut shield_on = false;
    for kit in kits.into_iter().flatten() {
        gold += kit.gold;
        for ki in &kit.items {
            // «Игровой набор (на выбор)» — выбранный вид, пока не выбран — общий.
            let id = sheet.kit_picks.get(&ki.item).unwrap_or(&ki.item);
            let Some(item) = rules::item(id) else {
                continue;
            };
            // Оружие и доспехи — каждый отдельно, остальное стопкой.
            let single = matches!(item.kind, ItemKind::Weapon | ItemKind::Armor);
            if let Some(existing) = items.iter_mut().find(|i| i.item == item.id && !single) {
                existing.qty += ki.qty;
                continue;
            }
            // Надеваем первый доспех и щит, берём в руки всё оружие.
            let equipped = match (&item.armor, item.kind) {
                (Some(a), _) if a.category == crate::srd::ArmorKind::Shield => {
                    !std::mem::replace(&mut shield_on, true)
                }
                (Some(_), _) => !std::mem::replace(&mut armor_on, true),
                (None, ItemKind::Weapon) => true,
                _ => false,
            };
            let one = InventoryItem {
                id: String::new(),
                item: item.id.clone(),
                name: item.name.clone(),
                qty: if single { 1 } else { ki.qty },
                equipped,
                weight: None,
                kind: None,
                damage: None,
                armor: None,
                cost: None,
                image: None,
                instance: None,
            };
            let entries = if single { ki.qty.max(1) } else { 1 };
            items.extend(std::iter::repeat_n(one, usize::from(entries)));
        }
    }
    fit_hands(&mut items);
    sheet.inventory = items;
    assign_item_ids(&mut sheet.inventory);
    sheet.coins = crate::sheet::Coins {
        gp: gold,
        sp: 0,
        cp: 0,
    };
}

/// В руках из набора — только то, что можно держать: одно двуручное оружие,
/// одноручное со щитом или два лёгких; остальное оружие и щит — в сумке.
fn fit_hands(items: &mut [InventoryItem]) {
    use crate::srd::WeaponProperty;
    let light = |it: &InventoryItem| {
        rules::item(&it.item)
            .and_then(|i| i.weapon.as_ref())
            .is_some_and(|w| w.properties.contains(&WeaponProperty::Light))
    };
    let ranged = |it: &InventoryItem| {
        rules::item(&it.item)
            .and_then(|i| i.weapon.as_ref())
            .is_some_and(|w| w.ranged)
    };
    let held: Vec<usize> = (0..items.len())
        .filter(|&i| items[i].equipped && super::hands(&items[i]) > 0)
        .collect();
    let shield = held.iter().copied().find(|&i| super::is_shield(&items[i]));
    let weapons: Vec<usize> = held
        .iter()
        .copied()
        .filter(|&i| !super::is_shield(&items[i]))
        .collect();
    // Рукопашное оружие в руки раньше дальнобойного.
    let mut order = weapons.clone();
    order.sort_by_key(|&i| ranged(&items[i]));
    let mut keep: Vec<usize> = Vec::new();
    match shield {
        Some(sh) => {
            if let Some(&w) = order.iter().find(|&&i| super::hands(&items[i]) == 1) {
                keep.push(w);
            }
            keep.push(sh);
        }
        None => {
            if let Some(&first) = order.first() {
                keep.push(first);
                if super::hands(&items[first]) == 1
                    && light(&items[first])
                    && let Some(&second) = order
                        .iter()
                        .find(|&&i| i != first && super::hands(&items[i]) == 1 && light(&items[i]))
                {
                    keep.push(second);
                }
            }
        }
    }
    for i in held {
        items[i].equipped = keep.contains(&i);
    }
}

/// Проверить лист `new` относительно прежнего `prev`.
/// У каждого предмета свой id: новым и повторившимся выдаём следующий свободный «i<n>».
pub fn assign_item_ids(items: &mut [InventoryItem]) {
    let valid = |id: &str| {
        id.strip_prefix('i')
            .is_some_and(|n| n.parse::<u32>().is_ok())
            || (id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()))
    };
    let mut occupied: std::collections::HashSet<_> = items
        .iter()
        .filter(|it| valid(&it.id))
        .map(|it| it.id.clone())
        .collect();
    let mut next = 1;
    let mut seen = std::collections::HashSet::new();
    for it in items.iter_mut() {
        if !valid(&it.id) || !seen.insert(it.id.clone()) {
            loop {
                let id = format!("i{next}");
                next += 1;
                if occupied.insert(id.clone()) {
                    it.id = id;
                    break;
                }
            }
            seen.insert(it.id.clone());
        }
    }
}

/// Заговоры и заклинания класса: только из его списка и не больше положенного.
fn class_list(ctx: &Ctx, class: &str) -> (Vec<String>, Vec<String>) {
    let (cantrips, spells) = ctx.sheet.class_spells(class);
    let keep = |ids: &[String], max: u8, levels: std::ops::RangeInclusive<u8>| {
        let mut out: Vec<String> = Vec::new();
        for id in ids {
            let fits = rules::spell(id)
                .is_some_and(|s| levels.contains(&s.level) && s.classes.iter().any(|c| c == class));
            if out.len() < usize::from(max) && !out.contains(id) && fits {
                out.push(id.clone());
            }
        }
        out
    };
    (
        keep(cantrips, ctx.cantrips_max(class), 0..=0),
        keep(
            spells,
            ctx.prepared_max(class),
            1..=ctx.max_spell_level(class),
        ),
    )
}

/// Сколько заклинаний мастер может даровать одному герою.
const MAX_GRANTED: usize = 30;

pub fn sanitize(mut new: Sheet, prev: &Sheet) -> Sheet {
    // Только сервер.
    new.level = prev.level.clamp(1, super::MAX_LEVEL);
    // Состав классов растёт только с уровнем; здесь — выбор внутри них.
    if !prev.multi.is_empty() {
        new.class.clone_from(&prev.class);
    }
    let asked = std::mem::replace(&mut new.multi, prev.multi.clone());
    for own in &mut new.multi {
        let Some(pick) = asked.iter().find(|m| m.class == own.class) else {
            continue;
        };
        own.subclass.clone_from(&pick.subclass);
        own.cantrips.clone_from(&pick.cantrips);
        own.spells.clone_from(&pick.spells);
        let known = |c: &crate::srd::Class| c.subclasses.iter().any(|s| s.id == own.subclass);
        if own.level < 3 || !rules::class(&own.class).is_some_and(known) {
            own.subclass.clear();
        }
    }
    new.hp_rolls = prev.hp_rolls.clone();
    new.rolled = prev.rolled.clone();
    new.level_hp = prev.level_hp.filter(|_| new.class == prev.class);
    new.level_class = match new.level_hp {
        Some(_) => prev.level_class.clone(),
        None => String::new(),
    };

    new.name = cut(&new.name, MAX_NAME);
    if !is_color(&new.color) {
        new.color = prev.color.clone();
    }
    new.step = new.step.clamp(1, 9);
    new.forms = super::forms::clean(std::mem::take(&mut new.forms));
    if !new.forms.iter().any(|f| f.id == new.form) {
        new.form.clear();
    }

    // Вид, класс, предыстория.
    let species = rules::species(&new.species);
    if species.is_none() {
        new.species.clear();
    }
    if !species.is_some_and(|s| s.lineages.iter().any(|l| l.id == new.lineage)) {
        new.lineage.clear();
    }
    let class = rules::class(&new.class);
    if class.is_none() {
        new.class.clear();
    }
    if new.first_level() < 3
        || !class.is_some_and(|c| c.subclasses.iter().any(|s| s.id == new.subclass))
    {
        new.subclass.clear();
    }
    let background = rules::background(&new.background);
    if background.is_none() {
        new.background.clear();
    }

    // Характеристики.
    new.base = new.base.map(|v| v.min(30));
    new.base = match new.method {
        AbilityMethod::Standard => take_from_pool(new.base, &STANDARD),
        AbilityMethod::Roll => take_from_pool(new.base, &new.rolled),
        AbilityMethod::Manual => new.base.map(|v| if (3..=20).contains(&v) { v } else { 0 }),
        AbilityMethod::PointBuy => {
            let mut spent = 0u8;
            new.base.map(|v| match point_cost(v) {
                Some(c) if spent + c <= POINT_BUY => {
                    spent += c;
                    v
                }
                _ => 0,
            })
        }
    };
    let bg_abilities: Vec<Ability> = background.map(|b| b.abilities.clone()).unwrap_or_default();
    let mut bonus_sum = 0u8;
    new.bonus = std::array::from_fn(|i| {
        let v = new.bonus[i].min(2);
        if v == 0 || !bg_abilities.contains(&Ability::ALL[i]) || bonus_sum + v > 3 {
            return 0;
        }
        bonus_sum += v;
        v
    });
    // +2 и +1 — да; +2 и +1 и ещё что-то — уже отсечено суммой.

    // Черты.
    let level = new.level;
    let (feat_levels, styles) = {
        let ctx = Ctx::new(&new);
        (ctx.feat_levels(), ctx.styles())
    };
    let mut feats: Vec<FeatPick> = Vec::new();
    for mut pick in std::mem::take(&mut new.feats) {
        let Some(f) = rules::feat(&pick.feat) else {
            continue;
        };
        let source_ok = match pick.source.as_str() {
            "species" => {
                species.is_some_and(|s| s.origin_feat) && f.category == FeatCategory::Origin
            }
            src if styles.iter().any(|s| s == src) => f.category == FeatCategory::FightingStyle,
            src => feat_levels.iter().any(|(own, l)| {
                own == src
                    && f.level <= level
                    && match f.category {
                        FeatCategory::EpicBoon => *l >= 19,
                        FeatCategory::FightingStyle => !styles.is_empty(),
                        _ => true,
                    }
            }),
        };
        let duplicate = feats.iter().any(|p| p.source == pick.source)
            || (!f.repeatable
                && (feats.iter().any(|p| p.feat == f.id)
                    || background.is_some_and(|b| b.feat == f.id)));
        if !source_ok || duplicate {
            continue;
        }
        let mut points = 0u8;
        pick.abilities = std::array::from_fn(|i| {
            let v = pick.abilities[i].min(f.ability_points);
            if v == 0 || !f.abilities.contains(&Ability::ALL[i]) || points + v > f.ability_points {
                return 0;
            }
            points += v;
            v
        });
        pick.list = if f.id == "magic-initiate" {
            match pick.list.as_str() {
                "cleric" | "druid" | "wizard" => pick.list,
                _ => "wizard".into(),
            }
        } else {
            String::new()
        };
        pick.spells = if f.id == "magic-initiate" {
            clean_initiate(&pick.spells, &pick.list)
        } else {
            Vec::new()
        };
        pick.skills.clear();
        feats.push(pick);
    }
    new.feats = feats;

    // Языки: два разных стандартных, Общий известен и так.
    let standard = super::standard_languages();
    let mut languages: Vec<String> = Vec::new();
    for l in std::mem::take(&mut new.languages) {
        if standard.contains(&l) && !languages.contains(&l) && languages.len() < 2 {
            languages.push(l);
        }
    }
    new.languages = languages;

    // «Оружейное мастерство»: только подходящее классу оружие, не больше положенного.
    let asked = std::mem::take(&mut new.masteries);
    let ctx = Ctx::new(&new);
    let picks = usize::from(ctx.mastery_picks());
    let mut masteries: Vec<String> = Vec::new();
    for id in asked {
        let ok = crate::rules::item(&id)
            .and_then(|i| i.weapon.as_ref())
            .is_some_and(|w| ctx.mastery_allowed(w));
        if ok && !masteries.contains(&id) && masteries.len() < picks {
            masteries.push(id);
        }
    }
    new.masteries = masteries;

    // Черта предыстории.
    let mut bf = std::mem::take(&mut new.background_feat);
    match background {
        Some(b) => {
            bf.feat = b.feat.clone();
            bf.source = "background".into();
            bf.abilities = [0; 6];
            bf.skills.clear();
            bf.list = b.feat_list.clone().unwrap_or_default();
            bf.spells = if b.feat == "magic-initiate" {
                clean_initiate(&bf.spells, &bf.list)
            } else {
                Vec::new()
            };
        }
        None => bf = FeatPick::default(),
    }
    new.background_feat = bf;

    // Варианты умений — до заклинаний: «Чудотворец» даёт ещё один заговор.
    crate::options::clean(&mut new);

    // Навыки: без повторов и без навыков предыстории, не больше положенного.
    let ctx = Ctx::new(&new);
    let picks = usize::from(ctx.skill_picks());
    let bg_skills: Vec<Skill> = background.map(|b| b.skills.clone()).unwrap_or_default();
    // Навыки второго класса — тоже из его списка; пустой список — любые.
    let lists = ctx
        .parts
        .iter()
        .filter(|p| p.first || p.class.multiclass.skills > 0);
    let mut allowed: Vec<Skill> = lists
        .clone()
        .flat_map(|p| p.class.skills.from.clone())
        .collect();
    let any = lists.clone().any(|p| p.class.skills.from.is_empty())
        || species
            .and_then(|s| s.skill_choice.as_ref())
            .is_some_and(|c| c.from.is_empty())
        || (ctx.parts.iter()).any(|p| p.subclass.is_some_and(|s| s.skills > 0))
        || ctx.has_feat("skilled");
    if let Some(c) = species.and_then(|s| s.skill_choice.as_ref()) {
        allowed.extend(c.from.iter().copied());
    }
    let mut skills: Vec<Skill> = Vec::new();
    for s in std::mem::take(&mut new.skills) {
        if skills.len() < picks
            && !skills.contains(&s)
            && !bg_skills.contains(&s)
            && (any || allowed.contains(&s))
        {
            skills.push(s);
        }
    }
    new.skills = skills;
    let ctx = Ctx::new(&new);
    let proficient = ctx.proficient_skills();
    let expertise_picks = usize::from(ctx.expertise_picks());
    let mut expertise: Vec<Skill> = Vec::new();
    for s in std::mem::take(&mut new.expertise) {
        if expertise.len() < expertise_picks && proficient.contains(&s) && !expertise.contains(&s) {
            expertise.push(s);
        }
    }
    new.expertise = expertise;

    // Заклинания класса.
    let ctx = Ctx::new(&new);
    let lists: Vec<_> = new
        .classes()
        .map(|c| (c.class.to_owned(), class_list(&ctx, c.class)))
        .collect();
    for (class, (cantrips, spells)) in lists {
        match new.multi.iter_mut().find(|m| m.class == class) {
            Some(m) => (m.cantrips, m.spells) = (cantrips, spells),
            None => (new.cantrips, new.spells) = (cantrips, spells),
        }
    }
    let mut known: Vec<String> = Vec::new();
    for c in new.classes() {
        let (cantrips, spells) = new.class_spells(c.class);
        known.extend(cantrips.iter().chain(spells).cloned());
    }
    let mut granted: Vec<String> = Vec::new();
    for id in &new.granted {
        if granted.len() < MAX_GRANTED
            && !granted.contains(id)
            && !known.contains(id)
            && rules::spell(id).is_some()
            && !crate::own::is(id)
        {
            granted.push(id.clone());
        }
    }
    new.granted = granted;

    // Снаряжение: смена набора заново заполняет инвентарь.
    let kit_ok = |k: Option<u8>, n: usize| k.filter(|k| usize::from(*k) < n);
    new.class_kit = kit_ok(new.class_kit, class.map_or(0, |c| c.equipment.len()));
    new.background_kit = kit_ok(
        new.background_kit,
        background.map_or(0, |b| b.equipment.len()),
    );
    new.kit_picks.retain(|generic, pick| {
        rules::item(pick).is_some_and(|i| i.variant_of.as_deref() == Some(generic.as_str()))
    });
    if new.class_kit != prev.class_kit
        || new.kit_picks != prev.kit_picks
        || new.background_kit != prev.background_kit
        || new.class != prev.class
        || new.background != prev.background
    {
        apply_kits(&mut new);
    }
    new.inventory.truncate(MAX_INVENTORY_ITEMS);
    for it in &mut new.inventory {
        if rules::item(&it.item).is_none() && it.instance.is_none() {
            it.item.clear();
        }
        it.name = cut(&it.name, 60);
        it.qty = it.qty.clamp(1, 9999);
        it.weight = it.weight.map(|w| w.clamp(0.0, 1000.0));
        it.kind = it.kind.as_deref().map(|s| cut(s, 30));
        it.damage = it.damage.as_deref().map(|s| cut(s, 30));
        it.cost = it.cost.as_deref().map(|s| cut(s, 30));
        it.image = it.image.as_deref().map(|s| cut(s, 120));
        it.armor = it.armor.map(|a| a.min(30));
    }
    assign_item_ids(&mut new.inventory);
    new.inventory.retain(|i| !i.name.is_empty());
    new.coins.gp = new.coins.gp.min(9_999_999);
    new.coins.sp = new.coins.sp.min(9_999_999);
    new.coins.cp = new.coins.cp.min(9_999_999);

    // Состояние.
    new.hp.temp = new.hp.temp.min(999);
    let dice = super::hit_dice(&new);
    new.hp.dice_used = new.hp.dice_used.min(dice.first().map_or(0, |d| d.max));
    new.hp.dice_other.retain(|die, used| {
        let own = dice.iter().skip(1).find(|d| d.die.to_string() == *die);
        *used = (*used).min(own.map_or(0, |d| d.max));
        *used > 0
    });
    new.hp.death_successes = new.hp.death_successes.min(3);
    new.hp.death_failures = new.hp.death_failures.min(3);
    let (slots, ..) = super::multi::all_slots(&Ctx::new(&new));
    new.slots_used = std::array::from_fn(|i| new.slots_used[i].min(slots[i]));
    new.xp = new.xp.min(999_999);

    let d = &mut new.details;
    d.alignment = cut(&d.alignment, 40);
    for t in [
        &mut d.appearance,
        &mut d.ideal,
        &mut d.bond,
        &mut d.flaw,
        &mut d.backstory,
        &mut d.notes,
    ] {
        *t = cut(t, MAX_TEXT);
    }
    new
}
