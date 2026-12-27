//! Изменения инвентаря под замком стола. Клиент передаёт id и намерение.

use crate::hero::{MAX_INVENTORY_ITEMS, derive};
use crate::inventory::{ItemInstance, ItemTemplate};
use crate::rules;
use crate::sheet::InventoryItem;
use rustforge_core::dice::Formula;
use rustforge_protocol::combat::RollEffect;

use crate::actions::InventoryAction;
use crate::srd::ItemKind;
use rustforge_protocol::{Audience, ChatBody, ChatEntry, MASTER_ID, ServerMsg};

use super::progress::ProgressWorld;
use super::*;

const MAX_QUANTITY: u16 = 9999;
const MAX_ITEM_DESCRIPTION: usize = 50_000;
/// Сколько свойств помещается в один предмет мастера.
const MAX_PROPS: usize = 12;
type R = Result<(), String>;

impl Ctx<'_> {
    pub(crate) fn inventory_act(&self, actor: &str, id: &str, action: InventoryAction) -> R {
        if let InventoryAction::Ground { item, quantity } = &action {
            return self.drop_to_ground(actor, id, item, *quantity);
        }
        // Предмет в бою тратит ресурс хода героя (зелье — бонусное действие).
        if let InventoryAction::Use { item, .. } = &action {
            let paid = {
                let inner = self.lock();
                let i = inner.editable(actor, id)?;
                let hero = inner.hero(i);
                let cost = hero
                    .sheet
                    .inventory
                    .iter()
                    .find(|it| &it.id == item)
                    .and_then(|it| {
                        Some(crate::casting::item_cost(
                            &it.instance.as_ref()?.template,
                            &it.item,
                        ))
                    })
                    .unwrap_or(crate::casting::ACTION);
                let token = inner
                    .combat
                    .as_ref()
                    .and_then(|c| {
                        c.order.iter().find(|x| {
                            inner
                                .token(&x.token)
                                .is_some_and(|t| t.character.as_deref() == Some(id))
                        })
                    })
                    .map(|x| x.token.clone());
                token.map(|t| (t, cost))
            };
            if let Some((token, cost)) = paid {
                return self.with_cost(actor, Some(&token), cost, || {
                    self.use_item(actor, id, action)
                });
            }
        }
        self.use_item(actor, id, action)
    }

    fn use_item(&self, actor: &str, id: &str, action: InventoryAction) -> R {
        let mut inner = self.lock();
        let mut hero = inner.hero(inner.editable(actor, id)?);
        let mut recipient = None;
        let mut body = None;
        let bag = &mut hero.system.sheet.inventory;
        match action {
            InventoryAction::Add { article, quantity } => {
                if actor != MASTER_ID {
                    return Err(
                        "Предметы из каталога выдаёт мастер, магазины, сундуки и крафт.".into(),
                    );
                }
                inner.grant_article(actor, &article, quantity, bag)?;
            }
            InventoryAction::AddCustom {
                name,
                weight,
                cost,
                damage,
                armor,
            } => {
                if actor != MASTER_ID {
                    return Err("Свои предметы создаёт мастер.".into());
                }
                let name = clean(&name, 60);
                if name.is_empty() || !weight.is_finite() || !(0.0..=1000.0).contains(&weight) {
                    return Err("Укажите название и допустимый вес предмета.".into());
                }
                let damage = formula(damage)?;
                let armor = armor.filter(|n| (1..=30).contains(n));
                let kind = if armor.is_some() {
                    Some("доспех".into())
                } else if damage.is_some() {
                    Some("оружие".into())
                } else {
                    None
                };
                add_to_bag(
                    bag,
                    InventoryItem {
                        weight: Some(weight),
                        kind,
                        damage,
                        armor,
                        cost: optional_text(Some(cost), 30),
                        ..fresh_item(String::new(), name)
                    },
                )?;
            }
            InventoryAction::Drop { item, quantity } => {
                take(bag, &item, quantity)?;
            }
            InventoryAction::Ground { .. } => {
                return Err("Предмет кладётся на землю отдельно.".into());
            }
            InventoryAction::DraftQuantity { item, quantity } => {
                if actor != MASTER_ID {
                    return Err("Игрок может выбрать готовый стартовый набор.".into());
                }
                check_quantity(quantity)?;
                let slot = get_mut(bag, &item)?;
                if !hero.system.draft || slot.instance.is_some() || !slot.id.starts_with('i') {
                    return Err(
                        "Количество вручную меняется у снаряжения стартового набора.".into(),
                    );
                }
                slot.qty = quantity;
            }
            InventoryAction::Transfer { item, quantity, to } => {
                if id == to {
                    return Err("Выберите другого героя.".into());
                }
                let mut other = inner.hero_by_id(&to).ok_or("Получатель не найден.")?;
                if actor != MASTER_ID && (hero.system.draft || other.draft) {
                    return Err("Передавать вещи могут готовые герои.".into());
                }
                let mut given = take(bag, &item, quantity)?;
                given.id = new_id();
                given.equipped = false;
                if let Some(instance) = &mut given.instance {
                    instance.attuned = false;
                }
                add_to_bag(&mut other.sheet.inventory, given)?;
                recipient = Some(other);
            }
            InventoryAction::Equip { item, equipped } => {
                let slot = get_mut(bag, &item)?;
                let can_equip = rules::item(&slot.item)
                    .is_some_and(|i| matches!(i.kind, ItemKind::Armor | ItemKind::Weapon))
                    || slot.damage.is_some()
                    || slot.armor.is_some()
                    || slot.instance.is_some();
                if equipped && !can_equip {
                    return Err("Этот предмет нельзя надеть или взять как оружие.".into());
                }
                // Из старой стопки надевается одна вещь, остальные — в сумке.
                let rest = (equipped && slot.qty > 1 && !stacks(slot)).then(|| {
                    let mut rest = slot.clone();
                    rest.qty -= 1;
                    rest.id = new_id();
                    slot.qty = 1;
                    rest
                });
                slot.equipped = equipped;
                if equipped {
                    // У оружия, выданного раньше, вид ещё не выбран.
                    if let Some(instance) = &mut slot.instance
                        && instance.base.is_none()
                    {
                        instance.base = crate::arms::default_base(&slot.item);
                    }
                    free_hands(bag, &item);
                }
                if let Some(rest) = rest {
                    add_to_bag(bag, rest)?;
                }
            }
            InventoryAction::Attune { item, attuned } => {
                let count = bag
                    .iter()
                    .filter(|i| i.instance.as_ref().is_some_and(|i| i.attuned))
                    .count();
                let slot = get_mut(bag, &item)?;
                let instance = instance(slot)?;
                if !instance.template.attunement {
                    return Err("Этот предмет не требует настройки.".into());
                }
                if attuned && !instance.attuned && count >= 3 {
                    return Err("Герой уже настроен на три предмета.".into());
                }
                instance.attuned = attuned;
            }
            InventoryAction::WeaponBase { item, base } => {
                let slot = get_mut(bag, &item)?;
                let all = crate::arms::all_bases(&slot.item);
                if all.is_empty() {
                    return Err("У этого предмета нет выбора.".into());
                }
                // Вид доспеха меняет КЗ, поэтому его решает мастер.
                if actor != MASTER_ID && all.iter().any(|i| i.armor.is_some()) {
                    return Err("Вид доспеха выбирает мастер.".into());
                }
                if !all.iter().any(|i| i.id == base) {
                    return Err("Этот предмет не может быть таким.".into());
                }
                instance(slot)?.base = Some(base);
                if slot.equipped {
                    free_hands(bag, &item);
                }
            }
            InventoryAction::Variant { item, variant } => {
                if actor != MASTER_ID {
                    return Err("Разновидность предмета выбирает мастер.".into());
                }
                let slot = get_mut(bag, &item)?;
                let chosen = crate::worn::variants(&slot.item)
                    .iter()
                    .find(|v| v.id == variant)
                    .ok_or("У этого предмета нет такой разновидности.")?;
                // Из пачки меняется один предмет.
                let mut one = slot.clone();
                if !stacks(&one) {
                    one.qty = one.qty.min(1);
                }
                instance(&mut one)?.variant = Some(chosen.id.clone());
                one.name = chosen.name.clone();
                if slot.qty > one.qty {
                    slot.qty -= one.qty;
                    one.id = new_id();
                    one.equipped = false;
                    add_to_bag(bag, one)?;
                } else {
                    *slot = one;
                }
            }
            InventoryAction::Load { item } => {
                let it = get_mut(bag, &item)?;
                let kind = crate::ammo::kind(it).ok_or("Это не боеприпас.")?;
                hero.system.sheet.quiver.insert(kind.into(), item);
            }
            InventoryAction::Gather => {
                if inner.hero_in_combat(id) {
                    return Err("Собрать стрелы можно после боя.".into());
                }
                let (text, _) = collect(&mut hero.system.sheet)?;
                body = Some(ChatBody::Text { text });
            }
            InventoryAction::Image { item, asset } => {
                if let Some(asset) = &asset
                    && inner.store.asset_path(asset).is_none()
                {
                    return Err("Картинка не найдена в этом мире.".into());
                }
                get_mut(bag, &item)?.image = asset;
            }
            InventoryAction::Unpack { item } => {
                let kit = bag
                    .iter()
                    .find(|i| i.id == item)
                    .ok_or("Такого предмета нет.")?;
                let contents = rules::item(&kit.item)
                    .filter(|i| !i.contents.is_empty())
                    .ok_or("Это не набор снаряжения.")?
                    .contents
                    .clone();
                take(bag, &item, 1)?;
                for c in &contents {
                    inner.grant_article(MASTER_ID, &format!("item/{}", c.item), c.qty, bag)?;
                }
            }
            InventoryAction::ScrollSpell { item, spell } => {
                if actor != MASTER_ID {
                    return Err("Заклинание в свиток вписывает мастер.".into());
                }
                let sp = rules::spell(&spell).ok_or("Нет такого заклинания.")?;
                let slot = get_mut(bag, &item)?;
                if slot.item != crate::inventory::SPELL_SCROLL {
                    return Err("Это не свиток заклинания.".into());
                }
                // Из пачки свитков вписывается один.
                let mut one = slot.clone();
                one.qty = 1;
                instance(&mut one)?.spell = Some(sp.id.clone());
                one.name = format!("Свиток заклинания «{}»", sp.name);
                if slot.qty > 1 {
                    slot.qty -= 1;
                    one.id = new_id();
                    add_to_bag(bag, one)?;
                } else {
                    *slot = one;
                }
            }
            InventoryAction::Recharge { item } => {
                if actor != MASTER_ID {
                    return Err("Заряды восстанавливает мастер.".into());
                }
                let instance = instance(get_mut(bag, &item)?)?;
                instance.charges = instance.template.max_charges;
            }
            InventoryAction::Use {
                item,
                spell,
                charges,
            } => {
                if hero.system.draft {
                    return Err("Сначала закончите создание героя.".into());
                }
                let slot = get_mut(bag, &item)?;
                let item_name = slot.name.clone();
                let scroll = slot.item == crate::inventory::SPELL_SCROLL;
                let instance = instance(slot)?;
                let template = &instance.template;
                if template.attunement && !instance.attuned {
                    return Err("Сначала настройтесь на предмет.".into());
                }
                if !(template.consumable || template.max_charges > 0 || template.formula.is_some())
                {
                    return Err("У этого предмета нет действия.".into());
                }
                if template.max_charges > 0 {
                    if charges == 0 || charges > instance.charges {
                        return Err("Недостаточно зарядов.".into());
                    }
                    instance.charges -= charges;
                }
                // Заклинание вписано в свиток; выбор клиента не учитывается.
                let _ = spell;
                let (label, description, formula, effect) = if scroll {
                    let sp = instance
                        .spell
                        .as_deref()
                        .and_then(rules::spell)
                        .ok_or("Мастер ещё не вписал заклинание в свиток.")?;
                    let text = if sp.text.is_empty() {
                        &sp.summary
                    } else {
                        &sp.text
                    };
                    let effect = sp.damage.as_ref().and_then(|_| {
                        if sp.summary.contains("восстанавлива") {
                            Some(RollEffect::Healing)
                        } else if text.to_lowercase().contains("урон") {
                            Some(RollEffect::Damage)
                        } else {
                            None
                        }
                    });
                    (
                        format!("{item_name} «{}»", sp.name),
                        text.as_str(),
                        sp.damage.as_deref(),
                        effect,
                    )
                } else {
                    (
                        item_name,
                        instance.description.as_str(),
                        template.formula.as_deref(),
                        template.effect,
                    )
                };
                body = Some(if let Some(formula) = formula {
                    ChatBody::Roll {
                        label: Some(clean(&label, 80)),
                        roll: Formula::parse(formula)?.roll(&mut inner.rng),
                        effect,
                    }
                } else {
                    ChatBody::Text {
                        text: format!(
                            "{} использует «{label}». {}",
                            hero.system.sheet.name,
                            clean(&rustforge_wiki::plain_text(description), 1500)
                        ),
                    }
                });
                if template.consumable {
                    take(bag, &item, 1)?;
                }
            }
        }

        let entry = body.map(|body| ChatEntry {
            id: inner.next_chat,
            at: now_ms(),
            author: inner.author(actor),
            audience: Audience::Public,
            // Бросок предмета — результат действия: применить его может и
            // тот, кто использовал предмет.
            buttons: super::battle::card_buttons(&body)
                .into_iter()
                .map(|b| rustforge_protocol::CardButton {
                    who: rustforge_protocol::ButtonWho::Author,
                    ..b
                })
                .collect(),
            body,
            said: false,
        });
        let mut changed = vec![hero];
        changed.extend(recipient);
        for hero in &mut changed {
            hero.derived = derive(&hero.sheet);
        }
        save_heroes(&inner.store, &changed, entry.as_ref()).map_err(|e| {
            tracing::error!("не удалось сохранить инвентарь: {e:#}");
            "Не удалось сохранить инвентарь.".to_owned()
        })?;
        for c in changed {
            let index = inner.hero_index(&c.id).expect("герой под замком");
            inner.set_hero(index, c.clone());
            self.send(Outbound::to(
                character_vis(&c),
                ServerMsg::CharacterUpsert {
                    character: Box::new(hero_record(&c)),
                },
            ));
        }
        if let Some(entry) = entry {
            inner.remember_chat(&entry);
            self.send(Outbound::Chat(entry));
        }
        Ok(())
    }
}

