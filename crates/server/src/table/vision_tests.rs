//! Этап 6: туман, стены, двери, свет, зрение — что игрок получает и чего нет.

use std::sync::Arc;

use rustforge_protocol::media::{MediaAction, MediaKind};
use rustforge_protocol::vision::{Door, LightDraft, Lighting, TokenVision, WallBlocks, WallDraft};
use rustforge_protocol::{ClientMsg, MASTER_ID, MapImage, ServerMsg, TokenDraft};
use rustforge_storage::Store;
use tokio::sync::broadcast;

use super::{Outbound, Table};

fn table() -> (Arc<Table>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    (
        Table::open(store, rustforge_systems::dev::dnd5e()).unwrap(),
        dir,
    )
}

fn draft(name: &str, owner: Option<&str>, col: i32, row: i32) -> TokenDraft {
    TokenDraft {
        name: name.into(),
        col,
        row,
        size: 1,
        color: "#7a2a1f".into(),
        owner: owner.map(Into::into),
        hidden: false,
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

/// Сцена 10×10 клеток по 70 px; Аня — игрок с токеном в (1, 1), гоблин в (8, 1).
fn setup() -> (Arc<Table>, tempfile::TempDir, String, String) {
    let (t, d) = table();
    let scene = t.snapshot(MASTER_ID, None).content.scene.id;
    let mut grid = t.snapshot(MASTER_ID, None).content.scene.grid;
    grid.cols = 10;
    grid.rows = 10;
    t.act(
        MASTER_ID,
        ClientMsg::SetGrid {
            scene_id: scene.clone(),
            grid,
        },
    );
    let anya = t.join("Аня", "", "x").unwrap().player.id;
    for (id, d) in [
        ("hero", draft("Арвен", Some(&anya), 1, 1)),
        ("gob", draft("Гоблин", None, 8, 1)),
    ] {
        t.act(
            MASTER_ID,
            ClientMsg::CreateToken {
                scene_id: scene.clone(),
                id: Some(id.into()),
                token: d,
            },
        );
    }
    (t, d, scene, anya)
}

fn names(t: &Table, viewer: &str) -> Vec<String> {
    let mut v: Vec<_> = t
        .snapshot(viewer, None)
        .content
        .tokens
        .into_iter()
        .map(|t| t.name)
        .collect();
    v.sort();
    v
}

fn lighting(t: &Table, scene: &str, fog: bool, vision: bool, darkness: f32) {
    t.act(
        MASTER_ID,
        ClientMsg::SetLighting {
            scene_id: scene.into(),
            lighting: Lighting {
                fog,
                // Эти тесты проверяют ручной туман мастера.
                scout: false,
                vision,
                darkness,
            },
        },
    );
}

fn seen(rx: &mut broadcast::Receiver<Arc<Outbound>>, viewer: &str) -> Vec<ServerMsg> {
    let mut out = Vec::new();
    while let Ok(o) = rx.try_recv() {
        out.extend(o.for_viewer(viewer, rustforge_systems::dev::shared_dnd5e()));
    }
    out
}

/// Стена поперёк сцены по x = 350 px (между колонками 4 и 5).
fn wall(door: Option<Door>) -> WallDraft {
    WallDraft {
        x1: 350.0,
        y1: 0.0,
        x2: 350.0,
        y2: 700.0,
        blocks: WallBlocks::default(),
        door,
    }
}

#[test]
fn atmosphere_visible_doors_and_true_sight_respect_hidden_tokens() {
    let (t, _d, scene, anya) = setup();
    let install = |locked| {
        wall(Some(Door {
            open: false,
            locked,
            secret: false,
        }))
    };
    t.act(
        MASTER_ID,
        ClientMsg::CreateWall {
            scene_id: scene.clone(),
            id: Some("door".into()),
            wall: install(false),
        },
    );
    let toggle = || ClientMsg::ToggleDoor { id: "door".into() };
    assert_eq!(t.snapshot(&anya, None).content.vision.doors.len(), 1);
    t.act(&anya, toggle());
    assert!(
        t.snapshot(&anya, None).content.vision.doors[0]
            .door
            .unwrap()
            .open
    );
    t.act(&anya, toggle());
    assert!(
        !t.snapshot(&anya, None).content.vision.doors[0]
            .door
            .unwrap()
            .open
    );
    t.act(
        MASTER_ID,
        ClientMsg::UpdateWall {
            id: "door".into(),
            wall: install(true),
        },
    );
    let mut rx = t.subscribe();
    t.act(&anya, toggle());
    assert!(
        seen(&mut rx, &anya)
            .iter()
            .any(|m| matches!(m, ServerMsg::Denied { .. }))
    );
    lighting(&t, &scene, true, true, 0.8);
    assert!(t.snapshot(&anya, None).content.vision.doors.is_empty());
    assert_eq!(names(&t, &anya), ["Арвен"]);

    let mut hero = draft("Арвен", Some(&anya), 1, 1);
    hero.vision = Some(TokenVision {
        truesight: 40,
        ..Default::default()
    });
    t.act(
        MASTER_ID,
        ClientMsg::UpdateToken {
            id: "hero".into(),
            token: hero.clone(),
        },
    );
    let view = t.snapshot(&anya, None).content;
    assert!(view.vision.revealed.contains(&[8, 1]));
    assert_eq!(names(&t, &anya), ["Арвен", "Гоблин"]);
    assert_eq!(view.vision.doors.len(), 1);
    assert!(view.walls.is_empty());
    let mut hidden = draft("Засада", None, 8, 1);
    hidden.hidden = true;
    t.act(
        MASTER_ID,
        ClientMsg::CreateToken {
            scene_id: scene,
            id: Some("ambush".into()),
            token: hidden,
        },
    );
    assert_eq!(names(&t, &anya), ["Арвен", "Гоблин"]);
    hero.vision = None;
    t.act(
        MASTER_ID,
        ClientMsg::UpdateToken {
            id: "hero".into(),
            token: hero,
        },
    );
    assert!(
        !t.snapshot(&anya, None)
            .content
            .vision
            .revealed
            .contains(&[8, 1])
    );
    assert_eq!(names(&t, &anya), ["Арвен"]);
}

#[test]
fn atmosphere_hidden_and_disabled_lights_never_reveal_tiles_to_players() {
    let (t, _d, scene, anya) = setup();
    lighting(&t, &scene, false, true, 0.8);
    let light = |hidden, disabled| LightDraft {
        x: 595.0,
        y: 105.0,
        bright: 10,
        dim: 15,
        color: "#ffcc66".into(),
        flame: true,
        hidden,
        disabled,
        name: None,
    };
    t.act(
        MASTER_ID,
        ClientMsg::CreateLight {
            scene_id: scene,
            id: Some("secret".into()),
            light: light(true, false),
        },
    );
    assert_eq!(names(&t, &anya), ["Арвен"]);
    assert!(t.snapshot(&anya, None).content.vision.lights.is_empty());
    assert_eq!(t.snapshot(MASTER_ID, None).content.vision.lights.len(), 1);
    let change = |hidden, disabled| {
        t.act(
            MASTER_ID,
            ClientMsg::UpdateLight {
                id: "secret".into(),
                light: light(hidden, disabled),
            },
        )
    };
    change(false, false);
    assert_eq!(names(&t, &anya), ["Арвен", "Гоблин"]);
    change(false, true);
    assert_eq!(names(&t, &anya), ["Арвен"]);
    assert!(t.snapshot(MASTER_ID, None).content.vision.lights.is_empty());
}

#[test]
fn atmosphere_sound_is_filtered_per_listener_and_saved_in_archives() {
    use rustforge_protocol::atmosphere::{
        Atmosphere, AudioAction, AudioTrack, SoundSource, Weather,
    };

    let (t, d, scene, anya) = setup();
    let distant = t.join("Дима", "", "x").unwrap();
    let owner = t
        .lock()
        .players
        .iter()
        .find(|p| p.stored.id == anya)
        .unwrap()
        .stored
        .token
        .clone();
    let asset = t.put_sound(b"RIFF\0\0\0\0WAVE").unwrap();
    assert!(rustforge_storage::is_sound_asset(&format!(
        "{}.",
        asset.to_ascii_uppercase()
    )));
    let sound = |action| ClientMsg::Audio {
        scene_id: scene.clone(),
        action: Box::new(action),
    };
    let track = AudioTrack {
        id: "fire".into(),
        name: "Костёр".into(),
        asset: asset.clone(),
        volume: 100,
        looping: true,
    };
    let source = |hidden| SoundSource {
        track: track.clone(),
        x: 470.0,
        y: 105.0,
        radius: 45,
        enabled: true,
        hidden,
    };
    t.act(
        MASTER_ID,
        sound(AudioAction::SaveSource {
            source: source(true),
        }),
    );
    assert!(t.snapshot(&anya, None).sound_mix.is_empty());
    assert!(t.sound_asset_for(&owner, &asset).is_none());
    let mut rx = t.subscribe();
    t.act(
        MASTER_ID,
        sound(AudioAction::SaveSource {
            source: source(false),
        }),
    );
    let clear = t.snapshot(&anya, None).sound_mix[0].gain;
    assert!(clear > 0);
    assert!(t.sound_asset_for(&owner, &asset).is_some());
    assert!(t.sound_asset_for(&distant.token, &asset).is_none());
    assert!(t.snapshot(&anya, None).content.scene.audio.is_none());
    assert!(
        !seen(&mut rx, &distant.player.id)
            .iter()
            .any(|m| matches!(m, ServerMsg::SoundMix { tracks, .. } if !tracks.is_empty()))
    );
    t.act(
        MASTER_ID,
        ClientMsg::CreateWall {
            scene_id: scene.clone(),
            id: None,
            wall: wall(None),
        },
    );
    assert!(t.snapshot(&anya, None).sound_mix[0].gain < clear);
    lighting(&t, &scene, true, false, 0.0);
    assert!(t.sound_asset_for(&owner, &asset).is_none());
    let atmosphere = Atmosphere {
        weather: Weather::Snow,
        intensity: 65,
        tint: "#8587cb".into(),
    };
    t.act(
        MASTER_ID,
        ClientMsg::SetAtmosphere {
            scene_id: scene.clone(),
            atmosphere: atmosphere.clone(),
            darkness: 0.58,
        },
    );
    assert_eq!(t.snapshot(&anya, None).content.scene.atmosphere, atmosphere);
    let mut music = track.clone();
    music.id = "song".into();
    t.act(MASTER_ID, sound(AudioAction::SaveTrack { track: music }));
    t.act(MASTER_ID, sound(AudioAction::Play { id: "song".into() }));
    assert!(t.sound_asset_for(&distant.token, &asset).is_some());
    let mut remote = source(false).track;
    remote.id = "stream".into();
    let url = "https://radio.example/live?station=1";
    remote.asset = url.into();
    t.act(MASTER_ID, sound(AudioAction::SaveTrack { track: remote }));
    t.act(
        MASTER_ID,
        sound(AudioAction::Play {
            id: "stream".into(),
        }),
    );
    let mix = t.snapshot(&distant.player.id, None).sound_mix;
    assert_eq!(mix[0].asset, url);
    let report = |started_at| ClientMsg::PlaybackReport {
        scene_id: scene.clone(),
        playback: rustforge_protocol::atmosphere::Playback {
            track: "stream".into(),
            started_at,
        },
        status: rustforge_protocol::atmosphere::PlaybackStatus::Playing,
    };
    let mut master = t.subscribe();
    let mut player = t.subscribe();
    t.act(&anya, report(0));
    assert!(seen(&mut master, MASTER_ID).is_empty());
    t.act(&anya, report(mix[0].started_at.unwrap()));
    assert!(
        matches!(&seen(&mut master, MASTER_ID)[..], [ServerMsg::PlaybackReport { player, .. }] if player == &anya)
    );
    assert!(seen(&mut player, &distant.player.id).is_empty());
    drop(t);
    let store = Store::open(d.path()).unwrap();
    let campaign = store.scenes().unwrap()[0].campaign_id.clone();
    let zip = d.path().join("sound.zip");
    rustforge_storage::export_campaign(&store, &campaign, &zip).unwrap();
    let copy = d.path().join("copy");
    rustforge_storage::import_world(&zip, &copy).unwrap();
    let store = Store::open(&copy).unwrap();
    assert!(store.asset_path(&asset).is_some());
    let scene = &store.scenes().unwrap()[0];
    assert_eq!(scene.atmosphere, atmosphere);
    assert_eq!(scene.audio.as_ref().unwrap().sources[0].track.asset, asset);
    assert_eq!(scene.audio.as_ref().unwrap().playlist[1].asset, url);
}

#[test]
fn fog_hides_tokens_until_revealed() {
    let (t, _d, scene, anya) = setup();
    assert_eq!(names(&t, &anya), ["Арвен", "Гоблин"]);
    lighting(&t, &scene, true, false, 0.0);
    // Под туманом гоблина нет; свой токен игрок видит всегда.
    assert_eq!(names(&t, &anya), ["Арвен"]);
    assert_eq!(names(&t, MASTER_ID), ["Арвен", "Гоблин"]);

    let mut rx = t.subscribe();
    t.act(
        MASTER_ID,
        ClientMsg::Fog {
            scene_id: scene.clone(),
            cells: vec![[8, 1]],
            reveal: true,
        },
    );
    let got = seen(&mut rx, &anya);
    assert!(
        got.iter()
            .any(|m| matches!(m, ServerMsg::TokenUpsert { token, .. } if token.name == "Гоблин"))
    );
    assert!(
        got.iter().any(
            |m| matches!(m, ServerMsg::Vision { vision, .. } if vision.revealed == vec![[8, 1]])
        )
    );

    t.act(
        MASTER_ID,
        ClientMsg::FogAll {
            scene_id: scene.clone(),
            reveal: false,
        },
    );
    let got = seen(&mut rx, &anya);
    assert!(
        got.iter()
            .any(|m| matches!(m, ServerMsg::TokenRemove { id, .. } if id == "gob"))
    );
    assert_eq!(names(&t, &anya), ["Арвен"]);

    // Игроки не открывают туман сами.
    t.act(
        &anya,
        ClientMsg::FogAll {
            scene_id: scene,
            reveal: true,
        },
    );
    assert_eq!(names(&t, &anya), ["Арвен"]);
}

#[test]
fn walls_and_lights_never_reach_players() {
    let (t, _d, scene, anya) = setup();
    let mut rx = t.subscribe();
    t.act(
        MASTER_ID,
        ClientMsg::CreateWall {
            scene_id: scene.clone(),
            id: Some("w1".into()),
            wall: wall(None),
        },
    );
    t.act(
        MASTER_ID,
        ClientMsg::CreateLight {
            scene_id: scene.clone(),
            id: Some("l1".into()),
            light: LightDraft {
                x: 100.0,
                y: 100.0,
                bright: 10,
                dim: 20,
                color: "#ffcc66".into(),
                flame: false,
                hidden: false,
                disabled: false,
                name: None,
            },
        },
    );
    let got = seen(&mut rx, &anya);
    assert!(!got.iter().any(|m| matches!(
        m,
        ServerMsg::WallUpsert { .. } | ServerMsg::LightUpsert { .. }
    )));
    let view = t.snapshot(&anya, None).content;
    assert!(view.walls.is_empty() && view.lights.is_empty());
    let master = t.snapshot(MASTER_ID, None).content;
    assert_eq!((master.walls.len(), master.lights.len()), (1, 1));
}

#[test]
fn walls_block_sight_doors_open_it() {
    let (t, _d, scene, anya) = setup();
    lighting(&t, &scene, false, true, 0.0);
    // Светло, стен нет — видно всё.
    assert_eq!(names(&t, &anya), ["Арвен", "Гоблин"]);

    t.act(
        MASTER_ID,
        ClientMsg::CreateWall {
            scene_id: scene.clone(),
            id: Some("door".into()),
            wall: wall(Some(Door::default())),
        },
    );
    assert_eq!(names(&t, &anya), ["Арвен"]);
    let eyes = t.snapshot(&anya, None).content.vision.eyes;
    assert_eq!(eyes.len(), 1);

    let mut open = wall(Some(Door {
        open: true,
        locked: false,
        secret: false,
    }));
    t.act(
        MASTER_ID,
        ClientMsg::UpdateWall {
            id: "door".into(),
            wall: open.clone(),
        },
    );
    assert_eq!(names(&t, &anya), ["Арвен", "Гоблин"]);

    // Окно: задерживает движение, но не взгляд.
    open.door = None;
    open.blocks = WallBlocks {
        movement: true,
        sight: false,
        light: false,
        sound: true,
    };
    t.act(
        MASTER_ID,
        ClientMsg::UpdateWall {
            id: "door".into(),
            wall: open,
        },
    );
    assert_eq!(names(&t, &anya), ["Арвен", "Гоблин"]);
}

#[test]
fn open_door_cuts_wall_under_it() {
    let (t, _d, scene, anya) = setup();
    lighting(&t, &scene, false, true, 0.0);
    // Сплошная стена поперёк сцены закрывает обзор.
    t.act(
        MASTER_ID,
        ClientMsg::CreateWall {
            scene_id: scene.clone(),
            id: Some("wall".into()),
            wall: wall(None),
        },
    );
    assert_eq!(names(&t, &anya), ["Арвен"]);

    // Дверь нарисована поверх стены и открыта: её участок стены больше не мешает.
    let mut open = wall(Some(Door {
        open: true,
        locked: false,
        secret: false,
    }));
    open.y2 = 210.0;
    t.act(
        MASTER_ID,
        ClientMsg::CreateWall {
            scene_id: scene.clone(),
            id: Some("door".into()),
            wall: open,
        },
    );
    assert_eq!(names(&t, &anya), ["Арвен", "Гоблин"]);

    // Закрытая дверь снова задерживает взгляд.
    let mut closed = wall(Some(Door::default()));
    closed.y2 = 210.0;
    t.act(
        MASTER_ID,
        ClientMsg::UpdateWall {
            id: "door".into(),
            wall: closed,
        },
    );
    assert_eq!(names(&t, &anya), ["Арвен"]);
}

#[test]
fn darkness_needs_light_or_darkvision() {
    let (t, _d, scene, anya) = setup();
    lighting(&t, &scene, false, true, 1.0);
    // Темно: гоблин в 7 клетках (35 фт) не виден.
    assert_eq!(names(&t, &anya), ["Арвен"]);

    // Жаровня рядом с гоблином.
    t.act(
        MASTER_ID,
        ClientMsg::CreateLight {
            scene_id: scene.clone(),
            id: Some("fire".into()),
            light: LightDraft {
                x: 595.0,
                y: 105.0,
                bright: 10,
                dim: 15,
                color: "#ff9933".into(),
                flame: true,
                hidden: false,
                disabled: false,
                name: None,
            },
        },
    );
    assert_eq!(names(&t, &anya), ["Арвен", "Гоблин"]);
    t.act(MASTER_ID, ClientMsg::DeleteLight { id: "fire".into() });
    assert_eq!(names(&t, &anya), ["Арвен"]);

    // Тёмное зрение 60 фт у токена Ани.
    let mut d = draft("Арвен", Some(&anya), 1, 1);
    d.vision = Some(TokenVision {
        darkvision: 60,
        truesight: 0,
        bright: 0,
        dim: 0,
        flame: false,
    });
    t.act(
        MASTER_ID,
        ClientMsg::UpdateToken {
            id: "hero".into(),
            token: d,
        },
    );
    assert_eq!(names(&t, &anya), ["Арвен", "Гоблин"]);
}

#[test]
fn players_do_not_walk_through_walls() {
    let (t, _d, scene, anya) = setup();
    t.act(
        MASTER_ID,
        ClientMsg::CreateWall {
            scene_id: scene.clone(),
            id: Some("door".into()),
            wall: wall(Some(Door::default())),
        },
    );
    let pos = |t: &Table| {
        let c = t.snapshot(MASTER_ID, None).content;
        let h = c.tokens.iter().find(|x| x.id == "hero").unwrap();
        (h.col, h.row)
    };
    let mut rx = t.subscribe();
    t.act(
        &anya,
        ClientMsg::MoveToken {
            id: "hero".into(),
            col: 7,
            row: 1,
        },
    );
    assert_eq!(pos(&t), (1, 1));
    assert!(
        seen(&mut rx, &anya)
            .iter()
            .any(|m| matches!(m, ServerMsg::Denied { .. }))
    );
    // Вдоль стены — можно.
    t.act(
        &anya,
        ClientMsg::MoveToken {
            id: "hero".into(),
            col: 3,
            row: 5,
        },
    );
    assert_eq!(pos(&t), (3, 5));
    // Открытая дверь пропускает.
    t.act(
        MASTER_ID,
        ClientMsg::UpdateWall {
            id: "door".into(),
            wall: wall(Some(Door {
                open: true,
                locked: false,
                secret: false,
            })),
        },
    );
    t.act(
        &anya,
        ClientMsg::MoveToken {
            id: "hero".into(),
            col: 7,
            row: 5,
        },
    );
    assert_eq!(pos(&t), (7, 5));
}

#[test]
fn fogged_map_is_blacked_out_for_players() {
    let (t, _d, scene, anya) = setup();
    // Карта 140×70: две клетки, обе белые.
    let img = image::RgbImage::from_pixel(140, 70, image::Rgb([255, 255, 255]));
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let asset = t.put_asset(&png, "png").unwrap();
    t.set_map(
        &scene,
        MapImage {
            asset: asset.clone(),
            width: 140,
            height: 70,
            still: None,
        },
    )
    .unwrap();
    lighting(&t, &scene, true, false, 0.0);
    t.act(
        MASTER_ID,
        ClientMsg::Fog {
            scene_id: scene.clone(),
            cells: vec![[0, 0]],
            reveal: true,
        },
    );
    let mine = t.snapshot(&anya, None).content.scene.map.unwrap().asset;
    assert_ne!(mine, asset, "игрок не знает настоящую карту");
    let master = t.snapshot(MASTER_ID, None).content.scene.map.unwrap().asset;
    assert_eq!(master, asset);

    let jpg = t.fog_map(&mine).expect("карта под туманом");
    let out = image::load_from_memory(&jpg).unwrap().into_rgb8();
    assert!(out.get_pixel(35, 35)[0] > 200, "открытая клетка видна");
    assert!(out.get_pixel(105, 35)[0] < 40, "закрытая — чёрная");
    // Старое имя после изменения тумана не отдаётся.
    t.act(
        MASTER_ID,
        ClientMsg::Fog {
            scene_id: scene,
            cells: vec![[1, 0]],
            reveal: true,
        },
    );
    assert!(t.fog_map(&mine).is_none());
}

#[test]
fn fogged_monsters_stay_out_of_initiative() {
    let (t, _d, scene, anya) = setup();
    lighting(&t, &scene, true, false, 0.0);
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene.clone(),
            group: false,
            surprised: Vec::new(),
        },
    );
    let order = |viewer: &str| {
        t.snapshot(viewer, None)
            .combat
            .map(|c| c.order.len())
            .unwrap_or(0)
    };
    assert_eq!((order(&anya), order(MASTER_ID)), (1, 2));
    let mut rx = t.subscribe();
    t.act(
        MASTER_ID,
        ClientMsg::FogAll {
            scene_id: scene,
            reveal: true,
        },
    );
    assert_eq!(order(&anya), 2);
    assert!(
        seen(&mut rx, &anya)
            .iter()
            .any(|m| matches!(m, ServerMsg::Combat { combat: Some(c) } if c.order.len() == 2))
    );
}

