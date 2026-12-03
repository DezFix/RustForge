use std::sync::Arc;

use rustforge_protocol::{
    Audience, CharacterStart, ChatBody, ClientMsg, MASTER_ID, MAX_NAME_LEN, NoteDraft, Portrait,
    RejectReason, ServerMsg, SheetRoll, TokenDraft,
};
use rustforge_storage::Store;
use tokio::sync::broadcast;

use super::{Outbound, Table};

fn table() -> (Arc<Table>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    (Table::open(store).unwrap(), dir)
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
        hp: None,
        conditions: Vec::new(),
        stat: None,
        vision: None,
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
        out.extend(o.for_viewer(viewer));
    }
    out
}

fn denied(msgs: &[ServerMsg]) -> bool {
    msgs.iter().any(|m| matches!(m, ServerMsg::Denied { .. }))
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
                x: 10.0,
                y: 10.0,
                title: "Тайна".into(),
                text: "Смотритель — вор".into(),
            },
        },
    );
    let events: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
    assert!(events.iter().all(|o| o.for_viewer(&anya).is_none()));
    assert!(events.iter().any(|o| o.for_viewer(MASTER_ID).is_some()));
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
        let t = Table::open(Store::open(dir.path()).unwrap()).unwrap();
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
    let t = Table::open(Store::open(dir.path()).unwrap()).unwrap();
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
        ClientMsg::CreateCharacter {
            id: Some(id.into()),
            start,
        },
    );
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
    let sheet = t.snapshot(&anya, None).characters[0].sheet.clone();
    for msg in [
        ClientMsg::UpdateCharacter {
            id: "h1".into(),
            sheet: Box::new(sheet),
        },
        ClientMsg::DeleteCharacter { id: "h1".into() },
        ClientMsg::ClaimCharacter { id: "h1".into() },
        ClientMsg::SheetRoll {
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
    t.act(&anya, ClientMsg::ReleaseCharacter { id: "h1".into() });
    t.act(&dima, ClientMsg::ClaimCharacter { id: "h1".into() });
    assert!(t.snapshot(&anya, None).characters.is_empty());
    assert_eq!(t.snapshot(&dima, None).characters[0].id, "h1");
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
            .into_iter()
            .find(|c| c.id == id)
            .unwrap()
            .sheet;
        sheet.portrait = Some(Portrait::Gallery { id: p.into() });
        t.act(
            who,
            ClientMsg::UpdateCharacter {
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
    t.act(&dima, ClientMsg::DeleteCharacter { id: "d".into() });
    set(&anya, "a", "elf-archer");
    assert_eq!(portrait("a"), gallery("elf-archer"));
}

#[test]
fn token_follows_hero_owner_and_sheet_rolls_use_server_numbers() {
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
        ClientMsg::AssignCharacter {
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
        ClientMsg::SheetRoll {
            id: "h".into(),
            roll: SheetRoll::Initiative,
            audience: Audience::Public,
        },
    );
    let init = t.snapshot(&anya, None).characters[0].derived.initiative;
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
    t.act(&anya, ClientMsg::FinishCharacter { id: "h".into() });
    t.act(
        &anya,
        ClientMsg::LevelUp {
            id: "h".into(),
            roll_hp: true,
        },
    );
    let before = t.snapshot(MASTER_ID, None).characters[0].clone();
    assert_eq!(before.sheet.level, 2);
    assert!(!before.draft);
    drop(t);
    let t = Table::open(Store::open(d.path()).unwrap()).unwrap();
    let after = t.snapshot(MASTER_ID, None).characters[0].clone();
    assert_eq!(after, before);

    // Удаление героя снимает привязку с токена.
    t.act(MASTER_ID, ClientMsg::DeleteCharacter { id: "h".into() });
    let tok = t.snapshot(MASTER_ID, None).content.tokens[0].clone();
    assert_eq!((tok.character, tok.owner), (None, None));
}

#[test]
fn export_import_round_trip() {
    let (t, _d) = table();
    let anya = t.join("Аня", "", "x").unwrap().player.id;
    new_hero(&t, &anya, "src", CharacterStart::Random);
    let src = t.snapshot(&anya, None).characters[0].clone();
    // Файл экспорта — это лист; импорт создаёт нового героя с тем же листом.
    let json = serde_json::to_string(&src.sheet).unwrap();
    let mut sheet: rustforge_protocol::Sheet = serde_json::from_str(&json).unwrap();
    // Портрет галереи уже занят оригиналом — у копии его не будет.
    t.act(
        &anya,
        ClientMsg::CreateCharacter {
            id: Some("copy".into()),
            start: CharacterStart::Import {
                sheet: Box::new(sheet.clone()),
            },
        },
    );
    let copy = t
        .snapshot(&anya, None)
        .characters
        .into_iter()
        .find(|c| c.id == "copy")
        .unwrap();
    assert_eq!(copy.owner.as_deref(), Some(anya.as_str()));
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
    assert!(msgs.iter().any(|m| matches!(m, ServerMsg::WikiCatalog { articles } if articles.iter().all(|a| a.id != "world/mill") && articles.len() > 500)));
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
        },
    );
    assert!(seen(&mut rx, &anya).iter().any(
        |m| matches!(m, ServerMsg::WikiShown { article } if article.meta.title == "Огненный шар")
    ));

    // Статьи мира переживают перезапуск; статьи SRD удалить нельзя.
    drop(t);
    let t = Table::open(Store::open(d.path()).unwrap()).unwrap();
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

// ---------------------------------------------------------------------------
// Бой
// ---------------------------------------------------------------------------

#[test]
fn combat_flow_hp_words_and_apply_damage() {
    use rustforge_protocol::combat::{ApplyMode, HpChange, RollEffect, TokenHp};
    let (t, _d) = table();
    let anya = t.join("Аня", "", "x").unwrap().player.id;
    let scene = active(&t);
    // Герой Ани и его токен; тролль и скрытый шаман мастера.
    new_hero(&t, &anya, "h", CharacterStart::Random);
    t.act(&anya, ClientMsg::FinishCharacter { id: "h".into() });
    let mut hero_tok = draft("Герой", None, false);
    hero_tok.character = Some("h".into());
    create(&t, &scene, hero_tok);
    let mut troll = draft("Тролль", None, false);
    troll.stat = Some("troll".into());
    troll.hp = Some(TokenHp {
        current: 94,
        max: 94,
        temp: 0,
    });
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
        },
    );
    assert!(denied(&seen(&mut rx, &anya)));

    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene.clone(),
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
    assert_eq!((tv.hp, tv.health.as_deref()), (None, Some("невредим")));
    assert!(view.iter().find(|x| x.id == hero).unwrap().hp.is_some());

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
        ClientMsg::ApplyRoll {
            entry,
            tokens: vec![troll.clone()],
            mode: ApplyMode::Full,
        },
    );
    let tv = t
        .snapshot(MASTER_ID, None)
        .content
        .tokens
        .into_iter()
        .find(|x| x.id == troll)
        .unwrap();
    assert_eq!(tv.hp.unwrap().current, 44);
    // Игроку прилетело слово, а точная запись урона — только мастеру.
    let msgs = seen(&mut rx, &anya);
    assert!(msgs.iter().any(|m| matches!(m, ServerMsg::TokenUpsert { token, .. } if token.id == troll && token.hp.is_none() && token.health.as_deref() == Some("тяжело ранен"))));
    assert!(!msgs.iter().any(|m| matches!(m, ServerMsg::Chat { entry } if matches!(&entry.body, ChatBody::Text { text } if text.contains("−50")))));

    // Половина урона по герою уходит в лист героя: временные хиты — первыми.
    t.act(
        &anya,
        ClientMsg::ChangeHp {
            id: hero.clone(),
            change: HpChange::SetTemp(5),
        },
    );
    let before = t.snapshot(&anya, None).characters[0].derived.hp;
    t.act(
        MASTER_ID,
        ClientMsg::ApplyRoll {
            entry,
            tokens: vec![hero.clone()],
            mode: ApplyMode::Half,
        },
    );
    let c = &t.snapshot(&anya, None).characters[0];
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
        tok.hp.unwrap().current,
        c.derived.hp,
        "токен героя показывает хиты листа"
    );

    // Состояние: игроку — только на своём токене.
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
