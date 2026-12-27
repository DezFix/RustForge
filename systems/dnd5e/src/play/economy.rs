//! Покупка, продажа, добыча и крафт пересчитываются под замком стола.

use std::collections::HashSet;

use crate::hero::derive;
use crate::rules;
use crate::{
    sheet::Character,
    sheet::{Coins, InventoryItem},
    srd::ItemKind,
};
use rustforge_core::dice::Formula;
use rustforge_protocol::{Audience, ChatBody, ChatEntry, MASTER_ID, SceneObject, ServerMsg, Token};

use super::inventory::{add_to_bag, take};
use super::*;
use crate::actions::EconomyAction;
use crate::economy::{Chest, Offer, Recipe, RecipeDraft, Shop, Stock};
use crate::msg::Dnd5eEvent;

pub(crate) const META_ECONOMY: &str = "economy_active";
/// Кнопка просьбы о долгой работе: `craft:герой:рецепт`.
pub(super) const CRAFT: &str = "craft:";
const MAX_STOCK: u16 = 9999;
const MAX_LINES: usize = 80;
const MAX_RESOLD: usize = 80;
const MAX_PRICE: u32 = 99_999_900;
const MAX_COPPER: u64 = 999_999_999;
type R<T = ()> = Result<T, String>;

impl Ctx<'_> {
    pub(crate) fn economy_act(&self, actor: &str, action: EconomyAction) -> R {
        use EconomyAction::*;
        match action {
            SetEconomy { enabled } => self.set_economy(actor, enabled),
            Buy {
                token,
                hero,
                article,
                quantity,
            } => self.trade(actor, &token, &hero, &article, false, quantity.unwrap_or(1)),
            Sell { token, hero, item } => self.trade(actor, &token, &hero, &item, true, 1),
            OpenChest { chest } => self.open_chest(actor, &chest),
            Loot {
                chest,
                hero,
                article,
            } => self.loot(actor, &chest, &hero, &article),
            Craft { hero, recipe } => self.craft(actor, &hero, &recipe),
            AskCraft { hero, recipe } => self.ask_craft(actor, &hero, &recipe),
            _ if actor != MASTER_ID => Err("Это может только мастер.".into()),
            SetShopRules {
                token,
                buys_all,
                remote,
                announce,
            } => self.edit_shop(&token, |_, shop| {
                shop.buys_all = buys_all;
                shop.remote = remote;
                shop.announce = announce;
                Ok(())
            }),
            SetShop { token, enabled } => {
                let mut inner = self.lock();
                let (si, ti) = inner.find_token(&token).ok_or("Такого токена нет.")?;
                let mut token = inner.scenes[si].tokens[ti].clone();
                if enabled {
                    if token.character.is_some() || token.owner.is_some() {
                        return Err("Для магазина выберите токен мастера без героя.".into());
                    }
                    // Торговец из заготовки открывается со своими товарами.
                    merchant_shop(&inner, &mut token);
                    if shop_of(&token).is_none() {
                        set_shop(&mut token, Some(&Shop::default()));
                    }
                } else {
                    set_shop(&mut token, None);
                }
                self.save_shop(&mut inner, si, ti, token, None)
            }
            SetOffer {
                token,
                article,
                quantity,
                price,
                payout,
            } => {
                if quantity > MAX_STOCK || price > MAX_PRICE || payout.is_some_and(|p| p > price) {
                    return Err(
                        "Проверьте запас и цены. Цена выкупа не должна превышать цену продажи."
                            .into(),
                    );
                }
                self.edit_shop(&token, |inner, shop| {
                    let stock = inner.stock(&article, quantity)?;
                    if let Some(offer) = shop.offers.iter_mut().find(|o| o.stock.article == article)
                    {
                        if usize::from(quantity) + used_count(offer) > usize::from(MAX_STOCK) {
                            return Err("Уменьшите запас с учётом выкупленных предметов.".into());
                        }
                        offer.stock = stock;
                        offer.unpriced = offer.unpriced && price == 0;
                        offer.price = price;
                        offer.payout = payout;
                    } else {
                        check_lines(shop.offers.len())?;
                        shop.offers.push(Offer {
                            stock,
                            price,
                            payout,
                            used: Vec::new(),
                            unpriced: false,
                        });
                    }
                    Ok(())
                })
            }
            RemoveOffer { token, article } => self.edit_shop(&token, |_, shop| {
                shop.offers.retain(|offer| offer.stock.article != article);
                Ok(())
            }),
            CreateChest { id, scene, x, y } => self.create_chest(id, &scene, x, y),
            SetChest {
                chest,
                name,
                locked,
                hidden,
            } => {
                let name = title(&name)?;
                self.edit_chest(&chest, |_, data| {
                    data.name = name;
                    data.locked = locked;
                    data.hidden = hidden;
                    if locked || hidden {
                        data.opened = false;
                    }
                    Ok(())
                })
            }
            SetLoot {
                chest,
                article,
                quantity,
            } => {
                if quantity > MAX_STOCK {
                    return Err("Количество должно быть от 0 до 9999.".into());
                }
                self.edit_chest(&chest, |inner, data| {
                    if quantity == 0 {
                        data.loot.retain(|row| row.article != article);
                        return Ok(());
                    }
                    let row = inner.stock(&article, quantity)?;
                    if let Some(old) = data.loot.iter_mut().find(|row| row.article == article) {
                        *old = row;
                    } else {
                        check_lines(data.loot.len())?;
                        data.loot.push(row);
                    }
                    Ok(())
                })
            }
            SaveRecipe { id, draft } => self.save_recipe(id, draft),
            RemoveRecipe { id } => {
                let mut inner = self.lock();
                if !inner.dnd().recipes.iter().any(|r| r.id == id) {
                    return Err("Такого рецепта мира нет.".into());
                }
                inner.store.delete_recipe(&id).map_err(storage_error)?;
                inner.dnd_mut().recipes.retain(|r| r.id != id);
                self.publish_recipes(&inner);
                Ok(())
            }
        }
    }

    fn edit_shop(&self, id: &str, edit: impl FnOnce(&World, &mut Shop) -> R) -> R {
        let mut inner = self.lock();
        let (si, ti) = inner.find_token(id).ok_or("Такого токена нет.")?;
        let mut token = inner.scenes[si].tokens[ti].clone();
        let mut shop = shop_of(&token).ok_or("У токена нет магазина.")?;
        edit(&inner, &mut shop)?;
        set_shop(&mut token, Some(&shop));
        self.save_shop(&mut inner, si, ti, token, None)
    }

    fn save_shop(
        &self,
        inner: &mut World,
        si: usize,
        ti: usize,
        token: Token,
        hero: Option<(usize, Character)>,
    ) -> R {
        let scene_id = inner.scenes[si].scene.id.clone();
        inner
            .store
            .transaction(|store| {
                store.save_token(&scene_id, &token)?;
                if let Some((_, hero)) = &hero {
                    store.save_character(&hero.id, hero)?;
                }
                Ok(())
            })
            .map_err(storage_error)?;
        inner.scenes[si].tokens[ti] = token.clone();
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::TokenUpsert { scene_id, token },
        ));
        if let Some((hi, hero)) = hero {
            self.publish_hero(inner, hi, hero);
        }
        Ok(())
    }

    fn trade(
        &self,
        actor: &str,
        id: &str,
        hero: &str,
        choice: &str,
        sell: bool,
        quantity: u16,
    ) -> R {
        if !(1..=99).contains(&quantity) {
            return Err("Покупать можно от 1 до 99 штук за раз.".into());
        }
        let mut inner = self.lock();
        if !inner.dnd().economy_active {
            return Err(
                "Экономика мира выключена: мастер включает её в настройках системы.".into(),
            );
        }
        let (si, ti) = inner.find_token(id).ok_or("Магазин недоступен.")?;
        if actor != MASTER_ID && !inner.player_sees(id) {
            return Err("Магазин недоступен.".into());
        }
        let (hi, mut hero) = inner.economy_hero(actor, hero)?;
        let mut token = inner.scenes[si].tokens[ti].clone();
        let mut shop = shop_of(&token).ok_or("Магазин недоступен.")?;
        // Торговать — только рядом с торговцем (как с сундуком), если мастер
        // не разрешил торговлю издалека.
        if actor != MASTER_ID && !shop.remote && !hero_near_token(&inner, si, &token, &hero.id) {
            return Err(format!(
                "Подойдите к «{}»: торговать можно только рядом с торговцем.",
                token.name
            ));
        }
        let (line, total) = if sell {
            let item = take(&mut hero.sheet.inventory, choice, 1)?;
            let article = article_id(&item).ok_or("Магазин не выкупает этот предмет.")?;
            let name = item.name.clone();
            let index = match shop.offers.iter().position(|o| o.stock.article == article) {
                Some(i) => i,
                None => {
                    // По правилам торговец берёт любой предмет с ценой за половину.
                    let price = article_price(&inner, &article, &item);
                    if !shop.buys_all || price == 0 {
                        return Err("Магазин не выкупает этот предмет.".into());
                    }
                    check_lines(shop.offers.len() + 1)?;
                    shop.offers.push(Offer {
                        stock: Stock {
                            article: article.clone(),
                            name: name.clone(),
                            quantity: 0,
                        },
                        price: price.min(MAX_PRICE),
                        payout: Some(price / 2),
                        used: Vec::new(),
                        unpriced: false,
                    });
                    shop.offers.len() - 1
                }
            };
            let offer = &mut shop.offers[index];
            let payout = match offer.payout {
                Some(p) => p,
                None if shop.buys_all && !offer.unpriced => offer.price / 2,
                None => return Err("Магазин не выкупает этот предмет.".into()),
            };
            if usize::from(offer.stock.quantity) + used_count(offer) >= usize::from(MAX_STOCK)
                || offer.used.len() >= MAX_RESOLD
            {
                return Err("У магазина больше нет места для этого товара.".into());
            }
            change_coins(&mut hero.sheet.coins, i64::from(payout))?;
            offer.used.push(storable(item));
            (format!("продаёт «{name}»"), i64::from(payout))
        } else {
            let offer = shop
                .offers
                .iter_mut()
                .find(|o| o.stock.article == choice)
                .ok_or("Такого товара нет.")?;
            if offer.unpriced {
                return Err("Мастер ещё не назначил цену этому товару.".into());
            }
            let have = usize::from(offer.stock.quantity) + offer.used.len();
            if usize::from(quantity) > have {
                return Err(format!("У торговца осталось только {have} шт."));
            }
            let total = i64::from(offer.price) * i64::from(quantity);
            change_coins(&mut hero.sheet.coins, -total)?;
            let name = offer.stock.name.clone();
            for _ in 0..quantity {
                if let Some(used) = offer.used.pop() {
                    add_to_bag(&mut hero.sheet.inventory, used)?;
                } else {
                    let bag = &mut hero.sheet.inventory;
                    offer.stock.quantity = offer
                        .stock
                        .quantity
                        .checked_sub(1)
                        .ok_or("Товар закончился.")?;
                    inner.grant_article(MASTER_ID, choice, 1, bag)?;
                }
            }
            let what = if quantity > 1 {
                format!("покупает «{name}» ×{quantity}")
            } else {
                format!("покупает «{name}»")
            };
            (what, -total)
        };
        hero.derived = derive(&hero.sheet);
        let text = format!(
            "{} {line} у «{}»: {}{}",
            hero.name,
            token.name,
            if total < 0 { "−" } else { "+" },
            coins_text(total.unsigned_abs()),
        );
        let audience = if shop.announce {
            Audience::Public
        } else {
            Audience::Master
        };
        set_shop(&mut token, Some(&shop));
        self.save_shop(&mut inner, si, ti, token, Some((hi, hero)))?;
        drop(inner);
        self.post(actor, audience, ChatBody::Text { text })
    }

    /// Предмет из сумки ложится мешком на клетку героя на текущей сцене.
    /// Рядом уже лежит мешок — предмет добавляется в него.
    pub(crate) fn drop_to_ground(&self, actor: &str, hero: &str, item: &str, quantity: u16) -> R {
        let mut inner = self.lock();
        let (hi, mut hero) = inner.economy_hero(actor, hero)?;
        let scene_id = inner.scene_id_for(actor).to_owned();
        let si = inner
            .scenes
            .iter()
            .position(|sd| sd.scene.id == scene_id)
            .ok_or("Нет текущей сцены.")?;
        let (cx, cy, cell) = {
            let sd = &inner.scenes[si];
            let token = sd
                .tokens
                .iter()
                .filter(|t| t.character.as_deref() == Some(hero.id.as_str()))
                .min_by_key(|t| t.hidden)
                .ok_or("Героя нет на текущей сцене: поставьте его токен на карту.")?;
            let g = &sd.scene.grid;
            let cell = g.size as f32;
            let half = f32::from(token.size.max(1)) / 2.0;
            (
                g.offset_x + (token.col as f32 + half) * cell,
                g.offset_y + (token.row as f32 + half) * cell,
                cell,
            )
        };
        let taken = take(&mut hero.sheet.inventory, item, quantity)?;
        let article = article_id(&taken)
            .ok_or("Свой предмет нельзя положить на землю — его можно только выбросить.")?;
        let name = rules::item(article.strip_prefix("item/").unwrap_or(&article))
            .map(|i| i.name.to_string())
            .unwrap_or_else(|| taken.name.clone());
        let near = inner.scenes[si].objects.iter().position(|o| {
            chest_of(o).is_some_and(|c| c.opened && !c.hidden && !c.locked && c.name == BAG)
                && ((o.x + o.w / 2.0 - cx).abs() < cell && (o.y + o.h / 2.0 - cy).abs() < cell)
        });
        let size = (cell * 0.6).max(10.0);
        let (oi, mut object) = match near {
            Some(oi) => (Some(oi), inner.scenes[si].objects[oi].clone()),
            None => (
                None,
                SceneObject {
                    id: inner.fresh_id(None)?,
                    asset: String::new(),
                    x: cx - size / 2.0,
                    y: cy - size / 2.0,
                    w: size,
                    h: size,
                    ..Default::default()
                },
            ),
        };
        let mut chest = chest_of(&object).unwrap_or(Chest {
            name: BAG.into(),
            hidden: false,
            locked: false,
            opened: true,
            loot: Vec::new(),
            unseen: false,
            lock: None,
        });
        match chest.loot.iter_mut().find(|s| s.article == article) {
            Some(stock) => stock.quantity = stock.quantity.saturating_add(taken.qty),
            None => chest.loot.push(Stock {
                article,
                name,
                quantity: taken.qty,
            }),
        }
        set_chest(&mut object, Some(&chest));
        hero.derived = derive(&hero.sheet);
        let oi = match oi {
            Some(oi) => oi,
            None => {
                inner.scenes[si].objects.push(object.clone());
                inner.scenes[si].objects.len() - 1
            }
        };
        self.save_chest(&mut inner, si, oi, object, Some((hi, hero)))
    }

    fn create_chest(&self, id: Option<String>, scene: &str, x: f32, y: f32) -> R {
        let mut inner = self.lock();
        let sd = inner.scene(scene).ok_or("Такой сцены нет.")?;
        let size = (sd.scene.grid.size as f32 * 0.8).max(12.0);
        if !x.is_finite() || !y.is_finite() || x.abs() > 100_000.0 || y.abs() > 100_000.0 {
            return Err("Неверное место сундука.".into());
        }
        let mut object = SceneObject {
            id: inner.fresh_id(id)?,
            asset: String::new(),
            x: x - size / 2.0,
            y: y - size / 2.0,
            w: size,
            h: size,
            ..Default::default()
        };
        set_chest(
            &mut object,
            Some(&Chest {
                name: "Сундук".into(),
                hidden: true,
                locked: false,
                opened: false,
                loot: Vec::new(),
                unseen: false,
                lock: None,
            }),
        );
        inner
            .store
            .transaction(|store| {
                store.save_object(scene, &object)?;
                Ok(())
            })
            .map_err(storage_error)?;
        inner
            .scene_mut(scene)
            .expect("scene under lock")
            .objects
            .push(object.clone());
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::ObjectUpsert {
                scene_id: scene.into(),
                object,
            },
        ));
        Ok(())
    }

    fn edit_chest(&self, id: &str, edit: impl FnOnce(&World, &mut Chest) -> R) -> R {
        let mut inner = self.lock();
        let (si, oi, mut object) = inner.chest_at(MASTER_ID, id)?;
        let mut chest = chest_of(&object).expect("checked chest");
        edit(&inner, &mut chest)?;
        set_chest(&mut object, Some(&chest));
        self.save_chest(&mut inner, si, oi, object, None)
    }

    fn open_chest(&self, actor: &str, id: &str) -> R {
        let mut inner = self.lock();
        let (si, oi, mut object) = inner.chest_at(actor, id)?;
        if actor != MASTER_ID
            && !inner
                .all_heroes()
                .iter()
                .any(|hero| !hero.draft && hero.owner.as_deref() == Some(actor))
        {
            return Err("Выберите готового героя за столом.".into());
        }
        if actor != MASTER_ID && !hero_token_near(&inner, si, &object, actor, None) {
            return Err("Подойдите к сундуку или мешку.".into());
        }
        let mut chest = chest_of(&object).expect("checked chest");
        if chest.locked {
            return Err("Сундук заперт. Попросите мастера открыть замок.".into());
        }
        if chest.opened {
            return Ok(());
        }
        chest.opened = true;
        set_chest(&mut object, Some(&chest));
        self.save_chest(&mut inner, si, oi, object, None)
    }

    fn loot(&self, actor: &str, id: &str, hero: &str, article: &str) -> R {
        let mut inner = self.lock();
        let (si, oi, mut object) = inner.chest_at(actor, id)?;
        let (hi, mut hero) = inner.economy_hero(actor, hero)?;
        if actor != MASTER_ID && !hero_token_near(&inner, si, &object, actor, Some(&hero.id)) {
            return Err("Подойдите к сундуку или мешку.".into());
        }
        let mut chest = chest_of(&object).expect("checked chest");
        if chest.locked || !chest.opened {
            return Err("Сначала откройте сундук.".into());
        }
        let stock = chest
            .loot
            .iter_mut()
            .find(|s| s.article == article)
            .ok_or("Предмета уже нет.")?;
        stock.quantity = stock.quantity.checked_sub(1).ok_or("Предмета уже нет.")?;
        inner.grant_article(MASTER_ID, article, 1, &mut hero.sheet.inventory)?;
        chest.loot.retain(|s| s.quantity > 0);
        set_chest(&mut object, Some(&chest));
        hero.derived = derive(&hero.sheet);
        self.save_chest(&mut inner, si, oi, object, Some((hi, hero)))?;
        let name = inner.stock(article, 1)?.name;
        let event = rustforge_protocol::campaign::SessionEvent::Loot {
            name,
            count: 1,
            coin: false,
        };
        super::progress::log_session(&inner, vec![event]);
        Ok(())
    }

    fn save_chest(
        &self,
        inner: &mut World,
        si: usize,
        oi: usize,
        object: SceneObject,
        hero: Option<(usize, Character)>,
    ) -> R {
        let scene_id = inner.scenes[si].scene.id.clone();
        inner
            .store
            .transaction(|store| {
                store.save_object(&scene_id, &object)?;
                if let Some((_, hero)) = &hero {
                    store.save_character(&hero.id, hero)?;
                }
                Ok(())
            })
            .map_err(storage_error)?;
        inner.scenes[si].objects[oi] = object.clone();
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::ObjectUpsert { scene_id, object },
        ));
        if let Some((hi, hero)) = hero {
            self.publish_hero(inner, hi, hero);
        }
        Ok(())
    }

    fn save_recipe(&self, id: Option<String>, mut draft: RecipeDraft) -> R {
        let mut inner = self.lock();
        draft.name = title(&draft.name)?;
        let pos = id
            .as_ref()
            .and_then(|id| inner.dnd().recipes.iter().position(|r| &r.id == id));
        if id.is_some() && pos.is_none() {
            return Err("Такого рецепта мира нет.".into());
        }
        if pos.is_none() {
            check_lines(inner.dnd().recipes.len())?;
        }
        if !(1..=MAX_STOCK).contains(&draft.quantity)
            || !(1..=525_600).contains(&draft.minutes)
            || !draft.dc.is_some_and(|dc| (1..=40).contains(&dc))
            || draft.material_cost > MAX_PRICE
            || draft.materials.len() > 20
            || (draft.materials.is_empty() && draft.material_cost == 0)
        {
            return Err("Укажите материалы, количество, время и СЛ от 1 до 40.".into());
        }
        let mut seen = HashSet::new();
        for material in &draft.materials {
            if !(1..=MAX_STOCK).contains(&material.quantity) || !seen.insert(&material.article) {
                return Err(
                    "Материалы должны быть уникальными с положительным количеством.".into(),
                );
            }
            inner.stock(&material.article, material.quantity)?;
        }
        inner.stock(&draft.output, draft.quantity)?;
        if !tool_item(&draft.tool).is_some_and(|item| item.kind == ItemKind::Tool) {
            return Err("Выберите инструмент из снаряжения SRD.".into());
        }
        let recipe = Recipe {
            id: id.unwrap_or_else(new_id),
            draft,
        };
        inner
            .store
            .transaction(|store| {
                store.save_recipe(&recipe.id, &recipe)?;
                Ok(())
            })
            .map_err(storage_error)?;
        if let Some(pos) = pos {
            inner.dnd_mut().recipes[pos] = recipe;
        } else {
            inner.dnd_mut().recipes.push(recipe);
        }
        self.publish_recipes(&inner);
        Ok(())
    }

    /// Просьба игрока начать долгую работу: у мастера появляется кнопка.
    fn ask_craft(&self, actor: &str, hero: &str, id: &str) -> R {
        let mut inner = self.lock();
        if !inner.dnd().economy_active {
            return Err("Экономика мира выключена.".into());
        }
        let (_, hero) = inner.economy_hero(actor, hero)?;
        let recipe = inner
            .recipes_for_play()
            .into_iter()
            .find(|r| r.id == id)
            .ok_or("Такого рецепта нет.")?;
        let button = format!("{CRAFT}{}:{}", hero.id, recipe.id);
        let asked = |e: &ChatEntry| e.buttons.iter().any(|b| b.id == button);
        if inner.chat.iter().any(asked) {
            return Err("Мастер уже получил этот запрос.".into());
        }
        let text = format!(
            "{} просит начать работу: «{}», {}. Календарь сдвинется у всей группы.",
            hero_name(&hero),
            recipe.draft.name,
            crate::crafts::work(recipe.draft.minutes),
        );
        let audience = Audience::Whisper {
            to: vec![MASTER_ID.into()],
        };
        let mut card = entry(&inner, actor, audience, ChatBody::Text { text }, 0);
        card.buttons.push(rustforge_protocol::CardButton {
            id: button,
            label: "Начать работу".into(),
            who: rustforge_protocol::ButtonWho::Master,
            targets: false,
        });
        self.commit_changes(&mut inner, Changes::default(), &[card], None, false)
    }

    /// Мастер согласился: работа идёт, просьба закрыта.
    pub(super) fn craft_button(&self, actor: &str, card: &ChatEntry, button: &str) -> R {
        if actor != MASTER_ID {
            return Err("Это может только мастер.".into());
        }
        let (hero, recipe) = button
            .strip_prefix(CRAFT)
            .and_then(|b| b.split_once(':'))
            .ok_or("Просьба испорчена.")?;
        self.craft(actor, hero, recipe)?;
        let mut inner = self.lock();
        let mut done = card.clone();
        done.buttons.clear();
        self.commit_changes(&mut inner, Changes::default(), &[], Some(done), false)
    }

    fn craft(&self, actor: &str, hero: &str, id: &str) -> R {
        let mut inner = self.lock();
        if !inner.dnd().economy_active {
            return Err(
                "Экономика мира выключена: мастер включает её в настройках системы.".into(),
            );
        }
        if inner.combat.is_some() {
            return Err("Во время боя работать некогда.".into());
        }
        let (hi, mut hero) = inner.economy_hero(actor, hero)?;
        let recipe = inner
            .recipes_for_play()
            .into_iter()
            .find(|r| r.id == id)
            .ok_or("Такого рецепта нет.")?
            .draft;
        // Как и отдых: календарь всей группы на дни вперёд двигает мастер.
        if actor != MASTER_ID && recipe.minutes >= crate::crafts::WORKDAY {
            return Err(
                "Работу на целые дни запускает мастер: она двигает календарь всей группы.".into(),
            );
        }
        let tool = tool_item(&recipe.tool).ok_or("Инструмент рецепта недоступен.")?;
        if !hero
            .sheet
            .inventory
            .iter()
            .any(|item| item.item == tool.id && item.qty > 0)
        {
            return Err(format!("Нужен инструмент «{}».", tool.name));
        }
        let proficient = hero
            .derived
            .tool_prof
            .to_lowercase()
            .contains(&tool.name.to_lowercase());
        if recipe.dc.is_none() && !proficient {
            return Err(format!("Нужно владение инструментом «{}».", tool.name));
        }
        change_coins(&mut hero.sheet.coins, -i64::from(recipe.material_cost))?;
        for material in &recipe.materials {
            let mut remaining = material.quantity;
            while remaining > 0 {
                let slot = hero
                    .sheet
                    .inventory
                    .iter()
                    .find(|item| article_id(item).as_deref() == Some(&material.article))
                    .ok_or("Не хватает материалов.")?;
                let qty = slot.qty.min(remaining);
                let slot = slot.id.clone();
                take(&mut hero.sheet.inventory, &slot, qty)?;
                remaining -= qty;
            }
        }
        let mut result = None;
        if let Some(dc) = recipe.dc {
            let bonus = i32::from(hero.derived.mods[recipe.ability.index()])
                + if proficient {
                    i32::from(hero.derived.prof)
                } else {
                    0
                };
            let roll = Formula::parse(&format!("1d20{bonus:+}"))?.roll(&mut inner.rng);
            result = Some((roll.total, dc));
        }
        let success = result.is_none_or(|(roll, dc)| roll >= i32::from(dc));
        // Работа занимает время кампании и тогда, когда ничего не вышло.
        let mut clock = inner.campaign_clock(&inner.scene_for(actor).scene.campaign_id)?;
        let passed = crate::crafts::elapsed(recipe.minutes);
        rustforge_system_api::forward(&mut clock.1.calendar, passed)?;
        let mut edits = Changes::default();
        edits.elapse_minutes(&inner, &clock.1.id, passed);
        edits.campaign = Some(clock);
        if success {
            inner.grant_article(
                MASTER_ID,
                &recipe.output,
                recipe.quantity,
                &mut hero.sheet.inventory,
            )?;
            hero.derived = derive(&hero.sheet);
            edits.stage_hero(&inner, hi, hero.clone(), false);
        }
        let result = result.map_or_else(String::new, |(roll, dc)| {
            format!(" · {roll} против СЛ {dc}")
        });
        let entry = ChatEntry {
            id: inner.next_chat,
            at: now_ms(),
            author: inner.author(actor),
            audience: Audience::Public,
            buttons: Vec::new(),
            body: ChatBody::Text {
                text: format!(
                    "{} · {} · {}{result} · {}",
                    hero.sheet.name,
                    recipe.name,
                    crate::crafts::work(recipe.minutes),
                    if success {
                        "изготовлено"
                    } else {
                        "не удалось, материалы сохранены"
                    },
                ),
            },
            said: false,
        };
        self.commit_changes(&mut inner, edits, &[entry], None, false)
    }

    fn publish_hero(&self, inner: &mut World, index: usize, hero: Character) {
        inner.set_hero(index, hero.clone());
        self.send(Outbound::to(
            character_vis(&hero),
            ServerMsg::CharacterUpsert {
                character: Box::new(hero_record(&hero)),
            },
        ));
    }

    /// Мастер включает или выключает экономику мира в настройках системы.
    fn set_economy(&self, actor: &str, enabled: bool) -> R {
        if actor != MASTER_ID {
            return Err("Это может только мастер.".into());
        }
        let mut inner = self.lock();
        inner
            .store
            .set_meta(META_ECONOMY, if enabled { "1" } else { "0" })
            .map_err(storage_error)?;
        inner.dnd_mut().economy_active = enabled;
        self.publish_recipes(&inner);
        Ok(())
    }

    fn publish_recipes(&self, inner: &World) {
        self.send(Outbound::to(
            Visibility::All,
            Dnd5eEvent::Recipes {
                recipes: inner.recipes_for_play(),
                economy_active: inner.dnd().economy_active,
            }
            .into(),
        ));
    }
}

