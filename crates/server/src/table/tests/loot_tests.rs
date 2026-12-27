//! Особые стрелы, добыча после боя, общая сумка, замки и просьба о работе.

use super::automation_tests::{allowed, foe, put};
use super::turn_tests::{Fight, hero, item};
use super::*;
use rustforge_dnd5e::StashAction;
use rustforge_dnd5e::actions::{EconomyAction, InventoryAction, LootDrop, ProgressAction};
use rustforge_dnd5e::economy::{Lock, LockTarget, LockTry, Stash};
use rustforge_dnd5e::house::HouseRules;
use rustforge_dnd5e::sheet::{Coins, InventoryItem, Sheet};
use rustforge_protocol::combat::TokenHp;
use rustforge_protocol::vision::{Door, WallBlocks, WallDraft};

fn arrow(id: &str, qty: u16, extra: serde_json::Value) -> InventoryItem {
    let mut template = serde_json::json!({ "kind": "Боеприпасы", "ammo": "arrows" });
    for (k, v) in extra.as_object().unwrap() {
        template[k] = v.clone();
    }
    serde_json::from_value(serde_json::json!({
        "id": id, "item": format!("world/{id}"), "name": id, "qty": qty,
        "instance": { "template": template, "description": "", "charges": 0, "attuned": false },
    }))
    .unwrap()
}

fn archer(ammo: Vec<InventoryItem>) -> Fight {
    let f = hero("fighter", 5, |s: &mut Sheet| {
        s.base = [10, 20, 10, 10, 10, 10];
        s.inventory = vec![item("longbow", true)];
        s.inventory.extend(ammo.clone());
        s.coins = Coins {
            gp: 10,
            sp: 0,
            cp: 0,
        };
    });
    foe(&f.t, &f.scene, "near", 8, 5);
    f
}

fn sheet(f: &Fight) -> Sheet {
    f.t.lock().characters.hero(0).system.sheet
}

fn count(s: &Sheet, item: &str) -> u16 {
    let bag = s.inventory.iter().filter(|i| i.item == item);
    bag.map(|i| i.qty).sum()
}

fn stash(f: &Fight, who: &str) -> Stash {
    let view = f.t.snapshot(who, None);
    serde_json::from_value(serde_json::to_value(&view).unwrap()["stash"].clone()).unwrap()
}

fn bag(f: &Fight, action: InventoryAction) {
    let hero = "mage".into();
    allowed(&f.t, &f.player, Dnd5eMsg::Inventory { hero, action });
}

fn refusal(f: &Fight, who: &str, msg: impl Into<ClientMsg>) {
    let mut rx = f.t.subscribe();
    f.t.act(who, msg);
    assert!(denied(&seen(&mut rx, who)), "должно быть запрещено");
}

/// Выбранная стрела летит вместо обычной: в попадании есть её урон.
#[test]
fn the_chosen_arrow_is_shot() {
    let fire = serde_json::json!({ "extra": { "damage": "20d6", "damageType": "огонь" } });
    let mut plain = item("arrows", false);
    plain.qty = 20;
    let f = archer(vec![plain, arrow("i7", 12, fire)]);
    bag(&f, InventoryAction::Load { item: "i7".into() });
    let mut burned = None;
    for _ in 0..12 {
        f.t.act(MASTER_ID, ClientMsg::EndCombat);
        f.ok("weapon:0", Some("near"));
        let o = f.strikes().pop().unwrap();
        if o.hit {
            burned = o.damage;
            break;
        }
    }
    // Обычная стрела даёт не больше 2к8 + 5 даже при критическом ударе.
    assert!(burned.unwrap() > 21, "огненный урон не нанесён: {burned:?}");
    let s = sheet(&f);
    assert_eq!(count(&s, "arrows"), 20, "обычные стрелы целы");
    let left = count(&s, "world/i7");
    let missed: u16 = s.spent.iter().map(|i| i.qty).sum();
    assert_eq!(
        left + missed + 1,
        12,
        "попавшая стрела сломалась, промахи лежат"
    );
}

/// Сигнальная стрела никого не ранит: броска атаки нет.
#[test]
fn a_signal_arrow_only_whistles() {
    let f = archer(vec![arrow("i7", 1, serde_json::json!({ "signal": true }))]);
    f.ok("weapon:0", Some("near"));
    assert!(f.strikes().is_empty());
    assert_eq!(count(&sheet(&f), "world/i7"), 0);
    let w = f.t.lock();
    let heard = |e: &rustforge_protocol::ChatEntry| matches!(&e.body, ChatBody::Text { text } if text.contains("600 футов"));
    assert!(w.chat.iter().any(heard));
}

