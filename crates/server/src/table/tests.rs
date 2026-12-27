use std::sync::Arc;

use rustforge_protocol::{
    Audience, ChatBody, ClientMsg, MASTER_ID, MAX_NAME_LEN, NoteDraft, Portrait, RejectReason,
    ServerMsg, TokenDraft,
};
use rustforge_storage::Store;
use tokio::sync::broadcast;

use rustforge_dnd5e::actions::{
    BattleAction as Battle5e, CharacterStart, EconomyAction, SheetRoll,
};
use rustforge_dnd5e::{Dnd5eEvent, Dnd5eMsg};

use super::movement::TrapScene;
use super::{Outbound, Table};

mod action_tests;
mod audit_tests;
mod automation_tests;
mod campaign_tests;
mod class_tests;
mod flight_tests;
mod forge_tests;
mod kinds_tests;
mod legendary_tests;
mod level_tests;
mod limits_tests;
mod loot_tests;
mod macro_tests;
mod magic_tests;
mod master_tests;
mod multi_tests;
mod own_tests;
mod reaction_tests;
mod resist_tests;
mod review_tests;
mod safety_tests;
mod spell_catalog_tests;
mod turn_tests;
mod worn_tests;

/// Герои мира — JSON ядра; тесты разбирают их в лист D&D.
trait HeroList {
    fn hero(&self, index: usize) -> rustforge_dnd5e::sheet::Character;
    fn heroes(&self) -> Vec<rustforge_dnd5e::sheet::Character>;
}

impl HeroList for [rustforge_protocol::ActorRecord] {
    fn hero(&self, index: usize) -> rustforge_dnd5e::sheet::Character {
        self[index].parse().unwrap()
    }

    fn heroes(&self) -> Vec<rustforge_dnd5e::sheet::Character> {
        self.iter().map(|c| c.parse().unwrap()).collect()
    }
}

/// Событие D&D внутри `ServerMsg::System`.
fn event(msg: &ServerMsg) -> Option<Dnd5eEvent> {
    match msg {
        ServerMsg::System(value) => serde_json::from_value(value.clone()).ok(),
        _ => None,
    }
}

/// D&D 5e из `rules.wasm` для тестов стола.
fn dnd5e() -> Arc<dyn rustforge_system_api::GameSystem> {
    rustforge_systems::dev::dnd5e()
}

fn table() -> (Arc<Table>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    (Table::open(store, dnd5e()).unwrap(), dir)
}

fn draft(name: &str, owner: Option<&str>, hidden: bool) -> TokenDraft {
    TokenDraft {
        name: name.into(),
        col: 1,
        row: 1,
        size: 1,
        color: "#7a2a1f".into(),
        owner: owner.map(Into::into),
        hidden,
        character: None,
        resources: Default::default(),
        bars: Vec::new(),
        legacy_hp: None,
        conditions: Vec::new(),
        stat: None,
        image: None,
        vision: None,
        template: None,
        aura: None,
        facing: None,
        disposition: None,
    }
}

fn active(t: &Table) -> String {
    t.snapshot(MASTER_ID, None).content.scene.id
}

fn create(t: &Table, scene: &str, d: TokenDraft) {
    t.act(
        MASTER_ID,
        ClientMsg::CreateToken {
            scene_id: scene.into(),
            id: None,
            token: d,
        },
    );
}

/// Все события, накопленные в подписке, глазами `viewer`.
fn seen(rx: &mut broadcast::Receiver<Arc<Outbound>>, viewer: &str) -> Vec<ServerMsg> {
    let mut out = Vec::new();
    while let Ok(o) = rx.try_recv() {
        out.extend(o.for_viewer(viewer, rustforge_systems::dev::shared_dnd5e()));
    }
    out
}

fn denied(msgs: &[ServerMsg]) -> bool {
    msgs.iter().any(|m| matches!(m, ServerMsg::Denied { .. }))
}

fn ready_hero(t: &Table, player: &str) -> rustforge_dnd5e::sheet::Character {
    let mut rng = fastrand::Rng::with_seed(3);
    let sheet = rustforge_dnd5e::hero::random_sheet(&mut rng, &[]);
    t.act(
        player,
        Dnd5eMsg::CreateCharacter {
            id: None,
            start: CharacterStart::Import {
                sheet: Box::new(sheet),
            },
        },
    );
    t.snapshot(MASTER_ID, None).characters[0].parse().unwrap()
}

#[test]
fn random_hero_is_ready_but_waits_for_master_and_player_has_only_one() {
    let (t, _dir) = table();
    let player = t.join("Игрок", "", "one").unwrap().player.id;
    t.act(
        &player,
        Dnd5eMsg::CreateCharacter {
            id: Some("hero".into()),
            start: CharacterStart::Random,
        },
    );
    let view = t.snapshot(MASTER_ID, None);
    assert_eq!(view.heroes.len(), 1);
    assert!(!view.heroes[0].draft);
    assert!(!view.heroes[0].approved);

    let mut rx = t.subscribe();
    t.act(
        &player,
        Dnd5eMsg::CreateCharacter {
            id: Some("second".into()),
            start: CharacterStart::Random,
        },
    );
    assert!(denied(&seen(&mut rx, &player)));

    t.act(
        &player,
        Dnd5eMsg::SheetRoll {
            id: "hero".into(),
            roll: SheetRoll::Ability {
                ability: rustforge_dnd5e::srd::Ability::Str,
            },
            audience: Audience::Public,
        },
    );
    assert!(denied(&seen(&mut rx, &player)));

    t.act(MASTER_ID, Dnd5eMsg::ApproveCharacter { id: "hero".into() });
    assert!(t.snapshot(MASTER_ID, None).heroes[0].approved);
}

#[test]
fn master_sees_scene_through_controlled_hero_eyes() {
    use rustforge_protocol::vision::{WallBlocks, WallDraft};

    let (t, _dir) = table();
    let scene = active(&t);
    let player = t.join("Игрок", "", "eyes").unwrap().player.id;
    let hero = ready_hero(&t, &player);
    t.act(
        MASTER_ID,
        Dnd5eMsg::ApproveCharacter {
            id: hero.id.clone(),
        },
    );
    let mut token = draft("Герой", Some(&player), false);
    token.character = Some(hero.id.clone());
    create(&t, &scene, token);
    t.act(
        MASTER_ID,
        ClientMsg::CreateWall {
            scene_id: scene,
            id: Some("wall".into()),
            wall: WallDraft {
                x1: 140.0,
                y1: 70.0,
                x2: 140.0,
                y2: 140.0,
                blocks: WallBlocks::default(),
                door: None,
            },
        },
    );
    assert!(!t.snapshot(MASTER_ID, None).content.walls.is_empty());
    let mut rx = t.subscribe();
    let mut others = t.subscribe();
    t.act(
        MASTER_ID,
        Dnd5eMsg::SetCharacterControl {
            id: hero.id.clone(),
            master_controlled: true,
        },
    );
    // Мастер получает и всю сцену, и вид глазами героя: без стен, с его зрением.
    let eyes_of = |msgs: &[ServerMsg]| {
        msgs.iter().rev().find_map(|m| match m {
            ServerMsg::Eyes { content } => Some(content.clone()),
            _ => None,
        })
    };
    let sent = eyes_of(&seen(&mut rx, MASTER_ID)).expect("вид не отправлен");
    let sent = sent.expect("вид пуст");
    assert!(sent.walls.is_empty());
    assert!(eyes_of(&seen(&mut others, &player)).is_none());
    let view = t.snapshot(MASTER_ID, None);
    assert!(!view.content.walls.is_empty());
    assert_eq!(view.eyes.as_deref(), Some(&*sent));
    assert!(t.snapshot(&player, None).eyes.is_none());
    // Движение героя обновляет вид сразу, без запроса снимка.
    let token = sent
        .tokens
        .iter()
        .find(|x| x.character.as_deref() == Some(hero.id.as_str()))
        .unwrap()
        .clone();
    t.act(
        MASTER_ID,
        ClientMsg::MoveToken {
            id: token.id.clone(),
            col: token.col,
            row: token.row + 1,
        },
    );
    let moved = eyes_of(&seen(&mut rx, MASTER_ID)).flatten().unwrap();
    assert!(
        moved
            .tokens
            .iter()
            .any(|x| x.id == token.id && x.row == token.row + 1)
    );
    t.act(
        MASTER_ID,
        Dnd5eMsg::SetCharacterControl {
            id: hero.id,
            master_controlled: false,
        },
    );
    assert_eq!(eyes_of(&seen(&mut rx, MASTER_ID)), Some(None));
    assert!(t.snapshot(MASTER_ID, None).eyes.is_none());
}

#[test]
fn level_up_after_long_rest_is_a_house_rule() {
    use rustforge_dnd5e::actions::ProgressAction;
    use rustforge_protocol::progress::{RestKind, RestTarget};

    let (t, _dir) = table();
    let player = t.join("Игрок", "", "rest").unwrap().player.id;
    let hero = ready_hero(&t, &player);
    let give_xp = |xp: u32| {
        let mut sheet = t.snapshot(MASTER_ID, None).characters.hero(0).sheet.clone();
        sheet.xp = xp;
        t.act(
            MASTER_ID,
            Dnd5eMsg::UpdateCharacter {
                id: hero.id.clone(),
                sheet: Box::new(sheet),
            },
        );
    };
    let level_up = || Dnd5eMsg::LevelUp {
        id: hero.id.clone(),
        roll_hp: false,
        class: String::new(),
        subclass: None,
        cantrips: None,
        spells: None,
        base: None,
        feats: None,
        expertise: None,
        skills: None,
        masteries: None,
        options: None,
    };
    let mut rx = t.subscribe();
    // По SRD 5.2.1 хватает опыта: правило выключено по умолчанию.
    give_xp(300);
    t.act(&player, level_up());
    assert!(!denied(&seen(&mut rx, &player)));
    assert_eq!(
        t.snapshot(MASTER_ID, None).characters.hero(0).sheet.level,
        2
    );
    // Домашнее правило включает только мастер.
    t.act(&player, Dnd5eMsg::SetLevelAfterRest { enabled: true });
    assert!(denied(&seen(&mut rx, &player)));
    t.act(MASTER_ID, Dnd5eMsg::SetLevelAfterRest { enabled: true });
    give_xp(900);
    t.act(&player, level_up());
    assert!(denied(&seen(&mut rx, &player)));
    t.act(
        MASTER_ID,
        Dnd5eMsg::Progress {
            action: ProgressAction::Rest {
                kind_of_rest: RestKind::Long,
                heroes: vec![RestTarget {
                    hero: hero.id.clone(),
                    dice: 0,
                    recovery: None,
                    other_dice: Default::default(),
                }],
            },
        },
    );
    t.act(&player, level_up());
    assert!(!denied(&seen(&mut rx, &player)));
    assert_eq!(
        t.snapshot(MASTER_ID, None).characters.hero(0).sheet.level,
        3
    );
}

#[test]
fn scene_folders_and_surfaces_are_master_only() {
    use rustforge_protocol::SurfaceKind;

    let (t, _dir) = table();
    let scene = active(&t);
    let player = t.join("Игрок", "", "terrain").unwrap().player.id;
    t.act(
        MASTER_ID,
        ClientMsg::SetSceneFolder {
            scene_id: scene.clone(),
            folder: Some("Подготовка".into()),
        },
    );
    assert_eq!(
        t.snapshot(MASTER_ID, None).library.unwrap().scenes[0]
            .folder
            .as_deref(),
        Some("Подготовка")
    );
    t.act(
        MASTER_ID,
        ClientMsg::SetSurface {
            scene_id: scene.clone(),
            cells: vec![[1, 1], [2, 1]],
            kind: Some(SurfaceKind::Slow),
        },
    );
    assert_eq!(t.snapshot(MASTER_ID, None).content.scene.surfaces.len(), 2);
    let mut rx = t.subscribe();
    t.act(
        &player,
        ClientMsg::SetSceneFolder {
            scene_id: scene.clone(),
            folder: None,
        },
    );
    t.act(
        &player,
        ClientMsg::SetSurface {
            scene_id: scene,
            cells: vec![[3, 3]],
            kind: Some(SurfaceKind::Ice),
        },
    );
    assert!(denied(&seen(&mut rx, &player)));
}

#[test]
fn difficult_terrain_preview_matches_spent_movement() {
    let (t, _dir) = table();
    let scene = active(&t);
    let owner = t.join("Игрок", "", "terrain").unwrap().player.id;
    let id = "walker".to_owned();
    t.act(
        MASTER_ID,
        ClientMsg::CreateToken {
            scene_id: scene.clone(),
            id: Some(id.clone()),
            token: draft("Герой", Some(&owner), false),
        },
    );
    t.act(
        MASTER_ID,
        ClientMsg::SetSurface {
            scene_id: scene.clone(),
            cells: vec![[2, 1]],
            kind: Some(rustforge_protocol::SurfaceKind::Slow),
        },
    );
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene,
            group: false,
            surprised: Vec::new(),
        },
    );
    let before = t.snapshot(&owner, None).movement.unwrap().remaining;
    let mut rx = t.subscribe();
    t.act(
        &owner,
        ClientMsg::PreviewPath {
            id: id.clone(),
            col: 2,
            row: 1,
        },
    );
    assert!(seen(&mut rx, &owner).iter().any(|m| matches!(
        m,
        ServerMsg::PathPreview {
            feet: 10,
            reachable: true,
            ..
        }
    )));
    t.act(&owner, ClientMsg::MoveToken { id, col: 2, row: 1 });
    assert_eq!(
        t.snapshot(&owner, None).movement.unwrap().remaining,
        before - 10
    );
}

#[test]
fn free_path_is_straight_on_open_grid() {
    let (t, _dir) = table();
    let scene = active(&t);
    create(&t, &scene, draft("Ходок", None, false));
    let inner = t.lock();
    let sd = inner.active_scene();
    let token = &sd.tokens[0];
    let path = inner.free_path(sd, token, [6, 1]).expect("путь");
    let expected: Vec<[i32; 2]> = (1..=6).map(|col| [col, 1]).collect();
    assert_eq!(path, expected);
}

#[test]
fn hero_attack_on_npc_starts_combat_even_on_miss() {
    let (t, _dir) = table();
    let scene = active(&t);
    let player = t.join("Игрок", "", "combat-start").unwrap().player.id;
    new_hero(&t, &player, "hero", CharacterStart::Random);
    let mut hero = draft("Герой", Some(&player), false);
    hero.character = Some("hero".into());
    let mut npc = draft("Житель", None, false);
    npc.col = 2;
    npc.resources.insert(
        "hp".into(),
        rustforge_protocol::combat::TokenHp {
            // Keep this participant alive even on a critical hit.
            current: 100,
            max: 100,
            temp: 0,
        },
    );
    for (id, token) in [("hero-token", hero), ("npc", npc)] {
        t.act(
            MASTER_ID,
            ClientMsg::CreateToken {
                scene_id: scene.clone(),
                id: Some(id.into()),
                token,
            },
        );
    }
    let mut rx = t.subscribe();
    t.act(
        &player,
        Dnd5eMsg::UseAction {
            hero: "hero".into(),
            action: "weapon:0".into(),
            target: Some("npc".into()),
            placement: None,
            cell: None,
            choice: None,
        },
    );
    let msgs = seen(&mut rx, &player);
    assert!(!denied(&msgs), "{msgs:?}");
    let combat = t.snapshot(MASTER_ID, None).combat.expect("бой начался");
    assert!(combat.order.iter().any(|c| c.token == "npc"));
    assert!(combat.order.iter().any(|c| c.token == "hero-token"));
}

#[test]
fn master_clears_offline_players() {
    let (t, _dir) = table();
    let first = t.join("Старый", "", "one").unwrap();
    let second = t.join("Новый", "", "two").unwrap();
    t.leave(&first.player.id, first.conn);
    t.act(MASTER_ID, ClientMsg::ClearPlayers);
    let roster = t.snapshot(MASTER_ID, None).roster;
    assert_eq!(roster.len(), 1);
    assert_eq!(roster[0].id, second.player.id);
    assert!(roster[0].online);
}

#[test]
fn master_shows_image_to_everyone() {
    let (t, _dir) = table();
    let player = t.join("Игрок", "", "image").unwrap().player.id;
    let asset = t.put_asset(b"not really an image", "png").unwrap();
    t.act(
        MASTER_ID,
        ClientMsg::ShowImage {
            asset: Some(asset.clone()),
            to: Vec::new(),
            keep: false,
        },
    );
    assert_eq!(
        t.snapshot(&player, None).shown_image.as_deref(),
        Some(asset.as_str())
    );
    let mut rx = t.subscribe();
    t.act(
        &player,
        ClientMsg::ShowImage {
            asset: Some(asset.clone()),
            to: Vec::new(),
            keep: false,
        },
    );
    assert!(denied(&seen(&mut rx, &player)));
    t.act(
        MASTER_ID,
        ClientMsg::ShowImage {
            asset: None,
            to: Vec::new(),
            keep: false,
        },
    );
    assert!(t.snapshot(&player, None).shown_image.is_none());
}

#[test]
fn player_cannot_change_inspiration() {
    let (t, _dir) = table();
    let player = t.join("Игрок", "", "insp").unwrap().player.id;
    let hero = ready_hero(&t, &player);
    let mut sheet = hero.sheet.clone();
    sheet.inspiration = true;
    t.act(
        &player,
        Dnd5eMsg::UpdateCharacter {
            id: hero.id.clone(),
            sheet: Box::new(sheet),
        },
    );
    let after: rustforge_dnd5e::sheet::Character =
        t.snapshot(MASTER_ID, None).characters[0].parse().unwrap();
    assert!(!after.sheet.inspiration);
}

#[test]
fn player_cannot_grant_catalog_items() {
    let (t, _dir) = table();
    let player = t.join("Игрок", "", "catalog").unwrap().player.id;
    let hero = ready_hero(&t, &player);
    let mut rx = t.subscribe();
    t.act(
        &player,
        Dnd5eMsg::Inventory {
            hero: hero.id.clone(),
            action: rustforge_dnd5e::actions::InventoryAction::Add {
                article: "item/halberd".into(),
                quantity: 1,
            },
        },
    );
    assert!(denied(&seen(&mut rx, &player)));
}

#[test]
fn chest_cannot_be_opened_from_afar() {
    let (t, _dir) = table();
    let scene = active(&t);
    let player = t.join("Игрок", "", "chest").unwrap().player.id;
    ready_hero(&t, &player);
    create(&t, &scene, draft("Герой", Some(&player), false));
    t.act(
        MASTER_ID,
        Dnd5eMsg::Economy {
            action: Box::new(EconomyAction::CreateChest {
                id: Some("far".into()),
                scene: scene.clone(),
                x: 900.0,
                y: 900.0,
            }),
        },
    );
    t.act(
        MASTER_ID,
        Dnd5eMsg::Economy {
            action: Box::new(EconomyAction::SetLoot {
                chest: "far".into(),
                article: "item/halberd".into(),
                quantity: 1,
            }),
        },
    );
    let mut rx = t.subscribe();
    t.act(
        &player,
        Dnd5eMsg::Economy {
            action: Box::new(EconomyAction::OpenChest {
                chest: "far".into(),
            }),
        },
    );
    assert!(denied(&seen(&mut rx, &player)));
}

#[test]
fn dead_heroes_do_not_roll_initiative() {
    let (t, _dir) = table();
    let scene = active(&t);
    let mut dead = draft("Мёртвый", None, false);
    dead.resources.insert(
        "hp".into(),
        rustforge_protocol::combat::TokenHp {
            current: 1,
            max: 10,
            temp: 0,
        },
    );
    create(&t, &scene, dead);
    create(&t, &scene, draft("Живой", None, false));
    let dead_id = t.snapshot(MASTER_ID, None).content.tokens[0].id.clone();
    t.resolve_hp(&dead_id, rustforge_protocol::combat::HpChange::Damage(5))
        .unwrap();
    let live = t
        .snapshot(MASTER_ID, None)
        .content
        .tokens
        .into_iter()
        .find(|t| t.name == "Живой")
        .unwrap()
        .id;
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene,
            group: false,
            surprised: Vec::new(),
        },
    );
    let order = t.snapshot(MASTER_ID, None).combat.expect("combat").order;
    assert_eq!(order.len(), 1);
    assert_eq!(order[0].token, live);
}

#[test]
fn master_creates_wondrous_item_article() {
    let (t, _dir) = table();
    let mut rx = t.subscribe();
    let msg: ClientMsg = serde_json::from_value(serde_json::json!({
        "type": "wikiSave",
        "id": "world/chudesny",
        "draft": {
            "section": "homebrew",
            "title": "Чудесный предмет",
            "summary": "",
            "body": "",
            "visible": false,
            "pages": [],
            "item": {
                "kind": "Чудесный предмет",
                "rarity": "необычный",
                "attunement": false,
                "maxCharges": 0,
                "initialCharges": null,
                "consumable": false,
                "formula": null,
                "effect": null,
                "image": null,
                "weightTenths": 0,
                "cost": "",
                "damage": null,
                "armor": null
            }
        }
    }))
    .unwrap();
    t.act(MASTER_ID, msg);
    let msgs = seen(&mut rx, MASTER_ID);
    assert!(!denied(&msgs), "{msgs:?}");
    let article = msgs
        .iter()
        .find_map(|m| match m {
            ServerMsg::WikiArticle { article } if article.meta.id == "world/chudesny" => {
                Some(article)
            }
            _ => None,
        })
        .expect("article");
    assert!(
        article
            .usage
            .system
            .get::<serde_json::Value>("item")
            .is_some(),
        "item lost: {article:?}"
    );
}

#[test]
fn trap_stops_a_walk_once_and_stays_spent_after_reopening() {
    use rustforge_protocol::NoteMechanism;
    let (t, dir) = table();
    let scene = active(&t);
    let player = t.join("Игрок", "", "trap").unwrap().player.id;
    create(&t, &scene, draft("Путник", Some(&player), false));
    let id = t.snapshot(MASTER_ID, None).content.tokens[0].id.clone();
    let action = ClientMsg::CreateNote {
        scene_id: scene.clone(),
        id: Some("trap".into()),
        note: NoteDraft {
            x: 175.0,
            y: 105.0,
            title: "Руна".into(),
            text: String::new(),
            mechanism: Some(NoteMechanism::Trap {
                armed: true,
                found: None,
            }),
        },
    };
    t.act(&player, action.clone());
    assert!(t.snapshot(MASTER_ID, None).notes.is_empty());
    t.act(MASTER_ID, action);
    let walk = ClientMsg::MoveToken { id, col: 4, row: 1 };
    let mover = t.snapshot(MASTER_ID, None).content.tokens[0].clone();
    let mut path = vec![[1, 1], [2, 1], [3, 1], [4, 1]];
    assert_eq!(
        t.lock().scenes[0].stop_at_trap(&mover, &mut path, &|_, _| true),
        vec![0]
    );
    assert_eq!(path.last(), Some(&[2, 1]));
    t.act(
        &player,
        ClientMsg::MoveToken {
            id: mover.id.clone(),
            col: 2,
            row: 1,
        },
    );
    assert!(t.snapshot(&player, None).notes.is_empty());
    drop(t);
    let t = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
    assert!(matches!(
        t.snapshot(MASTER_ID, None).notes[0].mechanism,
        Some(NoteMechanism::Trap { armed: false, .. })
    ));
    t.act(&player, walk);
    assert_eq!(t.snapshot(MASTER_ID, None).content.tokens[0].col, 4);
}