pub(crate) trait EconomyWorld {
    fn article_in_economy(&self, id: &str) -> bool;
    fn recipes_for_play(&self) -> Vec<Recipe>;
    fn stock(&self, article: &str, quantity: u16) -> R<Stock>;
    fn economy_hero(&self, actor: &str, id: &str) -> R<(usize, Character)>;
    fn chest_at(&self, actor: &str, id: &str) -> R<(usize, usize, SceneObject)>;
}

impl EconomyWorld for World {
    fn article_in_economy(&self, id: &str) -> bool {
        self.dnd().recipes.iter().any(|recipe| {
            recipe.draft.output == id
                || recipe
                    .draft
                    .materials
                    .iter()
                    .any(|material| material.article == id)
        }) || self.scenes.iter().any(|scene| {
            scene.tokens.iter().any(|token| {
                shop_of(token)
                    .is_some_and(|shop| shop.offers.iter().any(|offer| offer.stock.article == id))
            }) || scene.objects.iter().any(|object| {
                chest_of(object)
                    .is_some_and(|chest| chest.loot.iter().any(|stock| stock.article == id))
            })
        })
    }

    fn recipes_for_play(&self) -> Vec<Recipe> {
        crate::crafts::recipes()
            .iter()
            .cloned()
            .chain(self.dnd().recipes.iter().cloned())
            .collect()
    }