#[test]
fn arrows_are_gathered_after_the_fight_only() {
    let mut plain = item("arrows", false);
    plain.qty = 4;
    let f = archer(vec![plain]);
    f.start();
    f.ok("weapon:0", Some("near"));
    f.ok("weapon:0", Some("near"));
    let gather = || Dnd5eMsg::Inventory {
        hero: "mage".into(),
        action: InventoryAction::Gather,
    };
    refusal(&f, &f.player, gather());
    f.t.act(MASTER_ID, ClientMsg::EndCombat);
    allowed(&f.t, &f.player, gather());
    assert_eq!(count(&sheet(&f), "arrows"), 3, "вернулась половина");
    refusal(&f, &f.player, gather());
}

/// Снаряжение поверженного предлагается, раздаётся героям и в общую сумку.
#[test]
fn loot_is_shared_after_the_fight() {
    let f = archer(Vec::new());
    let mut token = draft("bandit", None, false);
    token.stat = Some("bandit".into());
    (token.col, token.row) = (6, 5);
    let hp = |current| TokenHp {
        current,
        max: 11,
        temp: 0,
    };
    token.resources.insert("hp".into(), hp(11));
    put(&f.t, &f.scene, "bandit", token);
    f.start();
    {
        let mut w = f.t.lock();
        let (s, i) = w.find_token("bandit").unwrap();
        w.scenes[s].tokens[i].resources.insert("hp".into(), hp(0));
    }
    let mut rx = f.t.subscribe();
    let act = |action| Dnd5eMsg::Progress { action };
    f.t.act(MASTER_ID, act(ProgressAction::PreviewReward));
    let reward = seen(&mut rx, MASTER_ID)
        .into_iter()
        .find_map(|m| match m {
            ServerMsg::System(v) if v["type"] == "combatReward" => Some(v["reward"].clone()),
            _ => None,
        })
        .expect("награда");
    let names = serde_json::to_string(&reward["loot"]).unwrap();
    assert!(names.contains("item/scimitar"), "{reward}");
    let drop = |article: &str, to: Option<&str>| LootDrop {
        article: article.into(),
        quantity: 1,
        to: to.map(Into::into),
    };
    let finish = act(ProgressAction::FinishCombat {
        combat: reward["combat"].as_str().unwrap().into(),
        awards: Vec::new(),
        loot: vec![
            drop("item/scimitar", Some("mage")),
            drop("item/light-crossbow", None),
            LootDrop {
                quantity: 3,
                ..drop("item/javelin", None)
            },
        ],
        coins: 1234,
        gather: false,
    });
    refusal(&f, &f.player, finish.clone());
    allowed(&f.t, MASTER_ID, finish);
    assert!(f.t.lock().combat.is_none());
    assert_eq!(count(&sheet(&f), "scimitar"), 1);
    let s = stash(&f, &f.player);
    assert_eq!(s.items[0].item, "light-crossbow");
    assert_eq!((s.items.len(), s.items[1].qty), (2, 3), "копья стопкой");
    assert_eq!((s.coins.gp, s.coins.sp, s.coins.cp), (12, 3, 4));
}

/// Положить, взять, поделить; сумка переживает перезапуск мира.
#[test]
fn the_party_bag_holds_things_and_coins() {
    let mut plain = item("arrows", false);
    plain.qty = 5;
    let f = archer(vec![plain]);
    let id = sheet(&f)
        .inventory
        .iter()
        .find(|i| i.item == "arrows")
        .unwrap()
        .id
        .clone();
    let act = |action| allowed(&f.t, &f.player, Dnd5eMsg::Stash { action });
    let hero = || "mage".to_owned();
    act(StashAction::Put {
        hero: hero(),
        item: id,
        quantity: 3,
    });
    act(StashAction::PutCoins {
        hero: hero(),
        coins: 405,
    });
    assert_eq!(count(&sheet(&f), "arrows"), 2);
    let s = stash(&f, MASTER_ID);
    assert_eq!((s.items[0].qty, s.coins.copper()), (3, 405));
    act(StashAction::Take {
        hero: hero(),
        item: s.items[0].id.clone(),
        quantity: 1,
    });
    assert_eq!(count(&sheet(&f), "arrows"), 3);
    assert_eq!(stash(&f, &f.player).items[0].qty, 2);
    act(StashAction::Split);
    assert_eq!(sheet(&f).coins.copper(), 1000);
    let too_much = StashAction::TakeCoins {
        hero: hero(),
        coins: 1,
    };
    refusal(&f, &f.player, Dnd5eMsg::Stash { action: too_much });
}