/// Собрать выпущенные боеприпасы героя: запись для летописи и сколько вернулось.
pub(crate) fn collect(sheet: &mut crate::sheet::Sheet) -> Result<(String, u16), String> {
    let (all, back) = crate::ammo::spent(sheet);
    if all == 0 {
        return Err("Собирать нечего: герой не стрелял.".into());
    }
    for it in crate::ammo::gather(sheet) {
        if let Some(mut it) = crate::ammo::put_back(sheet, it) {
            it.id = new_id();
            add_to_bag(&mut sheet.inventory, it)?;
        }
    }
    let text = format!(
        "{} собирает боеприпасы: {back} из {all}.",
        sheet.name.as_str()
    );
    Ok((text, back))
}

pub(crate) trait InventoryWorld {
    fn grant_article(
        &mut self,
        actor: &str,
        article: &str,
        quantity: u16,
        bag: &mut Vec<InventoryItem>,
    ) -> R;
    fn item_from_article(&self, actor: &str, id: &str) -> Result<InventoryItem, String>;
    fn clean_template(&self, item: &mut ItemTemplate) -> R;
    fn clean_imported_items(&self, items: &mut [InventoryItem]);
}

impl InventoryWorld for World {
    fn grant_article(
        &mut self,
        actor: &str,
        article: &str,
        quantity: u16,
        bag: &mut Vec<InventoryItem>,
    ) -> R {
        check_quantity(quantity)?;
        let mut item = self.item_from_article(actor, article)?;
        if let Some(instance) = &item.instance
            && (instance.template.max_charges > 0 || instance.template.attunement)
        {
            check_slots(bag, usize::from(quantity))?;
            for _ in 0..quantity {
                let mut entry = item.clone();
                let instance = entry.instance.as_mut().expect("checked instance");
                if let Some(formula) = &instance.template.initial_charges {
                    instance.charges = Formula::parse(formula)?
                        .roll(&mut self.rng)
                        .total
                        .clamp(0, i32::from(instance.template.max_charges))
                        as u16;
                }
                entry.id = new_id();
                bag.push(entry);
            }
        } else if stacks(&item) {
            item.qty = quantity;
            add_to_bag(bag, item)?;
        } else {
            check_slots(bag, usize::from(quantity))?;
            for _ in 0..quantity {
                let mut entry = item.clone();
                entry.id = new_id();
                add_to_bag(bag, entry)?;
            }
        }
        Ok(())
    }