    fn stock(&self, article: &str, quantity: u16) -> R<Stock> {
        let item = self.item_from_article(MASTER_ID, article)?;
        Ok(Stock {
            article: article.into(),
            name: item.name,
            quantity,
        })
    }

    fn economy_hero(&self, actor: &str, id: &str) -> R<(usize, Character)> {
        let index = self.editable(actor, id)?;
        let hero = self.hero(index);
        if hero.draft {
            return Err("Сначала закончите создание героя.".into());
        }
        Ok((index, hero))
    }

    fn chest_at(&self, actor: &str, id: &str) -> R<(usize, usize, SceneObject)> {
        self.scenes
            .iter()
            .enumerate()
            .filter(|(_, sd)| actor == MASTER_ID || sd.scene.id == self.scene_id_for(actor))
            .find_map(|(si, sd)| {
                sd.objects
                    .iter()
                    .enumerate()
                    .find(|(_, object)| {
                        object.id == id
                            && chest_of(object).is_some()
                            && (actor == MASTER_ID || self.player_sees_object(object))
                    })
                    .map(|(oi, object)| (si, oi, object.clone()))
            })
            .ok_or_else(|| "Сундук недоступен.".into())
    }
}

/// Стоит ли токен героя рядом с торговцем (соседняя клетка, с учётом размера).
fn hero_near_token(world: &World, scene: usize, trader: &Token, hero: &str) -> bool {
    let Some(sd) = world.scenes.get(scene) else {
        return false;
    };
    let grid = &sd.scene.grid;
    let (tx, ty) =
        rustforge_system_api::grid::cell_center(grid, trader.col, trader.row, trader.size);
    sd.tokens.iter().any(|t| {
        t.character.as_deref() == Some(hero) && {
            let (x, y) = rustforge_system_api::grid::cell_center(grid, t.col, t.row, t.size);
            let reach = grid.size as f32 * (f32::from(t.size + trader.size) / 2.0 + 0.6);
            (x - tx).hypot(y - ty) <= reach
        }
    })
}