#[test]
fn travel_resumes_a_saved_route_after_a_tactical_encounter_without_leaking_details() {
    use rustforge_protocol::travel::*;

    let (table, dir) = table();
    let world = active(&table);
    let campaign = table.snapshot(MASTER_ID, None).content.scene.campaign_id;
    let player = table.join("Аня", "", "x").unwrap().player.id;
    table.act(
        MASTER_ID,
        ClientMsg::CreateScene {
            campaign_id: campaign,
            id: Some("ambush".into()),
            name: "Старая дорога".into(),
        },
    );
    let send = |t: &Table, actor: &str, action| {
        t.act(
            actor,
            ClientMsg::Travel {
                action: Box::new(action),
            },
        )
    };
    send(
        &table,
        MASTER_ID,
        TravelAction::SetMapKind {
            scene: world.clone(),
            map_kind: MapKind::World,
        },
    );
    let point = |id: &str, x| TravelPoint {
        id: id.into(),
        name: id.into(),
        x,
        y: 0.5,
        region: None,
        tactical: Some("ambush".into()),
    };
    let config = WorldMapConfig {
        points: vec![point("village", 0.22), point("ford", 0.75)],
        routes: vec![TravelRoute {
            id: "path".into(),
            from: "village".into(),
            to: "ford".into(),
            minutes: 90,
            region: Some("forest".into()),
        }],
        regions: vec![TravelRegion {
            id: "forest".into(),
            name: "Скрытая таблица".into(),
            travel_every: 60,
            rest_every: 0,
            chance: 100,
            encounters: vec![EncounterOption {
                name: "Засада".into(),
                tactical: Some("ambush".into()),
            }],
            table: None,
        }],
        start: Some("village".into()),
        party: Vec::new(),
    };
    send(
        &table,
        MASTER_ID,
        TravelAction::SaveMap {
            scene: world.clone(),
            config,
        },
    );
    let move_it = || TravelAction::Move {
        scene: world.clone(),
        route: "path".into(),
        origin: "village".into(),
    };
    let mut events = table.subscribe();
    send(&table, &player, move_it());
    assert!(denied(&seen(&mut events, &player)));
    send(&table, MASTER_ID, move_it());
    let player_view = table.snapshot(&player, None).content;
    assert_eq!(player_view.calendar.minute, 540);
    let public = player_view.scene.world_map.unwrap();
    assert!(public.encounter.is_none() && public.config.regions.is_empty());
    assert!(public.config.points.iter().all(|p| p.tactical.is_none()));
    assert_eq!(public.pending.unwrap().remaining, 30);
    assert!(seen(&mut events, &player).iter().all(|msg| {
        !serde_json::to_string(msg)
            .unwrap()
            .contains("Скрытая таблица")
    }));
    drop(table);
    let table = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
    let master = table.snapshot(MASTER_ID, None).content;
    assert_eq!(master.calendar.minute, 540);
    assert_eq!(
        master
            .scene
            .world_map
            .unwrap()
            .encounter
            .unwrap()
            .entry
            .name,
        "Засада"
    );
    send(
        &table,
        MASTER_ID,
        TravelAction::ResolveEncounter {
            scene: world.clone(),
            open: true,
        },
    );
    assert_eq!(table.snapshot(&player, None).content.scene.id, "ambush");
    assert_eq!(table.snapshot(&player, None).content.calendar.minute, 540);
    send(
        &table,
        MASTER_ID,
        TravelAction::Return {
            scene: "ambush".into(),
        },
    );
    assert_eq!(table.snapshot(&player, None).content.scene.id, world);
    send(
        &table,
        MASTER_ID,
        TravelAction::Resume {
            scene: world.clone(),
        },
    );
    let arrived = table.snapshot(&player, None).content;
    assert_eq!(arrived.calendar.minute, 570);
    assert_eq!(
        arrived.scene.world_map.unwrap().location.as_deref(),
        Some("ford")
    );
    send(&table, MASTER_ID, move_it());
    assert_eq!(table.snapshot(&player, None).content.calendar.minute, 570);
    send(
        &table,
        MASTER_ID,
        TravelAction::OpenLocation {
            scene: world.clone(),
        },
    );
    assert_eq!(active(&table), "ambush");
    table.act(
        MASTER_ID,
        ClientMsg::DeleteScene {
            scene_id: "ambush".into(),
        },
    );
    assert_eq!(active(&table), world);
    drop(table);
    let table = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
    let world_map = table
        .snapshot(MASTER_ID, None)
        .content
        .scene
        .world_map
        .unwrap();
    assert!(
        world_map
            .config
            .points
            .iter()
            .all(|point| point.tactical.is_none())
    );
    assert!(world_map.config.regions[0].encounters[0].tactical.is_none());
    send(
        &table,
        MASTER_ID,
        TravelAction::Move {
            scene: world,
            route: "path".into(),
            origin: "ford".into(),
        },
    );
    let returned = table.snapshot(MASTER_ID, None).content;
    assert!(returned.calendar.minute > 570);
    let encounter = returned.scene.world_map.unwrap().encounter.unwrap();
    assert_eq!(encounter.entry.name, "Засада");
    assert!(encounter.entry.tactical.is_none());
}

#[test]
fn travel_interrupted_short_rest_changes_time_without_healing_and_completed_rest_is_atomic() {
    use rustforge_protocol::{
        progress::{RestKind, RestTarget},
        travel::*,
    };

    let (table, dir) = table();
    let world = active(&table);
    let player = table.join("Аня", "", "x").unwrap().player.id;
    new_hero(&table, &player, "hero", CharacterStart::Random);
    table.act(&player, Dnd5eMsg::FinishCharacter { id: "hero".into() });
    let mut sheet = table
        .snapshot(&player, None)
        .characters
        .hero(0)
        .sheet
        .clone();
    sheet.hp.current = Some(1);
    table.act(
        MASTER_ID,
        Dnd5eMsg::UpdateCharacter {
            id: "hero".into(),
            sheet: Box::new(sheet),
        },
    );
    let send = |t: &Table, action| {
        t.act(
            MASTER_ID,
            ClientMsg::Travel {
                action: Box::new(action),
            },
        )
    };
    send(
        &table,
        TravelAction::SetMapKind {
            scene: world.clone(),
            map_kind: MapKind::World,
        },
    );
    let mut config = WorldMapConfig {
        points: vec![TravelPoint {
            id: "camp".into(),
            name: "Привал".into(),
            x: 0.5,
            y: 0.5,
            region: Some("wild".into()),
            tactical: None,
        }],
        regions: vec![TravelRegion {
            id: "wild".into(),
            name: "Лес".into(),
            travel_every: 0,
            rest_every: 30,
            chance: 100,
            encounters: vec![EncounterOption {
                name: "Волки".into(),
                tactical: None,
            }],
            table: None,
        }],
        party: vec!["hero".into()],
        ..Default::default()
    };
    send(
        &table,
        TravelAction::SaveMap {
            scene: world.clone(),
            config: config.clone(),
        },
    );
    let rest = |kind| TravelAction::Rest {
        scene: world.clone(),
        rest: kind,
        heroes: vec![RestTarget {
            hero: "hero".into(),
            dice: 1,
            recovery: None,
            other_dice: Default::default(),
        }],
    };
    send(&table, rest(RestKind::Short));
    let snap = table.snapshot(&player, None);
    assert_eq!(snap.content.calendar.minute, 510);
    assert_eq!(snap.characters.hero(0).derived.hp, 1);
    assert_eq!(snap.characters.hero(0).sheet.hp.dice_used, 0);
    assert!(snap.chat.iter().any(
        |e| matches!(&e.body, ChatBody::Text { text } if text.contains("Короткий отдых прерван"))
    ));
    send(
        &table,
        TravelAction::ResolveEncounter {
            scene: world.clone(),
            open: false,
        },
    );
    config.regions[0].chance = 0;
    send(
        &table,
        TravelAction::SaveMap {
            scene: world.clone(),
            config,
        },
    );
    send(&table, rest(RestKind::Short));
    send(&table, rest(RestKind::Long));
    send(&table, rest(RestKind::Long));
    drop(table);
    let table = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
    let snap = table.snapshot(&player, None);
    assert_eq!(snap.content.calendar.minute, 1050);
    assert_eq!(
        snap.characters.hero(0).derived.hp,
        snap.characters.hero(0).derived.hp_max
    );
    assert_eq!(snap.characters.hero(0).sheet.hp.dice_used, 0);
}

#[test]
fn progression_awards_xp_once_after_reopen_and_unlocks_level_for_owner() {
    use rustforge_dnd5e::actions::{ProgressAction, XpAward};
    use rustforge_protocol::combat::{HpChange, TokenHp};
    use rustforge_protocol::progress::{RestKind, RestTarget};

    let (t, dir) = table();
    let player = t.join("Игрок", "", "x").unwrap().player.id;
    let observer = t.join("Зритель", "", "x").unwrap().player.id;
    new_hero(&t, &player, "hero", CharacterStart::Random);
    t.act(&player, Dnd5eMsg::FinishCharacter { id: "hero".into() });
    let scene = active(&t);
    let mut hero = draft("Герой", Some(&player), false);
    hero.character = Some("hero".into());
    let mut foe = draft("Гоблин", None, true);
    foe.col = 3;
    foe.stat = Some("goblin-warrior".into());
    foe.resources.insert(
        "hp".into(),
        TokenHp {
            current: 5,
            max: 5,
            temp: 0,
        },
    );
    let mut already_down = foe.clone();
    already_down.resources.get_mut("hp").unwrap().current = 0;
    for (id, token) in [("hero-token", hero), ("foe", foe), ("corpse", already_down)] {
        t.act(
            MASTER_ID,
            ClientMsg::CreateToken {
                scene_id: scene.clone(),
                id: Some(id.into()),
                token,
            },
        );
    }
    let mut sheet = t.snapshot(&player, None).characters.hero(0).sheet.clone();
    sheet.xp = 900;
    t.act(
        &player,
        Dnd5eMsg::UpdateCharacter {
            id: "hero".into(),
            sheet: Box::new(sheet),
        },
    );
    assert_eq!(t.snapshot(&player, None).characters.hero(0).sheet.xp, 0);
    let level_up = || Dnd5eMsg::LevelUp {
        id: "hero".into(),
        roll_hp: false,
        class: String::new(),
        subclass: None,
        cantrips: None,
        spells: None,
        base: None,
        feats: None,
        expertise: None,
        skills: None,
        masteries: None,
        options: None,
    };
    let mut owner_events = t.subscribe();
    t.act(&player, level_up());
    assert!(denied(&seen(&mut owner_events, &player)));
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene,
            group: false,
            surprised: Vec::new(),
        },
    );
    t.act(
        MASTER_ID,
        ClientMsg::ChangeHp {
            id: "foe".into(),
            change: HpChange::Damage(5),
        },
    );
    t.act(MASTER_ID, ClientMsg::DeleteToken { id: "foe".into() });
    let combat = t.snapshot(MASTER_ID, None).combat.unwrap().id;
    drop(t);
    let t = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
    let mut master_events = t.subscribe();
    let mut others = t.subscribe();
    t.act(
        MASTER_ID,
        Dnd5eMsg::Progress {
            action: ProgressAction::PreviewReward,
        },
    );
    assert!(seen(&mut master_events, MASTER_ID).iter().filter_map(event).any(|msg| matches!(msg,
        Dnd5eEvent::CombatReward { reward } if reward.foes.len() == 1 && reward.awards[0].xp == 50
    )));
    assert!(
        !seen(&mut others, &observer)
            .iter()
            .filter_map(event)
            .any(|m| matches!(m, Dnd5eEvent::CombatReward { .. }))
    );
    let finish = || Dnd5eMsg::Progress {
        action: ProgressAction::FinishCombat {
            combat: combat.clone(),
            awards: vec![XpAward {
                hero: "hero".into(),
                xp: 300,
            }],
            loot: Vec::new(),
            coins: 0,
            gather: false,
        },
    };
    t.act(MASTER_ID, finish());
    t.act(MASTER_ID, finish());
    drop(t);
    let t = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
    let view = t.snapshot(&player, None);
    assert_eq!(view.characters.hero(0).sheet.xp, 300);
    assert!(view.combat.is_none());
    assert!(
        view.chat
            .iter()
            .any(|e| matches!(&e.body, ChatBody::Text { text } if text.contains("Опыта хватает")))
    );
    assert!(
        !t.snapshot(&observer, None)
            .chat
            .iter()
            .any(|e| matches!(&e.body, ChatBody::Text { text } if text.contains("Опыта хватает")))
    );
    t.act(
        MASTER_ID,
        Dnd5eMsg::Progress {
            action: ProgressAction::Rest {
                kind_of_rest: RestKind::Long,
                heroes: vec![RestTarget {
                    hero: "hero".into(),
                    dice: 0,
                    recovery: None,
                    other_dice: Default::default(),
                }],
            },
        },
    );
    t.act(&player, level_up());
    assert_eq!(t.snapshot(&player, None).characters.hero(0).sheet.level, 2);
}

#[test]
fn progression_rests_restore_class_resources_and_sync_linked_tokens() {
    use rustforge_dnd5e::actions::ProgressAction;
    use rustforge_dnd5e::sheet::Sheet;
    use rustforge_protocol::progress::{RestKind, RestTarget};

    let (t, dir) = table();
    let owner = t.join("Игрок", "", "x").unwrap().player.id;
    let stranger = t.join("Чужой", "", "x").unwrap().player.id;
    for (id, class) in [("fighter", "fighter"), ("warlock", "warlock")] {
        // Второго героя создаёт мастер и отдаёт игроку: лимит «один герой»
        // проверяет создание игроком, а этому тесту нужны двое.
        let creator = if id == "fighter" { &owner } else { MASTER_ID };
        new_hero(
            &t,
            creator,
            id,
            CharacterStart::Import {
                sheet: Box::new(Sheet {
                    name: id.into(),
                    class: class.into(),
                    level: 2,
                    base: [10; 6],
                    ..Sheet::default()
                }),
            },
        );
        if id != "fighter" {
            t.act(
                MASTER_ID,
                Dnd5eMsg::AssignCharacter {
                    id: id.into(),
                    owner: Some(owner.clone()),
                },
            );
        }
        {
            let mut inner = t.lock();
            let i = inner.characters.iter().position(|c| c.id == id).unwrap();
            let mut c = inner.characters.hero(i);
            c.draft = false;
            c.sheet.hp.current = Some(1);
            c.sheet.slots_used[0] = 1;
            c.system.derived = rustforge_dnd5e::hero::derive(&c.sheet);
            inner.characters[i] = c.to_record().unwrap();
        }
        let mut token = draft(id, Some(&owner), false);
        token.character = Some(id.into());
        token.conditions = vec!["exhaustion".into()];
        create(&t, &active(&t), token);
    }
    let rest = |kind, heroes: &[&str], dice| Dnd5eMsg::Progress {
        action: ProgressAction::Rest {
            kind_of_rest: kind,
            heroes: heroes
                .iter()
                .map(|id| RestTarget {
                    hero: (*id).into(),
                    dice,
                    recovery: None,
                    other_dice: Default::default(),
                })
                .collect(),
        },
    };
    let mut events = t.subscribe();
    t.act(&stranger, rest(RestKind::Long, &["fighter"], 0));
    assert!(denied(&seen(&mut events, &stranger)));
    for _ in 0..2 {
        t.act(
            &owner,
            Dnd5eMsg::Progress {
                action: ProgressAction::SpendResource {
                    hero: "fighter".into(),
                    resource: "second-wind".into(),
                },
            },
        );
    }
    // Отдых группы начинает мастер, игрок в нём только тратит кости хитов.
    t.act(&owner, rest(RestKind::Short, &["warlock"], 0));
    assert!(denied(&seen(&mut events, &owner)));
    t.act(MASTER_ID, rest(RestKind::Short, &["fighter", "warlock"], 0));
    t.act(&owner, rest(RestKind::Short, &["fighter"], 1));
    let c = t.snapshot(&owner, None).characters.heroes();
    let fighter = c.iter().find(|x| x.id == "fighter").unwrap();
    assert_eq!(fighter.sheet.hp.dice_used, 1);
    assert!(fighter.derived.hp > 1);
    assert_eq!(
        fighter
            .derived
            .resources
            .iter()
            .find(|pool| pool.id == "second-wind")
            .unwrap()
            .remaining,
        1
    );
    assert_eq!(
        c.iter()
            .find(|x| x.id == "warlock")
            .unwrap()
            .sheet
            .slots_used[0],
        0
    );
    t.act(&owner, rest(RestKind::Short, &["fighter"], 2));
    assert!(denied(&seen(&mut events, &owner)));
    t.act(MASTER_ID, rest(RestKind::Long, &["fighter", "warlock"], 0));
    drop(t);
    let restored = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
    let view = restored.snapshot(&owner, None);
    assert!(
        view.characters
            .heroes()
            .iter()
            .all(|c| c.derived.hp == c.derived.hp_max
                && c.sheet.hp.dice_used == 0
                && c.sheet.resources_spent.is_empty())
    );
    assert!(view.content.tokens.iter().all(|token| {
        token.resource("hp").is_some_and(|hp| hp.current == hp.max)
            && !token.conditions.contains(&"exhaustion".into())
    }));
}

#[test]
fn battle_strike_is_authoritative_and_damage_survives_restart_once() {
    use rustforge_dnd5e::actions::{AttackChoice, BattleAction};
    use rustforge_protocol::combat::TokenHp;

    let (t, dir) = table();
    let scene = active(&t);
    let observer = t.join("Зритель", "", "x").unwrap().player.id;
    let mut attacker = draft("Бандит", None, false);
    attacker.stat = Some("bandit".into());
    let mut target = draft("Цель", None, false);
    target.col = 2;
    target.resources.insert(
        "hp".into(),
        TokenHp {
            current: 40,
            max: 40,
            temp: 3,
        },
    );
    for (id, token) in [("attacker", attacker), ("target", target)] {
        t.act(
            MASTER_ID,
            ClientMsg::CreateToken {
                scene_id: scene.clone(),
                id: Some(id.into()),
                token,
            },
        );
    }
    let attack = || Dnd5eMsg::Battle {
        action: Box::new(BattleAction::Attack {
            source: "attacker".into(),
            target: "target".into(),
            attack: AttackChoice::Monster("Скимитар".into()),
        }),
    };
    let mut events = t.subscribe();
    t.act(&observer, attack());
    assert!(denied(&seen(&mut events, &observer)));
    let (id, damage) = (0..32)
        .find_map(|_| {
            t.act(MASTER_ID, attack());
            seen(&mut events, &observer)
                .into_iter()
                .find_map(|event| match event {
                    ServerMsg::Chat { entry } => match entry.body {
                        ChatBody::Strike { outcome } if outcome.hit => {
                            assert!(outcome.applied);
                            Some((entry.id, outcome.damage.unwrap()))
                        }
                        _ => None,
                    },
                    _ => None,
                })
        })
        .expect("хотя бы одно попадание");
    let apply = || Dnd5eMsg::Battle {
        action: Box::new(BattleAction::ApplyHit { entry: id }),
    };
    t.act(&observer, apply());
    assert!(denied(&seen(&mut events, &observer)));
    t.act(MASTER_ID, apply());
    t.act(MASTER_ID, apply());
    assert!(denied(&seen(&mut events, MASTER_ID)));
    drop(t);
    let restored = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
    let snap = restored.snapshot(MASTER_ID, None);
    let hp = snap
        .content
        .tokens
        .iter()
        .find(|t| t.id == "target")
        .unwrap()
        .resource("hp")
        .unwrap();
    assert_eq!(hp.current, 40 - damage.saturating_sub(3));
    assert_eq!(hp.temp, 3_u16.saturating_sub(damage));
    assert!(
        snap.chat
            .iter()
            .any(|e| e.id == id
                && matches!(&e.body, ChatBody::Strike { outcome } if outcome.applied))
    );
}

#[test]
fn a_ranged_attack_rolls_only_against_its_target() {
    use rustforge_dnd5e::actions::{AttackChoice, BattleAction};
    use rustforge_protocol::combat::TokenHp;
    use rustforge_protocol::vision::{Door, WallBlocks, WallDraft};
    let (t, _dir) = table();
    let scene = active(&t);
    let observer = t.join("Зритель", "", "x").unwrap().player.id;
    let mut attacker = draft("Бандит", Some(&observer), false);
    attacker.stat = Some("bandit".into());
    let mut ally = draft("Союзник", Some(&observer), false);
    ally.col = 3;
    ally.resources.insert(
        "hp".into(),
        TokenHp {
            current: 40,
            max: 40,
            temp: 0,
        },
    );
    let mut target = ally.clone();
    target.name = "Цель".into();
    target.col = 5;
    let mut second = ally.clone();
    second.col = 4;
    let mut aside = ally.clone();
    aside.row += 1;
    for (id, token) in [
        ("archer", attacker),
        ("ally", ally),
        ("second", second),
        ("aside", aside),
        ("target", target),
    ] {
        t.act(
            MASTER_ID,
            ClientMsg::CreateToken {
                scene_id: scene.clone(),
                id: Some(id.into()),
                token,
            },
        );
    }
    let battle = |actor: &str, action| {
        t.act(
            actor,
            Dnd5eMsg::Battle {
                action: Box::new(action),
            },
        )
    };

    t.act(
        MASTER_ID,
        ClientMsg::CreateWall {
            scene_id: scene,
            id: Some("door".into()),
            wall: WallDraft {
                x1: 140.0,
                y1: 70.0,
                x2: 140.0,
                y2: 140.0,
                blocks: WallBlocks::default(),
                door: Some(Door::default()),
            },
        },
    );
    let attack = || AttackChoice::Monster("Лёгкий арбалет".into());
    let shot = || BattleAction::Attack {
        source: "archer".into(),
        target: "target".into(),
        attack: attack(),
    };
    let mut master = t.subscribe();
    let mut player = t.subscribe();
    battle(&observer, shot());
    assert!(denied(&seen(&mut player, &observer)));
    assert!(
        seen(&mut master, MASTER_ID)
            .iter()
            .filter_map(event)
            .any(|msg| matches!(msg,
                Dnd5eEvent::BattleVisual { visual, .. } if visual.blocked && visual.to[0] == 140.0
            ))
    );
    t.act(MASTER_ID, ClientMsg::ToggleDoor { id: "door".into() });
    battle(&observer, shot());
    let notices = seen(&mut player, &observer);
    let targets: Vec<_> = notices
        .iter()
        .filter_map(|msg| match msg {
            ServerMsg::Chat { entry } => match &entry.body {
                ChatBody::Strike { outcome } => Some(outcome.target.as_str()),
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(targets, ["target"], "существа на пути дают только укрытие");
}

#[test]
fn death_save_is_persistent_and_only_available_on_the_owners_turn() {
    use rustforge_protocol::combat::HpChange;
    let (t, dir) = table();
    let scene = active(&t);
    let owner = t.join("Герой", "", "x").unwrap().player.id;
    let other = t.join("Зритель", "", "y").unwrap().player.id;
    new_hero(&t, &owner, "hero", CharacterStart::Random);
    let mut token = draft("Герой", None, false);
    token.character = Some("hero".into());
    create(&t, &scene, token);
    let id = t.snapshot(MASTER_ID, None).content.tokens[0].id.clone();
    let hp = t.lock().token(&id).unwrap().resource("hp").unwrap();
    t.resolve_hp(&id, HpChange::Damage(hp.current)).unwrap();
    // Случайный герой может быть орком: он раз падает до 1 хита, а не до 0.
    if t.lock().token(&id).unwrap().resource("hp").unwrap().current == 1 {
        t.resolve_hp(&id, HpChange::Damage(1)).unwrap();
    }
    let save = || Dnd5eMsg::SheetRoll {
        id: "hero".into(),
        roll: SheetRoll::DeathSave,
        audience: Audience::Public,
    };
    let mut events = t.subscribe();
    t.act(&owner, save());
    assert!(denied(&seen(&mut events, &owner)));
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene,
            group: false,
            surprised: Vec::new(),
        },
    );
    assert!(
        t.snapshot(&owner, None)
            .combat
            .unwrap()
            .death_save_available
    );
    t.act(&other, save());
    assert!(denied(&seen(&mut events, &other)));
    t.act(&owner, save());
    assert!(
        !t.snapshot(&owner, None)
            .combat
            .unwrap()
            .death_save_available
    );
    let recorded = t.lock().characters.hero(0).sheet.hp.clone();
    assert!(recorded.current == Some(1) || recorded.death_successes + recorded.death_failures > 0);
    drop(t);
    let restored = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
    assert_eq!(restored.lock().characters.hero(0).sheet.hp, recorded);
    let mut events = restored.subscribe();
    restored.act(&owner, save());
    assert!(denied(&seen(&mut events, &owner)));
    for _ in 0..4 {
        restored.resolve_hp(&id, HpChange::Damage(1)).unwrap();
    }
    assert_eq!(
        restored.lock().token(&id).unwrap().health.as_deref(),
        Some("Мёртв")
    );
    // Мастер поднимает погибшего героя, вернув ему хиты.
    restored.resolve_hp(&id, HpChange::Heal(10)).unwrap();
    let hp = restored.lock().characters.hero(0).sheet.hp.clone();
    assert!(hp.current.is_none_or(|c| c > 0));
    assert_eq!((hp.death_successes, hp.death_failures), (0, 0));
    assert!(restored.lock().token(&id).unwrap().health.is_none());
}

#[test]
fn npc_death_is_visible_without_exposing_hit_points() {
    use rustforge_protocol::combat::{HpChange, TokenHp};
    let (t, _dir) = table();
    let viewer = t.join("Игрок", "", "x").unwrap().player.id;
    let mut npc = draft("Страж", None, false);
    npc.resources.insert(
        "hp".into(),
        TokenHp {
            current: 5,
            max: 5,
            temp: 3,
        },
    );
    create(&t, &active(&t), npc);
    let id = t.snapshot(MASTER_ID, None).content.tokens[0].id.clone();
    t.resolve_hp(&id, HpChange::Damage(8)).unwrap();
    let token = t.snapshot(&viewer, None).content.tokens.remove(0);
    assert_eq!(token.health.as_deref(), Some("Мёртв"));
    assert!(token.resource("hp").is_none());
    assert!(t.resolve_hp(&id, HpChange::Heal(1)).is_err());
}

#[test]
fn battle_area_resolves_immunity_concentration_and_timed_effects() {
    use rustforge_dnd5e::actions::BattleAction;
    use rustforge_dnd5e::sheet::SpellStats;
    use rustforge_dnd5e::srd::Ability;
    use rustforge_protocol::combat::{HpChange, PlacedArea, TokenHp};
    use rustforge_protocol::wiki::AreaShape;

    let (t, _dir) = table();
    let scene = active(&t);
    let owner = t.join("Маг", "", "x").unwrap().player.id;
    new_hero(&t, &owner, "wizard", CharacterStart::Random);
    {
        let mut inner = t.lock();
        let i = inner
            .characters
            .iter()
            .position(|h| h.id == "wizard")
            .unwrap();
        let mut hero = inner.characters.hero(i);
        hero.sheet.spells.extend(["fireball".into(), "web".into()]);
        hero.derived.spellcasting = Some(SpellStats {
            ability: Ability::Int,
            dc: 30,
            attack: 6,
            slots: [0, 1, 1, 0, 0, 0, 0, 0, 0],
            pact_level: 0,
            pact: 0,
            cantrips_max: 0,
            prepared_max: 2,
            max_level: 3,
        });
        inner.characters[i] = hero.to_record().unwrap();
    }
    let mut caster = draft("Маг", Some(&owner), false);
    caster.character = Some("wizard".into());
    let mut target = draft("Мишень", None, false);
    target.col = 10;
    target.resources.insert(
        "hp".into(),
        TokenHp {
            current: 70,
            max: 70,
            temp: 0,
        },
    );
    let mut dragon = target.clone();
    dragon.name = "Дракон".into();
    dragon.col += 1;
    dragon.stat = Some("young-red-dragon".into());
    let mut resistant = target.clone();
    resistant.name = "Элементаль".into();
    resistant.row += 1;
    resistant.stat = Some("water-elemental".into());
    resistant.hidden = true;
    for (id, token) in [
        ("caster", caster),
        ("target", target),
        ("dragon", dragon),
        ("resistant", resistant),
    ] {
        t.act(
            MASTER_ID,
            ClientMsg::CreateToken {
                scene_id: scene.clone(),
                id: Some(id.into()),
                token,
            },
        );
    }
    let tokens = || t.snapshot(MASTER_ID, None).content.tokens;
    let placement = || PlacedArea {
        shape: AreaShape::Line,
        feet: 1,
        label: String::new(),
        x: 735.0,
        y: 105.0,
        tx: 735.0,
        ty: 105.0,
        more: None,
        follow: None,
    };
    let cast = |spell: &str| {
        t.act(
            MASTER_ID,
            Dnd5eMsg::Battle {
                action: Box::new(BattleAction::Area {
                    source: "caster".into(),
                    spell: spell.into(),
                    placement: placement(),
                }),
            },
        )
    };
    let mut events = t.subscribe();
    t.act(
        &owner,
        Dnd5eMsg::Battle {
            action: Box::new(BattleAction::PreviewArea {
                source: "caster".into(),
                spell: "fireball".into(),
                placement: placement(),
                request: 7,
            }),
        },
    );
    assert!(
        seen(&mut events, &owner)
            .iter()
            .filter_map(event)
            .any(|msg| matches!(msg,
                Dnd5eEvent::BattleAreaPreview { request: 7, area, targets, .. }
                    if area.shape == AreaShape::Sphere && area.feet == 20
                        && targets.iter().any(|id| id == "target")
                        && !targets.iter().any(|id| id == "resistant")
            ))
    );
    cast("fireball");
    let hp = |id: &str| {
        tokens()
            .into_iter()
            .find(|t| t.id == id)
            .unwrap()
            .resource("hp")
            .unwrap()
            .current
    };
    let normal_damage = 70 - hp("target");
    assert!(normal_damage >= 8);
    assert_eq!(hp("dragon"), 70);
    assert_eq!(70 - hp("resistant"), normal_damage / 2);
    let used = || {
        t.snapshot(MASTER_ID, None)
            .characters
            .hero(0)
            .sheet
            .slots_used
    };
    assert_eq!(used()[2], 1, "огненный шар тратит ячейку 3 круга");
    let before = hp("target");
    cast("fireball");
    assert_eq!(hp("target"), before, "без ячейки заклинание не сотворить");
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene,
            group: false,
            surprised: Vec::new(),
        },
    );
    cast("web");
    assert_eq!(used()[1], 1, "паутина тратит ячейку 2 круга");
    assert!(
        tokens()
            .iter()
            .any(|t| t.id == "caster" && t.concentration.is_some())
    );
    assert!(
        tokens()
            .iter()
            .all(|t| t.effects.iter().all(|e| e.condition != "restrained"))
    );
    for _ in 0..6 {
        t.act(MASTER_ID, ClientMsg::NextTurn);
        if t.lock().combat.as_ref().unwrap().current() == Some("target") {
            break;
        }
    }
    assert!(
        tokens()
            .iter()
            .any(|t| t.id == "target" && t.effects.iter().any(|e| e.condition == "restrained"))
    );
    t.act(
        MASTER_ID,
        Dnd5eMsg::Battle {
            action: Box::new(BattleAction::Effect {
                token: "target".into(),
                condition: "shield".into(),
                rounds: 1,
            }),
        },
    );
    t.act(
        MASTER_ID,
        ClientMsg::ChangeHp {
            id: "caster".into(),
            change: HpChange::Damage(9999),
        },
    );
    assert!(tokens().iter().all(
        |t| t.concentration.is_none() && t.effects.iter().all(|e| e.condition != "restrained")
    ));
    assert!(
        tokens()
            .iter()
            .any(|t| t.effects.iter().any(|e| e.condition == "shield"))
    );
    for _ in 0..4 {
        t.act(MASTER_ID, ClientMsg::NextTurn);
    }
    assert!(tokens().iter().all(|t| t.effects.is_empty()));
}

