//! Боеприпасы: обычные SRD, магические «+1» и предметы мастера (огненная,
//! серебряная, сигнальная стрела). Герой выбирает, чем стрелять; половину
//! потраченного после боя можно собрать (SRD 5.2.1).

use crate::rules;
use crate::sheet::{DamagePart, InventoryItem, Load, Sheet};
use crate::srd::ItemKind;

/// Магические боеприпасы SRD: каким обычным они служат, выбирают в карточке.
const MAGIC: [&str; 2] = ["magic/ammunition-1-2-or-3", "magic/ammunition-of-slaying"];

/// Обычные боеприпасы SRD.
pub fn plain() -> impl Iterator<Item = &'static crate::srd::Item> {
    rules::srd()
        .items
        .iter()
        .filter(|i| i.kind == ItemKind::Ammo)
}

/// Каким видом боеприпаса стреляет предмет (`arrows`); `None` — не боеприпас.
pub fn kind(it: &InventoryItem) -> Option<&'static str> {
    let made = it.instance.as_ref();
    let id = match made.and_then(|m| m.template.ammo.as_deref()) {
        Some(id) => id,
        None if MAGIC.contains(&it.item.as_str()) => {
            made.and_then(|m| m.base.as_deref()).unwrap_or("arrows")
        }
        None => &it.item,
    };
    plain().find(|i| i.id == id).map(|i| i.id.as_str())
}

/// Каким обычным боеприпасом бывает магический.
pub fn bases(article: &str) -> Vec<&'static crate::srd::Item> {
    if MAGIC.contains(&article) {
        plain().collect()
    } else {
        Vec::new()
    }
}

/// Бонус к атаке и урону от самого боеприпаса.
pub fn plus(it: &InventoryItem) -> i8 {
    if it.item == MAGIC[0] {
        return crate::worn::variant(it)
            .and_then(|v| v.id.strip_prefix("plus-")?.parse().ok())
            .unwrap_or(1);
    }
    crate::worn::made(it).strike
}

pub fn extra(it: &InventoryItem) -> Option<&DamagePart> {
    it.instance.as_ref()?.template.extra.as_ref()
}

pub fn signal(it: &InventoryItem) -> bool {
    it.instance.as_ref().is_some_and(|m| m.template.signal)
}

/// Всё, чем герой может выстрелить из этого оружия: обычные — первыми.
fn rounds<'a>(sheet: &'a Sheet, ammo: &str) -> Vec<&'a InventoryItem> {
    let mut all: Vec<_> = sheet
        .inventory
        .iter()
        .filter(|i| i.qty > 0 && kind(i) == Some(ammo))
        .collect();
    all.sort_by_key(|i| i.item != ammo);
    all
}

/// Чем выстрелит: выбранное, а когда кончилось — обычное, потом любое.
pub fn loaded<'a>(sheet: &'a Sheet, ammo: &str) -> Option<&'a InventoryItem> {
    let all = rounds(sheet, ammo);
    let chosen = sheet.quiver.get(ammo);
    all.iter()
        .find(|i| Some(&i.id) == chosen)
        .or(all.first())
        .copied()
}

/// Список для действия атаки: `damage` — урон оружия без боеприпаса.
pub fn loads(sheet: &Sheet, ammo: &str, damage: &str, damage_type: &str) -> Vec<Load> {
    rounds(sheet, ammo)
        .into_iter()
        .map(|i| {
            let mut text = format!("{damage} {damage_type}");
            if signal(i) {
                text = "свистит, слышно за 600 футов, без урона".into();
            } else {
                let n = plus(i);
                if n != 0 {
                    text = format!("{n:+} к атаке и урону, {text}");
                }
                if let Some(e) = extra(i) {
                    text.push_str(&format!(" и {} {}", e.damage, e.damage_type));
                }
            }
            Load {
                id: i.id.clone(),
                name: i.name.clone(),
                text,
                qty: i.qty,
            }
        })
        .collect()
}

/// Предмет без счёта и id — чтобы складывать одинаковые выстрелы.
pub(crate) fn same(a: &InventoryItem, b: &InventoryItem) -> bool {
    a.item == b.item && a.name == b.name && a.instance == b.instance
}

