//! X-карта и «границы и вуали»: просьбы и темы без имени.

use super::*;
use rustforge_protocol::safety::{BoundaryAction, BoundaryKind};

fn add(text: &str, level: BoundaryKind) -> ClientMsg {
    ClientMsg::Boundary {
        action: BoundaryAction::Add {
            text: text.into(),
            level,
        },
    }
}

#[test]
fn x_card_reaches_only_the_master_and_names_nobody() {
    let (t, _dir) = table();
    let anya = t.join("Аня", "", "a").unwrap().player.id;
    let boris = t.join("Борис", "", "b").unwrap().player.id;
    let chat = t.lock().chat.len();
    let mut rx = t.subscribe();
    let mut other = t.subscribe();
    t.act(&anya, ClientMsg::XCard);
    let got = seen(&mut rx, MASTER_ID);
    assert!(got.iter().any(|m| matches!(m, ServerMsg::XCard)));
    let json = serde_json::to_string(&got).unwrap();
    assert!(!json.contains(&anya) && !json.contains("Аня"), "{json}");
    assert!(seen(&mut other, &boris).is_empty());
    assert_eq!(t.lock().chat.len(), chat, "в летописи следа нет");
}

#[test]
fn boundaries_are_shared_saved_and_anonymous() {
    let (t, dir) = table();
    let anya = t.join("Аня", "", "a").unwrap().player.id;
    t.act(&anya, add(" Пытки ", BoundaryKind::Veil));
    t.act(MASTER_ID, add("Вред детям", BoundaryKind::Line));
    let list = t.snapshot(MASTER_ID, None).boundaries;
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].text, "Пытки");
    let stored = t.lock().store.meta("boundaries").unwrap().unwrap();
    assert!(!stored.contains(&anya) && !stored.contains("Аня"));
    // Игрок может сделать строже, но не мягче, и не может убрать чужую тему.
    t.act(&anya, add("пытки", BoundaryKind::Line));
    t.act(&anya, add("пытки", BoundaryKind::Veil));
    let list = t.snapshot(&anya, None).boundaries;
    assert_eq!((list.len(), list[0].kind), (2, BoundaryKind::Line));
    let remove = ClientMsg::Boundary {
        action: BoundaryAction::Remove {
            id: list[0].id.clone(),
        },
    };
    let mut rx = t.subscribe();
    t.act(&anya, remove.clone());
    assert!(denied(&seen(&mut rx, &anya)));
    t.act(MASTER_ID, remove);
    assert_eq!(t.snapshot(&anya, None).boundaries.len(), 1);
    drop(dir);
}