/// Цена предмета по правилам (SRD) или по статье мира, в медных монетах.
fn article_price(world: &World, article: &str, item: &InventoryItem) -> u32 {
    let srd = article.strip_prefix("item/").and_then(rules::item);
    srd.map(|i| i.cost.clone())
        .or_else(|| item.cost.clone())
        .or_else(|| {
            world
                .item_from_article(MASTER_ID, article)
                .ok()
                .and_then(|i| i.cost)
        })
        .map_or(0, |c| crate::npc::copper(&c))
}

/// «1 зм 5 см» из медных монет.
pub(super) fn coins_text(copper: u64) -> String {
    let (gp, sp, cp) = (copper / 100, copper / 10 % 10, copper % 10);
    let mut parts = Vec::new();
    if gp > 0 {
        parts.push(format!("{gp} зм"));
    }
    if sp > 0 {
        parts.push(format!("{sp} см"));
    }
    if cp > 0 || parts.is_empty() {
        parts.push(format!("{cp} мм"));
    }
    parts.join(" ")
}

/// Есть ли рядом с объектом токен героя игрока (свой или конкретный).
fn hero_token_near(
    world: &World,
    scene: usize,
    object: &SceneObject,
    actor: &str,
    hero: Option<&str>,
) -> bool {
    let Some(sd) = world.scenes.get(scene) else {
        return false;
    };
    sd.tokens.iter().any(|t| {
        !t.hidden
            && world.controls_token(actor, t)
            && hero.is_none_or(|id| t.character.as_deref() == Some(id))
            && beside(&sd.scene.grid, t, object)
    })
}