#[test]
fn players_move_only_own_visible_tokens() {
    let (t, _d) = table();
    let scene = active(&t);
    let anya = t.join("Аня", "", "x").unwrap().player.id;
    let dima = t.join("Дима", "", "x").unwrap().player.id;
    create(&t, &scene, draft("Арвен", Some(&anya), false));
    let id = t.snapshot(MASTER_ID, None).content.tokens[0].id.clone();

    let mut rx = t.subscribe();
    t.act(
        &dima,
        ClientMsg::MoveToken {
            id: id.clone(),
            col: 5,
            row: 5,
        },
    );
    assert!(denied(&seen(&mut rx, &dima)));
    assert_eq!(t.snapshot(MASTER_ID, None).content.tokens[0].col, 1);

    t.act(&anya, ClientMsg::MoveToken { id, col: 5, row: 6 });
    let tok = &t.snapshot(MASTER_ID, None).content.tokens[0];
    assert_eq!((tok.col, tok.row), (5, 6));

    // Игрок не может делать то, что может только мастер.
    t.act(
        &anya,
        ClientMsg::CreateToken {
            scene_id: scene.clone(),
            id: None,
            token: draft("Чит", None, false),
        },
    );
    t.act(&anya, ClientMsg::SetActiveScene { scene_id: scene });
    assert!(denied(&seen(&mut rx, &anya)));
    assert_eq!(t.snapshot(MASTER_ID, None).content.tokens.len(), 1);
}

#[test]
fn hidden_tokens_and_notes_never_reach_players() {
    let (t, _d) = table();
    let scene = active(&t);
    let anya = t.join("Аня", "", "x").unwrap().player.id;
    let mut rx = t.subscribe();
    create(&t, &scene, draft("Шаман", None, true));
    t.act(
        MASTER_ID,
        ClientMsg::CreateNote {
            scene_id: scene.clone(),
            id: None,
            note: NoteDraft {
                mechanism: None,
                x: 10.0,
                y: 10.0,
                title: "Тайна".into(),
                text: "Смотритель — вор".into(),
            },
        },
    );
    let events: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
    assert!(events.iter().all(|o| {
        o.for_viewer(&anya, rustforge_systems::dev::shared_dnd5e())
            .is_none()
    }));
    assert!(events.iter().any(|o| o.for_master().is_some()));
    let view = t.snapshot(&anya, None);
    assert!(view.content.tokens.is_empty());
    assert!(view.notes.is_empty());
    assert!(view.library.is_none());
    let mview = t.snapshot(MASTER_ID, None);
    assert_eq!(mview.content.tokens.len(), 1);
    assert_eq!(mview.notes.len(), 1);

    // Открыли — игрок получает токен; спрятали — получает удаление.
    let id = mview.content.tokens[0].id.clone();
    t.act(
        MASTER_ID,
        ClientMsg::UpdateToken {
            id: id.clone(),
            token: draft("Шаман", None, false),
        },
    );
    assert!(
        seen(&mut rx, &anya)
            .iter()
            .any(|m| matches!(m, ServerMsg::TokenUpsert { .. }))
    );
    t.act(
        MASTER_ID,
        ClientMsg::UpdateToken {
            id,
            token: draft("Шаман", None, true),
        },
    );
    let got = seen(&mut rx, &anya);
    assert!(
        got.iter()
            .any(|m| matches!(m, ServerMsg::TokenRemove { .. }))
    );
    assert!(
        !got.iter()
            .any(|m| matches!(m, ServerMsg::TokenUpsert { .. }))
    );
}

#[test]
fn players_see_only_the_active_scene() {
    let (t, _d) = table();
    let first = active(&t);
    let campaign = t.snapshot(MASTER_ID, None).library.unwrap().campaigns[0]
        .id
        .clone();
    let anya = t.join("Аня", "", "x").unwrap().player.id;
    t.act(
        MASTER_ID,
        ClientMsg::CreateScene {
            campaign_id: campaign,
            id: Some("prep".into()),
            name: "Подготовка".into(),
        },
    );

    // Мастер готовит другую сцену — игрок ничего не получает.
    let mut rx = t.subscribe();
    create(&t, "prep", draft("Огр", None, false));
    t.act(
        MASTER_ID,
        ClientMsg::RenameScene {
            scene_id: "prep".into(),
            name: "Логово".into(),
        },
    );
    assert!(seen(&mut rx, &anya).is_empty());
    assert_eq!(t.snapshot(&anya, None).content.scene.id, first);
    // Игрок не может подсмотреть другую сцену через snapshot.
    assert_eq!(t.snapshot(&anya, Some("prep")).content.scene.id, first);

    // «Сцена для всех» — игрок получает её целиком.
    t.act(
        MASTER_ID,
        ClientMsg::SetActiveScene {
            scene_id: "prep".into(),
        },
    );
    let got = seen(&mut rx, &anya);
    let Some(ServerMsg::SceneSwitch { content }) = got
        .iter()
        .find(|m| matches!(m, ServerMsg::SceneSwitch { .. }))
    else {
        panic!("ожидали sceneSwitch");
    };
    assert_eq!(content.scene.name, "Логово");
    assert_eq!(content.tokens.len(), 1);

    // Удаление активной сцены переводит игроков на другую.
    t.act(
        MASTER_ID,
        ClientMsg::DeleteScene {
            scene_id: "prep".into(),
        },
    );
    assert!(
        seen(&mut rx, &anya)
            .iter()
            .any(|m| matches!(m, ServerMsg::SceneSwitch { .. }))
    );
    assert_eq!(t.snapshot(&anya, None).content.scene.id, first);
    // Последнюю сцену удалить нельзя.
    t.act(MASTER_ID, ClientMsg::DeleteScene { scene_id: first });
    assert!(denied(&seen(&mut rx, MASTER_ID)));
}

#[test]
fn client_ids_enable_undo_and_redo() {
    let (t, _d) = table();
    let scene = active(&t);
    let mut rx = t.subscribe();
    let mk = |id: &str| ClientMsg::CreateToken {
        scene_id: scene.clone(),
        id: Some(id.into()),
        token: draft("Гоблин", None, false),
    };
    t.act(MASTER_ID, mk("tok-1"));
    // Повтор с тем же id — отказ (id занят).
    t.act(MASTER_ID, mk("tok-1"));
    assert!(denied(&seen(&mut rx, MASTER_ID)));
    // Отмена создания = удаление; повтор = создание с тем же id.
    t.act(MASTER_ID, ClientMsg::DeleteToken { id: "tok-1".into() });
    t.act(MASTER_ID, mk("tok-1"));
    assert_eq!(t.snapshot(MASTER_ID, None).content.tokens[0].id, "tok-1");
    t.act(MASTER_ID, mk("../evil"));
    assert!(denied(&seen(&mut rx, MASTER_ID)));
}

#[test]
fn campaigns_and_world_structure() {
    let (t, _d) = table();
    t.act(
        MASTER_ID,
        ClientMsg::RenameWorld {
            name: "Тени Серого Предела".into(),
        },
    );
    t.act(
        MASTER_ID,
        ClientMsg::CreateCampaign {
            name: "Пепельный трон".into(),
        },
    );
    let lib = t.snapshot(MASTER_ID, None).library.unwrap();
    assert_eq!(lib.world_name, "Тени Серого Предела");
    assert_eq!(t.room_info().title, "Тени Серого Предела");
    assert!(!t.room_info().scene.is_empty());
    assert!(!t.room_info().system.is_empty());
    assert_eq!(lib.campaigns.len(), 2);
    assert_eq!(lib.scenes.len(), 2, "в новой кампании сразу есть сцена");
    let second = lib.campaigns[1].id.clone();
    t.act(MASTER_ID, ClientMsg::DeleteCampaign { id: second });
    let lib = t.snapshot(MASTER_ID, None).library.unwrap();
    assert_eq!((lib.campaigns.len(), lib.scenes.len()), (1, 1));
    let mut rx = t.subscribe();
    t.act(
        MASTER_ID,
        ClientMsg::DeleteCampaign {
            id: lib.campaigns[0].id.clone(),
        },
    );
    assert!(denied(&seen(&mut rx, MASTER_ID)));
}

#[test]
fn secret_and_whisper_rolls() {
    let (t, _d) = table();
    let anya = t.join("Аня", "", "x").unwrap().player.id;
    let dima = t.join("Дима", "", "x").unwrap().player.id;

    t.act(
        MASTER_ID,
        ClientMsg::Roll {
            formula: "1d20+2".into(),
            label: Some("Восприятие".into()),
            audience: Audience::Master,
            effect: None,
        },
    );
    let e = t.snapshot(&anya, None).chat.pop().unwrap();
    assert!(matches!(e.body, ChatBody::SecretRoll { .. }));
    let e = t.snapshot(MASTER_ID, None).chat.pop().unwrap();
    assert!(matches!(e.body, ChatBody::Roll { .. }));

    t.act(
        &anya,
        ClientMsg::Say {
            text: "тсс".into(),
            audience: Audience::Whisper {
                to: vec![MASTER_ID.into()],
            },
        },
    );
    assert_eq!(t.snapshot(&dima, None).chat.len(), 1); // только «???» мастера
    assert_eq!(t.snapshot(MASTER_ID, None).chat.len(), 2);
    assert_eq!(t.snapshot(&anya, None).chat.len(), 2);

    let mut rx = t.subscribe();
    t.act(
        &anya,
        ClientMsg::Roll {
            formula: "2d6 +".into(),
            label: None,
            audience: Audience::Public,
            effect: None,
        },
    );
    assert!(denied(&seen(&mut rx, &anya)));
}

#[test]
fn state_and_identity_survive_restart() {
    let dir = tempfile::tempdir().unwrap();
    let (token, id, scene) = {
        let t = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
        let scene = active(&t);
        let a = t.join("Аня", "", "x").unwrap();
        create(&t, &scene, draft("Арвен", Some(&a.player.id), false));
        t.act(
            &a.player.id,
            ClientMsg::Say {
                text: "привет".into(),
                audience: Audience::Public,
            },
        );
        (a.token, a.player.id, scene)
    };
    let t = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
    assert_eq!(active(&t), scene);
    let again = t.resume(&token, "y").unwrap();
    assert_eq!(again.player.id, id);
    let view = t.snapshot(&id, None);
    assert_eq!(view.content.tokens[0].owner.as_deref(), Some(id.as_str()));
    assert_eq!(view.chat.len(), 1);
    // Тот же игрок с нового браузера — по имени.
    t.leave(&id, again.conn);
    assert_eq!(t.join("аня", "", "z").unwrap().player.id, id);
}

#[test]
fn join_checks_password_and_name() {
    let (t, _d) = table();
    t.set_password("ключ");
    assert_eq!(
        t.join("Аня", "нет", "x").unwrap_err(),
        RejectReason::WrongPassword
    );
    assert_eq!(
        t.join("  ", "ключ", "x").unwrap_err(),
        RejectReason::NameEmpty
    );
    let long = "я".repeat(MAX_NAME_LEN + 1);
    assert_eq!(
        t.join(&long, "ключ", "x").unwrap_err(),
        RejectReason::NameTooLong
    );
    assert_eq!(
        t.join("мастер", "ключ", "x").unwrap_err(),
        RejectReason::NameTaken
    );
    let a = t.join(" Аня ", " ключ ", "x").unwrap();
    assert_eq!(
        t.join("аня", "ключ", "x").unwrap_err(),
        RejectReason::NameTaken
    );
    // Старое соединение не выкидывает новое.
    let b = t.resume(&a.token, "x").unwrap();
    assert!(!t.is_current(&a.player.id, a.conn));
    t.leave(&a.player.id, a.conn);
    assert_eq!(t.online().borrow().len(), 1);
    t.leave(&b.player.id, b.conn);
    assert!(t.online().borrow().is_empty());
}

// ---------------------------------------------------------------------------
// Герои
// ---------------------------------------------------------------------------

fn new_hero(t: &Table, actor: &str, id: &str, start: CharacterStart) {
    t.act(
        actor,
        Dnd5eMsg::CreateCharacter {
            id: Some(id.into()),
            start,
        },
    );
    // Для старых тестов герой сразу допущен мастером: подтверждение проверяют
    // отдельные тесты.
    if t.snapshot(MASTER_ID, None)
        .heroes
        .iter()
        .any(|h| h.id == id && !h.draft && !h.approved)
    {
        t.act(MASTER_ID, Dnd5eMsg::ApproveCharacter { id: id.into() });
    }
}

#[test]
fn placing_a_library_hero_is_master_only_and_atomic() {
    let (t, _dir) = table();
    let player = t.join("Мира", "", "x").unwrap().player.id;
    new_hero(&t, &player, "original", CharacterStart::Random);
    let scene = active(&t);
    let mut sheet = t.snapshot(MASTER_ID, None).characters.hero(0).sheet.clone();
    sheet.portrait = None;
    let place = |scene: &str| Dnd5eMsg::PlaceLibraryHero {
        scene_id: scene.into(),
        id: "placed".into(),
        token: draft("Копия", None, true),
        sheet: Box::new(sheet.clone()),
    };
    t.act(&player, place(&scene));
    t.act(MASTER_ID, place("missing"));
    assert_eq!(t.snapshot(MASTER_ID, None).characters.len(), 1);
    t.act(MASTER_ID, place(&scene));
    t.act(MASTER_ID, place(&scene));
    let view = t.snapshot(MASTER_ID, None);
    assert_eq!(view.characters.len(), 2);
    assert_eq!(view.content.tokens.len(), 1);
    let copy = view
        .characters
        .heroes()
        .into_iter()
        .find(|c| c.id != "original")
        .unwrap();
    assert_eq!(view.content.tokens[0].character.as_ref(), Some(&copy.id));
    assert!(copy.owner.is_none() && !copy.draft);
    assert_eq!(copy.sheet.base, sheet.base);
    assert!(t.snapshot(&player, None).content.tokens.is_empty());
}

#[test]
fn economy_trade_and_loot_are_authoritative_and_survive_export() {
    use rustforge_dnd5e::actions::EconomyAction::*;
    use rustforge_dnd5e::actions::InventoryAction;
    use rustforge_dnd5e::sheet::Coins;
    use rustforge_storage::{export_world, import_world};

    let (t, d) = table();
    let owner = t.join("Аня", "", "test").unwrap().player.id;
    let stranger = t.join("Дима", "", "test").unwrap().player.id;
    new_hero(&t, &owner, "buyer", CharacterStart::Random);
    t.act(&owner, Dnd5eMsg::FinishCharacter { id: "buyer".into() });
    let mut sheet = t.snapshot(&owner, None).characters.hero(0).sheet.clone();
    sheet.coins = Coins {
        gp: 1,
        sp: 1,
        cp: 0,
    };
    t.act(
        MASTER_ID,
        Dnd5eMsg::UpdateCharacter {
            id: "buyer".into(),
            sheet: Box::new(sheet),
        },
    );

    let scene = active(&t);
    create(&t, &scene, draft("Торговец", None, false));
    let token = t.snapshot(MASTER_ID, None).content.tokens[0].id.clone();
    let intent = |action| Dnd5eMsg::Economy {
        action: Box::new(action),
    };
    t.act(MASTER_ID, intent(SetEconomy { enabled: true }));
    t.act(
        MASTER_ID,
        intent(SetShop {
            token: token.clone(),
            enabled: true,
        }),
    );
    // У героя нет токена рядом с торговцем: мастер разрешает торговать издалека.
    t.act(
        MASTER_ID,
        intent(SetShopRules {
            token: token.clone(),
            buys_all: true,
            remote: true,
            announce: false,
        }),
    );
    let article = "magic/wand-of-fireballs".to_owned();
    let stock = |quantity, price| {
        intent(SetOffer {
            token: token.clone(),
            article: article.clone(),
            quantity,
            price,
            payout: Some(20),
        })
    };
    t.act(MASTER_ID, stock(1, 120));
    let buy = || {
        intent(Buy {
            token: token.clone(),
            hero: "buyer".into(),
            article: article.clone(),
            quantity: None,
        })
    };
    let mut rx = t.subscribe();
    t.act(&owner, buy());
    assert!(denied(&seen(&mut rx, &owner)));
    t.act(MASTER_ID, stock(1, 60));
    t.act(&stranger, buy());
    assert!(denied(&seen(&mut rx, &stranger)));
    let mut sheet = t.snapshot(&owner, None).characters.hero(0).sheet.clone();
    sheet.coins.gp = 900;
    t.act(
        &owner,
        Dnd5eMsg::UpdateCharacter {
            id: "buyer".into(),
            sheet: Box::new(sheet),
        },
    );
    t.act(
        &owner,
        Dnd5eMsg::Inventory {
            hero: "buyer".into(),
            action: InventoryAction::Add {
                article: article.clone(),
                quantity: 1,
            },
        },
    );
    let before = &t.snapshot(&owner, None).characters.hero(0).sheet;
    assert_eq!(before.coins.gp, 1);
    assert!(!before.inventory.iter().any(|item| item.item == article));

    // Выключенная экономика: торговли нет, пока мастер её не включит.
    t.act(MASTER_ID, intent(SetEconomy { enabled: false }));
    t.act(&owner, buy());
    assert!(denied(&seen(&mut rx, &owner)));
    assert_eq!(
        t.snapshot(&owner, None).characters.hero(0).sheet.coins.gp,
        1
    );
    t.act(&owner, intent(SetEconomy { enabled: true }));
    t.act(&owner, buy());
    assert_eq!(
        t.snapshot(&owner, None).characters.hero(0).sheet.coins.gp,
        1
    );
    t.act(MASTER_ID, intent(SetEconomy { enabled: true }));

    std::thread::scope(|scope| {
        scope.spawn(|| t.act(&owner, buy()));
        scope.spawn(|| t.act(&owner, buy()));
    });
    let sheet = &t.snapshot(&owner, None).characters.hero(0).sheet;
    assert_eq!(
        sheet.coins,
        Coins {
            gp: 0,
            sp: 5,
            cp: 0
        }
    );
    let bought = sheet
        .inventory
        .iter()
        .find(|item| item.item == article)
        .unwrap();
    t.act(
        &owner,
        Dnd5eMsg::Inventory {
            hero: "buyer".into(),
            action: InventoryAction::Attune {
                item: bought.id.clone(),
                attuned: true,
            },
        },
    );
    t.act(
        &owner,
        Dnd5eMsg::Inventory {
            hero: "buyer".into(),
            action: InventoryAction::Use {
                item: bought.id.clone(),
                spell: None,
                charges: 2,
            },
        },
    );
    t.act(
        &owner,
        intent(Sell {
            token: token.clone(),
            hero: "buyer".into(),
            item: bought.id.clone(),
        }),
    );
    assert_eq!(
        t.snapshot(&owner, None).characters.hero(0).sheet.coins.sp,
        7
    );
    assert_eq!(
        t.snapshot(&owner, None).content.tokens[0]
            .system
            .get::<rustforge_dnd5e::economy::Shop>("shop")
            .unwrap()
            .offers[0]
            .stock
            .quantity,
        1
    );
    t.act(&owner, buy());
    let sheet = &t.snapshot(&owner, None).characters.hero(0).sheet;
    assert_eq!(sheet.coins.sp, 1);
    assert_eq!(
        sheet
            .inventory
            .iter()
            .find(|item| item.item == article)
            .unwrap()
            .instance
            .as_ref()
            .unwrap()
            .charges,
        5
    );

    let chest = "chest".to_owned();
    t.act(
        MASTER_ID,
        intent(CreateChest {
            id: Some(chest.clone()),
            scene: scene.clone(),
            x: 120.0,
            y: 140.0,
        }),
    );
    t.act(
        MASTER_ID,
        intent(SetLoot {
            chest: chest.clone(),
            article: "item/dagger".into(),
            quantity: 1,
        }),
    );
    let mut buyer = draft("Покупатель", Some(&owner), false);
    buyer.character = Some("buyer".into());
    create(&t, &scene, buyer);
    assert!(t.snapshot(&owner, None).content.objects.is_empty());
    let reveal = |locked| {
        intent(SetChest {
            chest: chest.clone(),
            name: "Добыча".into(),
            locked,
            hidden: false,
        })
    };
    let open = || {
        intent(OpenChest {
            chest: chest.clone(),
        })
    };
    let loot = || {
        intent(Loot {
            chest: chest.clone(),
            hero: "buyer".into(),
            article: "item/dagger".into(),
        })
    };
    t.act(&owner, open());
    assert!(denied(&seen(&mut rx, &owner)));
    t.act(MASTER_ID, reveal(true));
    t.act(&owner, open());
    assert!(denied(&seen(&mut rx, &owner)));
    assert!(
        t.snapshot(&owner, None).content.objects[0]
            .system
            .get::<rustforge_dnd5e::economy::Chest>("chest")
            .unwrap()
            .loot
            .is_empty()
    );
    t.act(MASTER_ID, reveal(false));
    t.act(&owner, open());
    assert_eq!(
        t.snapshot(&owner, None).content.objects[0]
            .system
            .get::<rustforge_dnd5e::economy::Chest>("chest")
            .unwrap()
            .loot
            .len(),
        1
    );
    t.act(&owner, loot());
    seen(&mut rx, &owner);
    t.act(&owner, loot());
    assert!(denied(&seen(&mut rx, &owner)));

    drop(t);
    let store = Store::open(d.path()).unwrap();
    let archive = d.path().join("economy.zip");
    export_world(&store, &archive).unwrap();
    let restored = d.path().join("restored");
    import_world(&archive, &restored).unwrap();
    let t = Table::open(Store::open(&restored).unwrap(), dnd5e()).unwrap();
    let restored = t.snapshot(MASTER_ID, None);
    assert!(restored.system.get::<bool>("economyActive").unwrap());
    assert_eq!(
        restored.content.tokens[0]
            .system
            .get::<rustforge_dnd5e::economy::Shop>("shop")
            .unwrap()
            .offers[0]
            .price,
        60
    );
    let chest = restored.content.objects[0]
        .system
        .get::<rustforge_dnd5e::economy::Chest>("chest")
        .unwrap();
    assert!(chest.opened && chest.loot.is_empty());
}