    fn item_from_article(&self, actor: &str, id: &str) -> Result<InventoryItem, String> {
        let article = self
            .wiki
            .get(id)
            .filter(|a| actor == MASTER_ID || a.meta.visible)
            .ok_or("Такого предмета нет в справочнике.")?;
        if let Some(id) = id.strip_prefix("item/")
            && let Some(item) = rules::item(id)
        {
            return Ok(fresh_item(id.to_owned(), item.name.clone()));
        }
        let template =
            crate::articles::item_of(&article.usage).ok_or("Эта статья не описывает предмет.")?;
        // Пока мастер не выбрал разновидность — первая, самая простая.
        let variant = crate::worn::variants(id).first();
        Ok(InventoryItem {
            weight: Some(f32::from(template.weight_tenths) / 10.0),
            kind: Some(template.kind.clone()),
            damage: template.damage.clone(),
            armor: template.armor,
            cost: optional_text(Some(template.cost.clone()), 30),
            image: template.image.clone(),
            instance: Some(ItemInstance {
                charges: template.max_charges,
                attuned: false,
                spell: None,
                base: crate::arms::default_base(id),
                variant: variant.map(|v| v.id.clone()),
                description: clean(&article.body, MAX_ITEM_DESCRIPTION),
                template,
            }),
            ..fresh_item(
                id.to_owned(),
                variant.map_or_else(|| article.meta.title.clone(), |v| v.name.clone()),
            )
        })
    }