/// Выстрел: одна штука ушла из сумки и лежит где-то на поле боя.
pub fn shoot(sheet: &mut Sheet, id: &str) -> Option<InventoryItem> {
    let at = sheet
        .inventory
        .iter()
        .position(|i| i.id == id && i.qty > 0)?;
    let mut one = sheet.inventory[at].clone();
    one.qty = 1;
    sheet.inventory[at].qty -= 1;
    if sheet.inventory[at].qty == 0 {
        sheet.inventory.remove(at);
    }
    lay(sheet, one.clone());
    Some(one)
}

fn lay(sheet: &mut Sheet, one: InventoryItem) {
    match sheet.spent.iter_mut().find(|s| same(s, &one)) {
        Some(s) => s.qty = s.qty.saturating_add(one.qty),
        None => sheet.spent.push(one),
    }
}

/// Попадание: особый боеприпас ломается, магический становится обычным.
pub fn struck(sheet: &mut Sheet, one: &InventoryItem) {
    let magic = MAGIC.contains(&one.item.as_str());
    let special = extra(one).is_some() || plus(one) != 0;
    if !magic && !special {
        return;
    }
    if let Some(at) = sheet.spent.iter().position(|s| same(s, one)) {
        sheet.spent[at].qty -= 1;
        if sheet.spent[at].qty == 0 {
            sheet.spent.remove(at);
        }
    }
    if magic && let Some(item) = kind(one).and_then(rules::item) {
        lay(
            sheet,
            InventoryItem {
                id: String::new(),
                item: item.id.clone(),
                name: item.name.clone(),
                instance: None,
                kind: None,
                weight: None,
                cost: None,
                ..one.clone()
            },
        );
    }
}

/// Сколько потрачено и сколько из этого можно собрать.
pub fn spent(sheet: &Sheet) -> (u16, u16) {
    let mut all = 0_u16;
    let mut back = 0_u16;
    for ammo in plain() {
        let n = sheet
            .spent
            .iter()
            .filter(|s| kind(s) == Some(&ammo.id))
            .fold(0_u16, |n, s| n.saturating_add(s.qty));
        all += n;
        back += n / 2;
    }
    (all, back)
}

/// Собрать половину потраченного каждого вида: особое — первым, оно ценнее.
pub fn gather(sheet: &mut Sheet) -> Vec<InventoryItem> {
    let spent = std::mem::take(&mut sheet.spent);
    let mut out = Vec::new();
    for ammo in plain() {
        let mut lot: Vec<_> = spent
            .iter()
            .filter(|s| kind(s) == Some(&ammo.id))
            .cloned()
            .collect();
        lot.sort_by_key(|s| s.item == ammo.id);
        let total: u16 = lot.iter().map(|s| s.qty).sum();
        // Сначала половина каждой стопки, потом — что осталось до половины всех.
        let mut left = total / 2;
        let mut take: Vec<u16> = lot.iter().map(|s| s.qty / 2).collect();
        left -= take.iter().sum::<u16>();
        for (n, s) in take.iter_mut().zip(&lot) {
            if left > 0 && s.qty % 2 == 1 {
                *n += 1;
                left -= 1;
            }
        }
        for (mut s, n) in lot.into_iter().zip(take) {
            if n > 0 {
                s.qty = n;
                out.push(s);
            }
        }
    }
    out
}