#[test]
fn economy_craft_checks_tool_and_consumes_materials_only_on_success() {
    use rustforge_dnd5e::actions::EconomyAction::*;
    use rustforge_dnd5e::actions::InventoryAction;
    use rustforge_dnd5e::economy::{Ingredient, RecipeDraft};
    use rustforge_dnd5e::srd::Ability;

    let (t, d) = table();
    let owner = t.join("Аня", "", "test").unwrap().player.id;
    new_hero(&t, &owner, "artisan", CharacterStart::Random);
    t.act(
        &owner,
        Dnd5eMsg::FinishCharacter {
            id: "artisan".into(),
        },
    );
    let view = || t.snapshot(&owner, None);
    let ability = Ability::ALL
        .into_iter()
        .max_by_key(|a| view().characters.hero(0).derived.mods[a.index()])
        .unwrap();
    let material = "magic/potions-of-healing";
    let result = "magic/wand-of-fireballs";
    let tool = "item/herbalism-kit";
    let intent = |action| Dnd5eMsg::Economy {
        action: Box::new(action),
    };
    t.act(MASTER_ID, intent(SetEconomy { enabled: true }));
    let recipe = |id, dc| {
        intent(SaveRecipe {
            id,
            draft: RecipeDraft {
                name: "Работа ремесленника".into(),
                output: result.into(),
                quantity: 1,
                materials: vec![Ingredient {
                    article: material.into(),
                    quantity: 2,
                }],
                material_cost: 0,
                tool: tool.into(),
                minutes: 90,
                ability,
                dc: Some(dc),
            },
        })
    };
    t.act(MASTER_ID, recipe(None, 40));
    let id = view()
        .system
        .get::<Vec<rustforge_dnd5e::economy::Recipe>>("recipes")
        .unwrap()
        .iter()
        .find(|r| r.draft.dc == Some(40))
        .unwrap()
        .id
        .clone();
    let craft = || {
        intent(Craft {
            hero: "artisan".into(),
            recipe: id.clone(),
        })
    };
    let count = |article: &str| {
        view()
            .characters
            .hero(0)
            .sheet
            .inventory
            .iter()
            .filter(|it| it.item == article)
            .map(|it| it.qty)
            .sum::<u16>()
    };
    let give = |article: &str, quantity| Dnd5eMsg::Inventory {
        hero: "artisan".into(),
        action: InventoryAction::Add {
            article: article.into(),
            quantity,
        },
    };
    for item in &view().characters.hero(0).sheet.inventory {
        if item.item == "herbalism-kit" {
            t.act(
                MASTER_ID,
                Dnd5eMsg::Inventory {
                    hero: "artisan".into(),
                    action: InventoryAction::Drop {
                        item: item.id.clone(),
                        quantity: item.qty,
                    },
                },
            );
        }
    }
    t.act(MASTER_ID, give(material, 2));
    let minute = || t.lock().store.campaigns().unwrap()[0].calendar.minute;
    let start = minute();
    let mut rx = t.subscribe();
    t.act(&owner, craft());
    assert!(denied(&seen(&mut rx, &owner)), "нужен инструмент");
    assert_eq!(minute(), start, "отказ времени не тратит");
    t.act(MASTER_ID, give(tool, 1));
    t.act(&owner, craft());
    assert_eq!(count(material), 2);
    assert_eq!(count(result), 0);
    t.act(MASTER_ID, recipe(Some(id.clone()), 1));
    t.act(&owner, craft());
    assert_eq!(count(material), 0);
    assert_eq!(count(result), 1);
    // Неудачная и удачная работа по 90 минут.
    assert_eq!(minute(), start + 180);
    // Работу на целый день игрок сам не начнёт.
    let mut rx = t.subscribe();
    t.act(
        &owner,
        intent(Craft {
            hero: "artisan".into(),
            recipe: "srd-healing-potion".into(),
        }),
    );
    assert!(
        seen(&mut rx, &owner)
            .iter()
            .any(|m| format!("{m:?}").contains("запускает мастер"))
    );
    assert!(view().chat.iter().any(|entry| matches!(&entry.body, ChatBody::Text { text } if text.contains("1 ч 30 мин.") && text.contains("изготовлено"))));

    drop(t);
    let store = Store::open(d.path()).unwrap();
    let campaign = store.campaigns().unwrap().remove(0);
    let archive = d.path().join("recipes.zip");
    rustforge_storage::export_campaign(&store, &campaign.id, &archive).unwrap();
    let restored = d.path().join("restored");
    rustforge_storage::import_world(&archive, &restored).unwrap();
    let store = Store::open(&restored).unwrap();
    let recipes = store.recipes::<rustforge_dnd5e::economy::Recipe>().unwrap();
    assert_eq!(recipes[0].id, id);
    assert_eq!(recipes[0].draft.dc, Some(1));
}

#[test]
fn heroes_are_private_to_owner_and_master() {
    let (t, _d) = table();
    let anya = t.join("Аня", "", "x").unwrap().player.id;
    let dima = t.join("Дима", "", "x").unwrap().player.id;
    let mut rx = t.subscribe();
    new_hero(&t, &anya, "h1", CharacterStart::Random);
    let for_dima = seen(&mut rx, &dima);
    // Дима видит только сводку, без листа.
    assert!(
        for_dima
            .iter()
            .any(|m| matches!(m, ServerMsg::Heroes { heroes }
        if heroes.len() == 1 && heroes[0].owner.as_deref() == Some(anya.as_str())))
    );
    assert!(
        !for_dima
            .iter()
            .any(|m| matches!(m, ServerMsg::CharacterUpsert { .. }))
    );
    assert_eq!(t.snapshot(&anya, None).characters.len(), 1);
    assert!(t.snapshot(&dima, None).characters.is_empty());
    assert_eq!(t.snapshot(MASTER_ID, None).characters.len(), 1);

    // Чужого героя нельзя ни править, ни удалить, ни забрать, ни бросать за него.
    let mut rx = t.subscribe();
    let sheet = t.snapshot(&anya, None).characters.hero(0).sheet.clone();
    for msg in [
        Dnd5eMsg::UpdateCharacter {
            id: "h1".into(),
            sheet: Box::new(sheet),
        },
        Dnd5eMsg::DeleteCharacter { id: "h1".into() },
        Dnd5eMsg::ClaimCharacter { id: "h1".into() },
        Dnd5eMsg::SheetRoll {
            id: "h1".into(),
            roll: SheetRoll::Initiative,
            audience: Audience::Public,
        },
    ] {
        t.act(&dima, msg);
    }
    let msgs = seen(&mut rx, &dima);
    assert_eq!(
        msgs.iter()
            .filter(|m| matches!(m, ServerMsg::Denied { .. }))
            .count(),
        4
    );
    assert_eq!(t.snapshot(MASTER_ID, None).characters.len(), 1);

    // Аня отказывается — герой свободен, Дима его берёт.
    t.act(&anya, Dnd5eMsg::ReleaseCharacter { id: "h1".into() });
    t.act(&dima, Dnd5eMsg::ClaimCharacter { id: "h1".into() });
    assert!(t.snapshot(&anya, None).characters.is_empty());
    assert_eq!(t.snapshot(&dima, None).characters.hero(0).id, "h1");
}

#[test]
fn gallery_portrait_is_locked_to_one_hero() {
    let (t, _d) = table();
    let anya = t.join("Аня", "", "x").unwrap().player.id;
    let dima = t.join("Дима", "", "x").unwrap().player.id;
    new_hero(&t, &anya, "a", CharacterStart::Blank);
    new_hero(&t, &dima, "d", CharacterStart::Blank);
    let set = |who: &str, id: &str, p: &str| {
        let mut sheet = t
            .snapshot(MASTER_ID, None)
            .characters
            .heroes()
            .into_iter()
            .find(|c| c.id == id)
            .unwrap()
            .system
            .sheet;
        sheet.portrait = Some(Portrait::Gallery { id: p.into() });
        t.act(
            who,
            Dnd5eMsg::UpdateCharacter {
                id: id.into(),
                sheet: Box::new(sheet),
            },
        );
    };
    let portrait = |id: &str| {
        t.snapshot(MASTER_ID, None)
            .heroes
            .into_iter()
            .find(|h| h.id == id)
            .unwrap()
            .portrait
    };
    let gallery = |id: &str| Some(Portrait::Gallery { id: id.into() });
    set(&anya, "a", "elf-archer");
    let mut rx = t.subscribe();
    set(&dima, "d", "elf-archer");
    assert!(denied(&seen(&mut rx, &dima)), "портрет занят");
    assert_eq!(portrait("d"), None);
    // Несуществующий портрет тоже нельзя.
    set(&dima, "d", "no-such");
    assert_eq!(portrait("d"), None);
    // Аня сменила портрет — прежний освободился.
    set(&anya, "a", "drow");
    set(&dima, "d", "elf-archer");
    assert_eq!(portrait("d"), gallery("elf-archer"));
    // Удаление героя освобождает портрет.
    t.act(&dima, Dnd5eMsg::DeleteCharacter { id: "d".into() });
    set(&anya, "a", "elf-archer");
    assert_eq!(portrait("a"), gallery("elf-archer"));
    // Загруженный портрет остаётся у героя рядом с галереей.
    let asset = t.put_asset(b"RIFF    WEBP", "webp").unwrap();
    let mut sheet = t
        .snapshot(MASTER_ID, None)
        .characters
        .heroes()
        .into_iter()
        .find(|c| c.id == "a")
        .unwrap()
        .system
        .sheet;
    sheet.portrait = Some(Portrait::Upload {
        asset: asset.clone(),
    });
    t.act(
        &anya,
        Dnd5eMsg::UpdateCharacter {
            id: "a".into(),
            sheet: Box::new(sheet),
        },
    );
    assert_eq!(portrait("a"), Some(Portrait::Upload { asset }));
}

#[test]
fn token_follows_hero_owner_and_sheet_rolls_use_server_numbers() {
    use rustforge_dnd5e::actions::ProgressAction;
    use rustforge_protocol::progress::{RestKind, RestTarget};

    let (t, d) = table();
    let anya = t.join("Аня", "", "x").unwrap().player.id;
    new_hero(&t, MASTER_ID, "h", CharacterStart::Random);
    let scene = active(&t);
    let mut token = draft("Герой", None, false);
    token.character = Some("h".into());
    create(&t, &scene, token);
    let owner = |t: &Table| t.snapshot(MASTER_ID, None).content.tokens[0].owner.clone();
    assert_eq!(owner(&t), None, "герой мастера свободен");
    t.act(
        MASTER_ID,
        Dnd5eMsg::AssignCharacter {
            id: "h".into(),
            owner: Some(anya.clone()),
        },
    );
    assert_eq!(
        owner(&t),
        Some(anya.clone()),
        "токен ходит за владельцем героя"
    );

    // Бросок с листа: формулу считает сервер.
    let mut rx = t.subscribe();
    t.act(
        &anya,
        Dnd5eMsg::SheetRoll {
            id: "h".into(),
            roll: SheetRoll::Initiative,
            audience: Audience::Public,
        },
    );
    let init = t
        .snapshot(&anya, None)
        .characters
        .hero(0)
        .derived
        .initiative;
    let msgs = seen(&mut rx, &anya);
    let (roll, label) = msgs
        .iter()
        .find_map(|m| match m {
            ServerMsg::Chat { entry } => match &entry.body {
                ChatBody::Roll { roll, label, .. } => Some((roll.clone(), label.clone())),
                _ => None,
            },
            _ => None,
        })
        .expect("бросок в летописи");
    let expected = match init {
        0 => "1d20".to_owned(),
        b if b > 0 => format!("1d20+{b}"),
        b => format!("1d20-{}", -b),
    };
    assert_eq!(roll.formula, expected);
    assert!(label.unwrap().ends_with("инициатива"));

    // Готового героя можно повысить; уровень и хиты переживают перезапуск.
    t.act(&anya, Dnd5eMsg::FinishCharacter { id: "h".into() });
    let mut sheet = t.snapshot(&anya, None).characters.hero(0).sheet.clone();
    sheet.xp = rustforge_dnd5e::hero::next_level_xp(sheet.level).unwrap();
    t.act(
        MASTER_ID,
        Dnd5eMsg::UpdateCharacter {
            id: "h".into(),
            sheet: Box::new(sheet),
        },
    );
    t.act(
        MASTER_ID,
        Dnd5eMsg::Progress {
            action: ProgressAction::Rest {
                kind_of_rest: RestKind::Long,
                heroes: vec![RestTarget {
                    hero: "h".into(),
                    dice: 0,
                    recovery: None,
                    other_dice: Default::default(),
                }],
            },
        },
    );
    t.act(
        &anya,
        Dnd5eMsg::LevelUp {
            id: "h".into(),
            roll_hp: true,
            class: String::new(),
            subclass: None,
            cantrips: None,
            spells: None,
            base: None,
            feats: None,
            expertise: None,
            skills: None,
            masteries: None,
            options: None,
        },
    );
    let before = t.snapshot(MASTER_ID, None).characters.hero(0).clone();
    assert_eq!(before.sheet.level, 2);
    assert!(!before.draft);
    drop(t);
    let t = Table::open(Store::open(d.path()).unwrap(), dnd5e()).unwrap();
    let after = t.snapshot(MASTER_ID, None).characters.hero(0).clone();
    assert_eq!(after, before);

    // Удаление героя снимает привязку с токена.
    t.act(MASTER_ID, Dnd5eMsg::DeleteCharacter { id: "h".into() });
    let tok = t.snapshot(MASTER_ID, None).content.tokens[0].clone();
    assert_eq!((tok.character, tok.owner), (None, None));
}

#[test]
fn master_control_survives_resume_and_preserves_the_current_turn() {
    use rustforge_dnd5e::actions::{AttackChoice, BattleAction};

    let (t, dir) = table();
    let player = t.join("Аня", "", "controller").unwrap();
    let owner = &player.player.id;
    // Голиаф и паладин после попадания выбирают дар или кару, и стол ждёт
    // ответа: герой здесь всегда воин-человек.
    let sheet = (0..)
        .map(|seed| rustforge_dnd5e::hero::random_sheet(&mut fastrand::Rng::with_seed(seed), &[]))
        .find(|s| s.species == "human" && s.class == "fighter")
        .unwrap();
    let start = CharacterStart::Import {
        sheet: Box::new(sheet),
    };
    new_hero(&t, owner, "hero", start);
    t.act(owner, Dnd5eMsg::FinishCharacter { id: "hero".into() });
    let scene = active(&t);
    let mut hero_token = draft("Герой", None, false);
    hero_token.character = Some("hero".into());
    create(&t, &scene, hero_token);
    let id = t.snapshot(MASTER_ID, None).content.tokens[0].id.clone();
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene.clone(),
            group: false,
            surprised: Vec::new(),
        },
    );
    let mut target = draft("Цель", None, false);
    target.col = 3;
    create(&t, &scene, target);
    let target = t
        .snapshot(MASTER_ID, None)
        .content
        .tokens
        .into_iter()
        .find(|tok| tok.name == "Цель")
        .unwrap()
        .id;

    let take = |master_controlled| Dnd5eMsg::SetCharacterControl {
        id: "hero".into(),
        master_controlled,
    };
    let walk = |col, row| ClientMsg::MoveToken {
        id: id.clone(),
        col,
        row,
    };
    let roll = || Dnd5eMsg::SheetRoll {
        id: "hero".into(),
        roll: SheetRoll::Initiative,
        audience: Audience::Public,
    };
    let attack = || Dnd5eMsg::Battle {
        action: Box::new(BattleAction::Attack {
            source: id.clone(),
            target: target.clone(),
            attack: AttackChoice::Weapon(0),
        }),
    };

    let mut events = t.subscribe();
    t.act(owner, take(true));
    assert!(denied(&seen(&mut events, owner)));
    t.act(owner, walk(2, 1));
    assert!(!denied(&seen(&mut events, owner)));
    let before = t.snapshot(owner, None);
    assert!(
        before
            .movement
            .as_ref()
            .is_some_and(|m| m.remaining < m.limit)
    );
    t.act(MASTER_ID, take(true));
    let moved = t.snapshot(MASTER_ID, None).movement.unwrap();
    assert_eq!(before.movement.as_ref(), Some(&moved));
    assert!(seen(&mut events, owner).iter().any(|m| matches!(m,
        ServerMsg::CharacterUpsert { character } if character.master_controlled
    )));
    assert!(t.snapshot(owner, None).movement.is_none());

    t.leave(owner, player.conn);
    drop(t);
    let t = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
    assert_eq!(
        &t.resume(&player.token, "controller").unwrap().player.id,
        owner
    );
    let resumed = t.snapshot(owner, None);
    let mut expected = before.characters.hero(0).clone();
    expected.master_controlled = true;
    assert_eq!(resumed.characters.heroes(), [expected]);
    assert_eq!(resumed.combat, before.combat);
    assert_eq!(t.snapshot(MASTER_ID, None).movement.as_ref(), Some(&moved));

    let mut events = t.subscribe();
    for command in [
        walk(2, 2),
        roll().into(),
        attack().into(),
        ClientMsg::NextTurn,
        Dnd5eMsg::ReleaseCharacter { id: "hero".into() }.into(),
    ] {
        t.act(owner, command);
        assert!(denied(&seen(&mut events, owner)));
    }

    t.act(MASTER_ID, walk(2, 2));
    t.act(MASTER_ID, roll());
    t.act(MASTER_ID, attack());
    assert!(!denied(&seen(&mut events, MASTER_ID)));
    let current_movement = t.snapshot(MASTER_ID, None).movement.unwrap();
    assert!(current_movement.remaining < moved.remaining);

    t.act(MASTER_ID, take(false));
    let returned = t.snapshot(owner, None);
    assert_eq!(returned.characters, before.characters);
    // Ход тот же; ресурсы хода мастер потратил за героя.
    let turn = |c: &Option<rustforge_protocol::combat::CombatView>| {
        c.as_ref()
            .map(|c| (c.id.clone(), c.round, c.turn.clone(), c.order.clone()))
    };
    assert_eq!(turn(&returned.combat), turn(&before.combat));
    assert_eq!(returned.movement, Some(current_movement));
    for command in [roll().into(), walk(1, 2)] {
        t.act(owner, command);
        let msgs = seen(&mut events, owner);
        assert!(!denied(&msgs), "{msgs:?}");
    }

    t.act(MASTER_ID, take(true));
    t.act(MASTER_ID, ClientMsg::NextTurn);
    assert!(!denied(&seen(&mut events, MASTER_ID)));
    assert_eq!(
        t.snapshot(owner, None).combat.unwrap().round,
        before.combat.unwrap().round + 1
    );
}

#[test]
fn export_import_round_trip() {
    let (t, _d) = table();
    let anya = t.join("Аня", "", "x").unwrap().player.id;
    let copy_owner = t.join("Копия", "", "x").unwrap().player.id;
    new_hero(&t, &anya, "src", CharacterStart::Random);
    let src = t.snapshot(&anya, None).characters.hero(0).clone();
    // Файл экспорта — это лист; импорт создаёт нового героя с тем же листом.
    let json = serde_json::to_string(&src.sheet).unwrap();
    let mut sheet: rustforge_dnd5e::sheet::Sheet = serde_json::from_str(&json).unwrap();
    // Портрет галереи уже занят оригиналом — у копии его не будет.
    t.act(
        &copy_owner,
        Dnd5eMsg::CreateCharacter {
            id: Some("copy".into()),
            start: CharacterStart::Import {
                sheet: Box::new(sheet.clone()),
            },
        },
    );
    let copy = t
        .snapshot(&copy_owner, None)
        .characters
        .heroes()
        .into_iter()
        .find(|c| c.id == "copy")
        .unwrap();
    assert_eq!(copy.owner.as_deref(), Some(copy_owner.as_str()));
    assert_eq!(copy.sheet.portrait, None);
    sheet.portrait = None;
    assert_eq!(copy.sheet, sheet);
    assert_eq!(copy.derived, src.derived);
    assert!(!copy.draft, "полный лист импортируется готовым героем");
}

// ---------------------------------------------------------------------------
// Вики
// ---------------------------------------------------------------------------

fn draft_article(title: &str, visible: bool) -> rustforge_protocol::wiki::WikiDraft {
    rustforge_protocol::wiki::WikiDraft {
        section: rustforge_protocol::wiki::WikiSection::Places,
        title: title.into(),
        summary: String::new(),
        body: "Тайный склад контрабандистов под мельницей.".into(),
        visible,
        pages: Vec::new(),
        system: Default::default(),
    }
}