    fn clean_template(&self, item: &mut ItemTemplate) -> R {
        item.kind = clean(&item.kind, 30);
        item.rarity = clean(&item.rarity, 30);
        item.cost = clean(&item.cost, 30);
        item.max_charges = item.max_charges.min(999);
        item.weight_tenths = item.weight_tenths.min(10_000);
        item.armor = item.armor.filter(|n| (1..=30).contains(n));
        item.damage = formula(item.damage.take())?;
        item.base = item
            .base
            .take()
            .filter(|id| rules::item(id).is_some_and(|i| i.weapon.is_some() || i.armor.is_some()));
        item.ammo = item
            .ammo
            .take()
            .filter(|id| crate::ammo::plain().any(|i| i.id == *id));
        item.signal &= item.ammo.is_some();
        item.props.retain(|p| crate::worn::prop_gift(p).is_some());
        item.props.truncate(MAX_PROPS);
        if let Some(e) = &mut item.extra {
            Formula::parse(&e.damage)?;
            e.damage_type = clean(&e.damage_type, 30);
        }
        item.formula = formula(item.formula.take())?;
        item.initial_charges = formula(item.initial_charges.take())?;
        if item.formula.is_none() {
            item.effect = None;
        }
        if let Some(image) = &item.image
            && self.store.asset_path(image).is_none()
        {
            return Err("Картинка предмета не найдена.".into());
        }
        Ok(())
    }