/// Стоит ли токен на соседней с объектом клетке.
pub(super) fn beside(grid: &rustforge_protocol::Grid, t: &Token, object: &SceneObject) -> bool {
    use rustforge_system_api::grid::{cell_at, cell_center};
    let middle = (object.x + object.w / 2.0, object.y + object.h / 2.0);
    let (cx, cy) = cell_at(grid, middle);
    let target = cell_center(grid, cx, cy, 1);
    let at = cell_center(grid, t.col, t.row, t.size);
    (at.0 - target.0).hypot(at.1 - target.1) <= grid.size as f32 * 1.5
}

/// Открытый сундук с содержимым — для того, чей токен (или «Волшебная рука»)
/// рядом. Остальным содержимое не отправляется.
pub(crate) fn chest_up_close(
    object: &SceneObject,
    tokens: &[Token],
    grid: &rustforge_protocol::Grid,
) -> Option<SceneObject> {
    chest_of(object).filter(|c| c.opened && !c.locked && !c.hidden)?;
    tokens
        .iter()
        .any(|t| beside(grid, t, object) || super::battle::hand_beside(t, grid, object))
        .then(|| object.clone())
}

/// Имя мешка, который появляется, когда герой кладёт предмет на землю.
const BAG: &str = "Мешок";

fn used_count(offer: &Offer) -> usize {
    offer.used.iter().map(|item| usize::from(item.qty)).sum()
}

