//! Типы существ: на кого действуют заклинания, «Изгнание нежити», магическое
//! оружие. И медиатека, которая повторяет папку мира.

use super::automation_tests::{allowed, cast, mage, put};
use super::*;
use rustforge_dnd5e::actions::{AttackChoice, BattleAction, InventoryAction};
use rustforge_protocol::combat::{HpChange, TokenHp};
use rustforge_protocol::media::MediaAction;

/// Существо бестиария с 200 хитами.
fn beast(t: &Table, scene: &str, id: &str, col: i32) {
    let mut token = draft(id, None, false);
    token.stat = Some(id.into());
    (token.col, token.row) = (col, 5);
    token.resources.insert(
        "hp".into(),
        TokenHp {
            current: 200,
            max: 200,
            temp: 0,
        },
    );
    put(t, scene, id, token);
}

fn at(spell: &str, target: &str, circle: u8) -> Dnd5eMsg {
    Dnd5eMsg::CastTargets {
        center: None,
        hero: "mage".into(),
        spell: spell.into(),
        targets: vec![target.into()],
        circle: Some(circle),
        variant: None,
    }
}

fn states(t: &Table, id: &str) -> Vec<String> {
    let w = t.lock();
    let token = w.token(id).unwrap();
    token.effects.iter().map(|e| e.condition.clone()).collect()
}

fn spent(t: &Table) -> u32 {
    let hero = t.lock().characters.hero(0);
    hero.sheet.slots_used.iter().map(|n| u32::from(*n)).sum()
}

fn chat(msgs: &[ServerMsg]) -> String {
    let list: Vec<_> = msgs
        .iter()
        .filter_map(|m| match m {
            ServerMsg::Chat { entry } => Some(serde_json::to_string(&entry.body).unwrap()),
            _ => None,
        })
        .collect();
    list.join("\n")
}

/// Маг из заготовки становится жрецом `level` уровня.
fn cleric(t: &Table, level: u8) {
    let mut w = t.lock();
    let mut hero = w.characters.hero(0);
    let magic = hero.derived.spellcasting.clone();
    hero.sheet.class = "cleric".into();
    hero.sheet.level = level;
    hero.derived = rustforge_dnd5e::hero::derive(&hero.sheet);
    // Сложность «Изгнания нежити» — жреца, и она тоже непосильная.
    for c in &mut hero.derived.casters {
        c.dc = magic.as_ref().map_or(c.dc, |m| m.dc);
    }
    hero.derived.spellcasting = magic;
    w.characters[0] = hero.to_record().unwrap();
}

fn turn() -> Dnd5eMsg {
    Dnd5eMsg::UseAction {
        hero: "mage".into(),
        action: "turn:".into(),
        target: None,
        placement: None,
        cell: None,
        choice: None,
    }
}

#[test]
fn wrong_creature_type_wastes_the_slot_and_stays_secret() {
    for (spell, circle) in [("charm-person", 1), ("hold-person", 2)] {
        let (t, _dir, scene, player) = mage(&[spell]);
        beast(&t, &scene, "wolf", 7);
        beast(&t, &scene, "bandit", 8);
        let before = spent(&t);
        let (mut hers, mut masters) = (t.subscribe(), t.subscribe());
        t.act(&player, at(spell, "wolf", circle));
        let (hers, masters) = (seen(&mut hers, &player), seen(&mut masters, MASTER_ID));
        assert!(!denied(&hers), "{spell}: {hers:?}");
        assert!(states(&t, "wolf").is_empty(), "{spell}");
        assert_eq!(spent(&t), before + 1, "{spell}");
        assert!(chat(&masters).contains("не действует"), "{spell}");
        assert!(!chat(&hers).contains("не действует"), "{spell}");
        assert!(!chat(&hers).contains("зверь"), "{spell}");
        allowed(&t, &player, at(spell, "bandit", circle));
        assert!(!states(&t, "bandit").is_empty(), "{spell}");
    }
}

#[test]
fn turn_undead_touches_only_undead_and_ends_on_damage() {
    let (t, _dir, scene, player) = mage(&[]);
    cleric(&t, 2);
    beast(&t, &scene, "zombie", 7);
    beast(&t, &scene, "wolf", 8);
    allowed(&t, &player, turn());
    let on = states(&t, "zombie");
    assert!(on.contains(&"frightened".to_owned()), "{on:?}");
    assert!(on.contains(&"incapacitated".to_owned()), "{on:?}");
    assert!(states(&t, "wolf").is_empty());
    assert_eq!(
        t.lock()
            .token("zombie")
            .unwrap()
            .resource("hp")
            .unwrap()
            .current,
        200,
        "до 5-го уровня урона нет"
    );
    t.act(
        MASTER_ID,
        ClientMsg::ChangeHp {
            id: "zombie".into(),
            change: HpChange::Damage(1),
        },
    );
    assert!(states(&t, "zombie").is_empty());
}