#[test]
fn fog_memory_keeps_seen_cells_until_reset() {
    let (t, d, scene, anya) = setup();
    t.act(
        MASTER_ID,
        ClientMsg::CreateWall {
            scene_id: scene.clone(),
            id: Some("door".into()),
            wall: wall(Some(Door::default())),
        },
    );
    lighting(&t, &scene, false, true, 0.0);
    let explored = |t: &Table| t.snapshot(&anya, None).content.vision.explored;
    let left = explored(&t);
    assert!(left.contains(&[1, 1]));
    assert!(!left.contains(&[8, 1]), "за закрытой дверью ещё не были");

    let door = |open: bool| ClientMsg::UpdateWall {
        id: "door".into(),
        wall: wall(Some(Door {
            open,
            locked: false,
            secret: false,
        })),
    };
    t.act(MASTER_ID, door(true));
    assert!(explored(&t).contains(&[8, 1]));
    t.act(MASTER_ID, door(false));
    // Дверь закрылась, гоблина не видно, но комната за ней осталась в памяти.
    assert_eq!(names(&t, &anya), ["Арвен"]);
    assert!(explored(&t).contains(&[8, 1]));
    let saved = Store::open(d.path()).unwrap().explored(&scene).unwrap();
    assert!(saved.contains(&[8, 1]), "память тумана сохраняется в мире");

    // Сбросить может только мастер.
    t.act(
        &anya,
        ClientMsg::ResetExplored {
            scene_id: scene.clone(),
        },
    );
    assert!(explored(&t).contains(&[8, 1]));
    t.act(
        MASTER_ID,
        ClientMsg::ResetExplored {
            scene_id: scene.clone(),
        },
    );
    let after = explored(&t);
    assert!(
        after.contains(&[1, 1]),
        "что видно сейчас, сразу запоминается"
    );
    assert!(!after.contains(&[8, 1]));

    // Без динамического зрения памяти тумана нет.
    lighting(&t, &scene, false, false, 0.0);
    assert!(explored(&t).is_empty());
}