/// Делят на всех героев из окна «Группа», и на тех, кого ведёт мастер.
#[test]
fn the_split_counts_every_hero() {
    let f = archer(Vec::new());
    {
        let mut w = f.t.lock();
        let mut friend = w.characters.hero(0);
        friend.id = "friend".into();
        friend.owner = None;
        w.characters.push(friend.to_record().unwrap());
    }
    let act = |action| allowed(&f.t, &f.player, Dnd5eMsg::Stash { action });
    act(StashAction::PutCoins {
        hero: "mage".into(),
        coins: 401,
    });
    act(StashAction::Split);
    let purse = |i| f.t.lock().characters.hero(i).system.sheet.coins.copper();
    assert_eq!((purse(0), purse(1)), (1000 - 401 + 200, 1000 + 200));
    assert_eq!(stash(&f, MASTER_ID).coins.copper(), 1);
}

fn thief(tools: bool) -> Fight {
    hero("rogue", 5, |s| {
        s.base = [10, 20, 10, 10, 10, 10];
        s.inventory = if tools {
            vec![item("thieves-tools", false)]
        } else {
            Vec::new()
        };
    })
}

fn door(f: &Fight, x: f32) -> LockTarget {
    let (col, row) = {
        let w = f.t.lock();
        let t = w.token("caster").unwrap();
        (t.col as f32, t.row as f32)
    };
    f.t.act(
        MASTER_ID,
        ClientMsg::CreateWall {
            scene_id: f.scene.clone(),
            id: Some("door".into()),
            wall: WallDraft {
                x1: (col + 1.0 + x) * 70.0,
                y1: row * 70.0,
                x2: (col + 1.0 + x) * 70.0,
                y2: (row + 1.0) * 70.0,
                blocks: WallBlocks::default(),
                door: Some(Door {
                    open: false,
                    locked: true,
                    secret: false,
                }),
            },
        },
    );
    LockTarget::Door("door".into())
}

fn locked(f: &Fight) -> bool {
    let w = f.t.lock();
    let wall = w.scenes.iter().flat_map(|s| &s.walls);
    wall.clone().any(|w| w.door.is_some_and(|d| d.locked))
}

fn work(target: &LockTarget, attempt: LockTry) -> Dnd5eMsg {
    Dnd5eMsg::TryLock {
        target: target.clone(),
        hero: "mage".into(),
        attempt,
    }
}

fn set(f: &Fight, target: &LockTarget, dc: u8, needle: bool) {
    let msg = Dnd5eMsg::SetLock {
        target: target.clone(),
        lock: Lock {
            dc,
            needle,
            found: false,
        },
    };
    refusal(f, &f.player, msg.clone());
    allowed(&f.t, MASTER_ID, msg);
}

#[test]
fn a_thief_picks_a_lock() {
    let f = thief(true);
    let d = door(&f, 0.0);
    // Лёгкий замок этому плуту поддаётся при любом броске: 1 + 5 + 3.
    set(&f, &d, 9, false);
    allowed(&f.t, &f.player, work(&d, LockTry::Pick));
    assert!(!locked(&f));
    refusal(&f, &f.player, work(&d, LockTry::Pick));
}

#[test]
fn a_lock_needs_tools_and_a_near_hero() {
    let f = thief(false);
    let d = door(&f, 0.0);
    refusal(&f, &f.player, work(&d, LockTry::Pick));
    f.t.act(MASTER_ID, ClientMsg::DeleteWall { id: "door".into() });
    let d = door(&f, 3.0);
    refusal(&f, &f.player, work(&d, LockTry::Break));
    assert!(locked(&f));
}

/// Сложность игроку не приходит: ни в снимке, ни в летописи.
#[test]
fn players_never_see_the_lock() {
    let f = thief(true);
    let d = door(&f, 0.0);
    // 20 + 9 = 29: даже лучший бросок этого плута замок не открывает.
    set(&f, &d, 30, true);
    let mut rx = f.t.subscribe();
    allowed(&f.t, &f.player, work(&d, LockTry::Pick));
    let told = format!("{:?}", seen(&mut rx, &f.player));
    assert!(!told.contains("СЛ"), "{told}");
    let view = serde_json::to_string(&f.t.snapshot(&f.player, None)).unwrap();
    assert!(view.contains("\"locked\":true"));
    assert!(!view.contains("\"needle\":"));
    assert!(!view.contains("СЛ 30"));
}

/// Скрытый сундук для игрока не существует, даже если он знает его id.
#[test]
fn a_hidden_chest_cannot_be_picked() {
    let f = thief(true);
    let economy = |action| Dnd5eMsg::Economy {
        action: Box::new(action),
    };
    let create = EconomyAction::CreateChest {
        id: Some("box".into()),
        scene: f.scene.clone(),
        x: 6. * 70. + 35.,
        y: 5. * 70. + 35.,
    };
    allowed(&f.t, MASTER_ID, economy(create));
    let set = |hidden| EconomyAction::SetChest {
        chest: "box".into(),
        name: "Сундук".into(),
        locked: true,
        hidden,
    };
    let look = || Dnd5eMsg::TryLock {
        target: LockTarget::Chest("box".into()),
        hero: "mage".into(),
        attempt: LockTry::Look,
    };
    allowed(&f.t, MASTER_ID, economy(set(false)));
    allowed(&f.t, &f.player, look());
    allowed(&f.t, MASTER_ID, economy(set(true)));
    refusal(&f, &f.player, look());
}