#[test]
fn turning_ends_when_the_cleric_falls() {
    let (t, _dir, scene, player) = mage(&[]);
    cleric(&t, 2);
    beast(&t, &scene, "zombie", 7);
    allowed(&t, &player, turn());
    assert!(!states(&t, "zombie").is_empty());
    t.act(
        MASTER_ID,
        ClientMsg::ChangeHp {
            id: "caster".into(),
            change: HpChange::Damage(500),
        },
    );
    assert!(states(&t, "zombie").is_empty());
}

#[test]
fn sear_undead_burns_without_ending_the_turning() {
    let (t, _dir, scene, player) = mage(&[]);
    cleric(&t, 5);
    beast(&t, &scene, "zombie", 7);
    allowed(&t, &player, turn());
    assert!(
        t.lock()
            .token("zombie")
            .unwrap()
            .resource("hp")
            .unwrap()
            .current
            < 200
    );
    assert!(states(&t, "zombie").contains(&"frightened".to_owned()));
    // Каналов у жреца 5-го уровня два, третий раз — отказ.
    allowed(&t, &player, turn());
    let mut rx = t.subscribe();
    t.act(&player, turn());
    assert!(denied(&seen(&mut rx, &player)));
}

#[test]
fn divine_smite_needs_a_fresh_hit() {
    let (t, _dir, scene, player) = mage(&["divine-smite"]);
    beast(&t, &scene, "zombie", 6);
    let mut smite = cast("divine-smite", Some("1"));
    if let Dnd5eMsg::UseAction { target, .. } = &mut smite {
        *target = Some("zombie".into());
    }
    let mut rx = t.subscribe();
    t.act(&player, smite.clone());
    assert!(denied(&seen(&mut rx, &player)), "без попадания кары нет");
    for _ in 0..60 {
        let mut rx = t.subscribe();
        t.act(
            &player,
            Dnd5eMsg::Battle {
                action: Box::new(BattleAction::Attack {
                    source: "caster".into(),
                    target: "zombie".into(),
                    attack: AttackChoice::Weapon(0),
                }),
            },
        );
        let hit = seen(&mut rx, &player).iter().any(|m| {
            matches!(m, ServerMsg::Chat { entry }
                if matches!(&entry.body, ChatBody::Strike { outcome } if outcome.hit))
        });
        // Первый удар сам начинает бой, а ход решает кубик: тест не о нём.
        t.lock().combat = None;
        if hit {
            allowed(&t, &player, smite);
            return;
        }
    }
    panic!("ни одного попадания");
}

#[test]
fn dragon_slayer_is_a_weapon_of_the_chosen_kind() {
    let (t, _dir, _scene, _player) = mage(&[]);
    let inventory = |action| {
        allowed(
            &t,
            MASTER_ID,
            Dnd5eMsg::Inventory {
                hero: "mage".into(),
                action,
            },
        );
    };
    inventory(InventoryAction::Add {
        article: "magic/dragon-slayer".into(),
        quantity: 1,
    });
    let item = |t: &Table| {
        let hero = t.lock().characters.hero(0);
        let bag = hero.sheet.inventory.clone();
        bag.into_iter()
            .find(|i| i.item == "magic/dragon-slayer")
            .unwrap()
    };
    let id = item(&t).id;
    inventory(InventoryAction::Equip {
        item: id.clone(),
        equipped: true,
    });
    let attack = |t: &Table| {
        let hero = t.lock().characters.hero(0);
        let all = hero.derived.attacks.clone();
        all.into_iter()
            .find(|a| a.arm.as_deref() == Some("magic/dragon-slayer"))
            .unwrap()
    };
    assert!(attack(&t).damage.starts_with("1d8"));
    inventory(InventoryAction::WeaponBase {
        item: id,
        base: "greatsword".into(),
    });
    assert!(attack(&t).damage.starts_with("2d6"));
}

#[test]
fn only_the_master_learns_the_type() {
    let (t, _dir, scene, player) = mage(&[]);
    beast(&t, &scene, "zombie", 7);
    let ask = |who: &str, token: &str| {
        let mut rx = t.subscribe();
        t.act(
            who,
            Dnd5eMsg::TokenDefense {
                token: token.into(),
            },
        );
        format!("{:?}", seen(&mut rx, who))
    };
    assert!(ask(MASTER_ID, "zombie").contains("undead"));
    assert!(!ask(&player, "zombie").contains("undead"));
    assert!(!ask(&player, "caster").contains("humanoid"));
}