    fn clean_imported_items(&self, items: &mut [InventoryItem]) {
        let mut attuned = 0;
        for item in items {
            if item
                .image
                .as_ref()
                .is_some_and(|image| self.store.asset_path(image).is_none())
            {
                item.image = None;
            }
            if let Some(instance) = &mut item.instance {
                if instance
                    .template
                    .image
                    .as_ref()
                    .is_some_and(|image| self.store.asset_path(image).is_none())
                {
                    instance.template.image = None;
                }
                if self.clean_template(&mut instance.template).is_err() {
                    item.instance = None;
                    item.item.clear();
                    continue;
                }
                instance.description = clean(&instance.description, MAX_ITEM_DESCRIPTION);
                instance.charges = instance.charges.min(instance.template.max_charges);
                if instance.template.max_charges > 0 || instance.template.attunement {
                    item.qty = 1;
                }
                instance.attuned &= instance.template.attunement && attuned < 3;
                attuned += usize::from(instance.attuned);
            }
        }
    }
}

/// Только что надетый предмет вытесняет лишнее: второй доспех и то, что
/// не помещается в две руки (снимается то, что надето раньше всего).
fn free_hands(bag: &mut [InventoryItem], put_on: &str) {
    use crate::hero::{hands, is_body_armor};
    let Some(new) = bag.iter().find(|i| i.id == put_on).cloned() else {
        return;
    };
    if is_body_armor(&new) {
        for it in bag.iter_mut() {
            if it.id != put_on && it.equipped && is_body_armor(it) {
                it.equipped = false;
            }
        }
    }
    // Одна обувь, один плащ, одни перчатки; колец — два (SRD 5.2.1).
    if let Some((slot, room)) = crate::hero::place(&new) {
        let same = |i: &InventoryItem| {
            i.id != put_on && i.equipped && crate::hero::place(i).is_some_and(|(s, _)| s == slot)
        };
        let mut extra = (bag.iter().filter(|i| same(i)).count() + 1).saturating_sub(room);
        for it in bag.iter_mut() {
            if extra > 0 && same(it) {
                it.equipped = false;
                extra -= 1;
            }
        }
    }
    let need = hands(&new);
    if need == 0 {
        return;
    }
    let mut used: u8 = bag
        .iter()
        .filter(|i| i.equipped && i.id != put_on)
        .map(hands)
        .sum();
    for it in bag.iter_mut() {
        if used + need <= 2 {
            break;
        }
        if it.id != put_on && it.equipped && hands(it) > 0 {
            used -= hands(it);
            it.equipped = false;
        }
    }
}

