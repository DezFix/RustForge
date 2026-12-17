//! Макросы: шаги по порядку, остановка на первом отказе, права — как у нажатия.

use super::automation_tests::{foe, give_turn, mage};
use super::*;

fn run(steps: Vec<ClientMsg>) -> ClientMsg {
    ClientMsg::Macro {
        name: "Залп".into(),
        steps,
    }
}

fn say(text: &str) -> ClientMsg {
    ClientMsg::Say {
        text: text.into(),
        audience: Audience::Public,
    }
}

fn texts(t: &Table) -> Vec<String> {
    t.lock()
        .chat
        .iter()
        .filter_map(|e| match &e.body {
            ChatBody::Text { text } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn reason(t: &Table, who: &str, msg: ClientMsg) -> Option<String> {
    let mut rx = t.subscribe();
    t.act(who, msg);
    seen(&mut rx, who).into_iter().find_map(|m| match m {
        ServerMsg::Denied { reason } => Some(reason),
        _ => None,
    })
}

#[test]
fn macro_runs_in_order_and_stops_at_the_first_refusal() {
    let (t, _dir, scene, player) = mage(&["fire-bolt"]);
    foe(&t, &scene, "wolf", 7, 5);
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene,
            group: false,
        },
    );
    give_turn(&t, "caster");
    let bolt = || {
        ClientMsg::from(Dnd5eMsg::UseAction {
            hero: "mage".into(),
            action: "spell:fire-bolt".into(),
            target: Some("wolf".into()),
            placement: None,
            cell: None,
            choice: None,
        })
    };
    let roll = ClientMsg::Roll {
        formula: "1d6+3".into(),
        label: Some("огонь".into()),
        audience: Audience::Public,
        effect: None,
    };
    let strikes = |t: &Table| {
        t.lock()
            .chat
            .iter()
            .filter(|e| matches!(e.body, ChatBody::Strike { .. }))
            .count()
    };
    let got = reason(&t, &player, run(vec![say("За горы!"), bolt(), roll]));
    assert_eq!(got, None);
    assert_eq!(strikes(&t), 1);
    // Действие потрачено: второй раз макрос встаёт на втором шаге.
    let got = reason(&t, &player, run(vec![say("Ещё!"), bolt(), say("Никогда")])).unwrap();
    assert!(got.starts_with("Макрос «Залп», шаг 2:"), "{got}");
    assert_eq!(strikes(&t), 1);
    let said = texts(&t);
    assert!(said.contains(&"Ещё!".into()) && !said.contains(&"Никогда".into()));
}

#[test]
fn macro_gives_no_extra_rights() {
    let (t, _dir, scene, player) = mage(&[]);
    for step in [
        ClientMsg::SetPaused { paused: true },
        ClientMsg::EndCombat,
        run(vec![say("вложенный")]),
        ClientMsg::MoveToken {
            id: "caster".into(),
            col: 1,
            row: 1,
        },
    ] {
        assert!(reason(&t, &player, run(vec![step])).is_some());
    }
    assert!(reason(&t, &player, run(Vec::new())).is_some());
    assert!(reason(&t, &player, run(vec![say("раз"); 11])).is_some());
    assert!(!t.paused());
    // Чужим токеном не ударить и из макроса.
    foe(&t, &scene, "wolf", 7, 5);
    let attack = Dnd5eMsg::Battle {
        action: Box::new(Battle5e::Attack {
            source: "wolf".into(),
            target: "caster".into(),
            attack: rustforge_dnd5e::actions::AttackChoice::Monster("Укус".into()),
        }),
    };
    assert!(reason(&t, &player, run(vec![attack.into()])).is_some());
}