#[test]
fn media_library_mirrors_the_folder() {
    let (t, dir) = table();
    let assets = dir.path().join(rustforge_storage::ASSETS_DIR);
    // Папка сверяется, когда два раза подряд выглядит одинаково.
    let sync = || {
        t.sync_media();
        t.sync_media();
    };
    let names = || {
        let files = t.lock().media().files;
        files
            .into_iter()
            .map(|f| (f.name, f.folder, f.asset))
            .collect::<Vec<_>>()
    };
    sync();
    assert!(names().is_empty());
    std::fs::create_dir_all(assets.join("Карты")).unwrap();
    let picture = b"\x89PNG\r\n\x1a\n1";
    std::fs::write(assets.join("Карты/Таверна.png"), picture).unwrap();
    std::fs::write(assets.join("Thumbs.db"), b"x").unwrap();
    let mut rx = t.subscribe();
    sync();
    let msgs = seen(&mut rx, MASTER_ID);
    assert!(msgs.iter().any(|m| matches!(m, ServerMsg::Media { .. })));
    let list = names();
    assert_eq!(list.len(), 1);
    assert_eq!(
        (list[0].0.as_str(), list[0].1.as_str()),
        ("Таверна", "Карты")
    );
    let asset = list[0].2.clone();
    // Без перемен окно мастера не тревожим.
    let mut rx = t.subscribe();
    sync();
    assert!(seen(&mut rx, MASTER_ID).is_empty());

    t.act(
        MASTER_ID,
        ClientMsg::Media {
            action: MediaAction::Remove {
                asset: asset.clone(),
            },
        },
    );
    assert!(!assets.join(&asset).exists());
    assert!(names().is_empty());
    // Файл вернули из корзины — вернулись и название с папкой.
    std::fs::write(assets.join(&asset), picture).unwrap();
    sync();
    assert_eq!(names()[0].0, "Таверна");
    // Удалили в проводнике — пропал и в медиатеке.
    std::fs::remove_file(assets.join(&asset)).unwrap();
    let mut rx = t.subscribe();
    sync();
    assert!(!seen(&mut rx, MASTER_ID).is_empty());
    assert!(names().is_empty());
}

#[test]
fn player_attacks_again_after_the_master_returns_the_hero() {
    let (t, _dir, scene, player) = mage(&[]);
    beast(&t, &scene, "zombie", 6);
    let hp = || {
        let w = t.lock();
        w.token("zombie").unwrap().resource("hp").unwrap().current
    };
    let attack = || Dnd5eMsg::Battle {
        action: Box::new(BattleAction::Attack {
            source: "caster".into(),
            target: "zombie".into(),
            attack: AttackChoice::Weapon(0),
        }),
    };
    // Бьёт, пока не попадёт: урон применяется сам.
    let hit = |actor: &str| {
        let before = hp();
        for _ in 0..60 {
            allowed(&t, actor, attack());
            // Первый удар сам начинает бой, а ход решает кубик: тест не о нём.
            t.lock().combat = None;
            if hp() < before {
                return;
            }
        }
        panic!("урон не применился");
    };
    let control = |master_controlled| {
        allowed(
            &t,
            MASTER_ID,
            Dnd5eMsg::SetCharacterControl {
                id: "mage".into(),
                master_controlled,
            },
        );
    };
    hit(&player);
    control(true);
    let mut rx = t.subscribe();
    t.act(&player, attack());
    assert!(denied(&seen(&mut rx, &player)), "героем управляет мастер");
    hit(MASTER_ID);
    control(false);
    hit(&player);
}

#[test]
fn players_do_not_read_enemy_stat_blocks() {
    let (t, _dir, _scene, player) = mage(&[]);
    let titles = |player| {
        let w = t.lock();
        let list = w.wiki.catalog(player);
        list.into_iter().map(|a| a.id).collect::<Vec<_>>()
    };
    let has = |list: &[String], id: &str| list.iter().any(|x| x == id);
    let (master, players) = (titles(false), titles(true));
    assert!(has(&master, "monster/zombie") && !has(&players, "monster/zombie"));
    // Звери нужны друиду, правила и заклинания — всем.
    assert!(has(&players, "monster/wolf") && has(&players, "spell/fireball"));
    let open = |actor: &str, id: &str| {
        let mut rx = t.subscribe();
        t.act(actor, ClientMsg::WikiOpen { id: id.into() });
        !denied(&seen(&mut rx, actor))
    };
    assert!(!open(&player, "monster/zombie"));
    assert!(open(&player, "monster/wolf"));
    assert!(open(MASTER_ID, "monster/zombie"));
    // Картинка на токене врага от статьи не зависит.
    let w = t.lock();
    assert_eq!(
        w.wiki.monster_art().contains_key("zombie"),
        w.wiki.get("monster/zombie").unwrap().meta.art.is_some()
    );
}