#[test]
fn heroes_scout_fog_by_walking() {
    let (t, _d, scene, anya) = setup();
    // Гоблин в 35 футах — в пределах 60 футов разведки без динамического зрения.
    t.act(
        MASTER_ID,
        ClientMsg::SetLighting {
            scene_id: scene.clone(),
            lighting: Lighting {
                fog: true,
                ..Lighting::default()
            },
        },
    );
    assert_eq!(names(&t, &anya), ["Арвен", "Гоблин"]);
    let revealed = t.lock().active_scene().revealed.clone();
    assert!(revealed.contains(&[1, 1]) && revealed.contains(&[8, 1]));
    // Открытое остаётся открытым и после перезапуска стола.
    assert!(!t.lock().store.fog(&scene).unwrap().is_empty());
}

#[test]
fn map_sound_nearby_mutes_scene_music() {
    use rustforge_protocol::atmosphere::{AudioAction, AudioTrack, SoundSource};
    let (t, _d, scene, anya) = setup();
    let distant = t.join("Дима", "", "x").unwrap().player.id;
    let sound = |action| ClientMsg::Audio {
        scene_id: scene.clone(),
        action: Box::new(action),
    };
    let track = |id: &str, asset: &str| AudioTrack {
        id: id.into(),
        name: id.into(),
        asset: asset.into(),
        volume: 80,
        looping: true,
    };
    t.act(
        MASTER_ID,
        sound(AudioAction::SaveTrack {
            track: track("tavern", "ambient:tavern"),
        }),
    );
    t.act(
        MASTER_ID,
        sound(AudioAction::Play {
            id: "tavern".into(),
        }),
    );
    assert_eq!(t.snapshot(&anya, None).sound_mix[0].gain, 80);
    t.act(
        MASTER_ID,
        sound(AudioAction::SaveSource {
            source: SoundSource {
                track: track("fire", "ambient:night-camp"),
                x: 470.0,
                y: 105.0,
                radius: 45,
                enabled: true,
                hidden: false,
            },
        }),
    );
    let mix = t.snapshot(&anya, None).sound_mix;
    let gain = |id: &str| mix.iter().find(|x| x.id == id).unwrap().gain;
    assert_eq!(gain("tavern"), 0, "музыка сцены стихла");
    assert!(gain("fire") > 0);
    // У игрока без токена рядом музыка сцены играет как прежде.
    assert_eq!(t.snapshot(&distant, None).sound_mix[0].gain, 80);
}