/// Складывается ли предмет в стопку: оружие, доспехи и всё, что надевают, —
/// нет; боеприпасы, зелья и расходное снаряжение — да.
pub(crate) fn stacks(it: &InventoryItem) -> bool {
    if let Some(i) = rules::item(&it.item) {
        return !matches!(i.kind, ItemKind::Weapon | ItemKind::Armor);
    }
    match crate::worn::slot(&it.item) {
        Some(slot) => slot.is_empty(),
        None => {
            let made = it.instance.as_ref().map(|m| &m.template);
            it.damage.is_none()
                && it.armor.is_none()
                && made.is_none_or(|t| t.damage.is_none() && t.armor.is_none())
                && crate::hero::place(it).is_none()
        }
    }
}

fn fresh_item(item: String, name: String) -> InventoryItem {
    InventoryItem {
        id: new_id(),
        item,
        name,
        qty: 1,
        equipped: false,
        weight: None,
        kind: None,
        damage: None,
        armor: None,
        cost: None,
        image: None,
        instance: None,
    }
}

fn instance(item: &mut InventoryItem) -> Result<&mut ItemInstance, String> {
    item.instance
        .as_mut()
        .ok_or_else(|| "У этого предмета нет особых свойств.".into())
}

fn get_mut<'a>(bag: &'a mut [InventoryItem], id: &str) -> Result<&'a mut InventoryItem, String> {
    bag.iter_mut()
        .find(|i| i.id == id)
        .ok_or_else(|| "Предмета уже нет в инвентаре.".into())
}

pub(crate) fn take(
    bag: &mut Vec<InventoryItem>,
    id: &str,
    qty: u16,
) -> Result<InventoryItem, String> {
    check_quantity(qty)?;
    let pos = bag
        .iter()
        .position(|i| i.id == id)
        .ok_or("Предмета уже нет в инвентаре.")?;
    let slot = &mut bag[pos];
    if slot.qty < qty {
        return Err("Столько предметов нет в инвентаре.".into());
    }
    if slot.qty == qty {
        return Ok(bag.remove(pos));
    }
    slot.qty -= qty;
    let mut taken = slot.clone();
    taken.id = new_id();
    taken.qty = qty;
    Ok(taken)
}

pub(crate) fn add_to_bag(bag: &mut Vec<InventoryItem>, item: InventoryItem) -> R {
    if !item.item.is_empty()
        && stacks(&item)
        && item
            .instance
            .as_ref()
            .is_none_or(|i| i.template.max_charges == 0 && !i.template.attunement)
        && let Some(same) = bag.iter_mut().find(|i| {
            !i.id.starts_with('i')
                && i.item == item.item
                && i.instance == item.instance
                && i.image == item.image
                && !i.equipped
                && !item.equipped
        })
    {
        let qty = same.qty.saturating_add(item.qty);
        check_quantity(qty)?;
        same.qty = qty;
    } else {
        check_slots(bag, 1)?;
        let mut item = item;
        if bag.iter().any(|existing| existing.id == item.id) {
            item.id = new_id();
        }
        bag.push(item);
    }
    Ok(())
}

fn check_slots(bag: &[InventoryItem], add: usize) -> R {
    if bag.len() + add > MAX_INVENTORY_ITEMS {
        return Err("В инвентаре нет свободного места.".into());
    }
    Ok(())
}

fn check_quantity(quantity: u16) -> R {
    if !(1..=MAX_QUANTITY).contains(&quantity) {
        return Err("Укажите количество от 1 до 9999.".into());
    }
    Ok(())
}

fn clean(value: &str, max: usize) -> String {
    value.trim().chars().take(max).collect()
}

fn optional_text(value: Option<String>, max: usize) -> Option<String> {
    value
        .map(|text| clean(&text, max))
        .filter(|text| !text.is_empty())
}

fn formula(value: Option<String>) -> Result<Option<String>, String> {
    let value = optional_text(value, 60);
    if let Some(value) = &value {
        Formula::parse(value)?;
    }
    Ok(value)
}