/// Мастер поставил героя второй раз, а старый токен скрыл: действует открытый.
#[test]
fn hidden_copy_of_the_hero_does_not_block_the_player() {
    let (t, _dir, scene, player) = mage(&[]);
    beast(&t, &scene, "zombie", 8);
    let mut copy = draft("Маг", Some(&player), false);
    copy.character = Some("mage".into());
    (copy.col, copy.row) = (7, 5);
    put(&t, &scene, "copy", copy.clone());
    let mut old = copy;
    (old.col, old.row, old.hidden) = (5, 5, true);
    allowed(
        &t,
        MASTER_ID,
        ClientMsg::UpdateToken {
            id: "caster".into(),
            token: old,
        },
    );
    allowed(
        &t,
        &player,
        Dnd5eMsg::UseAction {
            hero: "mage".into(),
            action: "weapon:0".into(),
            target: Some("zombie".into()),
            placement: None,
            cell: None,
            choice: None,
        },
    );
}

/// «Аура жизни» (SRD 5.2.1): круг 30 фт идёт за заклинателем, союзники внутри
/// под защитой, враги и далёкие — нет; союзник с 0 хитов в начале хода — 1 хит.
#[test]
fn aura_of_life_covers_allies_and_revives_them() {
    let (t, _dir, scene, player) = mage(&["aura-of-life"]);
    let friend = |id: &str, col: i32, hp: u16| {
        let mut token = draft(id, Some(&player), false);
        (token.col, token.row) = (col, 5);
        token.resources.insert(
            "hp".into(),
            TokenHp {
                current: hp,
                max: 20,
                temp: 0,
            },
        );
        put(&t, &scene, id, token);
    };
    friend("near", 11, 20);
    friend("far", 12, 20);
    let other = t.join("Боря", "", "y").unwrap().player.id;
    new_hero(&t, &other, "fallen", CharacterStart::Random);
    t.act(
        &other,
        Dnd5eMsg::FinishCharacter {
            id: "fallen".into(),
        },
    );
    let mut fallen = draft("Боря", Some(&other), false);
    fallen.character = Some("fallen".into());
    (fallen.col, fallen.row) = (6, 5);
    put(&t, &scene, "down", fallen);
    beast(&t, &scene, "wolf", 7);
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene.clone(),
            group: false,
            surprised: Vec::new(),
        },
    );
    super::automation_tests::give_turn(&t, "caster");
    let hp = |id: &str| t.lock().token(id).unwrap().resource("hp").unwrap().current;
    // Герой случайный: орк с «Неукротимостью» первый раз остаётся
    // с 1 хитом и падает только со второго.
    for _ in 0..2 {
        if hp("down") > 0 {
            t.act(
                MASTER_ID,
                ClientMsg::ChangeHp {
                    id: "down".into(),
                    change: HpChange::Damage(hp("down")),
                },
            );
        }
    }
    assert_eq!(hp("down"), 0);
    allowed(&t, &player, cast("aura-of-life", None));
    let on = |id: &str| states(&t, id).contains(&"aura-of-life".to_owned());
    let area = || {
        let w = t.lock();
        let focus = w.token("caster").unwrap().concentration.clone();
        focus.and_then(|c| c.area)
    };
    let before = area().expect("круг на карте");
    assert_eq!(
        (before.label.as_str(), before.feet),
        ("Аура жизни · 30 фт", 33)
    );
    assert!(on("caster") && on("near") && on("down"));
    assert!(!on("far") && !on("wolf"));
    // Сопротивление некротическому урону даёт сам эффект рецепта.
    assert!(rustforge_dnd5e::magic::mods("aura-of-life").is_some_and(|m| m.resist == ["некрот"]));

    // Лежащий союзник получает ход и встаёт в его начале.
    super::automation_tests::give_turn(&t, "down");
    assert_eq!(hp("down"), 1);
    assert_eq!(hp("near"), 20);

    // Круг идёт за заклинателем: дальний вошёл, эффект у него появился.
    super::automation_tests::give_turn(&t, "caster");
    t.act(
        MASTER_ID,
        ClientMsg::MoveToken {
            id: "caster".into(),
            col: 6,
            row: 6,
        },
    );
    assert!(area().unwrap().x > before.x);
    assert!(on("far"));

    // Бой кончился — аура держится, пока не прервать концентрацию.
    t.act(MASTER_ID, ClientMsg::EndCombat);
    assert!(area().is_some() && on("near"));
    allowed(&t, &player, end_focus("caster"));
    assert!(area().is_none());
    assert!(!on("near") && !on("caster"));
}

