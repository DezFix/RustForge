//! Случаи, найденные при проверке кода: видимость, порядок хода, крупные цели.

use super::*;
use rustforge_protocol::combat::{HpChange, TokenHp};

fn with_hp(mut token: TokenDraft, max: u16) -> TokenDraft {
    token.resources.insert(
        "hp".into(),
        TokenHp {
            current: max,
            max,
            temp: 0,
        },
    );
    token
}

fn put(t: &Table, scene: &str, id: &str, token: TokenDraft) {
    t.act(
        MASTER_ID,
        ClientMsg::CreateToken {
            scene_id: scene.into(),
            id: Some(id.into()),
            token,
        },
    );
}

#[test]
fn clearing_players_does_not_leak_tokens_of_other_scenes() {
    let (t, _dir) = table();
    let gone = t.join("Старый", "", "one").unwrap();
    let viewer = t.join("Новый", "", "two").unwrap().player.id;
    let campaign = t.campaigns()[0].id.clone();
    t.act(
        MASTER_ID,
        ClientMsg::CreateScene {
            campaign_id: campaign,
            id: Some("secret".into()),
            name: "Тайная".into(),
        },
    );
    put(
        &t,
        "secret",
        "spy",
        draft("Шпион", Some(&gone.player.id), false),
    );
    t.leave(&gone.player.id, gone.conn);
    let mut rx = t.subscribe();
    t.act(MASTER_ID, ClientMsg::ClearPlayers);
    let msgs = seen(&mut rx, &viewer);
    assert!(
        !msgs
            .iter()
            .any(|m| matches!(m, ServerMsg::TokenUpsert { .. })),
        "{msgs:?}"
    );
}

#[test]
fn leaving_combat_on_own_turn_passes_it_to_the_next() {
    let (t, _dir) = table();
    let scene = active(&t);
    for (i, id) in ["a", "b", "c"].into_iter().enumerate() {
        let mut token = with_hp(draft(id, None, false), 10);
        token.col = i as i32 * 2;
        put(&t, &scene, id, token);
    }
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene,
            group: false,
            surprised: Vec::new(),
        },
    );
    let order: Vec<String> = t
        .snapshot(MASTER_ID, None)
        .combat
        .unwrap()
        .order
        .iter()
        .map(|x| x.token.clone())
        .collect();
    t.act(MASTER_ID, ClientMsg::NextTurn);
    t.act(
        MASTER_ID,
        ClientMsg::LeaveCombat {
            token: order[1].clone(),
        },
    );
    let combat = t.snapshot(MASTER_ID, None).combat.unwrap();
    assert_eq!(combat.order.len(), 2);
    assert_eq!(combat.turn.as_deref(), Some(order[2].as_str()));
    assert_eq!(combat.round, 1);
}

#[test]
fn scene_with_a_fight_is_not_deleted() {
    let (t, _dir) = table();
    let campaign = t.campaigns()[0].id.clone();
    t.act(
        MASTER_ID,
        ClientMsg::CreateScene {
            campaign_id: campaign,
            id: Some("arena".into()),
            name: "Арена".into(),
        },
    );
    put(&t, "arena", "a", with_hp(draft("a", None, false), 10));
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: "arena".into(),
            group: false,
            surprised: Vec::new(),
        },
    );
    let delete = || ClientMsg::DeleteScene {
        scene_id: "arena".into(),
    };
    t.act(MASTER_ID, delete());
    assert!(t.lock().scene("arena").is_some());
    t.act(MASTER_ID, ClientMsg::EndCombat);
    t.act(MASTER_ID, delete());
    assert!(t.lock().scene("arena").is_none());
}

/// Герой в клетке 1:1, цель 2×2 занимает соседние клетки 2–3.
#[test]
fn melee_reaches_an_adjacent_large_creature() {
    let (t, _dir) = table();
    let scene = active(&t);
    let player = t.join("Игрок", "", "x").unwrap().player.id;
    new_hero(&t, &player, "hero", CharacterStart::Random);
    {
        let mut w = t.lock();
        let mut hero = w.characters.hero(0);
        // Без оружия остаётся безоружный удар с досягаемостью 5 футов.
        hero.sheet.inventory.clear();
        hero.derived = rustforge_dnd5e::hero::derive(&hero.sheet);
        w.characters[0] = hero.to_record().unwrap();
    }
    let mut hero = draft("Герой", Some(&player), false);
    hero.character = Some("hero".into());
    (hero.col, hero.row) = (1, 1);
    put(&t, &scene, "hero-token", hero);
    let mut ogre = with_hp(draft("Огр", None, false), 200);
    (ogre.size, ogre.col, ogre.row) = (2, 2, 1);
    put(&t, &scene, "ogre", ogre);
    let strike = || Dnd5eMsg::UseAction {
        hero: "hero".into(),
        action: "weapon:0".into(),
        target: Some("ogre".into()),
        placement: None,
        cell: None,
        choice: None,
    };
    let mut rx = t.subscribe();
    t.act(&player, strike());
    let msgs = seen(&mut rx, &player);
    assert!(!denied(&msgs), "{msgs:?}");

    // Через клетку 5 футов уже не достают.
    t.act(MASTER_ID, ClientMsg::EndCombat);
    t.lock().scenes[0]
        .tokens
        .iter_mut()
        .find(|t| t.id == "ogre")
        .unwrap()
        .col = 3;
    let mut rx = t.subscribe();
    t.act(&player, strike());
    assert!(denied(&seen(&mut rx, &player)));
}

/// SRD 5.2.1: оставшийся урон не меньше максимума хитов — мгновенная смерть.
#[test]
fn massive_damage_kills_a_hero_outright() {
    let (t, _dir) = table();
    let scene = active(&t);
    let player = t.join("Игрок", "", "x").unwrap().player.id;
    new_hero(&t, &player, "hero", CharacterStart::Random);
    {
        // Орк с «Неукротимостью» остался бы на ногах с одним хитом.
        let mut w = t.lock();
        let mut hero = w.characters.hero(0);
        hero.sheet.species = "human".into();
        hero.sheet.lineage.clear();
        hero.derived = rustforge_dnd5e::hero::derive(&hero.sheet);
        w.characters[0] = hero.to_record().unwrap();
    }
    let mut hero = draft("Герой", Some(&player), false);
    hero.character = Some("hero".into());
    put(&t, &scene, "hero-token", hero);
    let health = || t.lock().token("hero-token").unwrap().health.clone();
    let max = t
        .lock()
        .token("hero-token")
        .unwrap()
        .resource("hp")
        .unwrap()
        .max;
    t.resolve_hp("hero-token", HpChange::Damage(max * 2 - 1))
        .unwrap();
    assert_eq!(health().as_deref(), Some("Без сознания"));
    t.resolve_hp("hero-token", HpChange::Heal(max)).unwrap();
    t.resolve_hp("hero-token", HpChange::Damage(max * 2))
        .unwrap();
    assert_eq!(health().as_deref(), Some("Мёртв"));
}