#[test]
fn hidden_world_articles_never_reach_players() {
    let (t, d) = table();
    let anya = t.join("Аня", "", "x").unwrap().player.id;
    let mut rx = t.subscribe();
    t.act(
        MASTER_ID,
        ClientMsg::WikiSave {
            id: Some("world/mill".into()),
            draft: draft_article("Старая мельница", false),
        },
    );
    // Игрок не получает ни изменения, ни статьи.
    assert!(seen(&mut rx, &anya).is_empty());
    let mut rx = t.subscribe();
    t.act(
        &anya,
        ClientMsg::WikiSearch {
            req: 7,
            query: "контрабандистов".into(),
            filter: Default::default(),
        },
    );
    t.act(
        &anya,
        ClientMsg::WikiOpen {
            id: "world/mill".into(),
        },
    );
    t.act(&anya, ClientMsg::WikiCatalog);
    let msgs = seen(&mut rx, &anya);
    assert!(
        msgs.iter()
            .any(|m| matches!(m, ServerMsg::WikiResults { req: 7, hits, .. } if hits.is_empty()))
    );
    assert!(denied(&msgs), "прямой запрос скрытой статьи отклонён");
    assert!(
        msgs.iter()
            .any(|m| matches!(m, ServerMsg::WikiCatalog { articles, .. }
        if articles.iter().all(|a| a.id != "world/mill")
            && articles.iter().all(|a| matches!(
                a.section,
                rustforge_protocol::wiki::WikiSection::Rules
                    | rustforge_protocol::wiki::WikiSection::Conditions
            ) || a.section.is_world()
                || a.pack.as_deref().is_some_and(|p| p.starts_with("system-")))))
    );
    // Игрок не может писать статьи.
    let mut rx = t.subscribe();
    t.act(
        &anya,
        ClientMsg::WikiSave {
            id: None,
            draft: draft_article("Взлом", true),
        },
    );
    assert!(denied(&seen(&mut rx, &anya)));

    // Мастер открывает статью — игрок её видит и находит.
    let mut rx = t.subscribe();
    t.act(
        MASTER_ID,
        ClientMsg::WikiSave {
            id: Some("world/mill".into()),
            draft: draft_article("Старая мельница", true),
        },
    );
    assert!(
        seen(&mut rx, &anya)
            .iter()
            .any(|m| matches!(m, ServerMsg::WikiChanged { meta } if meta.id == "world/mill"))
    );
    // «Показать игрокам».
    let mut rx = t.subscribe();
    t.act(
        MASTER_ID,
        ClientMsg::WikiShow {
            id: "spell/fireball".into(),
            page: None,
            to: Vec::new(),
            keep: false,
        },
    );
    assert!(seen(&mut rx, &anya).iter().any(
        |m| matches!(m, ServerMsg::WikiShown { article } if article.meta.title == "Огненный шар")
    ));

    // Статьи мира переживают перезапуск; статьи SRD удалить нельзя.
    drop(t);
    let t = Table::open(Store::open(d.path()).unwrap(), dnd5e()).unwrap();
    let mut rx = t.subscribe();
    t.act(
        &anya,
        ClientMsg::WikiSearch {
            req: 1,
            query: "мельницы".into(),
            filter: Default::default(),
        },
    );
    assert!(seen(&mut rx, &anya).iter().any(|m| matches!(m, ServerMsg::WikiResults { hits, .. } if hits.iter().any(|h| h.meta.id == "world/mill"))));
    let mut rx = t.subscribe();
    t.act(
        MASTER_ID,
        ClientMsg::WikiDelete {
            id: "spell/fireball".into(),
        },
    );
    assert!(denied(&seen(&mut rx, MASTER_ID)));
    t.act(
        MASTER_ID,
        ClientMsg::WikiDelete {
            id: "world/mill".into(),
        },
    );
    let mut rx = t.subscribe();
    t.act(
        &anya,
        ClientMsg::WikiOpen {
            id: "world/mill".into(),
        },
    );
    assert!(denied(&seen(&mut rx, &anya)));
}

#[test]
fn wiki_artwork_is_master_only_and_persists() {
    let (t, d) = table();
    let player = t.join("Аня", "", "x").unwrap().player.id;
    let asset = t.put_asset(b"test image", "png").unwrap();
    let monster = "monster/goblin-warrior";
    let set = |id: &str, asset: Option<&str>| ClientMsg::WikiArtwork {
        id: id.to_owned(),
        asset: asset.map(str::to_owned),
    };

    let mut rx = t.subscribe();
    t.act(&player, set(monster, Some(&asset)));
    assert!(denied(&seen(&mut rx, &player)));
    t.act(MASTER_ID, set(monster, Some("missing.png")));
    assert!(denied(&seen(&mut rx, MASTER_ID)));
    assert!(t.snapshot(&player, None).monster_art.is_empty());

    t.act(MASTER_ID, set(monster, Some(&asset)));
    assert!(seen(&mut rx, &player).iter().any(|msg| {
        matches!(msg, ServerMsg::WikiChanged { meta } if meta.id == monster
            && meta.art.as_ref().is_some_and(|art| art.custom && art.asset == asset))
    }));
    assert_eq!(
        t.snapshot(&player, None).monster_art["goblin-warrior"],
        asset
    );

    let id = "world/hidden-art";
    let save = |visible| ClientMsg::WikiSave {
        id: Some(id.into()),
        draft: draft_article("Мельница", visible),
    };
    t.act(MASTER_ID, save(false));
    t.act(MASTER_ID, set(id, Some(&asset)));
    assert!(seen(&mut rx, &player).is_empty());
    t.act(MASTER_ID, save(true));
    assert!(seen(&mut rx, &player).iter().any(|msg| {
        matches!(msg, ServerMsg::WikiChanged { meta } if meta.id == id && meta.art.is_some())
    }));

    drop(t);
    let t = Table::open(Store::open(d.path()).unwrap(), dnd5e()).unwrap();
    assert_eq!(
        t.snapshot(&player, None).monster_art["goblin-warrior"],
        asset
    );
    let mut rx = t.subscribe();
    t.act(MASTER_ID, set(monster, None));
    t.act(MASTER_ID, ClientMsg::WikiDelete { id: id.into() });
    assert!(t.snapshot(&player, None).monster_art.is_empty());
    assert!(seen(&mut rx, &player).iter().any(|msg| {
        matches!(msg, ServerMsg::WikiChanged { meta } if meta.id == monster && meta.art.is_none())
    }));
    assert!(
        Store::open(d.path())
            .unwrap()
            .wiki_art()
            .unwrap()
            .is_empty()
    );
}

// ---------------------------------------------------------------------------
// Бой
// ---------------------------------------------------------------------------

#[test]
fn inventory_consumption_transfer_and_sheet_updates_use_server_state() {
    use rustforge_dnd5e::actions::InventoryAction::*;
    use rustforge_protocol::combat::{HpChange, RollEffect};

    let (t, dir) = table();
    let scene = active(&t);
    let alice = t.join("Аня", "", "x").unwrap().player.id;
    let bob = t.join("Борис", "", "x").unwrap().player.id;
    for (user, hero) in [(&alice, "owner"), (&bob, "receiver")] {
        new_hero(&t, user, hero, CharacterStart::Random);
        t.act(user, Dnd5eMsg::FinishCharacter { id: hero.into() });
    }
    let owner = |t: &Table| t.snapshot(&alice, None).characters.hero(0);
    let receiver = |t: &Table| t.snapshot(&bob, None).characters.hero(0);
    let intent = |action| Dnd5eMsg::Inventory {
        hero: "owner".into(),
        action,
    };
    let potion = "magic/potions-of-healing";
    let add = || {
        intent(Add {
            article: potion.into(),
            quantity: 2,
        })
    };
    let find = |c: &rustforge_dnd5e::sheet::Character| {
        c.sheet.inventory.iter().find(|i| i.item == potion).cloned()
    };
    let mut bob_events = t.subscribe();
    t.act(&bob, add());
    assert!(denied(&seen(&mut bob_events, &bob)));
    assert!(find(&owner(&t)).is_none());
    t.act(MASTER_ID, add());
    let stack = find(&owner(&t)).unwrap();
    assert_eq!(stack.qty, 2);
    let old = owner(&t).system.sheet;
    let image = t.put_asset(b"test-item-image", "png").unwrap();
    t.act(
        &alice,
        intent(Image {
            item: stack.id.clone(),
            asset: Some(image.clone()),
        }),
    );
    assert_eq!(
        find(&owner(&t)).unwrap().image.as_deref(),
        Some(image.as_str())
    );

    let mut token = draft("Герой Ани", None, false);
    token.character = Some("owner".into());
    t.act(
        MASTER_ID,
        ClientMsg::CreateToken {
            scene_id: scene,
            id: Some("healing-target".into()),
            token,
        },
    );
    // Случайный орк «Неумолимой стойкостью» остался бы с 1 хитом.
    {
        let mut w = t.lock();
        let mut hero = w.characters.hero(0);
        automation_tests::plain(&mut hero, "fighter");
        w.characters[0] = hero.to_record().unwrap();
    }
    // Ровно до нуля: вдвое больший урон убил бы героя на месте.
    let hp_max = owner(&t).derived.hp_max;
    t.act(
        MASTER_ID,
        ClientMsg::ChangeHp {
            id: "healing-target".into(),
            change: HpChange::Damage(hp_max),
        },
    );
    assert_eq!(owner(&t).derived.hp, 0);
    t.act(
        &alice,
        intent(Use {
            item: stack.id.clone(),
            spell: None,
            charges: 1,
        }),
    );
    let history = t.snapshot(&alice, None).chat;
    let entry = history.last().unwrap();
    assert!(matches!(
        entry.body,
        ChatBody::Roll {
            effect: Some(RollEffect::Healing),
            ..
        }
    ));
    assert_eq!(find(&owner(&t)).unwrap().qty, 1);
    t.act(
        &alice,
        ClientMsg::ChatButton {
            entry: entry.id,
            button: "heal".into(),
            tokens: vec!["healing-target".into()],
        },
    );
    assert!(owner(&t).derived.hp > 0);

    let mut alice_events = t.subscribe();
    t.act(
        &alice,
        intent(Transfer {
            item: stack.id.clone(),
            quantity: 2,
            to: "receiver".into(),
        }),
    );
    assert!(denied(&seen(&mut alice_events, &alice)));
    assert!(find(&receiver(&t)).is_none());
    t.act(
        &alice,
        intent(Transfer {
            item: stack.id,
            quantity: 1,
            to: "receiver".into(),
        }),
    );
    assert!(find(&owner(&t)).is_none());
    assert_eq!(
        find(&receiver(&t)).unwrap().image.as_deref(),
        Some(image.as_str())
    );
    assert!(!seen(&mut alice_events, &alice).iter().any(|msg| matches!(
        msg, ServerMsg::CharacterUpsert { character } if character.id == "receiver"
    )));
    t.act(
        &alice,
        Dnd5eMsg::UpdateCharacter {
            id: "owner".into(),
            sheet: Box::new(old),
        },
    );
    assert!(find(&owner(&t)).is_none());

    drop(t);
    let t = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
    assert!(find(&owner(&t)).is_none());
    let item = find(&receiver(&t)).unwrap();
    assert_eq!(item.qty, 1);
    t.act(
        MASTER_ID,
        Dnd5eMsg::Inventory {
            hero: "receiver".into(),
            action: Drop {
                item: item.id,
                quantity: 1,
            },
        },
    );
    assert!(find(&receiver(&t)).is_none());
}

#[test]
fn magical_templates_require_authority_and_keep_instance_charges() {
    use rustforge_dnd5e::actions::InventoryAction::*;
    use rustforge_dnd5e::inventory::ItemTemplate;
    use rustforge_protocol::wiki::{WikiDraft, WikiSection};

    let (t, _dir) = table();
    let owner = t.join("Аня", "", "x").unwrap().player.id;
    new_hero(&t, &owner, "hero", CharacterStart::Random);
    t.act(&owner, Dnd5eMsg::FinishCharacter { id: "hero".into() });
    let template_id = "world/test-charm";
    t.act(
        MASTER_ID,
        ClientMsg::WikiSave {
            id: Some(template_id.into()),
            draft: WikiDraft {
                title: "Талисман углей".into(),
                section: WikiSection::Homebrew,
                summary: String::new(),
                body: "Пускает россыпь искр.".into(),
                visible: false,
                pages: Vec::new(),
                system: rustforge_dnd5e::item_data(&ItemTemplate {
                    kind: "Талисман".into(),
                    rarity: "редкий".into(),
                    attunement: true,
                    max_charges: 3,
                    formula: Some("2d4".into()),
                    ..Default::default()
                }),
            },
        },
    );
    let intent = |action| Dnd5eMsg::Inventory {
        hero: "hero".into(),
        action,
    };
    let instance = || {
        t.snapshot(&owner, None)
            .characters
            .hero(0)
            .sheet
            .inventory
            .iter()
            .find(|i| i.item == template_id)
            .cloned()
    };
    let add = || {
        intent(Add {
            article: template_id.into(),
            quantity: 1,
        })
    };
    t.act(&owner, add());
    assert!(instance().is_none());
    t.act(MASTER_ID, add());
    let id = instance().unwrap().id;
    let use_it = || {
        intent(Use {
            item: id.clone(),
            spell: None,
            charges: 2,
        })
    };
    t.act(&owner, use_it());
    assert_eq!(instance().unwrap().instance.unwrap().charges, 3);
    t.act(
        &owner,
        intent(Attune {
            item: id.clone(),
            attuned: true,
        }),
    );
    t.act(&owner, use_it());
    assert_eq!(instance().unwrap().instance.unwrap().charges, 1);
    t.act(&owner, use_it());
    t.act(&owner, intent(Recharge { item: id.clone() }));
    assert_eq!(instance().unwrap().instance.unwrap().charges, 1);
    t.act(MASTER_ID, intent(Recharge { item: id }));
    assert_eq!(instance().unwrap().instance.unwrap().charges, 3);

    let wand = "magic/wand-of-fireballs";
    t.act(
        MASTER_ID,
        intent(Add {
            article: wand.into(),
            quantity: 2,
        }),
    );
    let view = t.snapshot(&owner, None);
    let hero = view.characters.hero(0);
    let wands: Vec<_> = hero
        .sheet
        .inventory
        .iter()
        .filter(|i| i.item == wand)
        .collect();
    assert_eq!(wands.len(), 2);
    assert!(
        wands
            .iter()
            .all(|i| i.qty == 1 && i.instance.as_ref().unwrap().charges == 7)
    );
    assert_ne!(wands[0].id, wands[1].id);
}

#[test]
fn combat_movement_routes_around_walls_and_only_shares_budget_with_owner() {
    use rustforge_protocol::vision::{Door, Lighting, WallBlocks, WallDraft};

    let (t, _dir) = table();
    let scene = active(&t);
    let owner = t.join("Аня", "", "x").unwrap().player.id;
    let observer = t.join("Дима", "", "x").unwrap().player.id;
    let hero = "walker".to_owned();
    let mut other = draft("Занятая клетка", Some(&observer), false);
    other.col = 0;
    create(&t, &scene, other);
    t.act(
        MASTER_ID,
        ClientMsg::CreateToken {
            scene_id: scene.clone(),
            id: Some(hero.clone()),
            token: draft("Герой", Some(&owner), false),
        },
    );
    let mut wall = WallDraft {
        x1: 140.0,
        y1: 0.0,
        x2: 140.0,
        y2: 210.0,
        blocks: WallBlocks::default(),
        door: Some(Door::default()),
    };
    t.act(
        MASTER_ID,
        ClientMsg::CreateWall {
            scene_id: scene.clone(),
            id: Some("route-door".into()),
            wall: wall.clone(),
        },
    );
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene.clone(),
            group: false,
            surprised: Vec::new(),
        },
    );
    t.act(
        MASTER_ID,
        ClientMsg::SetInitiative {
            token: hero.clone(),
            value: 99,
        },
    );
    if t.snapshot(MASTER_ID, None).combat.unwrap().turn.as_ref() != Some(&hero) {
        t.act(MASTER_ID, ClientMsg::NextTurn);
    }

    let move_view = t.snapshot(&owner, None).movement.unwrap();
    assert_eq!(move_view.origin, [1, 1]);
    assert!(move_view.cells.contains(&[2, 1]));
    assert!(!move_view.cells.contains(&[0, 1]));
    assert!(t.snapshot(&observer, None).movement.is_none());

    let mut master_events = t.subscribe();
    let mut owner_events = t.subscribe();
    let mut observer_events = t.subscribe();
    t.act(
        &owner,
        ClientMsg::MoveToken {
            id: hero.clone(),
            col: 2,
            row: 1,
        },
    );
    let master = seen(&mut master_events, MASTER_ID);
    assert!(master.iter().any(|msg| matches!(
        msg, ServerMsg::TokenWalk { token, path, .. } if token.id == hero
        && path.len() == 6 && path[0] == [1, 1] && path[5] == [2, 1]
        && path.iter().any(|cell| cell[1] >= 3)
    )));
    assert!(seen(&mut owner_events, &owner).iter().any(|msg| matches!(
        msg, ServerMsg::Movement { movement: Some(m) } if m.remaining == 5
    )));
    let observer_messages = seen(&mut observer_events, &observer);
    assert!(observer_messages.iter().any(|msg| matches!(
        msg, ServerMsg::TokenWalk { token, path, .. } if token.id == hero && path.len() == 6
    )));
    assert!(
        !observer_messages
            .iter()
            .any(|msg| matches!(msg, ServerMsg::Movement { .. }))
    );
    t.act(
        &observer,
        Dnd5eMsg::Battle {
            action: Box::new(Battle5e::Dash {
                token: hero.clone(),
            }),
        },
    );
    assert!(denied(&seen(&mut observer_events, &observer)));
    t.act(
        &owner,
        ClientMsg::MoveToken {
            id: hero.clone(),
            col: 5,
            row: 5,
        },
    );
    assert!(denied(&seen(&mut owner_events, &owner)));
    assert_eq!(t.snapshot(&owner, None).movement.unwrap().origin, [2, 1]);
    let return_move = ClientMsg::MoveToken {
        id: hero,
        col: 1,
        row: 1,
    };
    t.act(&owner, return_move.clone());
    assert!(denied(&seen(&mut owner_events, &owner)));
    wall.door = Some(Door {
        open: true,
        locked: false,
        secret: false,
    });
    t.act(
        MASTER_ID,
        ClientMsg::UpdateWall {
            id: "route-door".into(),
            wall,
        },
    );
    assert!(
        t.snapshot(&owner, None)
            .movement
            .unwrap()
            .cells
            .contains(&[1, 1])
    );
    t.act(&owner, return_move);
    let move_view = t.snapshot(&owner, None).movement.unwrap();
    assert_eq!((move_view.origin, move_view.remaining), ([1, 1], 0));

    t.act(
        MASTER_ID,
        ClientMsg::SetLighting {
            scene_id: scene.clone(),
            lighting: Lighting {
                fog: true,
                scout: false,
                ..Lighting::default()
            },
        },
    );
    t.act(
        MASTER_ID,
        ClientMsg::Fog {
            scene_id: scene,
            cells: vec![[1, 1], [2, 1]],
            reveal: true,
        },
    );
    t.act(
        &owner,
        Dnd5eMsg::Battle {
            action: Box::new(Battle5e::Dash {
                token: "walker".into(),
            }),
        },
    );
    assert_eq!(t.snapshot(&owner, None).movement.unwrap().cells, [[2, 1]]);
    assert!(
        t.snapshot(MASTER_ID, None)
            .movement
            .unwrap()
            .cells
            .contains(&[3, 1])
    );
    let mut observer_events = t.subscribe();
    t.act(
        MASTER_ID,
        ClientMsg::MoveToken {
            id: "walker".into(),
            col: 3,
            row: 1,
        },
    );
    assert!(seen(&mut observer_events, &observer).iter().any(|msg| matches!(
        msg, ServerMsg::TokenWalk { token, path, .. } if token.id == "walker" && path.is_empty()
    )));
}

#[test]
fn finished_hero_keeps_build_and_coins_on_player_edits() {
    let (t, _dir) = table();
    let owner = t.join("Игрок", "", "hero-edit").unwrap().player.id;
    new_hero(&t, &owner, "locked", CharacterStart::Random);
    let before = t.snapshot(&owner, None).characters.hero(0).sheet.clone();
    let mut edited = before.clone();
    edited.method = rustforge_dnd5e::sheet::AbilityMethod::Manual;
    edited.base = [20; 6];
    edited.coins.gp = 999999;
    edited.name = "Клён".into();
    t.act(
        &owner,
        Dnd5eMsg::UpdateCharacter {
            id: "locked".into(),
            sheet: Box::new(edited),
        },
    );
    let after = t.snapshot(&owner, None).characters.hero(0).sheet.clone();
    assert_eq!(after.name, "Клён");
    assert_eq!(after.base, before.base);
    assert_eq!(after.method, before.method);
    assert_eq!(after.coins, before.coins);
}

#[test]
fn combat_movement_counts_hex_steps_and_persists_hero_speed_budget() {
    use rustforge_protocol::GridKind;

    let (t, dir) = table();
    let scene = active(&t);
    let owner = t.join("Аня", "", "x").unwrap().player.id;
    new_hero(&t, &owner, "wood-elf", CharacterStart::Random);
    let mut sheet = t.snapshot(&owner, None).characters.hero(0).system.sheet;
    sheet.species = "elf".into();
    sheet.lineage = "wood".into();
    sheet.class = "fighter".into();
    t.act(
        MASTER_ID,
        Dnd5eMsg::UpdateCharacter {
            id: "wood-elf".into(),
            sheet: Box::new(sheet),
        },
    );
    t.act(
        &owner,
        Dnd5eMsg::FinishCharacter {
            id: "wood-elf".into(),
        },
    );
    let mut token = draft("Эльф", Some(&owner), false);
    token.character = Some("wood-elf".into());
    let id = "walker".to_owned();
    t.act(
        MASTER_ID,
        ClientMsg::CreateToken {
            scene_id: scene.clone(),
            id: Some(id.clone()),
            token,
        },
    );
    let mut grid = t.snapshot(MASTER_ID, None).content.scene.grid;
    // Оба варианта смещения гексов. От (1, 1) до (2, 2) один шаг.
    for kind in [GridKind::HexCols, GridKind::HexRows] {
        grid.kind = kind;
        t.act(
            MASTER_ID,
            ClientMsg::SetGrid {
                scene_id: scene.clone(),
                grid: grid.clone(),
            },
        );
        t.act(
            MASTER_ID,
            ClientMsg::StartCombat {
                scene_id: scene.clone(),
                group: false,
                surprised: Vec::new(),
            },
        );
        assert_eq!(t.snapshot(&owner, None).movement.unwrap().remaining, 35);
        t.act(
            &owner,
            ClientMsg::MoveToken {
                id: id.clone(),
                col: 2,
                row: 2,
            },
        );
        assert_eq!(t.snapshot(&owner, None).movement.unwrap().remaining, 30);
        t.act(
            &owner,
            ClientMsg::MoveToken {
                id: id.clone(),
                col: 1,
                row: 1,
            },
        );
        assert_eq!(t.snapshot(&owner, None).movement.unwrap().remaining, 25);
    }
    t.act(
        &owner,
        Dnd5eMsg::Battle {
            action: Box::new(Battle5e::Dash { token: id.clone() }),
        },
    );
    t.act(
        &owner,
        Dnd5eMsg::Battle {
            action: Box::new(Battle5e::Dash { token: id }),
        },
    );
    let movement = t.snapshot(&owner, None).movement.unwrap();
    assert_eq!((movement.limit, movement.remaining), (70, 60));

    drop(t);
    let t = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
    assert_eq!(t.snapshot(&owner, None).movement.unwrap(), movement);
    t.act(&owner, ClientMsg::NextTurn);
    let movement = t.snapshot(&owner, None).movement.unwrap();
    assert_eq!((movement.limit, movement.remaining), (35, 35));
}