/// Игрок не выдаёт заклинания готовому герою ни в книгу, ни даром; мастер — может.
#[test]
fn only_the_master_gives_spells_to_a_ready_hero() {
    let (t, _dir, _scene, player) = mage(&[]);
    let give = |who: &str| {
        let mut sheet = t.lock().characters.hero(0).sheet.clone();
        sheet.granted.push("fireball".into());
        sheet.spells.push("shield".into());
        t.act(
            who,
            Dnd5eMsg::UpdateCharacter {
                id: "mage".into(),
                sheet: Box::new(sheet),
            },
        );
        t.lock().characters.hero(0).sheet.clone()
    };
    let before = t.lock().characters.hero(0).sheet.clone();
    let after = give(&player);
    assert!(after.granted.is_empty());
    assert_eq!(after.spells, before.spells);
    assert_eq!(give(MASTER_ID).granted, ["fireball"]);
}

fn end_focus(token: &str) -> Dnd5eMsg {
    Dnd5eMsg::Battle {
        action: Box::new(BattleAction::EndConcentration {
            token: token.into(),
        }),
    }
}

/// «Танцующие огоньки» гаснут вместе с концентрацией, свой факел остаётся.
#[test]
fn concentration_light_goes_out_with_the_spell() {
    use rustforge_protocol::vision::TokenVision;
    let (t, _dir, _scene, player) = mage(&["dancing-lights", "blur"]);
    let sight = || t.lock().token("caster").unwrap().vision;
    let before = sight();
    allowed(&t, &player, cast("dancing-lights", None));
    assert_eq!(sight().map(|v| v.dim), Some(10));
    allowed(&t, &player, end_focus("caster"));
    assert_eq!(sight(), before);

    // Срок вышел сам: концентрация пропала без «прервать».
    allowed(&t, &player, cast("dancing-lights", None));
    {
        let mut w = t.lock();
        let (si, ti) = w.find_token("caster").unwrap();
        w.scenes[si].tokens[ti].concentration = None;
    }
    allowed(&t, &player, cast("blur", None));
    assert_eq!(sight(), before);

    // Повтор и смена заклинания: свет не копится и тоже гаснет.
    allowed(&t, &player, cast("dancing-lights", None));
    allowed(&t, &player, cast("dancing-lights", None));
    allowed(&t, &player, cast("blur", None));
    assert_eq!(sight(), before);

    let torch = TokenVision {
        bright: 20,
        dim: 40,
        flame: true,
        ..Default::default()
    };
    {
        let mut w = t.lock();
        let (si, ti) = w.find_token("caster").unwrap();
        w.scenes[si].tokens[ti].vision = Some(torch);
    }
    allowed(&t, &player, cast("dancing-lights", None));
    allowed(&t, &player, end_focus("caster"));
    assert_eq!(sight(), Some(torch));
}

/// Концентрация у героя одна, даже если у него два токена.
#[test]
fn hero_with_two_tokens_holds_one_concentration() {
    let (t, _dir, scene, player) = mage(&["dancing-lights"]);
    let mut twin = draft("Маг", Some(&player), false);
    twin.character = Some("mage".into());
    (twin.col, twin.row) = (9, 9);
    put(&t, &scene, "twin", twin);
    {
        // Мир прошлой версии: концентрация на обоих токенах.
        let mut w = t.lock();
        for id in ["caster", "twin"] {
            let (si, ti) = w.find_token(id).unwrap();
            w.scenes[si].tokens[ti].concentration =
                Some(rustforge_protocol::combat::Concentration {
                    area: None,
                    traits: Default::default(),
                    spell: "Размытый образ".into(),
                    until_round: 10,
                    level: 2,
                });
        }
    }
    let held = || {
        let w = t.lock();
        ["caster", "twin"]
            .iter()
            .filter(|id| w.token(id).unwrap().concentration.is_some())
            .count()
    };
    assert_eq!(held(), 2);
    allowed(&t, &player, cast("dancing-lights", None));
    assert_eq!(held(), 1);
    allowed(&t, &player, end_focus("twin"));
    assert_eq!(held(), 0);
}