/// Вернуть в ту же стопку, из которой стреляли; нет такой — отдать обратно.
pub fn put_back(sheet: &mut Sheet, it: InventoryItem) -> Option<InventoryItem> {
    let stack = sheet
        .inventory
        .iter_mut()
        .find(|x| same(x, &it) && x.image == it.image && x.qty.checked_add(it.qty).is_some());
    let Some(stack) = stack else { return Some(it) };
    stack.qty += it.qty;
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hero::derive;

    fn arrow(id: &str, qty: u16, template: serde_json::Value) -> InventoryItem {
        let mut t = serde_json::json!({ "kind": "Боеприпасы", "ammo": "arrows" });
        for (k, v) in template.as_object().unwrap() {
            t[k] = v.clone();
        }
        serde_json::from_value(serde_json::json!({
            "id": id, "item": format!("world/{id}"), "name": id, "qty": qty,
            "instance": { "template": t, "description": "", "charges": 0, "attuned": false },
        }))
        .unwrap()
    }

    fn plain_arrows(qty: u16) -> InventoryItem {
        serde_json::from_value(serde_json::json!({
            "id": "p", "item": "arrows", "name": "Стрелы", "qty": qty,
        }))
        .unwrap()
    }

    fn archer(ammo: Vec<InventoryItem>) -> Sheet {
        let mut bag = ammo;
        bag.push(
            serde_json::from_value(serde_json::json!({
                "id": "b", "item": "longbow", "name": "Длинный лук", "qty": 1, "equipped": true,
            }))
            .unwrap(),
        );
        Sheet {
            class: "fighter".into(),
            base: [10, 16, 10, 10, 10, 10],
            inventory: bag,
            ..Sheet::default()
        }
    }

    fn fire() -> serde_json::Value {
        serde_json::json!({ "extra": { "damage": "1d6", "damageType": "огонь" } })
    }

    #[test]
    fn a_chosen_arrow_changes_the_bow() {
        let mut s = archer(vec![plain_arrows(20), arrow("f", 3, fire())]);
        let bow = |s: &Sheet| derive(s).attacks[0].clone();
        let a = bow(&s);
        assert_eq!((a.shots, a.loads.len()), (Some(20), 2), "обычные — первыми");
        assert!(a.extra.is_empty());
        s.quiver.insert("arrows".into(), "f".into());
        let a = bow(&s);
        assert_eq!(a.load.as_deref(), Some("f"));
        assert_eq!((a.shots, a.extra[0].damage.as_str()), (Some(3), "1d6"));
        // Огненные кончились — снова обычные.
        s.inventory.retain(|i| i.id != "f");
        assert_eq!(bow(&s).shots, Some(20));
    }

    #[test]
    fn a_plus_two_arrow_adds_to_attack_and_damage() {
        let plus = serde_json::json!({ "props": [{ "prop": "strike", "value": "2" }] });
        let plain = derive(&archer(vec![plain_arrows(1)])).attacks[0].clone();
        let a = derive(&archer(vec![arrow("x", 1, plus)])).attacks[0].clone();
        assert_eq!(a.to_hit, plain.to_hit + 2);
        assert_eq!(
            (plain.damage.as_str(), a.damage.as_str()),
            ("1d8+3", "1d8+5")
        );
    }

    /// Собирается половина; особая стрела после попадания пропадает, а
    /// магическая становится обычной (SRD 5.2.1).
    #[test]
    fn half_of_the_arrows_come_back() {
        let mut magic = arrow("m", 2, serde_json::json!({ "ammo": null }));
        magic.item = "magic/ammunition-1-2-or-3".into();
        let mut s = archer(vec![plain_arrows(20), arrow("f", 4, fire()), magic]);
        for _ in 0..5 {
            shoot(&mut s, "p");
        }
        for hit in [true, false, false] {
            let one = shoot(&mut s, "f").unwrap();
            if hit {
                struck(&mut s, &one);
            }
        }
        let one = shoot(&mut s, "m").unwrap();
        struck(&mut s, &one);
        // Лежат: 5 обычных и 1 бывшая магическая, 2 огненные.
        assert_eq!(spent(&s), (8, 4));
        let back: Vec<_> = gather(&mut s)
            .into_iter()
            .map(|i| (i.item, i.qty))
            .collect();
        assert_eq!(back, [("world/f".into(), 1), ("arrows".to_owned(), 3)]);
        assert_eq!(spent(&s), (0, 0));
    }

    /// Собранное ложится в прежнюю стопку, даже если она из стартового набора.
    #[test]
    fn arrows_return_to_their_stack() {
        let mut kit = plain_arrows(18);
        kit.id = "i5".into();
        let mut s = archer(vec![kit]);
        let mut one = plain_arrows(1);
        one.id = "new".into();
        assert!(put_back(&mut s, one).is_none());
        assert_eq!(
            (s.inventory.len(), s.inventory[0].qty),
            (2, 19),
            "лук и стрелы"
        );
        let other = arrow("f", 1, fire());
        assert!(put_back(&mut s, other).is_some());
    }
}