pub(super) fn article_id(item: &InventoryItem) -> Option<String> {
    if item.item.is_empty() {
        return None;
    }
    Some(if item.item.contains('/') {
        item.item.clone()
    } else {
        format!("item/{}", item.item)
    })
}

pub(super) fn storable(mut item: InventoryItem) -> InventoryItem {
    item.id = new_id();
    item.equipped = false;
    if let Some(instance) = &mut item.instance {
        instance.attuned = false;
    }
    item
}

fn tool_item(article: &str) -> Option<&'static crate::srd::Item> {
    rules::item(article.strip_prefix("item/")?)
}

pub(super) fn change_coins(coins: &mut Coins, delta: i64) -> R {
    let before = u64::from(coins.gp) * 100 + u64::from(coins.sp) * 10 + u64::from(coins.cp);
    let total = before
        .checked_add_signed(delta)
        .ok_or("Недостаточно монет.")?;
    if total > MAX_COPPER {
        return Err("Слишком много монет у героя.".into());
    }
    if delta != 0 {
        *coins = Coins {
            gp: (total / 100) as u32,
            sp: ((total / 10) % 10) as u32,
            cp: (total % 10) as u32,
        };
    }
    Ok(())
}

fn check_lines(count: usize) -> R {
    if count >= MAX_LINES {
        Err("Достигнут предел в 80 записей.".into())
    } else {
        Ok(())
    }
}