#[test]
fn combat_flow_hp_words_and_apply_damage() {
    use rustforge_protocol::combat::{HpChange, RollEffect, TokenHp};
    let (t, _d) = table();
    let anya = t.join("Аня", "", "x").unwrap().player.id;
    let scene = active(&t);
    // Герой Ани и его токен; тролль и скрытый шаман мастера.
    new_hero(&t, &anya, "h", CharacterStart::Random);
    t.act(&anya, Dnd5eMsg::FinishCharacter { id: "h".into() });
    {
        // Запас хитов, чтобы 20 урона не убили героя 1 уровня на месте.
        let mut w = t.lock();
        let mut hero = w.characters.hero(0);
        hero.sheet.level = 9;
        hero.sheet.hp_rolls = vec![8; 8];
        hero.derived = rustforge_dnd5e::hero::derive(&hero.sheet);
        w.characters[0] = hero.to_record().unwrap();
    }
    let mut hero_tok = draft("Герой", None, false);
    hero_tok.character = Some("h".into());
    create(&t, &scene, hero_tok);
    let mut troll = draft("Тролль", None, false);
    troll.stat = Some("troll".into());
    troll.resources.insert(
        "hp".into(),
        TokenHp {
            current: 94,
            max: 94,
            temp: 0,
        },
    );
    create(&t, &scene, troll);
    create(&t, &scene, draft("Шаман", None, true));
    let id_of = |name: &str| {
        t.snapshot(MASTER_ID, None)
            .content
            .tokens
            .into_iter()
            .find(|x| x.name == name)
            .unwrap()
            .id
    };
    let (hero, troll, shaman) = (id_of("Герой"), id_of("Тролль"), id_of("Шаман"));

    // Игрок не может начать бой.
    let mut rx = t.subscribe();
    t.act(
        &anya,
        ClientMsg::StartCombat {
            scene_id: scene.clone(),
            group: false,
            surprised: Vec::new(),
        },
    );
    assert!(denied(&seen(&mut rx, &anya)));

    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene.clone(),
            group: false,
            surprised: Vec::new(),
        },
    );
    let master = t.snapshot(MASTER_ID, None).combat.unwrap();
    assert_eq!(master.order.len(), 3);
    let player = t.snapshot(&anya, None).combat.unwrap();
    assert_eq!(player.order.len(), 2, "скрытый шаман игроку не виден");
    assert!(player.order.iter().all(|c| c.token != shaman));

    // Игрок видит хиты тролля только словом, свой токен — точно.
    let view = t.snapshot(&anya, None).content.tokens;
    let tv = view.iter().find(|x| x.id == troll).unwrap();
    assert_eq!(
        (tv.resource("hp"), tv.health.as_deref()),
        (None, Some("невредим"))
    );
    assert!(
        view.iter()
            .find(|x| x.id == hero)
            .unwrap()
            .resource("hp")
            .is_some()
    );

    // Мастер бросает урон и применяет его к троллю: −сумма броска.
    t.act(
        MASTER_ID,
        ClientMsg::Roll {
            formula: "50".into(),
            label: Some("Огненный шар".into()),
            audience: Audience::Public,
            effect: Some(RollEffect::Damage),
        },
    );
    let entry = t.snapshot(MASTER_ID, None).chat.last().unwrap().id;
    let mut rx = t.subscribe();
    t.act(
        MASTER_ID,
        ClientMsg::ChatButton {
            entry,
            button: "apply".into(),
            tokens: vec![troll.clone()],
        },
    );
    let tv = t
        .snapshot(MASTER_ID, None)
        .content
        .tokens
        .into_iter()
        .find(|x| x.id == troll)
        .unwrap();
    assert_eq!(tv.resource("hp").unwrap().current, 44);
    // Игроку прилетело слово, а точная запись урона — только мастеру.
    let msgs = seen(&mut rx, &anya);
    assert!(msgs.iter().any(|m| matches!(m, ServerMsg::TokenUpsert { token, .. } if token.id == troll && token.resource("hp").is_none() && token.health.as_deref() == Some("тяжело ранен"))));
    assert!(!msgs.iter().any(|m| matches!(m, ServerMsg::Chat { entry } if matches!(&entry.body, ChatBody::Text { text } if text.contains("−50")))));

    // Половина урона по герою уходит в лист героя: временные хиты — первыми.
    t.act(
        MASTER_ID,
        ClientMsg::ChangeHp {
            id: hero.clone(),
            change: HpChange::SetTemp(5),
        },
    );
    let before = t.snapshot(&anya, None).characters.hero(0).derived.hp;
    t.act(
        MASTER_ID,
        ClientMsg::ChatButton {
            entry,
            button: "half".into(),
            tokens: vec![hero.clone()],
        },
    );
    let c = &t.snapshot(&anya, None).characters.hero(0);
    assert_eq!(c.sheet.hp.temp, 0);
    assert_eq!(c.derived.hp, before.saturating_sub(20));
    let tok = t
        .snapshot(&anya, None)
        .content
        .tokens
        .into_iter()
        .find(|x| x.id == hero)
        .unwrap();
    assert_eq!(
        tok.resource("hp").unwrap().current,
        c.derived.hp,
        "токен героя показывает хиты листа"
    );

    // Состояния ставит только мастер: игрок не может ни чужому, ни своему.
    let mut rx = t.subscribe();
    t.act(
        &anya,
        ClientMsg::SetCondition {
            id: troll.clone(),
            condition: "prone".into(),
            on: true,
        },
    );
    assert!(denied(&seen(&mut rx, &anya)));
    t.act(
        &anya,
        ClientMsg::SetCondition {
            id: hero.clone(),
            condition: "poisoned".into(),
            on: true,
        },
    );
    assert!(denied(&seen(&mut rx, &anya)));
    t.act(
        MASTER_ID,
        ClientMsg::SetCondition {
            id: hero.clone(),
            condition: "poisoned".into(),
            on: true,
        },
    );
    t.act(
        MASTER_ID,
        ClientMsg::SetCondition {
            id: troll.clone(),
            condition: "prone".into(),
            on: true,
        },
    );
    let view = t.snapshot(&anya, None).content.tokens;
    assert_eq!(
        view.iter().find(|x| x.id == troll).unwrap().conditions,
        ["prone"]
    );
    assert_eq!(
        view.iter().find(|x| x.id == hero).unwrap().conditions,
        ["poisoned"]
    );

    // «Конец хода» — только в свой ход; мастер ведёт очередь.
    let order = t.snapshot(MASTER_ID, None).combat.unwrap();
    let first = order.turn.clone().unwrap();
    if first != hero {
        let mut rx = t.subscribe();
        t.act(&anya, ClientMsg::NextTurn);
        assert!(denied(&seen(&mut rx, &anya)));
    }
    for _ in 0..3 {
        t.act(MASTER_ID, ClientMsg::NextTurn);
    }
    let c = t.snapshot(MASTER_ID, None).combat.unwrap();
    assert_eq!((c.round, c.turn.as_deref()), (2, Some(first.as_str())));
    t.act(MASTER_ID, ClientMsg::EndCombat);
    assert!(t.snapshot(&anya, None).combat.is_none());
}

/// Предмет статьи мира — отдельная запись предмета; старые статьи с шаблоном
/// в черновике переносятся при открытии мира, герои получают тип и имя.
#[test]
fn world_items_are_records_and_old_articles_migrate() {
    use rustforge_dnd5e::inventory::ItemTemplate;
    use rustforge_protocol::wiki::{WikiDraft, WikiSection};
    use rustforge_storage::WorldArticle;

    let dir = tempfile::tempdir().unwrap();
    {
        let store = Store::open(dir.path()).unwrap();
        // Статья в формате до общих записей: шаблон предмета в черновике.
        store
            .save_article(&WorldArticle {
                id: "world/old-ring".into(),
                draft: WikiDraft {
                    section: WikiSection::Homebrew,
                    title: "Старое кольцо".into(),
                    summary: String::new(),
                    body: "Кольцо из старого мира.".into(),
                    visible: false,
                    pages: Vec::new(),
                    system: rustforge_dnd5e::item_data(&ItemTemplate {
                        kind: "Кольцо".into(),
                        ..Default::default()
                    }),
                },
            })
            .unwrap();
    }
    let t = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
    let owner = t.join("Аня", "", "x").unwrap().player.id;
    new_hero(&t, &owner, "hero", CharacterStart::Random);
    {
        let inner = t.lock();
        assert_eq!(inner.items.len(), 1);
        assert_eq!(inner.items[0].id, "world/old-ring");
        assert_eq!(inner.items[0].kind, "item");
        assert_eq!(inner.items[0].name, "Старое кольцо");
        let article = inner.wiki.get("world/old-ring").unwrap();
        assert!(rustforge_dnd5e::item_of(&article.usage).is_some());
        assert_eq!(article.meta.inventory_item, Some(true));
        let stored = inner.store.articles().unwrap();
        assert!(
            stored[0].draft.system.is_empty(),
            "шаблон ушёл из черновика"
        );
        assert_eq!(inner.characters[0].kind, "hero");
    }
    t.act(
        MASTER_ID,
        ClientMsg::WikiSave {
            id: Some("world/new-amulet".into()),
            draft: WikiDraft {
                section: WikiSection::Places,
                title: "Амулет".into(),
                summary: String::new(),
                body: "Тёплый на ощупь.".into(),
                visible: false,
                pages: Vec::new(),
                system: rustforge_dnd5e::item_data(&ItemTemplate {
                    kind: "Амулет".into(),
                    ..Default::default()
                }),
            },
        },
    );
    assert_eq!(t.lock().store.items().unwrap().len(), 2);
    t.act(
        MASTER_ID,
        ClientMsg::WikiDelete {
            id: "world/new-amulet".into(),
        },
    );
    drop(t);
    let t = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
    let inner = t.lock();
    assert_eq!(inner.items.len(), 1);
    assert!(inner.wiki.get("world/new-amulet").is_none());
    let hero = &inner.characters[0];
    assert_eq!(
        hero.name,
        hero.parse::<rustforge_dnd5e::HeroData>()
            .unwrap()
            .sheet
            .name
    );
}

/// Запрос броска мастера: игрок отвечает своим героем, чужим — нельзя;
/// скрытая СЛ игрокам не уходит, мастер видит итог и успех.
#[test]
fn roll_request_collects_answers_and_hides_the_dc() {
    use rustforge_dnd5e::srd::Ability;
    let (t, _d) = table();
    let anya = t.join("Аня", "", "x").unwrap().player.id;
    let boris = t.join("Борис", "", "y").unwrap().player.id;
    new_hero(&t, MASTER_ID, "h", CharacterStart::Random);
    t.act(MASTER_ID, Dnd5eMsg::FinishCharacter { id: "h".into() });
    t.act(
        MASTER_ID,
        Dnd5eMsg::AssignCharacter {
            id: "h".into(),
            owner: Some(anya.clone()),
        },
    );
    let scene = active(&t);
    let mut token = draft("Герой", None, false);
    token.character = Some("h".into());
    create(&t, &scene, token);

    // Игрок запросить бросок не может.
    let mut rx = t.subscribe();
    t.act(
        &anya,
        Dnd5eMsg::RequestRoll {
            roll: SheetRoll::Save {
                ability: Ability::Dex,
            },
            dc: Some(13),
            hide_dc: true,
            heroes: Vec::new(),
        },
    );
    assert!(denied(&seen(&mut rx, &anya)));

    // Мастер просит всю группу; игрок видит запрос без СЛ.
    t.act(
        MASTER_ID,
        Dnd5eMsg::RequestRoll {
            roll: SheetRoll::Save {
                ability: Ability::Dex,
            },
            dc: Some(13),
            hide_dc: true,
            heroes: Vec::new(),
        },
    );
    let request = |chat: &[rustforge_protocol::ChatEntry]| {
        chat.iter().find_map(|entry| match &entry.body {
            ChatBody::Request { dc, answers, .. } => Some((entry.id, *dc, answers.clone())),
            _ => None,
        })
    };
    let chat_of = |msgs: &[ServerMsg]| -> Vec<rustforge_protocol::ChatEntry> {
        msgs.iter()
            .filter_map(|m| match m {
                ServerMsg::Chat { entry } => Some(entry.clone()),
                _ => None,
            })
            .collect()
    };
    let mut rx_player = t.subscribe();
    let (id, dc, answers) = request(&t.snapshot(&anya, None).chat).expect("запрос в летописи");
    assert_eq!(dc, None, "скрытая СЛ игроку не видна");
    assert_eq!(answers.len(), 1);
    assert_eq!(answers[0].hero, "h");
    assert_eq!(
        request(&t.snapshot(MASTER_ID, None).chat).unwrap().1,
        Some(13),
        "мастер видит СЛ"
    );

    // Чужой игрок за героя не бросает.
    t.act(
        &boris,
        Dnd5eMsg::AnswerRequest {
            entry: id,
            hero: "h".into(),
            fix: None,
        },
    );
    assert!(denied(&seen(&mut rx_player, &boris)));

    // Владелец бросает; итог и успех попадают в запрос, повторно бросить нельзя.
    let mut rx = t.subscribe();
    t.act(
        &anya,
        Dnd5eMsg::AnswerRequest {
            entry: id,
            hero: "h".into(),
            fix: None,
        },
    );
    let msgs = seen(&mut rx, MASTER_ID);
    let (_, _, answers) = request(&chat_of(&msgs)).expect("запрос обновлён");
    let total = answers[0].total.expect("итог броска");
    assert_eq!(answers[0].success, Some(total >= 13));
    assert!(msgs.iter().any(
        |m| matches!(m, ServerMsg::Chat { entry } if matches!(entry.body, ChatBody::Roll { .. }))
    ));
    let (_, _, stored) = request(&t.snapshot(MASTER_ID, None).chat).unwrap();
    assert_eq!(stored[0].total, Some(total));
    let (_, _, shown) = request(&t.snapshot(&anya, None).chat).unwrap();
    assert_eq!(shown[0].total, Some(total), "игрок видит свой итог");
    assert_eq!(
        shown[0].success, None,
        "успех при скрытой СЛ игроку не виден"
    );
    let mut rx = t.subscribe();
    t.act(
        &anya,
        Dnd5eMsg::AnswerRequest {
            entry: id,
            hero: "h".into(),
            fix: None,
        },
    );
    assert!(denied(&seen(&mut rx, &anya)), "второй бросок отклонён");
}

/// Рисунки: игрок рисует только на активной сцене и стирает только свои;
/// мастер стирает все; рисунки переживают перезапуск.
#[test]
fn drawings_are_shared_and_erased_by_their_author() {
    use rustforge_protocol::drawing::{DrawingDraft, DrawingShape};
    let (t, d) = table();
    let anya = t.join("Аня", "", "x").unwrap().player.id;
    let scene = active(&t);
    let line = |id: &str| ClientMsg::Draw {
        scene_id: scene.clone(),
        id: Some(id.into()),
        drawing: DrawingDraft {
            shape: DrawingShape::Free,
            points: vec![[10.0, 10.0], [40.0, 30.0]],
            width: 4.0,
            text: String::new(),
            color: None,
        },
    };
    t.act(&anya, line("a1"));
    t.act(MASTER_ID, line("m1"));
    let drawings = |t: &Table, who: &str| t.snapshot(who, None).content.drawings;
    assert_eq!(drawings(&t, &anya).len(), 2, "рисунки видят все");
    assert_eq!(drawings(&t, &anya)[0].author, anya);

    // Чужой рисунок игрок не стирает.
    let mut rx = t.subscribe();
    t.act(&anya, ClientMsg::EraseDrawing { id: "m1".into() });
    assert!(denied(&seen(&mut rx, &anya)));
    // «Очистить мои» стирает только своё.
    t.act(
        &anya,
        ClientMsg::ClearDrawings {
            scene_id: scene.clone(),
            all: true,
        },
    );
    let left = drawings(&t, MASTER_ID);
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].id, "m1");

    // На неактивной сцене игрок не рисует.
    t.act(
        MASTER_ID,
        ClientMsg::CreateScene {
            campaign_id: t.snapshot(MASTER_ID, None).library.unwrap().campaigns[0]
                .id
                .clone(),
            id: Some("s2".into()),
            name: "Вторая".into(),
        },
    );
    let mut rx = t.subscribe();
    t.act(
        &anya,
        ClientMsg::Draw {
            scene_id: "s2".into(),
            id: None,
            drawing: DrawingDraft {
                shape: DrawingShape::Text,
                points: vec![[1.0, 1.0]],
                width: 2.0,
                text: "здесь".into(),
                color: None,
            },
        },
    );
    assert!(denied(&seen(&mut rx, &anya)));

    drop(t);
    let t = Table::open(Store::open(d.path()).unwrap(), dnd5e()).unwrap();
    assert_eq!(drawings(&t, MASTER_ID).len(), 1, "рисунок сохранился");
    t.act(
        MASTER_ID,
        ClientMsg::ClearDrawings {
            scene_id: scene.clone(),
            all: true,
        },
    );
    assert!(drawings(&t, MASTER_ID).is_empty(), "мастер стирает все");
}

#[test]
fn hero_actions_scrolls_and_token_defense_follow_rules() {
    use rustforge_dnd5e::actions::InventoryAction::*;
    use rustforge_dnd5e::inventory::SPELL_SCROLL;

    let (t, _dir) = table();
    let scene = active(&t);
    let owner = t.join("Аня", "", "x").unwrap().player.id;
    let stranger = t.join("Дима", "", "x").unwrap().player.id;
    new_hero(&t, &owner, "hero", CharacterStart::Random);
    t.act(&owner, Dnd5eMsg::FinishCharacter { id: "hero".into() });
    let hero = || t.snapshot(&owner, None).characters.hero(0);
    let mut rx = t.subscribe();

    // Атаки и заклинания больше не бросаются с листа напрямую.
    for roll in [
        SheetRoll::Attack { index: 0 },
        SheetRoll::Damage { index: 0 },
        SheetRoll::SpellAttack,
        SheetRoll::SpellEffect {
            spell: "fire-bolt".into(),
        },
    ] {
        t.act(
            &owner,
            Dnd5eMsg::SheetRoll {
                id: "hero".into(),
                roll,
                audience: Audience::Public,
            },
        );
        assert!(denied(&seen(&mut rx, &owner)));
    }
    // Список действий строит система; оружие есть у любого готового героя.
    assert!(
        hero()
            .derived
            .actions
            .iter()
            .any(|a| a.id.starts_with("weapon:"))
    );

    // Свиток: заклинание вписывает только мастер, игрок его не выбирает.
    let intent = |action| Dnd5eMsg::Inventory {
        hero: "hero".into(),
        action,
    };
    t.act(
        MASTER_ID,
        intent(Add {
            article: SPELL_SCROLL.into(),
            quantity: 2,
        }),
    );
    let blank = hero()
        .sheet
        .inventory
        .iter()
        .find(|i| i.item == SPELL_SCROLL)
        .unwrap()
        .id
        .clone();
    let scroll_spell = || {
        intent(ScrollSpell {
            item: blank.clone(),
            spell: "fireball".into(),
        })
    };
    t.act(&owner, scroll_spell());
    assert!(denied(&seen(&mut rx, &owner)));
    assert!(
        hero()
            .sheet
            .inventory
            .iter()
            .all(|i| i.instance.as_ref().is_none_or(|x| x.spell.is_none()))
    );
    t.act(MASTER_ID, scroll_spell());
    let scrolls: Vec<_> = hero()
        .sheet
        .inventory
        .iter()
        .filter(|i| i.item == SPELL_SCROLL)
        .cloned()
        .collect();
    assert_eq!(scrolls.len(), 2, "из пачки вписан один свиток");
    let written = scrolls
        .iter()
        .find(|i| {
            i.instance
                .as_ref()
                .is_some_and(|x| x.spell.as_deref() == Some("fireball"))
        })
        .expect("заклинание хранится в свитке");
    assert_eq!(written.qty, 1);
    let action = format!("item:{}", written.id);
    assert!(hero().derived.actions.iter().any(|a| a.id == action));

    // КД героя видят все, кто видит его токен; КД монстра — только мастер.
    let mut token = draft("Аня", Some(&owner), false);
    token.character = Some("hero".into());
    let mut monster = draft("Гоблин", None, false);
    monster.col = 5;
    monster.stat = Some("goblin-warrior".into());
    for (id, token) in [("hero-token", token), ("monster", monster)] {
        t.act(
            MASTER_ID,
            ClientMsg::CreateToken {
                scene_id: scene.clone(),
                id: Some(id.into()),
                token,
            },
        );
    }
    let ask = |token: &str| Dnd5eMsg::TokenDefense {
        token: token.into(),
    };
    let defense = |viewer: &str, rx: &mut _| {
        seen(rx, viewer)
            .iter()
            .filter_map(event)
            .find_map(|e| match e {
                Dnd5eEvent::TokenDefense { defense, .. } => Some(defense.ac),
                _ => None,
            })
    };
    let ac = Some(i32::from(hero().derived.ac));
    t.act(&owner, ask("hero-token"));
    assert_eq!(defense(&owner, &mut rx), ac);
    t.act(&stranger, ask("hero-token"));
    assert_eq!(defense(&stranger, &mut rx), ac);
    t.act(&stranger, ask("monster"));
    assert_eq!(defense(&stranger, &mut rx), None);
    t.act(MASTER_ID, ask("monster"));
    assert!(defense(MASTER_ID, &mut rx).is_some());
}

/// Папки каталогов: мастер раскладывает персонажей, заготовки и предметы мира,
/// папки переживают перезапуск и правку статьи; игроку нельзя.
#[test]
fn catalog_folders_survive_edits_and_restart() {
    use rustforge_dnd5e::inventory::ItemTemplate;
    use rustforge_protocol::Catalog;
    use rustforge_protocol::wiki::{WikiDraft, WikiSection};

    let dir = tempfile::tempdir().unwrap();
    let t = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
    let anya = t.join("Аня", "", "x").unwrap().player.id;
    new_hero(&t, &anya, "hero", CharacterStart::Random);
    let amulet = || WikiDraft {
        section: WikiSection::Homebrew,
        title: "Амулет".into(),
        summary: String::new(),
        body: "Тёплый на ощупь.".into(),
        visible: true,
        pages: Vec::new(),
        system: rustforge_dnd5e::item_data(&ItemTemplate {
            kind: "Амулет".into(),
            ..Default::default()
        }),
    };
    t.act(
        MASTER_ID,
        ClientMsg::WikiSave {
            id: Some("world/amulet".into()),
            draft: amulet(),
        },
    );
    t.act(
        MASTER_ID,
        ClientMsg::SaveTemplate {
            id: Some("goblin".into()),
            template: rustforge_protocol::TemplateDraft {
                name: "Гоблин".into(),
                size: 1,
                color: "#336633".into(),
                note: String::new(),
                ..Default::default()
            },
        },
    );
    let folder = |catalog, id: &str, name: &str| ClientMsg::SetFolder {
        catalog,
        id: id.into(),
        folder: Some(format!("  {name}  ")),
    };
    let mut rx = t.subscribe();
    t.act(&anya, folder(Catalog::Actors, "hero", "Мои"));
    assert!(denied(&seen(&mut rx, &anya)), "папки раскладывает мастер");
    t.act(MASTER_ID, folder(Catalog::Actors, "hero", "Отряд"));
    t.act(MASTER_ID, folder(Catalog::Templates, "goblin", "Гоблины"));
    t.act(
        MASTER_ID,
        folder(Catalog::Items, "world/amulet", "Сокровища"),
    );
    let msgs = seen(&mut rx, &anya);
    assert!(msgs.iter().any(|m| matches!(m,
        ServerMsg::CharacterUpsert { character } if character.folder.as_deref() == Some("Отряд"))));
    assert!(msgs.iter().any(|m| matches!(m,
        ServerMsg::WikiChanged { meta } if meta.folder.as_deref() == Some("Сокровища"))));
    assert!(
        msgs.iter().any(|m| matches!(m,
        ServerMsg::Heroes { heroes } if heroes[0].folder.as_deref() == Some("Отряд"))),
        "игроки видят папки героев"
    );
    t.act(MASTER_ID, folder(Catalog::Items, "srd/nope", "X"));
    assert!(denied(&seen(&mut rx, MASTER_ID)));
    // Правка статьи и заготовки не выкладывает их из папок.
    t.act(
        MASTER_ID,
        ClientMsg::WikiSave {
            id: Some("world/amulet".into()),
            draft: amulet(),
        },
    );
    t.act(
        MASTER_ID,
        ClientMsg::SaveTemplate {
            id: Some("goblin".into()),
            template: rustforge_protocol::TemplateDraft {
                name: "Гоблин-лучник".into(),
                size: 1,
                color: "#336633".into(),
                note: String::new(),
                ..Default::default()
            },
        },
    );
    drop(t);
    let t = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
    let inner = t.lock();
    assert_eq!(inner.characters[0].folder.as_deref(), Some("Отряд"));
    assert_eq!(inner.templates[0].folder.as_deref(), Some("Гоблины"));
    assert_eq!(inner.items[0].folder.as_deref(), Some("Сокровища"));
    let catalog = inner.wiki.catalog(true);
    let meta = catalog.iter().find(|a| a.id == "world/amulet").unwrap();
    assert_eq!(meta.folder.as_deref(), Some("Сокровища"));
    drop(inner);
    // Пустое имя — обратно в корень.
    t.act(
        MASTER_ID,
        ClientMsg::SetFolder {
            catalog: Catalog::Actors,
            id: "hero".into(),
            folder: Some("   ".into()),
        },
    );
    assert_eq!(t.lock().characters[0].folder, None);
}