/// Игла бьёт вскрывшего; найденную можно обезвредить.
#[test]
fn a_needle_stings_whoever_opens_the_lock() {
    let f = thief(true);
    let d = door(&f, 0.0);
    set(&f, &d, 5, true);
    allowed(&f.t, &f.player, work(&d, LockTry::Pick));
    let text = |f: &Fight| {
        let w = f.t.lock();
        format!("{:?}", w.chat.iter().map(|e| &e.body).collect::<Vec<_>>())
    };
    assert!(text(&f).contains("отравленная игла"), "{}", text(&f));
    let f = thief(true);
    let d = door(&f, 0.0);
    set(&f, &d, 5, true);
    refusal(&f, &f.player, work(&d, LockTry::Disarm));
    for _ in 0..200 {
        allowed(&f.t, &f.player, work(&d, LockTry::Look));
        if text(&f).contains("замечает в замке") {
            break;
        }
    }
    let view = serde_json::to_string(&f.t.snapshot(&f.player, None)).unwrap();
    assert!(view.contains("\"needle\":"), "найденную иглу игрок видит");
    allowed(&f.t, &f.player, work(&d, LockTry::Disarm));
    assert!(locked(&f));
}

/// Поломка инструментов — домашнее правило, обычно выключено.
#[test]
fn tools_break_only_by_the_house_rule() {
    let f = thief(true);
    let d = door(&f, 0.0);
    set(&f, &d, 30, false);
    allowed(&f.t, &f.player, work(&d, LockTry::Pick));
    assert_eq!(count(&sheet(&f), "thieves-tools"), 1);
    let rules = HouseRules {
        pick_breaks: true,
        ..Default::default()
    };
    refusal(&f, &f.player, Dnd5eMsg::SetHouseRules { rules });
    allowed(&f.t, MASTER_ID, Dnd5eMsg::SetHouseRules { rules });
    for _ in 0..40 {
        if count(&sheet(&f), "thieves-tools") == 0 {
            return;
        }
        f.t.act(&f.player, work(&d, LockTry::Pick));
    }
    panic!("инструменты целы");
}

/// Работу на дни игрок просит у мастера: одна кнопка — и она сделана.
#[test]
fn long_work_waits_for_the_master() {
    let f = hero("fighter", 5, |s| {
        s.coins = Coins {
            gp: 5000,
            sp: 0,
            cp: 0,
        };
        s.inventory = vec![item("smiths-tools", false)];
    });
    let eco = |action| Dnd5eMsg::Economy {
        action: Box::new(action),
    };
    allowed(
        &f.t,
        MASTER_ID,
        eco(EconomyAction::SetEconomy { enabled: true }),
    );
    allowed(
        &f.t,
        MASTER_ID,
        eco(EconomyAction::SaveRecipe {
            id: None,
            draft: serde_json::from_value(serde_json::json!({
                "name": "Кинжал долгой ковки", "output": "item/dagger", "quantity": 1,
                "materials": [], "materialCost": 100, "tool": "item/smiths-tools",
                "minutes": 960, "ability": "dex", "dc": 1,
            }))
            .unwrap(),
        }),
    );
    let id = {
        let view = serde_json::to_value(f.t.snapshot(MASTER_ID, None)).unwrap();
        let all = view["recipes"].as_array().unwrap().clone();
        let own = all
            .iter()
            .find(|r| r["draft"]["name"] == "Кинжал долгой ковки");
        own.unwrap()["id"].as_str().unwrap().to_owned()
    };
    let ask = || {
        eco(EconomyAction::AskCraft {
            hero: "mage".into(),
            recipe: id.clone(),
        })
    };
    allowed(&f.t, &f.player, ask());
    refusal(&f, &f.player, ask());
    let (entry, button) = {
        let w = f.t.lock();
        let card = w.chat.iter().find(|e| !e.buttons.is_empty()).unwrap();
        (card.id, card.buttons[0].id.clone())
    };
    let press = ClientMsg::ChatButton {
        entry,
        button,
        tokens: Vec::new(),
    };
    refusal(&f, &f.player, press.clone());
    allowed(&f.t, MASTER_ID, press);
    assert_eq!(count(&sheet(&f), "dagger"), 1);
    assert!(f.t.lock().chat.iter().all(|e| e.buttons.is_empty()));
}
