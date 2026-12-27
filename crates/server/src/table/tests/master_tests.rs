//! Имя мастера и закрытие стола (возврат к копии, перенос папки миров).

use super::*;
use rustforge_protocol::RejectReason;

#[test]
fn master_name_is_seen_by_everyone_and_cannot_be_taken() {
    let (t, _dir) = table();
    let anya = t.join("Аня", "", "one").unwrap().player.id;
    assert_eq!(t.snapshot(&anya, None).master_name, "Мастер");

    let mut rx = t.subscribe();
    t.act(
        MASTER_ID,
        ClientMsg::SetMasterName {
            name: "  Борис  ".into(),
        },
    );
    assert!(seen(&mut rx, &anya).iter().any(|m| matches!(
        m,
        ServerMsg::MasterName { name } if name == "Борис"
    )));
    assert_eq!(t.snapshot(&anya, None).master_name, "Борис");
    assert_eq!(t.snapshot(MASTER_ID, None).me.name, "Борис");
    for name in ["борис", "Мастер"] {
        assert!(matches!(
            t.join(name, "", "two"),
            Err(RejectReason::NameTaken)
        ));
    }

    // Игрок имя мастера не меняет, пустое — снова «Мастер».
    let mut rx = t.subscribe();
    t.act(
        &anya,
        ClientMsg::SetMasterName {
            name: "Аня".into()
        },
    );
    assert!(denied(&seen(&mut rx, &anya)));
    t.set_master_name("   ");
    assert_eq!(t.snapshot(&anya, None).master_name, "Мастер");
    t.set_master_name(&"я".repeat(100));
    assert_eq!(t.snapshot(&anya, None).master_name.chars().count(), 32);
}

#[test]
fn closed_table_no_longer_writes_to_the_world() {
    let (t, dir) = table();
    let rename = |t: &Table, name: &str| {
        t.act(MASTER_ID, ClientMsg::RenameWorld { name: name.into() });
    };
    rename(&t, "Тени");
    let store = t.close().unwrap();
    rename(&t, "Поздняя запись");
    assert_eq!(store.meta("name").unwrap().as_deref(), Some("Тени"));
    drop(store);
    // Файл базы свободен: папку мира можно убрать, хотя стол ещё жив.
    std::fs::remove_dir_all(dir.path().join("assets")).unwrap();
    std::fs::remove_file(dir.path().join("world.sqlite")).unwrap();
    drop(t);
    assert!(!dir.path().join("world.sqlite").exists());
}

/// Клиент переводит надписи стола, но не слова людей — запись их различает.
#[test]
fn chat_tells_people_from_the_table() {
    let (t, _dir) = table();
    let anya = t.join("Аня", "", "one").unwrap().player.id;
    t.act(
        &anya,
        ClientMsg::Say {
            text: "Атака!".into(),
            audience: Audience::Public,
        },
    );
    t.post(
        MASTER_ID,
        Audience::Public,
        ChatBody::Text {
            text: "Атака!".into(),
        },
    )
    .unwrap();
    let said: Vec<bool> = t
        .snapshot(MASTER_ID, None)
        .chat
        .iter()
        .map(|e| e.said)
        .collect();
    assert_eq!(said, [true, false]);
}

/// Копия статьи берёт слова мастера, а механику — из самой записи.
#[test]
fn copied_article_keeps_the_rules_in_any_language() {
    let (t, _dir) = table();
    let copy = |text: Option<rustforge_protocol::wiki::CopyText>| {
        let mut rx = t.subscribe();
        t.act(
            MASTER_ID,
            ClientMsg::WikiImport {
                id: "magic/potion-of-poison".into(),
                text,
            },
        );
        seen(&mut rx, MASTER_ID)
            .into_iter()
            .find_map(|m| match m {
                ServerMsg::WikiArticle { article } => Some(*article),
                _ => None,
            })
            .expect("копия")
    };
    let ru = copy(None);
    let en = copy(Some(rustforge_protocol::wiki::CopyText {
        title: "Potion of Poison".into(),
        summary: "A deadly brew.".into(),
        body: "It smells sweet.".into(),
    }));
    assert_eq!(en.meta.title, "Potion of Poison");
    assert_eq!(en.pages[0].body, "It smells sweet.");
    assert_ne!(ru.meta.title, en.meta.title);
    assert_eq!(ru.usage.roll, en.usage.roll);
    assert_eq!(ru.usage.system, en.usage.system);
}