/// Компендиумы: пакеты системы по разделам, пакет мира от мастера и пакет
/// плагина; поиск по всем пакетам со стеммером; импорт записи в мир.
#[test]
fn compendium_packs_search_and_import() {
    use rustforge_protocol::wiki::{PackEntry, PackFile, PackSource, WikiFilter, WikiSection};

    let dir = tempfile::tempdir().unwrap();
    let t = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
    let anya = t.join("Аня", "", "x").unwrap().player.id;
    let pack = PackFile {
        id: "swamp".into(),
        label: "Болотные истории".into(),
        source: "Своё, CC-BY-4.0".into(),
        entries: vec![PackEntry {
            id: "hag".into(),
            section: WikiSection::People,
            title: "Болотная ведьма".into(),
            summary: String::new(),
            body: "Ведьма варит зелья из тины у старой мельницы.".into(),
            system: Default::default(),
        }],
    };
    let mut rx = t.subscribe();
    t.act(
        &anya,
        ClientMsg::PackSave {
            pack: Box::new(pack.clone()),
        },
    );
    assert!(denied(&seen(&mut rx, &anya)), "пакеты загружает мастер");
    t.act(
        MASTER_ID,
        ClientMsg::PackSave {
            pack: Box::new(pack.clone()),
        },
    );
    {
        let inner = t.lock();
        let packs = inner.wiki.packs(false);
        let src = |s| packs.iter().filter(|p| p.source == s).count();
        assert!(
            src(PackSource::System) >= 3,
            "заклинания, бестиарий, предметы"
        );
        assert!(
            packs
                .iter()
                .any(|p| p.id == "system-spells" && p.count > 100)
        );
        assert_eq!(src(PackSource::World), 1);
        // Поиск по всем пакетам с русским стеммером: «зелье» → «зелья».
        let all = inner.wiki.search("зелье", &WikiFilter::default(), true);
        let found = rustforge_wiki::titles(&all.hits);
        assert!(found.contains(&"Болотная ведьма".to_owned()), "{found:?}");
        let only = inner.wiki.search(
            "зелье",
            &WikiFilter {
                pack: Some("world-swamp".into()),
                ..Default::default()
            },
            true,
        );
        assert_eq!(rustforge_wiki::titles(&only.hits), ["Болотная ведьма"]);
    }
    // Импорт: запись пакета — статья мира с источником; монстр — ещё и заготовка.
    t.act(
        &anya,
        ClientMsg::WikiImport {
            id: "pack/world-swamp/hag".into(),
            text: None,
        },
    );
    assert!(denied(&seen(&mut rx, &anya)));
    t.act(
        MASTER_ID,
        ClientMsg::WikiImport {
            id: "pack/world-swamp/hag".into(),
            text: None,
        },
    );
    t.act(
        MASTER_ID,
        ClientMsg::WikiImport {
            id: "monster/goblin-warrior".into(),
            text: None,
        },
    );
    {
        let inner = t.lock();
        let world: Vec<_> = inner
            .wiki
            .catalog(false)
            .into_iter()
            .filter(|a| a.id.starts_with("world/"))
            .collect();
        let hag = world.iter().find(|a| a.title == "Болотная ведьма").unwrap();
        assert_eq!(hag.section, WikiSection::People);
        assert!(
            !hag.visible,
            "импорт скрыт от игроков, пока мастер не покажет"
        );
        let body = &inner.wiki.get(&hag.id).unwrap().body;
        assert!(body.contains("Источник: Своё, CC-BY-4.0"), "{body}");
        let goblin = world
            .iter()
            .find(|a| a.section == WikiSection::Homebrew)
            .unwrap();
        let gb = &inner.wiki.get(&goblin.id).unwrap().body;
        assert!(gb.contains("Источник: "), "{gb}");
        assert_eq!(inner.templates.len(), 1, "монстр стал заготовкой токена");
    }
    // Пакет мира переживает перезапуск, а удалять его может только мастер.
    drop(t);
    let t = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
    assert!(t.lock().wiki.get("pack/world-swamp/hag").is_some());
    t.act(MASTER_ID, ClientMsg::PackDelete { id: "swamp".into() });
    assert!(t.lock().wiki.get("pack/world-swamp/hag").is_none());
    assert!(t.lock().store.packs().unwrap().is_empty());
}

/// Журнал: страницы, секреты мастера не уходят игрокам (открытие, показ,
/// поиск), старые статьи становятся записью с одной страницей.
#[test]
fn journal_pages_hide_secrets_and_old_articles_migrate() {
    use rustforge_protocol::wiki::{JournalPage, WikiDraft, WikiFilter, WikiSection};
    use rustforge_storage::WorldArticle;

    let dir = tempfile::tempdir().unwrap();
    {
        let store = Store::open(dir.path()).unwrap();
        store
            .save_article(&WorldArticle {
                id: "world/old".into(),
                draft: WikiDraft {
                    section: WikiSection::Places,
                    title: "Старая мельница".into(),
                    summary: String::new(),
                    body: "Мельница скрипит по ночам.".into(),
                    visible: true,
                    pages: Vec::new(),
                    system: Default::default(),
                },
            })
            .unwrap();
    }
    let t = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
    let anya = t.join("Аня", "", "x").unwrap().player.id;
    {
        let inner = t.lock();
        let old = &inner.store.articles().unwrap()[0].draft;
        assert!(old.body.is_empty());
        assert_eq!(old.pages.len(), 1);
        assert_eq!(old.pages[0].body, "Мельница скрипит по ночам.");
        assert_eq!(old.pages[0].id, "p1");
        assert!(
            inner
                .wiki
                .get("world/old")
                .unwrap()
                .body
                .contains("скрипит")
        );
    }
    let page = |title: &str, body: &str, secret| JournalPage {
        id: String::new(),
        title: title.into(),
        body: body.into(),
        secret,
    };
    t.act(
        MASTER_ID,
        ClientMsg::WikiSave {
            id: Some("world/crypt".into()),
            draft: WikiDraft {
                section: WikiSection::Plot,
                title: "Затопленный склеп".into(),
                summary: String::new(),
                body: String::new(),
                visible: true,
                pages: vec![
                    page(
                        "Вход",
                        "Вода по колено. Там ждёт [[@actor:hero|Кира]].",
                        false,
                    ),
                    page("Тайна", "Культист Мара прячет идола.", true),
                ],
                system: Default::default(),
            },
        },
    );
    {
        let inner = t.lock();
        let a = inner.wiki.get("world/crypt").unwrap();
        assert_eq!(a.pages.len(), 2, "мастеру — все страницы");
        assert_eq!(
            (a.pages[0].id.as_str(), a.pages[1].id.as_str()),
            ("p1", "p2")
        );
        assert!(!a.body.contains("идола"), "секрет не в тексте для поиска");
        assert!(a.meta.summary.contains("Вход") || a.meta.summary.contains("Вода"));
        let hits = inner.wiki.search("идол", &WikiFilter::default(), true);
        assert!(hits.hits.is_empty(), "игрок не найдёт секрет поиском");
    }
    let mut rx = t.subscribe();
    t.act(
        &anya,
        ClientMsg::WikiOpen {
            id: "world/crypt".into(),
        },
    );
    t.act(
        MASTER_ID,
        ClientMsg::WikiShow {
            id: "world/crypt".into(),
            page: None,
            to: Vec::new(),
            keep: false,
        },
    );
    let msgs = seen(&mut rx, &anya);
    let pages: Vec<_> = msgs
        .iter()
        .filter_map(|m| match m {
            ServerMsg::WikiArticle { article } | ServerMsg::WikiShown { article } => {
                Some(article.pages.clone())
            }
            _ => None,
        })
        .collect();
    assert_eq!(pages.len(), 2, "открыл сам и показал мастер");
    for p in pages {
        assert_eq!(p.len(), 1);
        assert!(!p[0].secret && !p[0].body.contains("идола"));
    }
    let raw = format!("{msgs:?}");
    assert!(
        !raw.contains("идола"),
        "секрет не уходит игроку ни в каком виде"
    );
}

/// Таблицы случайных результатов: мастер создаёт и бросает в чат, игроку
/// нельзя; встреча карты мира бросает таблицу региона.
#[test]
fn roll_tables_post_results_and_drive_world_encounters() {
    use rustforge_protocol::tables::{RollTableDraft, TableRow};
    use rustforge_protocol::travel::*;

    let (t, dir) = table();
    let anya = t.join("Аня", "", "x").unwrap().player.id;
    let row = |from, to, text: &str| TableRow {
        from,
        to,
        text: text.into(),
    };
    let draft = |rows| RollTableDraft {
        name: "Болота".into(),
        formula: "1d1".into(),
        rows,
    };
    let save = |actor: &str, rows| {
        t.act(
            actor,
            ClientMsg::SaveRollTable {
                id: Some("swamp".into()),
                table: draft(rows),
            },
        )
    };
    let mut rx = t.subscribe();
    save(&anya, vec![row(1, 1, "Туман")]);
    assert!(denied(&seen(&mut rx, &anya)), "таблицы — у мастера");
    save(MASTER_ID, vec![row(1, 3, "Туман"), row(3, 4, "Лягушки")]);
    assert!(denied(&seen(&mut rx, MASTER_ID)), "пересечение диапазонов");
    save(MASTER_ID, vec![row(1, 1, "Болотные огни")]);
    assert_eq!(t.snapshot(MASTER_ID, None).roll_tables.len(), 1);
    assert!(t.snapshot(&anya, None).roll_tables.is_empty());
    t.act(
        MASTER_ID,
        ClientMsg::RollOnTable {
            id: "swamp".into(),
            audience: Audience::Public,
        },
    );
    let msgs = seen(&mut rx, &anya);
    assert!(
        format!("{msgs:?}").contains("Болота → Болотные огни"),
        "результат в чате"
    );

    // Встреча на карте мира — бросок таблицы региона.
    let world = active(&t);
    let send = |action| {
        t.act(
            MASTER_ID,
            ClientMsg::Travel {
                action: Box::new(action),
            },
        )
    };
    send(TravelAction::SetMapKind {
        scene: world.clone(),
        map_kind: MapKind::World,
    });
    let point = |id: &str, x| TravelPoint {
        id: id.into(),
        name: id.into(),
        x,
        y: 0.5,
        region: None,
        tactical: None,
    };
    send(TravelAction::SaveMap {
        scene: world.clone(),
        config: WorldMapConfig {
            points: vec![point("village", 0.2), point("ford", 0.8)],
            routes: vec![TravelRoute {
                id: "path".into(),
                from: "village".into(),
                to: "ford".into(),
                minutes: 90,
                region: Some("marsh".into()),
            }],
            regions: vec![TravelRegion {
                id: "marsh".into(),
                name: "Топи".into(),
                travel_every: 60,
                rest_every: 0,
                chance: 100,
                encounters: Vec::new(),
                table: Some("swamp".into()),
            }],
            start: Some("village".into()),
            party: Vec::new(),
        },
    });
    send(TravelAction::Move {
        scene: world.clone(),
        route: "path".into(),
        origin: "village".into(),
    });
    let map = t.snapshot(MASTER_ID, None).content.scene.world_map.unwrap();
    assert_eq!(map.encounter.unwrap().entry.name, "Болота: Болотные огни");
    drop(t);
    let t = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
    assert_eq!(t.lock().roll_tables[0].rows[0].text, "Болотные огни");
}

#[test]
fn turn_check_turn_resources_and_hp_only_from_master() {
    use rustforge_protocol::combat::{HpChange, TokenHp};
    let (t, _d) = table();
    let anya = t.join("Аня", "", "x").unwrap().player.id;
    let boris = t.join("Борис", "", "y").unwrap().player.id;
    let scene = active(&t);
    new_hero(&t, &anya, "h", CharacterStart::Random);
    t.act(&anya, Dnd5eMsg::FinishCharacter { id: "h".into() });
    let mut hero_tok = draft("Герой", None, false);
    hero_tok.character = Some("h".into());
    create(&t, &scene, hero_tok);
    let mut goblin = draft("Гоблин", None, false);
    goblin.stat = Some("goblin".into());
    goblin.col = 4;
    goblin.resources.insert(
        "hp".into(),
        TokenHp {
            current: 7,
            max: 7,
            temp: 0,
        },
    );
    create(&t, &scene, goblin);
    let id_of = |name: &str| {
        t.snapshot(MASTER_ID, None)
            .content
            .tokens
            .into_iter()
            .find(|x| x.name == name)
            .unwrap()
            .id
    };
    let (hero, goblin) = (id_of("Герой"), id_of("Гоблин"));
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene.clone(),
            group: false,
            surprised: Vec::new(),
        },
    );
    let turn = || t.snapshot(MASTER_ID, None).combat.unwrap().turn;
    let turn_to = |token: &str| {
        while turn().as_deref() != Some(token) {
            t.act(MASTER_ID, ClientMsg::NextTurn);
        }
    };
    let dash = |token: &str| Dnd5eMsg::Battle {
        action: Box::new(Battle5e::Dash {
            token: token.into(),
        }),
    };
    let left = |who: &str, id: &str| {
        t.snapshot(who, None)
            .combat
            .unwrap()
            .resources
            .into_iter()
            .find(|r| r.id == id)
            .map(|r| r.left)
    };
    let mut rx = t.subscribe();

    // Не в свой ход игрок не действует; чужим героем — никогда.
    turn_to(&goblin);
    t.act(&anya, dash(&hero));
    assert!(denied(&seen(&mut rx, &anya)), "не свой ход");
    assert_eq!(
        left(&anya, "action"),
        None,
        "ресурсы чужого хода игроку не нужны"
    );

    turn_to(&hero);
    t.act(&boris, dash(&hero));
    assert!(denied(&seen(&mut rx, &boris)), "чужой герой");
    let speed = left(&anya, "movement").expect("движение — ресурс хода");
    assert_eq!(left(&anya, "action"), Some(1));

    // Рывок тратит действие и добавляет движение; второго действия нет.
    t.act(&anya, dash(&hero));
    assert!(!denied(&seen(&mut rx, &anya)));
    assert_eq!(left(&anya, "action"), Some(0));
    assert_eq!(left(&anya, "movement"), Some(speed * 2));
    t.act(&anya, dash(&hero));
    let msgs = seen(&mut rx, &anya);
    assert!(
        msgs.iter()
            .any(|m| matches!(m, ServerMsg::Denied { reason } if reason.contains("уже потрачен")))
    );

    // В начале своего хода ресурсы восстанавливаются.
    t.act(&anya, ClientMsg::NextTurn);
    turn_to(&hero);
    assert_eq!(left(&anya, "action"), Some(1));
    assert_eq!(left(&anya, "movement"), Some(speed));

    // Мастер действует за любого в любой ход.
    turn_to(&goblin);
    t.act(MASTER_ID, dash(&hero));
    assert!(!denied(&seen(&mut rx, MASTER_ID)));

    // Хиты меняет только мастер: ни намерением, ни правкой листа.
    let hp = |who: &str| t.snapshot(who, None).characters.hero(0).sheet.hp.clone();
    let before = hp(&anya);
    t.act(
        &anya,
        ClientMsg::ChangeHp {
            id: hero.clone(),
            change: HpChange::Damage(3),
        },
    );
    assert!(denied(&seen(&mut rx, &anya)));
    let mut sheet = t.snapshot(&anya, None).characters.hero(0).sheet.clone();
    sheet.hp.current = Some(1);
    sheet.hp.temp = 30;
    t.act(
        &anya,
        Dnd5eMsg::UpdateCharacter {
            id: "h".into(),
            sheet: Box::new(sheet),
        },
    );
    let after = hp(&anya);
    assert_eq!((after.current, after.temp), (before.current, before.temp));
    t.act(
        MASTER_ID,
        ClientMsg::ChangeHp {
            id: goblin.clone(),
            change: HpChange::Damage(3),
        },
    );
    let g = t
        .snapshot(MASTER_ID, None)
        .content
        .tokens
        .into_iter()
        .find(|x| x.id == goblin)
        .unwrap();
    assert_eq!(g.resource("hp").unwrap().current, 4);
}

#[test]
fn chat_card_buttons_check_who_may_press_them() {
    use rustforge_protocol::combat::{RollEffect, TokenHp};
    let (t, _d) = table();
    let anya = t.join("Аня", "", "x").unwrap().player.id;
    let scene = active(&t);
    let mut ogre = draft("Огр", None, false);
    ogre.resources.insert(
        "hp".into(),
        TokenHp {
            current: 59,
            max: 59,
            temp: 0,
        },
    );
    create(&t, &scene, ogre);
    let ogre = t.snapshot(MASTER_ID, None).content.tokens[0].id.clone();
    let hp = || {
        t.snapshot(MASTER_ID, None).content.tokens[0]
            .resource("hp")
            .unwrap()
            .current
    };
    t.act(
        &anya,
        ClientMsg::Roll {
            formula: "9".into(),
            label: None,
            audience: Audience::Public,
            effect: Some(RollEffect::Damage),
        },
    );
    let entry = t.snapshot(&anya, None).chat.last().unwrap().clone();
    let ids: Vec<_> = entry.buttons.iter().map(|b| b.id.as_str()).collect();
    assert_eq!(ids, ["apply", "half", "double"], "кнопки объявляет система");
    let press = |who: &str, button: &str, tokens: Vec<String>| {
        t.act(
            who,
            ClientMsg::ChatButton {
                entry: entry.id,
                button: button.into(),
                tokens,
            },
        )
    };
    let mut rx = t.subscribe();
    // Урон по чужому броску применяет мастер, игрок — нет.
    press(&anya, "apply", vec![ogre.clone()]);
    assert!(denied(&seen(&mut rx, &anya)));
    assert_eq!(hp(), 59);
    // Кнопка с целью без цели и несуществующая кнопка отклоняются.
    press(MASTER_ID, "apply", Vec::new());
    assert!(denied(&seen(&mut rx, MASTER_ID)));
    press(MASTER_ID, "nope", vec![ogre.clone()]);
    assert!(denied(&seen(&mut rx, MASTER_ID)));
    press(MASTER_ID, "half", vec![ogre]);
    assert_eq!(hp(), 55);
}

#[test]
fn hero_forms_keep_identity_cost_a_bonus_action_and_survive_reopening() {
    let (t, dir) = table();
    let anya = t.join("Аня", "", "x").unwrap().player.id;
    let scene = active(&t);
    new_hero(&t, &anya, "h", CharacterStart::Random);
    t.act(&anya, Dnd5eMsg::FinishCharacter { id: "h".into() });
    let mut tok = draft("Герой", None, false);
    tok.character = Some("h".into());
    create(&t, &scene, tok);
    let mut goblin = draft("Гоблин", None, false);
    goblin.stat = Some("goblin".into());
    goblin.col = 5;
    create(&t, &scene, goblin);
    let hero = |t: &Table| t.snapshot(MASTER_ID, None).characters.hero(0);
    let before = hero(&t);
    let mut rx = t.subscribe();

    // Формы назначает только мастер; игрок не добавит их правкой листа.
    t.act(
        &anya,
        Dnd5eMsg::AddBeastForm {
            hero: "h".into(),
            beast: "wolf".into(),
        },
    );
    assert!(denied(&seen(&mut rx, &anya)));
    let mut sheet = before.sheet.clone();
    sheet.forms = vec![rustforge_dnd5e::sheet::HeroForm {
        id: "x".into(),
        name: "Дракон".into(),
        ..Default::default()
    }];
    t.act(
        &anya,
        Dnd5eMsg::UpdateCharacter {
            id: "h".into(),
            sheet: Box::new(sheet),
        },
    );
    assert!(hero(&t).sheet.forms.is_empty());
    t.act(
        MASTER_ID,
        Dnd5eMsg::AddBeastForm {
            hero: "h".into(),
            beast: "wolf".into(),
        },
    );
    let wolf = hero(&t).sheet.forms[0].clone();
    assert_eq!(wolf.name, "Волк");

    // Владелец меняет форму в бою: это бонусное действие в свой ход.
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene.clone(),
            group: false,
            surprised: Vec::new(),
        },
    );
    let hero_token = t
        .snapshot(MASTER_ID, None)
        .content
        .tokens
        .into_iter()
        .find(|x| x.name == "Герой")
        .unwrap()
        .id;
    while t.snapshot(MASTER_ID, None).combat.unwrap().turn.as_deref() != Some(&hero_token) {
        t.act(MASTER_ID, ClientMsg::NextTurn);
    }
    let order = t.snapshot(MASTER_ID, None).combat.unwrap().order;
    let change = |form: Option<&str>| Dnd5eMsg::ChangeForm {
        hero: "h".into(),
        form: form.map(Into::into),
    };
    seen(&mut rx, &anya);
    t.act(&anya, change(Some(&wolf.id)));
    assert!(!denied(&seen(&mut rx, &anya)));
    let now = hero(&t);
    assert_eq!(now.sheet.form, wolf.id);
    assert_eq!(now.derived.ac, wolf.ac.unwrap());
    assert_eq!(now.derived.speed, 40);
    assert_eq!(now.derived.attacks[0].name, wolf.attacks[0].name);
    assert!(
        now.derived
            .actions
            .iter()
            .any(|a| a.name == wolf.attacks[0].name)
    );
    // Личность, инвентарь, опыт, хиты и место в инициативе — свои.
    assert_eq!(now.sheet.name, before.sheet.name);
    assert_eq!(now.sheet.portrait, before.sheet.portrait);
    assert_eq!(now.sheet.inventory, before.sheet.inventory);
    assert_eq!(now.sheet.xp, before.sheet.xp);
    assert_eq!(now.derived.hp_max, before.derived.hp_max);
    assert_eq!(now.derived.scores[3..], before.derived.scores[3..]);
    assert_eq!(t.snapshot(MASTER_ID, None).combat.unwrap().order, order);
    // Облик токена видят все, портрет героя не меняется.
    let summary = t
        .snapshot(&anya, None)
        .heroes
        .into_iter()
        .find(|h| h.id == "h")
        .unwrap();
    assert_eq!(
        summary.look,
        Some(Portrait::Art {
            article: "monster/wolf".into()
        })
    );
    assert_eq!(summary.portrait, before.sheet.portrait);
    let bonus = t
        .snapshot(&anya, None)
        .combat
        .unwrap()
        .resources
        .into_iter()
        .find(|r| r.id == "bonus")
        .unwrap()
        .left;
    assert_eq!(bonus, 0);
    t.act(&anya, change(None));
    assert!(
        denied(&seen(&mut rx, &anya)),
        "второго бонусного действия нет"
    );
    assert_eq!(hero(&t).sheet.form, wolf.id);

    // Форма сохраняется в мире.
    drop(t);
    let t = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
    assert_eq!(hero(&t).sheet.form, wolf.id);
    assert_eq!(hero(&t).derived.speed, 40);

    // Мастер снимает форму, удалив её; вне боя смена бесплатна.
    t.act(MASTER_ID, ClientMsg::EndCombat);
    t.act(
        MASTER_ID,
        Dnd5eMsg::SetForms {
            hero: "h".into(),
            forms: Vec::new(),
        },
    );
    let back = hero(&t);
    assert!(back.sheet.form.is_empty());
    assert_eq!(back.derived.speed, before.derived.speed);
    assert_eq!(back.derived.ac, before.derived.ac);
}

#[test]
fn summons_check_spell_slot_range_and_cell_and_survive_reopening() {
    use rustforge_dnd5e::sheet::SpellStats;
    use rustforge_dnd5e::srd::Ability;
    use rustforge_dnd5e::summons::Summon;

    let (t, dir) = table();
    let scene = active(&t);
    let anya = t.join("Аня", "", "x").unwrap().player.id;
    let boris = t.join("Борис", "", "y").unwrap().player.id;
    new_hero(&t, &anya, "mage", CharacterStart::Random);
    t.act(&anya, Dnd5eMsg::FinishCharacter { id: "mage".into() });
    {
        let mut inner = t.lock();
        let i = inner
            .characters
            .iter()
            .position(|h| h.id == "mage")
            .unwrap();
        let mut hero = inner.characters.hero(i);
        hero.sheet
            .spells
            .extend(["find-familiar".into(), "find-steed".into()]);
        hero.derived.spellcasting = Some(SpellStats {
            ability: Ability::Int,
            dc: 13,
            attack: 5,
            slots: [2, 1, 0, 0, 0, 0, 0, 0, 0],
            pact_level: 0,
            pact: 0,
            cantrips_max: 0,
            prepared_max: 4,
            max_level: 2,
        });
        hero.derived.actions = rustforge_dnd5e::casting::hero_actions(&hero.sheet, &hero.derived);
        inner.characters[i] = hero.to_record().unwrap();
    }
    let mut tok = draft("Маг", Some(&anya), false);
    tok.character = Some("mage".into());
    create(&t, &scene, tok);
    let summon = |spell: &str, creature: &str, cell: [i32; 2]| Dnd5eMsg::UseAction {
        hero: "mage".into(),
        action: format!("spell:{spell}"),
        target: None,
        placement: None,
        cell: Some(cell),
        choice: Some(creature.into()),
    };
    let summoned = |t: &Table| -> Vec<(rustforge_protocol::Token, Summon)> {
        t.snapshot(MASTER_ID, None)
            .content
            .tokens
            .into_iter()
            .filter_map(|x| {
                let s = x.system.get("summon")?;
                Some((x, s))
            })
            .collect()
    };
    let mut rx = t.subscribe();

    // Действие призыва объявляет существ на выбор.
    let hero = t.snapshot(&anya, None).characters.hero(0);
    let familiar = hero
        .derived
        .actions
        .iter()
        .find(|a| a.id == "spell:find-familiar")
        .unwrap();
    assert!(
        familiar
            .choices
            .iter()
            .any(|c| c.id == "owl" && c.name == "Сова")
    );

    // Чужое существо, далеко, занято — отказ.
    for bad in [
        summon("find-familiar", "wolf", [2, 1]),
        summon("find-familiar", "owl", [9, 9]),
        summon("find-familiar", "owl", [1, 1]),
    ] {
        t.act(&anya, bad);
        assert!(denied(&seen(&mut rx, &anya)));
    }
    assert!(summoned(&t).is_empty());

    // Вне боя фамильяр призывается ритуалом: ячейка цела.
    t.act(&anya, summon("find-familiar", "owl", [2, 1]));
    assert!(!denied(&seen(&mut rx, &anya)));
    let list = summoned(&t);
    assert_eq!(list.len(), 1);
    let (owl, info) = &list[0];
    assert_eq!(owl.stat.as_deref(), Some("owl"));
    assert_eq!(owl.owner.as_deref(), Some(anya.as_str()));
    assert_eq!((owl.col, owl.row), (2, 1));
    assert_eq!(info.hero, "mage");
    assert_eq!(info.term, "пока не отпустят");
    assert_eq!(
        t.snapshot(&anya, None).characters.hero(0).sheet.slots_used,
        [0; 9]
    );
    assert!(
        t.snapshot(&anya, None)
            .content
            .tokens
            .iter()
            .any(|x| x.id == owl.id),
        "владелец видит фамильяра"
    );

    // Новый фамильяр заменяет прежнего; скакун стоит ячейку 2 круга.
    t.act(&anya, summon("find-familiar", "cat", [1, 2]));
    t.act(&anya, summon("find-steed", "warhorse", [3, 3]));
    assert!(!denied(&seen(&mut rx, &anya)));
    let mut names: Vec<_> = summoned(&t)
        .into_iter()
        .map(|(x, _)| x.stat.unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["cat", "warhorse"]);
    assert_eq!(
        t.snapshot(&anya, None).characters.hero(0).sheet.slots_used[1],
        1
    );
    t.act(&anya, summon("find-steed", "elk", [5, 1]));
    assert!(denied(&seen(&mut rx, &anya)), "ячеек 2 круга больше нет");

    // Призыв переживает повторное открытие мира; отпускает владелец или мастер.
    drop(t);
    let t = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
    let list = summoned(&t);
    assert_eq!(list.len(), 2);
    let cat = list
        .iter()
        .find(|(x, _)| x.stat.as_deref() == Some("cat"))
        .unwrap()
        .0
        .id
        .clone();
    let mut rx = t.subscribe();
    t.act(&boris, Dnd5eMsg::Dismiss { token: cat.clone() });
    assert!(denied(&seen(&mut rx, &boris)));
    t.act(&anya, Dnd5eMsg::Dismiss { token: cat });
    assert!(!denied(&seen(&mut rx, &anya)));
    assert_eq!(summoned(&t).len(), 1);
}