/// Путь через неразведанное: владелец сначала получает полный маршрут, а общая
/// рассылка без пути приходит после. Глаза помнят, за кем им идти.
#[test]
fn owner_gets_the_route_before_the_shared_update() {
    let (t, _d, scene, anya) = setup();
    lighting(&t, &scene, true, true, 1.0);
    let mut rx = t.subscribe();
    t.act(
        &anya,
        ClientMsg::MoveToken {
            id: "hero".into(),
            col: 5,
            row: 5,
        },
    );
    let paths: Vec<_> = seen(&mut rx, &anya)
        .into_iter()
        .filter_map(|m| match m {
            ServerMsg::TokenWalk { path, .. } => Some(path.len()),
            _ => None,
        })
        .collect();
    assert!(paths.first().is_some_and(|n| *n > 1), "{paths:?}");
    let eyes = t.snapshot(&anya, None).content.vision.eyes;
    assert_eq!(eyes[0].token.as_deref(), Some("hero"));
}

#[test]
fn animated_map_is_a_still_frame_under_fog() {
    let (t, _d, scene, anya) = setup();
    let img = image::RgbImage::from_pixel(140, 70, image::Rgb([255, 255, 255]));
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let still = t.put_asset(&png, "png").unwrap();
    assert!(t.put_video(b"not a video", &still).is_err());
    let webm = [&[0x1a, 0x45, 0xdf, 0xa3][..], b"frames"].concat();
    let video = t.put_video(&webm, &still).unwrap();
    assert_eq!((video.width, video.height), (140, 70));
    let use_as_map = ClientMsg::Media {
        action: MediaAction::UseAsMap {
            asset: video.asset.clone(),
            scene: scene.clone(),
        },
    };
    // Без кадра видео картой не становится: под туманом показать было бы нечего.
    let mut rx = t.subscribe();
    t.act(MASTER_ID, use_as_map.clone());
    assert!(
        seen(&mut rx, MASTER_ID)
            .iter()
            .any(|m| matches!(m, ServerMsg::Denied { .. }))
    );
    t.act(
        MASTER_ID,
        ClientMsg::Media {
            action: MediaAction::Still {
                asset: video.asset.clone(),
                still: still.clone(),
            },
        },
    );
    t.act(MASTER_ID, use_as_map);
    let files = t.snapshot(MASTER_ID, None).media.unwrap().files;
    assert_eq!(files.len(), 1, "кадр отдельно не показывается");
    assert_eq!(files[0].kind, MediaKind::Video);
    let map = |who: &str| t.snapshot(who, None).content.scene.map.unwrap();
    assert_eq!(map(&anya).asset, video.asset, "без тумана видео у всех");
    lighting(&t, &scene, true, false, 0.0);
    let mine = map(&anya);
    assert!(mine.asset.ends_with(".jpg") && mine.still.is_none());
    assert!(t.fog_map(&mine.asset).is_some());
    assert_eq!(map(MASTER_ID).asset, video.asset);
}