fn title(value: &str) -> R<String> {
    let title: String = value.trim().chars().take(80).collect();
    if title.is_empty() {
        Err("Укажите название.".into())
    } else {
        Ok(title)
    }
}

fn storage_error(error: anyhow::Error) -> String {
    tracing::error!("не удалось сохранить операцию экономики: {error:#}");
    "Не удалось сохранить операцию.".into()
}

/// Отметка мира: торговцы, поставленные до исправления, уже открыты.
const META_MERCHANTS: &str = "placed_merchants_open";

/// До версии 0.2.1 токен торговца ставился без лавки: открыть такие один раз.
/// Потом закрытая мастером лавка остаётся закрытой.
pub(crate) fn open_placed_merchants(world: &mut World) -> anyhow::Result<()> {
    // Без справочника предметов товары не собрать.
    if world.store.meta(META_MERCHANTS)?.as_deref() == Some("1")
        || world.wiki.get("item/dagger").is_none()
    {
        return Ok(());
    }
    let mut opened = Vec::new();
    for (si, sd) in world.scenes.iter().enumerate() {
        for (ti, old) in sd.tokens.iter().enumerate() {
            let mut token = old.clone();
            merchant_shop(world, &mut token);
            if token != *old {
                opened.push((si, ti, token));
            }
        }
    }
    world.store.transaction(|store| {
        for (si, _, token) in &opened {
            store.save_token(&world.scenes[*si].scene.id, token)?;
        }
        store.set_meta(META_MERCHANTS, "1")
    })?;
    for (si, ti, token) in opened {
        world.scenes[si].tokens[ti] = token;
    }
    Ok(())
}

