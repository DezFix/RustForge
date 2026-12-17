//! Механизмы: рычаг держит положение, кнопка срабатывает, плита держится,
//! пока на ней стоят; связи видит только мастер.

use std::sync::Arc;

use rustforge_protocol::mechanism::{
    LinkAction, LinkTarget, MechanismDraft, MechanismKind, MechanismLink,
};
use rustforge_protocol::vision::{Door, LightDraft, WallBlocks, WallDraft};
use rustforge_protocol::{ChatBody, ClientMsg, MASTER_ID, ServerMsg, TokenDraft};
use rustforge_storage::Store;
use tokio::sync::broadcast;

use super::{Outbound, Table};

fn token(name: &str, owner: Option<&str>, col: i32, row: i32) -> TokenDraft {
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

fn seen(rx: &mut broadcast::Receiver<Arc<Outbound>>, viewer: &str) -> Vec<ServerMsg> {
    let mut out = Vec::new();
    while let Ok(o) = rx.try_recv() {
        out.extend(o.for_viewer(viewer, rustforge_systems::dev::shared_dnd5e()));
    }
    out
}

fn denied(msgs: &[ServerMsg]) -> Option<String> {
    msgs.iter().find_map(|m| match m {
        ServerMsg::Denied { reason } => Some(reason.clone()),
        _ => None,
    })
}

/// Сцена 10×10; Аня с токеном в (1, 1); дверь по x = 350 и свет в (7, 7).
fn setup(dir: &std::path::Path) -> (Arc<Table>, String, String) {
    let t = Table::open(Store::open(dir).unwrap(), rustforge_systems::dev::dnd5e()).unwrap();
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
    t.act(
        MASTER_ID,
        ClientMsg::CreateToken {
            scene_id: scene.clone(),
            id: Some("hero".into()),
            token: token("Арвен", Some(&anya), 1, 1),
        },
    );
    t.act(
        MASTER_ID,
        ClientMsg::CreateWall {
            scene_id: scene.clone(),
            id: Some("door".into()),
            wall: WallDraft {
                x1: 350.0,
                y1: 0.0,
                x2: 350.0,
                y2: 700.0,
                blocks: WallBlocks::default(),
                door: Some(Door {
                    open: false,
                    locked: true,
                    secret: false,
                }),
            },
        },
    );
    t.act(
        MASTER_ID,
        ClientMsg::CreateLight {
            scene_id: scene.clone(),
            id: Some("lamp".into()),
            light: LightDraft {
                x: 525.0,
                y: 525.0,
                bright: 20,
                dim: 20,
                color: "#ffcc88".into(),
                flame: true,
                disabled: false,
                hidden: false,
                name: None,
            },
        },
    );
    (t, scene, anya)
}

fn links() -> Vec<MechanismLink> {
    vec![
        MechanismLink {
            target: LinkTarget::Door { id: "door".into() },
            on: LinkAction::On,
            off: LinkAction::Off,
        },
        MechanismLink {
            target: LinkTarget::Light { id: "lamp".into() },
            on: LinkAction::Off,
            off: LinkAction::On,
        },
    ]
}

fn place(t: &Table, scene: &str, id: &str, kind: MechanismKind, col: i32, row: i32, hidden: bool) {
    t.act(
        MASTER_ID,
        ClientMsg::CreateMechanism {
            scene_id: scene.into(),
            id: Some(id.into()),
            mechanism: MechanismDraft {
                kind,
                col,
                row,
                label: String::new(),
                hidden,
                links: links(),
            },
        },
    );
}

fn door_open(t: &Table) -> bool {
    let s = t.snapshot(MASTER_ID, None).content;
    s.walls
        .iter()
        .find(|w| w.id == "door")
        .unwrap()
        .door
        .unwrap()
        .open
}

fn lamp_lit(t: &Table) -> bool {
    let s = t.snapshot(MASTER_ID, None).content;
    !s.lights.iter().find(|l| l.id == "lamp").unwrap().disabled
}

fn use_lever(t: &Table, actor: &str, token: Option<&str>) {
    t.act(
        actor,
        ClientMsg::UseMechanism {
            id: "lever".into(),
            token: token.map(Into::into),
        },
    );
}

#[test]
fn lever_keeps_position_and_links_stay_with_the_master() {
    let dir = tempfile::tempdir().unwrap();
    let (t, scene, anya) = setup(dir.path());
    // Игрок механизмы не ставит.
    let mut rx = t.subscribe();
    t.act(
        &anya,
        ClientMsg::CreateMechanism {
            scene_id: scene.clone(),
            id: None,
            mechanism: MechanismDraft {
                kind: MechanismKind::Lever,
                col: 2,
                row: 2,
                label: String::new(),
                hidden: false,
                links: Vec::new(),
            },
        },
    );
    assert!(denied(&seen(&mut rx, &anya)).is_some());

    place(&t, &scene, "lever", MechanismKind::Lever, 2, 1, false);
    // Игрок видит рычаг, но не связи.
    let view = t.snapshot(&anya, None).content.mechanisms;
    assert_eq!(view.len(), 1);
    assert!(view[0].links.is_empty());
    assert_eq!(
        t.snapshot(MASTER_ID, None).content.mechanisms[0]
            .links
            .len(),
        2
    );

    // Рычаг тянет герой рядом: запертая дверь открывается, свет гаснет.
    use_lever(&t, &anya, Some("hero"));
    let msgs = seen(&mut rx, &anya);
    assert_eq!(denied(&msgs), None);
    assert!(door_open(&t) && !lamp_lit(&t));
    assert!(msgs.iter().any(|m| matches!(m, ServerMsg::Chat { entry }
        if matches!(&entry.body, ChatBody::Text { text } if text == "Арвен тянет рычаг."))));
    assert!(t.snapshot(&anya, None).content.mechanisms[0].on);
    // Ни одна посылка игроку не несёт связей.
    assert!(!msgs.iter().any(
        |m| matches!(m, ServerMsg::MechanismUpsert { mechanism, .. } if !mechanism.links.is_empty())
    ));

    // Положение сохраняется после перезапуска; следующий рывок — обратно.
    drop(t);
    let t = Table::open(
        Store::open(dir.path()).unwrap(),
        rustforge_systems::dev::dnd5e(),
    )
    .unwrap();
    assert!(t.snapshot(MASTER_ID, None).content.mechanisms[0].on);
    use_lever(&t, &anya, Some("hero"));
    assert!(!door_open(&t) && lamp_lit(&t));

    // Далеко от рычага — нельзя; без токена — тоже, мастер — может.
    let mut rx = t.subscribe();
    t.act(
        &anya,
        ClientMsg::MoveToken {
            id: "hero".into(),
            col: 1,
            row: 4,
        },
    );
    use_lever(&t, &anya, Some("hero"));
    assert_eq!(
        denied(&seen(&mut rx, &anya)).as_deref(),
        Some("Подойдите к механизму вплотную.")
    );
    use_lever(&t, &anya, None);
    assert!(denied(&seen(&mut rx, &anya)).is_some());
    use_lever(&t, MASTER_ID, None);
    assert!(door_open(&t));
}

#[test]
fn button_fires_and_plate_holds_while_a_token_stands_on_it() {
    let dir = tempfile::tempdir().unwrap();
    let (t, scene, anya) = setup(dir.path());
    place(&t, &scene, "button", MechanismKind::Button, 1, 2, false);
    t.act(
        &anya,
        ClientMsg::UseMechanism {
            id: "button".into(),
            token: Some("hero".into()),
        },
    );
    assert!(door_open(&t), "кнопка выполняет действия «вкл»");
    assert!(!t.snapshot(MASTER_ID, None).content.mechanisms[0].on);

    // Скрытая плита: игроку не видна, но держит дверь, пока на ней стоят.
    t.act(
        MASTER_ID,
        ClientMsg::DeleteMechanism {
            id: "button".into(),
        },
    );
    t.act(MASTER_ID, ClientMsg::ToggleDoor { id: "door".into() });
    assert!(!door_open(&t));
    place(&t, &scene, "plate", MechanismKind::Plate, 2, 1, true);
    assert!(t.snapshot(&anya, None).content.mechanisms.is_empty());
    let mut rx = t.subscribe();
    t.act(
        &anya,
        ClientMsg::UseMechanism {
            id: "plate".into(),
            token: Some("hero".into()),
        },
    );
    assert!(denied(&seen(&mut rx, &anya)).is_some(), "плиту не нажимают");
    let step = |col, row| {
        t.act(
            &anya,
            ClientMsg::MoveToken {
                id: "hero".into(),
                col,
                row,
            },
        )
    };
    step(2, 1);
    assert!(door_open(&t) && !lamp_lit(&t));
    step(2, 2);
    assert!(!door_open(&t) && lamp_lit(&t));
    assert!(t.snapshot(&anya, None).content.mechanisms.is_empty());
}

/// Плита срабатывает, когда идущий токен дошёл до неё на экране, а не в миг,
/// когда сервер принял ход.
#[tokio::test]
async fn plate_waits_until_the_walking_token_arrives() {
    let dir = tempfile::tempdir().unwrap();
    let (t, scene, anya) = setup(dir.path());
    place(&t, &scene, "plate", MechanismKind::Plate, 1, 4, false);
    t.act(
        &anya,
        ClientMsg::MoveToken {
            id: "hero".into(),
            col: 1,
            row: 4,
        },
    );
    assert!(!door_open(&t), "токен ещё в пути");
    tokio::time::sleep(std::time::Duration::from_millis(800)).await;
    assert!(door_open(&t), "дошёл — плита нажата");
}

#[test]
fn master_checks_links_before_the_game() {
    let dir = tempfile::tempdir().unwrap();
    let (t, scene, _anya) = setup(dir.path());
    place(&t, &scene, "lever", MechanismKind::Lever, 2, 1, false);
    let mut rx = t.subscribe();
    let mut check = || {
        t.act(MASTER_ID, ClientMsg::CheckMechanism { id: "lever".into() });
        seen(&mut rx, MASTER_ID)
            .into_iter()
            .find_map(|m| match m {
                ServerMsg::MechanismCheck { check } => Some(check),
                _ => None,
            })
            .unwrap()
    };
    let report = check();
    assert!(report.broken.is_empty());
    assert_eq!(report.lines.len(), 2);
    assert!(report.lines[0].contains("при включении — откроется"));
    assert!(report.lines[1].contains("погаснет"));
    // Дверь удалили — связь оборвана, мастер видит это до игры.
    t.act(MASTER_ID, ClientMsg::DeleteWall { id: "door".into() });
    let mut rx2 = t.subscribe();
    let report = check();
    assert_eq!(report.lines.len(), 1);
    assert_eq!(report.broken.len(), 1);
    // Связь только со своей сцены.
    t.act(
        MASTER_ID,
        ClientMsg::UpdateMechanism {
            id: "lever".into(),
            mechanism: MechanismDraft {
                kind: MechanismKind::Lever,
                col: 2,
                row: 1,
                label: "У ворот".into(),
                hidden: false,
                links: links(),
            },
        },
    );
    assert!(denied(&seen(&mut rx2, MASTER_ID)).is_some());
}

#[test]
fn trap_rule_rolls_a_save_and_deals_damage_only_to_its_target() {
    use rustforge_protocol::{Note, NoteDraft, NoteMechanism, combat::TokenHp};
    let dir = tempfile::tempdir().unwrap();
    let (t, scene, anya) = setup(dir.path());
    // У героя хиты; гоблин мастера стоит рядом.
    let mut hp = std::collections::BTreeMap::new();
    hp.insert(
        "hp".to_owned(),
        TokenHp {
            current: 30,
            max: 30,
            temp: 0,
        },
    );
    let mut hero = token("Арвен", Some(&anya), 1, 1);
    hero.resources = hp.clone();
    t.act(
        MASTER_ID,
        ClientMsg::UpdateToken {
            id: "hero".into(),
            token: hero,
        },
    );
    let mut goblin = token("Гоблин", None, 1, 3);
    goblin.resources = hp;
    t.act(
        MASTER_ID,
        ClientMsg::CreateToken {
            scene_id: scene.clone(),
            id: Some("goblin".into()),
            token: goblin,
        },
    );
    // Ловушка в клетке (2, 1) и (2, 3): одна заметка на героев, другая на монстров.
    let trap = |id: &str, row: i32| {
        t.act(
            MASTER_ID,
            ClientMsg::CreateNote {
                scene_id: scene.clone(),
                id: Some(id.into()),
                note: NoteDraft {
                    x: 175.0,
                    y: 70.0 * row as f32 + 35.0,
                    title: "Шипы".into(),
                    text: String::new(),
                    mechanism: Some(NoteMechanism::Trap {
                        armed: true,
                        found: None,
                    }),
                },
            },
        );
    };
    trap("spikes", 1);
    trap("pit", 3);
    let rule = |note: &str, trigger: &str, dc: u8| {
        serde_json::json!({
            "type": "setTrap",
            "note": note,
            "rule": { "trigger": trigger, "save": "dex", "dc": dc,
                      "damage": "4d6", "damageType": "колющий", "half": false },
        })
    };
    // Игрок правил не задаёт; СЛ проверяется.
    let mut rx = t.subscribe();
    t.act(&anya, ClientMsg::System(rule("spikes", "heroes", 30)));
    assert!(denied(&seen(&mut rx, &anya)).is_some());
    t.act(MASTER_ID, ClientMsg::System(rule("spikes", "heroes", 40)));
    assert!(denied(&seen(&mut rx, MASTER_ID)).is_some());
    // СЛ 30: спасбросок не пройти — урон наверняка.
    t.act(MASTER_ID, ClientMsg::System(rule("spikes", "heroes", 30)));
    t.act(MASTER_ID, ClientMsg::System(rule("pit", "heroes", 30)));
    let note = |id: &str| -> Note {
        t.snapshot(MASTER_ID, None)
            .notes
            .into_iter()
            .find(|n| n.id == id)
            .unwrap()
    };
    assert!(
        note("spikes")
            .system
            .get::<serde_json::Value>("trap")
            .is_some()
    );
    // Правка заметки правила не стирает.
    t.act(
        MASTER_ID,
        ClientMsg::UpdateNote {
            id: "spikes".into(),
            note: NoteDraft {
                x: 175.0,
                y: 105.0,
                title: "Шипы в полу".into(),
                text: String::new(),
                mechanism: Some(NoteMechanism::Trap {
                    armed: true,
                    found: None,
                }),
            },
        },
    );
    assert!(
        note("spikes")
            .system
            .get::<serde_json::Value>("trap")
            .is_some()
    );

    // Гоблин проходит ловушку «на героев» насквозь.
    t.act(
        MASTER_ID,
        ClientMsg::MoveToken {
            id: "goblin".into(),
            col: 3,
            row: 3,
        },
    );
    let hp_of = |id: &str| {
        t.snapshot(MASTER_ID, None)
            .content
            .tokens
            .iter()
            .find(|x| x.id == id)
            .unwrap()
            .resources["hp"]
            .current
    };
    let at = |id: &str| {
        let s = t.snapshot(MASTER_ID, None).content;
        let x = s.tokens.iter().find(|x| x.id == id).unwrap();
        (x.col, x.row)
    };
    assert_eq!(at("goblin"), (3, 3));
    assert_eq!(hp_of("goblin"), 30);
    assert!(matches!(
        note("pit").mechanism,
        Some(NoteMechanism::Trap { armed: true, .. })
    ));

    // Герой наступает: ход обрывается, спасбросок провален, урон 4–24.
    let mut rx = t.subscribe();
    t.act(
        &anya,
        ClientMsg::MoveToken {
            id: "hero".into(),
            col: 4,
            row: 1,
        },
    );
    assert_eq!(at("hero"), (2, 1));
    let left = hp_of("hero");
    assert!((6..=26).contains(&left), "хиты {left}");
    let msgs = seen(&mut rx, &anya);
    assert!(msgs.iter().any(|m| matches!(m, ServerMsg::Chat { entry }
        if matches!(&entry.body, ChatBody::Text { text }
            if text.starts_with("Ловушка «Шипы в полу»: Арвен — спасбросок Лвк")
                && text.contains("против СЛ 30, провал")))));
    // Правила ловушки игроку не уходят.
    assert!(t.snapshot(&anya, None).notes.is_empty());
}

/// Герой идёт по коридору прямо на ловушку, но замечает её за две клетки:
/// ход прерывается там, где он её заметил, и ловушка не срабатывает.
#[test]
fn noticing_a_trap_on_the_way_stops_the_walk_before_it() {
    use rustforge_protocol::{NoteDraft, NoteMechanism};
    let dir = tempfile::tempdir().unwrap();
    let (t, scene, anya) = setup(dir.path());
    t.act(
        MASTER_ID,
        ClientMsg::CreateNote {
            scene_id: scene.clone(),
            id: Some("pit".into()),
            note: NoteDraft {
                x: 70.0 + 35.0,
                y: 70.0 * 6.0 + 35.0,
                title: "Яма".into(),
                text: String::new(),
                mechanism: Some(NoteMechanism::Trap {
                    armed: true,
                    found: None,
                }),
            },
        },
    );
    t.act(
        MASTER_ID,
        ClientMsg::System(serde_json::json!({
            "type": "setTrap",
            "note": "pit",
            "rule": { "save": "dex", "dc": 13, "damage": "2d10", "detectDc": 1, "detectRadius": 10 },
        })),
    );
    t.act(
        &anya,
        ClientMsg::MoveToken {
            id: "hero".into(),
            col: 1,
            row: 8,
        },
    );
    let snap = t.snapshot(MASTER_ID, None);
    let hero = snap.content.tokens.iter().find(|x| x.id == "hero").unwrap();
    assert_eq!([hero.col, hero.row], [1, 4], "встал там, где заметил");
    let pit = snap.notes.iter().find(|n| n.id == "pit").unwrap();
    assert!(
        matches!(
            pit.mechanism,
            Some(NoteMechanism::Trap {
                armed: true,
                found: Some(true)
            })
        ),
        "ловушка замечена и не сработала"
    );
    // Второй ход прямо через неё — уже без проверки: ловушка срабатывает и останавливает.
    t.act(
        &anya,
        ClientMsg::MoveToken {
            id: "hero".into(),
            col: 1,
            row: 8,
        },
    );
    let snap = t.snapshot(MASTER_ID, None).content;
    let hero = snap.tokens.iter().find(|x| x.id == "hero").unwrap();
    assert_eq!([hero.col, hero.row], [1, 6], "ловушка остановила движение");
}

#[test]
fn hero_near_a_trap_rolls_quietly_once_and_sees_it_only_when_found() {
    use rustforge_protocol::{NoteDraft, NoteMechanism};
    let dir = tempfile::tempdir().unwrap();
    let (t, scene, anya) = setup(dir.path());
    // Две ловушки в двух клетках от героя: одну заметить легко, другую нельзя.
    for (id, col, dc) in [("easy", 3, 1), ("hard", 1, 30)] {
        let row = if id == "easy" { 1 } else { 3 };
        t.act(
            MASTER_ID,
            ClientMsg::CreateNote {
                scene_id: scene.clone(),
                id: Some(id.into()),
                note: NoteDraft {
                    x: 70.0 * col as f32 + 35.0,
                    y: 70.0 * row as f32 + 35.0,
                    title: id.into(),
                    text: String::new(),
                    mechanism: Some(NoteMechanism::Trap {
                        armed: true,
                        found: None,
                    }),
                },
            },
        );
        t.act(
            MASTER_ID,
            ClientMsg::System(serde_json::json!({
                "type": "setTrap",
                "note": id,
                "rule": { "save": "dex", "dc": 13, "detectDc": dc, "detectRadius": 5 },
            })),
        );
    }
    assert!(t.snapshot(&anya, None).content.traps.is_empty());
    // Шаг в (2, 2): обе ловушки в 5 футах. Бросок тихий: игроку — только шёпот.
    let mut rx = t.subscribe();
    let mut step = |col, row| {
        t.act(
            &anya,
            ClientMsg::MoveToken {
                id: "hero".into(),
                col,
                row,
            },
        );
        seen(&mut rx, &anya)
    };
    let msgs = step(2, 2);
    let texts: Vec<String> = msgs
        .iter()
        .filter_map(|m| match m {
            ServerMsg::Chat { entry } => match &entry.body {
                ChatBody::Text { text } => Some(text.clone()),
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(texts, vec!["Арвен замечает ловушку!".to_owned()]);
    let marks = t.snapshot(&anya, None).content.traps;
    assert_eq!(marks.len(), 1);
    assert_eq!(marks[0].id, "easy");
    assert!(
        msgs.iter()
            .any(|m| matches!(m, ServerMsg::TrapMarks { traps, .. } if traps.len() == 1))
    );
    // Мастер видит обе проверки; повторный шаг рядом не бросает снова.
    let master_checks = || {
        t.snapshot(MASTER_ID, None)
            .chat
            .iter()
            .filter(|e| matches!(&e.body, ChatBody::Text { text } if text.starts_with("Тихая проверка")))
            .count()
    };
    assert_eq!(master_checks(), 2);
    step(2, 1);
    step(2, 2);
    assert_eq!(master_checks(), 2);
    assert_eq!(t.snapshot(&anya, None).content.traps.len(), 1);
}

#[test]
fn secret_door_is_a_wall_for_players_until_a_hero_finds_it() {
    let dir = tempfile::tempdir().unwrap();
    let (t, scene, anya) = setup(dir.path());
    // Двадцать тайных дверей рядом: при СЛ 15 часть найдётся, часть нет.
    for i in 0..20 {
        t.act(
            MASTER_ID,
            ClientMsg::CreateWall {
                scene_id: scene.clone(),
                id: Some(format!("secret{i}")),
                wall: WallDraft {
                    x1: 280.0,
                    y1: 70.0,
                    x2: 280.0,
                    y2: 140.0,
                    blocks: WallBlocks::default(),
                    door: Some(Door {
                        open: false,
                        locked: false,
                        secret: true,
                    }),
                },
            },
        );
    }
    let player_doors = || -> Vec<String> {
        t.snapshot(&anya, None)
            .content
            .vision
            .doors
            .into_iter()
            .map(|w| w.id)
            .collect()
    };
    assert!(!player_doors().iter().any(|id| id.starts_with("secret")));
    // Игрок не может открыть дверь, о которой не знает.
    let mut rx = t.subscribe();
    t.act(
        &anya,
        ClientMsg::ToggleDoor {
            id: "secret0".into(),
        },
    );
    assert_eq!(
        denied(&seen(&mut rx, &anya)).as_deref(),
        Some("Дверь недоступна.")
    );
    // Шаг рядом: тихая проверка за каждую дверь, один раз.
    let step = |col, row| {
        t.act(
            &anya,
            ClientMsg::MoveToken {
                id: "hero".into(),
                col,
                row,
            },
        )
    };
    step(2, 1);
    let master = t.snapshot(MASTER_ID, None);
    let checks = |chat: &[rustforge_protocol::ChatEntry]| {
        chat.iter()
            .filter(|e| matches!(&e.body, ChatBody::Text { text } if text.contains("тайную дверь")))
            .count()
    };
    assert_eq!(checks(&master.chat), 20);
    let found: Vec<String> = master
        .content
        .walls
        .iter()
        .filter(|w| w.id.starts_with("secret") && !w.hidden_door())
        .map(|w| w.id.clone())
        .collect();
    assert!(
        !found.is_empty() && found.len() < 20,
        "найдено {}",
        found.len()
    );
    // Игроку уходят только найденные двери.
    let doors = player_doors();
    assert!(
        doors
            .iter()
            .filter(|id| id.starts_with("secret"))
            .all(|id| found.contains(id))
    );
    step(1, 1);
    step(2, 1);
    assert_eq!(checks(&t.snapshot(MASTER_ID, None).chat), 20);
    // Мастер открывает ненайденную дверь — тайны больше нет.
    let hidden = (0..20)
        .map(|i| format!("secret{i}"))
        .find(|id| !found.contains(id))
        .unwrap();
    t.act(MASTER_ID, ClientMsg::ToggleDoor { id: hidden.clone() });
    let wall = t
        .snapshot(MASTER_ID, None)
        .content
        .walls
        .into_iter()
        .find(|w| w.id == hidden)
        .unwrap();
    assert!(wall.door.is_some_and(|d| d.open && !d.secret));
}

#[test]
fn lever_springs_linked_trap_on_whoever_pulls_it() {
    use rustforge_protocol::{Note, NoteDraft, NoteMechanism};
    let d = tempfile::tempdir().unwrap();
    let (t, scene, anya) = setup(d.path());
    t.act(
        MASTER_ID,
        ClientMsg::CreateNote {
            scene_id: scene.clone(),
            id: Some("darts".into()),
            note: NoteDraft {
                x: 595.0,
                y: 595.0,
                title: "Дротики".into(),
                text: String::new(),
                mechanism: Some(NoteMechanism::Trap {
                    armed: true,
                    found: None,
                }),
            },
        },
    );
    t.act(
        MASTER_ID,
        ClientMsg::CreateMechanism {
            scene_id: scene.clone(),
            id: Some("lever".into()),
            mechanism: MechanismDraft {
                kind: MechanismKind::Lever,
                col: 2,
                row: 1,
                label: String::new(),
                hidden: false,
                links: vec![MechanismLink {
                    target: LinkTarget::Trap { id: "darts".into() },
                    on: LinkAction::On,
                    off: LinkAction::Nothing,
                }],
            },
        },
    );
    let note = |id: &str| -> Note {
        t.snapshot(MASTER_ID, None)
            .notes
            .into_iter()
            .find(|n| n.id == id)
            .unwrap()
    };
    let lever = t.snapshot(MASTER_ID, None).content.mechanisms;
    assert_eq!(lever[0].links.len(), 1, "связь с ловушкой сохранилась");
    t.act(
        &anya,
        ClientMsg::UseMechanism {
            id: "lever".into(),
            token: Some("hero".into()),
        },
    );
    assert!(matches!(
        note("darts").mechanism,
        Some(NoteMechanism::Trap { armed: false, .. })
    ));
}