/// НПЦ мастера — заготовка с неполным листом: КЗ и атаки берутся из неё,
/// токен ссылается на заготовку, а игроки заготовок не получают.
#[test]
fn npc_template_gives_its_token_armor_and_attacks() {
    use rustforge_dnd5e::actions::{AttackChoice, BattleAction};
    use rustforge_protocol::combat::TokenHp;
    use rustforge_protocol::{TemplateDraft, TemplateNpc};

    let (t, _dir) = table();
    let scene = active(&t);
    let anya = t.join("Аня", "", "x").unwrap().player.id;
    let mut data = rustforge_protocol::SystemData::default();
    data.set("ac", Some(&17));
    data.set(
        "attacks",
        Some(&serde_json::json!([
            { "name": "Посох старосты", "bonus": 30, "damage": "1d4+1", "kind": "дробящий" }
        ])),
    );
    let hp = TokenHp {
        current: 22,
        max: 22,
        temp: 0,
    };
    t.act(
        MASTER_ID,
        ClientMsg::SaveTemplate {
            id: Some("elder".into()),
            template: TemplateDraft {
                name: "Староста Ивар".into(),
                size: 1,
                color: "#336633".into(),
                note: "сюжетный НПЦ".into(),
                npc: TemplateNpc {
                    resources: [("hp".to_string(), hp), ("bogus".to_string(), hp)].into(),
                    bars: vec!["hp".into(), "bogus".into()],
                    notes: "Знает, где вход в склеп.".into(),
                    data,
                    ..Default::default()
                },
                ..Default::default()
            },
        },
    );
    let saved = t.snapshot(MASTER_ID, None).templates;
    let npc = &saved.iter().find(|x| x.id == "elder").unwrap().system.npc;
    assert_eq!(
        npc.resources.keys().collect::<Vec<_>>(),
        ["hp"],
        "чужие ресурсы отброшены"
    );
    assert_eq!(npc.bars, ["hp"]);
    assert!(
        t.snapshot(&anya, None).templates.is_empty(),
        "игроку НПЦ не уходят"
    );

    let mut elder = draft("Староста Ивар", None, false);
    elder.template = Some("elder".into());
    elder.resources = npc.resources.clone();
    let mut target = draft("Цель", None, false);
    target.col = 2;
    target.resources.insert(
        "hp".into(),
        TokenHp {
            current: 40,
            max: 40,
            temp: 0,
        },
    );
    for (id, token) in [("ivar", elder), ("target", target)] {
        t.act(
            MASTER_ID,
            ClientMsg::CreateToken {
                scene_id: scene.clone(),
                id: Some(id.into()),
                token,
            },
        );
    }
    let mut rx = t.subscribe();
    t.act(
        MASTER_ID,
        Dnd5eMsg::TokenDefense {
            token: "ivar".into(),
        },
    );
    let ac = seen(&mut rx, MASTER_ID)
        .iter()
        .filter_map(event)
        .find_map(|e| match e {
            Dnd5eEvent::TokenDefense { defense, .. } => Some((defense.ac, defense.ac_note)),
            _ => None,
        })
        .unwrap();
    assert_eq!(ac.0, 17);
    assert!(ac.1.contains("лист НПЦ"), "{}", ac.1);

    // Бонус +30 у атаки НПЦ: попадает всегда, кроме естественной 1.
    let hits = (0..8)
        .filter_map(|_| {
            t.act(
                MASTER_ID,
                Dnd5eMsg::Battle {
                    action: Box::new(BattleAction::Attack {
                        source: "ivar".into(),
                        target: "target".into(),
                        attack: AttackChoice::Monster("Посох старосты".into()),
                    }),
                },
            );
            seen(&mut rx, MASTER_ID).into_iter().find_map(|m| match m {
                ServerMsg::Chat { entry } => match entry.body {
                    ChatBody::Strike { outcome } => Some(outcome),
                    _ => None,
                },
                _ => None,
            })
        })
        .collect::<Vec<_>>();
    assert_eq!(hits.len(), 8, "каждая атака даёт исход");
    assert!(hits.iter().filter(|o| o.hit).count() >= 6);
    assert!(
        hits.iter().all(|o| o.roll.formula.contains("30")),
        "{:?}",
        hits[0].roll.formula
    );
}

/// Пауза: игроки не двигают токены и не действуют, но говорят и бросают кубы;
/// мастер действует как обычно. Пауза видна в снимке у всех.
#[test]
fn pause_stops_players_but_not_chat_or_master() {
    use rustforge_dnd5e::actions::{AttackChoice, BattleAction};
    let (t, _dir) = table();
    let scene = active(&t);
    let anya = t.join("Аня", "", "x").unwrap().player.id;
    create(&t, &scene, draft("Путник", Some(&anya), false));
    let id = t.snapshot(MASTER_ID, None).content.tokens[0].id.clone();
    let col = |t: &Table| t.snapshot(MASTER_ID, None).content.tokens[0].col;
    let start = col(&t);

    let mut rx = t.subscribe();
    t.act(&anya, ClientMsg::SetPaused { paused: true });
    assert!(denied(&seen(&mut rx, &anya)), "паузу ставит только мастер");
    t.act(MASTER_ID, ClientMsg::SetPaused { paused: true });
    assert!(
        seen(&mut rx, &anya)
            .iter()
            .any(|m| matches!(m, ServerMsg::Paused { paused: true }))
    );
    assert!(t.snapshot(&anya, None).paused);

    t.act(
        &anya,
        ClientMsg::MoveToken {
            id: id.clone(),
            col: start + 2,
            row: 1,
        },
    );
    assert!(denied(&seen(&mut rx, &anya)), "на паузе токен стоит");
    assert_eq!(col(&t), start);
    t.act(
        &anya,
        Dnd5eMsg::Battle {
            action: Box::new(BattleAction::Attack {
                source: id.clone(),
                target: id.clone(),
                attack: AttackChoice::Weapon(0),
            }),
        },
    );
    let reasons: Vec<String> = seen(&mut rx, &anya)
        .into_iter()
        .filter_map(|m| match m {
            ServerMsg::Denied { reason } => Some(reason),
            _ => None,
        })
        .collect();
    assert_eq!(reasons, ["Игра на паузе."], "действия системы тоже стоят");
    t.act(
        &anya,
        ClientMsg::Say {
            text: "Ждём".into(),
            audience: Audience::Public,
        },
    );
    assert!(!denied(&seen(&mut rx, &anya)), "чат работает и на паузе");

    t.act(
        MASTER_ID,
        ClientMsg::MoveToken {
            id: id.clone(),
            col: start + 1,
            row: 1,
        },
    );
    assert_eq!(col(&t), start + 1, "мастер двигает и на паузе");
    t.act(MASTER_ID, ClientMsg::SetPaused { paused: false });
    t.act(
        &anya,
        ClientMsg::MoveToken {
            id,
            col: start + 2,
            row: 1,
        },
    );
    assert_eq!(col(&t), start + 2);
    assert!(!t.snapshot(&anya, None).paused);
}

#[test]
fn hero_drops_item_into_a_bag_on_the_ground_and_picks_it_up() {
    use rustforge_dnd5e::actions::EconomyAction::{Loot, OpenChest};
    use rustforge_dnd5e::actions::InventoryAction;
    use rustforge_dnd5e::economy::Chest;

    let (t, _dir) = table();
    let owner = t.join("Аня", "", "test").unwrap().player.id;
    new_hero(&t, &owner, "hero", CharacterStart::Random);
    t.act(&owner, Dnd5eMsg::FinishCharacter { id: "hero".into() });
    t.act(
        MASTER_ID,
        Dnd5eMsg::Inventory {
            hero: "hero".into(),
            action: InventoryAction::Add {
                article: "item/dagger".into(),
                quantity: 2,
            },
        },
    );
    let ground = |t: &Table| {
        let dagger = t
            .snapshot(&owner, None)
            .characters
            .hero(0)
            .sheet
            .inventory
            .iter()
            .find(|i| i.item.ends_with("dagger"))
            .map(|i| i.id.clone());
        Dnd5eMsg::Inventory {
            hero: "hero".into(),
            action: InventoryAction::Ground {
                item: dagger.unwrap_or_default(),
                quantity: 1,
            },
        }
    };
    // Без токена на сцене класть некуда.
    t.act(&owner, ground(&t));
    assert!(t.snapshot(MASTER_ID, None).content.objects.is_empty());

    let scene = active(&t);
    let mut token = draft("Герой", Some(&owner), false);
    token.character = Some("hero".into());
    create(&t, &scene, token);
    let daggers = |t: &Table| {
        t.snapshot(&owner, None)
            .characters
            .hero(0)
            .sheet
            .inventory
            .iter()
            .filter(|i| i.item.ends_with("dagger"))
            .map(|i| i.qty)
            .sum::<u16>()
    };
    let before = daggers(&t);
    t.act(&owner, ground(&t));
    t.act(&owner, ground(&t));
    assert_eq!(daggers(&t), before - 2);
    let view = t.snapshot(&owner, None);
    assert_eq!(
        view.content.objects.len(),
        1,
        "второй предмет ложится в тот же мешок"
    );
    let bag = &view.content.objects[0];
    let chest = bag.system.get::<Chest>("chest").unwrap();
    assert_eq!(chest.loot[0].quantity, 2);

    t.act(
        &owner,
        Dnd5eMsg::Economy {
            action: Box::new(OpenChest {
                chest: bag.id.clone(),
            }),
        },
    );
    t.act(
        &owner,
        Dnd5eMsg::Economy {
            action: Box::new(Loot {
                chest: bag.id.clone(),
                hero: "hero".into(),
                article: chest.loot[0].article.clone(),
            }),
        },
    );
    assert_eq!(daggers(&t), before - 1);
}

#[test]
fn hands_hold_two_one_handed_or_one_two_handed_weapon() {
    use rustforge_dnd5e::actions::InventoryAction;

    let (t, _dir) = table();
    let owner = t.join("Аня", "", "test").unwrap().player.id;
    new_hero(&t, &owner, "hero", CharacterStart::Random);
    t.act(&owner, Dnd5eMsg::FinishCharacter { id: "hero".into() });
    for article in [
        "item/dagger",
        "item/handaxe",
        "item/greatsword",
        "item/shield",
    ] {
        t.act(
            MASTER_ID,
            Dnd5eMsg::Inventory {
                hero: "hero".into(),
                action: InventoryAction::Add {
                    article: article.into(),
                    quantity: 1,
                },
            },
        );
    }
    let sheet = |t: &Table| t.snapshot(&owner, None).characters.hero(0).sheet.clone();
    // Снять всё, что надето в начальном наборе.
    for it in sheet(&t).inventory.iter().filter(|i| i.equipped) {
        t.act(
            &owner,
            Dnd5eMsg::Inventory {
                hero: "hero".into(),
                action: InventoryAction::Equip {
                    item: it.id.clone(),
                    equipped: false,
                },
            },
        );
    }
    let id = |t: &Table, name: &str| {
        sheet(t)
            .inventory
            .iter()
            .rev()
            .find(|i| i.item.ends_with(name))
            .unwrap()
            .id
            .clone()
    };
    let equip = |t: &Table, name: &str| {
        let item = id(t, name);
        t.act(
            &owner,
            Dnd5eMsg::Inventory {
                hero: "hero".into(),
                action: InventoryAction::Equip {
                    item,
                    equipped: true,
                },
            },
        );
    };
    let worn = |t: &Table| {
        let mut names: Vec<String> = sheet(t)
            .inventory
            .iter()
            .filter(|i| i.equipped && rustforge_dnd5e::hero::hands(i) > 0)
            .map(|i| i.item.clone())
            .collect();
        names.sort();
        names
    };
    equip(&t, "dagger");
    equip(&t, "handaxe");
    assert_eq!(worn(&t).len(), 2, "два одноручных — в обеих руках");
    equip(&t, "greatsword");
    assert_eq!(worn(&t).len(), 1, "двуручное вытесняет оба");
    assert!(worn(&t)[0].ends_with("greatsword"));
    equip(&t, "shield");
    equip(&t, "dagger");
    let now = worn(&t);
    assert_eq!(now.len(), 2, "щит и кинжал: {now:?}");
    assert!(now.iter().any(|i| i.ends_with("shield")) && now.iter().any(|i| i.ends_with("dagger")));
    let bag = &t.snapshot(&owner, None).characters.hero(0).derived.bag;
    assert!(bag.iter().any(|b| b.main) && bag.iter().any(|b| b.off));
}

#[test]
fn player_attacks_from_hero_token_placed_before_claiming_the_hero() {
    let (t, _dir) = table();
    let owner = t.join("Аня", "", "test").unwrap().player.id;
    new_hero(&t, &owner, "hero", CharacterStart::Random);
    t.act(&owner, Dnd5eMsg::FinishCharacter { id: "hero".into() });
    let scene = active(&t);
    // Мастер поставил токен героя без владельца.
    let mut tok = draft("Герой", None, false);
    tok.character = Some("hero".into());
    create(&t, &scene, tok);
    let mut foe = draft("Гоблин", None, false);
    foe.col = 2;
    create(&t, &scene, foe);
    let view = t.snapshot(&owner, None);
    let foe = view
        .content
        .tokens
        .iter()
        .find(|x| x.character.is_none())
        .unwrap()
        .id
        .clone();
    let weapon = view
        .characters
        .hero(0)
        .derived
        .actions
        .iter()
        .find(|a| a.id.starts_with("weapon:"))
        .expect("у героя есть оружие")
        .id
        .clone();
    let mut rx = t.subscribe();
    t.act(
        &owner,
        Dnd5eMsg::UseAction {
            hero: "hero".into(),
            action: weapon.clone(),
            target: Some(foe.clone()),
            placement: None,
            cell: None,
            choice: None,
        },
    );
    let msgs = seen(&mut rx, &owner);
    assert!(!denied(&msgs), "атака отклонена: {msgs:?}");

    // В бою у героя одно действие за ход — и когда за него бьёт мастер.
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene,
            group: false,
            surprised: Vec::new(),
        },
    );
    let attack = || Dnd5eMsg::UseAction {
        hero: "hero".into(),
        action: weapon.clone(),
        target: Some(foe.clone()),
        placement: None,
        cell: None,
        choice: None,
    };
    seen(&mut rx, MASTER_ID);
    t.act(MASTER_ID, attack());
    assert!(!denied(&seen(&mut rx, MASTER_ID)), "первая атака в бою");
    t.act(MASTER_ID, attack());
    assert!(denied(&seen(&mut rx, MASTER_ID)), "второй атаки за ход нет");
}

#[test]
fn single_target_spells_damage_with_save_heal_and_never_miss() {
    use rustforge_dnd5e::sheet::SpellStats;
    use rustforge_dnd5e::srd::Ability;
    use rustforge_protocol::combat::TokenHp;

    let (t, _dir) = table();
    let scene = active(&t);
    let anya = t.join("Аня", "", "x").unwrap().player.id;
    new_hero(&t, &anya, "mage", CharacterStart::Random);
    t.act(&anya, Dnd5eMsg::FinishCharacter { id: "mage".into() });
    {
        let mut inner = t.lock();
        let i = inner
            .characters
            .iter()
            .position(|h| h.id == "mage")
            .unwrap();
        let mut hero = inner.characters.hero(i);
        hero.sheet.cantrips.push("sacred-flame".into());
        hero.sheet
            .spells
            .extend(["healing-word".into(), "magic-missile".into()]);
        hero.derived.spellcasting = Some(SpellStats {
            ability: Ability::Int,
            dc: 30,
            attack: 5,
            slots: [9, 0, 0, 0, 0, 0, 0, 0, 0],
            pact_level: 0,
            pact: 0,
            cantrips_max: 0,
            prepared_max: 4,
            max_level: 1,
        });
        hero.derived.actions = rustforge_dnd5e::casting::hero_actions(&hero.sheet, &hero.derived);
        inner.characters[i] = hero.to_record().unwrap();
    }
    let mut me = draft("Маг", Some(&anya), false);
    me.character = Some("mage".into());
    create(&t, &scene, me);
    let mut foe = draft("Гоблин", None, false);
    foe.col = 3;
    foe.resources.insert(
        "hp".into(),
        TokenHp {
            current: 100,
            max: 100,
            temp: 0,
        },
    );
    create(&t, &scene, foe);
    let tokens = t.snapshot(MASTER_ID, None).content.tokens;
    let foe = tokens
        .iter()
        .find(|x| x.character.is_none())
        .unwrap()
        .id
        .clone();
    let hp = |t: &Table| {
        t.snapshot(MASTER_ID, None)
            .content
            .tokens
            .iter()
            .find(|x| x.id == foe)
            .unwrap()
            .resources["hp"]
            .current
    };
    let cast = |spell: &str, target: &str| Dnd5eMsg::UseAction {
        hero: "mage".into(),
        action: format!("spell:{spell}"),
        target: Some(target.into()),
        placement: None,
        cell: None,
        choice: None,
    };
    let mut rx = t.subscribe();
    // СЛ 30: гоблин почти наверняка проваливает спасбросок.
    t.act(&anya, cast("sacred-flame", &foe));
    assert!(!denied(&seen(&mut rx, &anya)));
    let after_flame = hp(&t);
    assert!(after_flame < 100, "священное пламя ранит цель");
    t.act(&anya, cast("magic-missile", &foe));
    assert!(!denied(&seen(&mut rx, &anya)));
    assert!(
        hp(&t) <= after_flame - 6,
        "волшебная стрела не промахивается"
    );
    let wounded = hp(&t);
    t.act(&anya, cast("healing-word", &foe));
    assert!(!denied(&seen(&mut rx, &anya)));
    assert!(hp(&t) > wounded, "целебное слово лечит цель");
}

#[test]
fn master_undoes_last_combat_action() {
    let (t, _dir) = table();
    let scene = active(&t);
    let mut foe = draft("Гоблин", None, false);
    foe.resources.insert(
        "hp".into(),
        rustforge_protocol::combat::TokenHp {
            current: 10,
            max: 10,
            temp: 0,
        },
    );
    create(&t, &scene, foe);
    let id = t.snapshot(MASTER_ID, None).content.tokens[0].id.clone();
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene,
            group: false,
            surprised: Vec::new(),
        },
    );
    let hp = |t: &Table| t.snapshot(MASTER_ID, None).content.tokens[0].resources["hp"].current;
    t.act(
        MASTER_ID,
        ClientMsg::ChangeHp {
            id: id.clone(),
            change: rustforge_protocol::combat::HpChange::Damage(4),
        },
    );
    assert_eq!(hp(&t), 6);
    let mut rx = t.subscribe();
    t.act("someone", ClientMsg::UndoCombat);
    assert_eq!(hp(&t), 6, "игрок не отменяет");
    t.act(MASTER_ID, ClientMsg::UndoCombat);
    assert_eq!(hp(&t), 10);
    let msgs = seen(&mut rx, MASTER_ID);
    assert!(msgs.iter().any(|m| matches!(m, ServerMsg::Chat { entry }
        if matches!(&entry.body, ChatBody::Text { text } if text.contains("отменил")))));
    t.act(MASTER_ID, ClientMsg::UndoCombat);
    assert_eq!(hp(&t), 10, "больше отменять нечего");
}

#[test]
fn draft_hero_starts_at_chosen_level() {
    let (t, _d) = table();
    let anya = t.join("Аня", "", "x").unwrap().player.id;
    new_hero(&t, &anya, "a", CharacterStart::Blank);
    let hero = |t: &Table| {
        t.snapshot(MASTER_ID, None)
            .characters
            .heroes()
            .into_iter()
            .find(|c| c.id == "a")
            .unwrap()
            .system
    };
    let mut sheet = hero(&t).sheet;
    sheet.class = "fighter".into();
    t.act(
        &anya,
        Dnd5eMsg::UpdateCharacter {
            id: "a".into(),
            sheet: Box::new(sheet),
        },
    );
    t.act(
        &anya,
        Dnd5eMsg::SetStartLevel {
            id: "a".into(),
            level: 5,
        },
    );
    let h = hero(&t);
    assert!(h.draft);
    assert_eq!(h.sheet.level, 5);
    assert_eq!(h.sheet.hp_rolls, vec![6; 4], "среднее к10");
    assert_eq!(h.sheet.xp, 6500);
    assert!(
        h.derived
            .issues
            .iter()
            .any(|i| i.text.contains("черту 4 уровня"))
    );
    t.act(
        &anya,
        Dnd5eMsg::SetStartLevel {
            id: "a".into(),
            level: 1,
        },
    );
    assert_eq!(hero(&t).sheet.level, 1);
}

#[test]
fn hidden_objects_stay_with_the_master_and_old_objects_still_open() {
    let (t, _dir) = table();
    let scene = active(&t);
    let player = t.join("Аня", "", "x").unwrap().player.id;
    let old = r#"{"id":"o","asset":"","x":10.0,"y":20.0,"w":70.0,"h":70.0}"#;
    let old: rustforge_protocol::SceneObject = serde_json::from_str(old).unwrap();
    assert!(!old.hidden && !old.roof && old.rotation == 0 && old.order == 0);
    let asset = t.lock().store.put_asset(b"picture", "png").unwrap();
    let draft = |hidden: bool| rustforge_protocol::ObjectDraft {
        asset: asset.clone(),
        x: 10.0,
        y: 20.0,
        w: 140.0,
        h: 70.0,
        rotation: 45,
        hidden,
        roof: true,
        order: 3,
    };
    t.act(
        MASTER_ID,
        ClientMsg::CreateObject {
            scene_id: scene.clone(),
            id: Some("tree".into()),
            object: draft(false),
        },
    );
    let mine = |who: &str| t.snapshot(who, None).content.objects;
    let shown = mine(&player);
    assert_eq!((shown[0].rotation, shown[0].order), (45, 3));
    assert!(shown[0].roof);
    let mut rx = t.subscribe();
    t.act(
        MASTER_ID,
        ClientMsg::UpdateObject {
            id: "tree".into(),
            object: draft(true),
        },
    );
    let gone = seen(&mut rx, &player);
    assert!(
        gone.iter()
            .any(|m| matches!(m, ServerMsg::ObjectRemove { id, .. } if id == "tree"))
    );
    assert!(mine(&player).is_empty(), "скрытое игроку не отправляется");
    assert_eq!(mine(MASTER_ID).len(), 1);
}