/// Токен с заготовки торговца сразу становится лавкой с товарами заготовки.
pub(crate) fn merchant_shop(world: &World, token: &mut Token) {
    if shop_of(token).is_some() || token.character.is_some() || token.owner.is_some() {
        return;
    }
    let Some(sheet) = crate::npc::NpcSheet::of_token(&world.templates, token) else {
        return;
    };
    if !sheet.merchant {
        return;
    }
    let offers = sheet
        .goods
        .iter()
        .filter_map(|g| {
            let item = world.item_from_article(MASTER_ID, &g.article).ok()?;
            let price = if g.price > 0 {
                g.price
            } else {
                // У предметов SRD цена в правилах, у предметов мира — в статье.
                let srd = g.article.strip_prefix("item/").and_then(rules::item);
                srd.map(|i| i.cost.as_str())
                    .or(item.cost.as_deref())
                    .map_or(0, crate::npc::copper)
            };
            Some(Offer {
                stock: Stock {
                    article: g.article.clone(),
                    name: item.name,
                    quantity: g.quantity.min(MAX_STOCK),
                },
                price: price.min(MAX_PRICE),
                // По правилам торговец выкупает за половину цены.
                payout: (price > 0).then_some(price.min(MAX_PRICE) / 2),
                used: Vec::new(),
                unpriced: price == 0,
            })
        })
        .collect();
    set_shop(
        token,
        Some(&Shop {
            offers,
            ..Shop::default()
        }),
    );
}
