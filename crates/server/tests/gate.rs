//! Сквозная проверка: настоящий сервер, стол и WebSocket-клиенты.

use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use rustforge_protocol::{
    Audience, ChatBody, ClientMsg, MASTER_ID, RejectReason, ServerMsg, TokenDraft,
};
use rustforge_server::{ServerConfig, Table, start};
use rustforge_storage::Store;
use tokio_tungstenite::tungstenite::Message;

type Ws =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn connect(port: u16) -> Ws {
    let (ws, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/ws"))
        .await
        .unwrap();
    ws
}

async fn say(ws: &mut Ws, msg: ClientMsg) {
    let text = serde_json::to_string(&msg).unwrap();
    ws.send(Message::Text(text.into())).await.unwrap();
}

/// Следующее сообщение, кроме служебных ping.
async fn hear(ws: &mut Ws) -> ServerMsg {
    loop {
        let msg = tokio::time::timeout(Duration::from_secs(5), ws.next())
            .await
            .expect("сервер молчит")
            .unwrap()
            .unwrap();
        if let Message::Text(t) = msg {
            let m: ServerMsg = serde_json::from_str(&t).unwrap();
            if !matches!(m, ServerMsg::Ping { .. }) {
                return m;
            }
        }
    }
}

/// Ждать сообщение, подходящее под условие (остальные пропускаем).
async fn hear_until(ws: &mut Ws, f: impl Fn(&ServerMsg) -> bool) -> ServerMsg {
    loop {
        let m = hear(ws).await;
        if f(&m) {
            return m;
        }
    }
}

fn open_table(dir: &std::path::Path) -> Arc<Table> {
    {
        let t = Table::open(Store::open(dir).unwrap(), rustforge_systems::dev::dnd5e()).unwrap();
        t.act(
            MASTER_ID,
            ClientMsg::RenameWorld {
                name: "Тени Серого Предела".into(),
            },
        );
        t
    }
}

#[tokio::test]
async fn join_play_and_reconnect() {
    let dir = tempfile::tempdir().unwrap();
    let table = open_table(dir.path());
    let server = start(
        ServerConfig {
            port: 0,
            password: "лунный-камень".into(),
        },
        table.clone(),
    )
    .await
    .unwrap();
    let port = server.local_addr().port();

    // Неверный пароль — отказ.
    let mut bad = connect(port).await;
    say(
        &mut bad,
        ClientMsg::Join {
            name: "Аня".into(),
            password: "нет".into(),
        },
    )
    .await;
    assert_eq!(
        hear(&mut bad).await,
        ServerMsg::Rejected {
            reason: RejectReason::WrongPassword
        }
    );

    // Верный — приветствие и снимок стола.
    let mut ws = connect(port).await;
    say(
        &mut ws,
        ClientMsg::Join {
            name: "Аня".into(),
            password: "лунный-камень".into(),
        },
    )
    .await;
    let ServerMsg::Welcome {
        player,
        token,
        room,
    } = hear(&mut ws).await
    else {
        panic!("ожидали welcome");
    };
    assert_eq!(room.title, "Тени Серого Предела");
    let ServerMsg::Snapshot { table: view } = hear(&mut ws).await else {
        panic!("ожидали snapshot");
    };
    assert!(!view.me.is_master);
    let scene = view.content.scene.id.clone();
    assert_eq!(view.me.id, player.id);

    // Мастер ставит токен игрока и скрытого врага — игрок видит только свой.
    let draft = |name: &str, owner: Option<String>, hidden| TokenDraft {
        name: name.into(),
        col: 2,
        row: 2,
        size: 1,
        color: "#2f6a3e".into(),
        owner,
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
    };
    table.act(
        MASTER_ID,
        ClientMsg::CreateToken {
            scene_id: scene.clone(),
            id: None,
            token: draft("Шаман", None, true),
        },
    );
    table.act(
        MASTER_ID,
        ClientMsg::CreateToken {
            scene_id: scene.clone(),
            id: None,
            token: draft("Арвен", Some(player.id.clone()), false),
        },
    );
    let ServerMsg::TokenUpsert { token: mine, .. } =
        hear_until(&mut ws, |m| matches!(m, ServerMsg::TokenUpsert { .. })).await
    else {
        unreachable!()
    };
    assert_eq!(mine.name, "Арвен");

    // Двигает свой токен — сервер подтверждает.
    say(
        &mut ws,
        ClientMsg::MoveToken {
            id: mine.id.clone(),
            col: 4,
            row: 3,
        },
    )
    .await;
    let ServerMsg::TokenWalk {
        token: moved, path, ..
    } = hear_until(&mut ws, |m| matches!(m, ServerMsg::TokenWalk { .. })).await
    else {
        unreachable!()
    };
    assert_eq!((moved.col, moved.row), (4, 3));
    assert_eq!(path.first(), Some(&[2, 2]));
    assert_eq!(path.last(), Some(&[4, 3]));

    // Бросок кубов — считает сервер.
    say(
        &mut ws,
        ClientMsg::Roll {
            formula: "2d20kh1+5".into(),
            label: None,
            audience: Audience::Public,
            effect: None,
        },
    )
    .await;
    let ServerMsg::Chat { entry } =
        hear_until(&mut ws, |m| matches!(m, ServerMsg::Chat { .. })).await
    else {
        unreachable!()
    };
    let ChatBody::Roll { roll, .. } = entry.body else {
        panic!("ожидали бросок")
    };
    assert!((6..=25).contains(&roll.total));

    // Перезагрузка вкладки — тот же игрок по токену.
    ws.close(None).await.unwrap();
    let mut ws = connect(port).await;
    say(
        &mut ws,
        ClientMsg::Resume {
            token: token.clone(),
        },
    )
    .await;
    let ServerMsg::Welcome { player: again, .. } = hear(&mut ws).await else {
        panic!("ожидали welcome");
    };
    assert_eq!(again.id, player.id);
    let ServerMsg::Snapshot { table: view } = hear(&mut ws).await else {
        panic!("ожидали snapshot");
    };
    assert_eq!(
        view.content.tokens.len(),
        1,
        "скрытый токен не должен прийти игроку"
    );

    // Мастер закрыл врата — соединение закрыто.
    server.stop().await;
    let closed = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match ws.next().await {
                None | Some(Err(_)) | Some(Ok(Message::Close(_))) => break,
                _ => {}
            }
        }
    })
    .await;
    assert!(closed.is_ok(), "соединение не закрылось при остановке");

    // Перезапуск приложения: тот же мир, игрок входит по старому токену.
    drop(table);
    let table = open_table(dir.path());
    let server = start(
        ServerConfig {
            port: 0,
            ..Default::default()
        },
        table,
    )
    .await
    .unwrap();
    let mut ws = connect(server.local_addr().port()).await;
    say(&mut ws, ClientMsg::Resume { token }).await;
    assert!(matches!(hear(&mut ws).await, ServerMsg::Welcome { .. }));
    let ServerMsg::Snapshot { table: view } = hear(&mut ws).await else {
        panic!("ожидали snapshot");
    };
    assert_eq!(
        (view.content.tokens[0].col, view.content.tokens[0].row),
        (4, 3)
    );
    assert_eq!(view.chat.len(), 1);
    server.stop().await;
}

#[tokio::test]
async fn serves_player_page() {
    let dir = tempfile::tempdir().unwrap();
    let server = start(
        ServerConfig {
            port: 0,
            ..Default::default()
        },
        open_table(dir.path()),
    )
    .await
    .unwrap();
    let port = server.local_addr().port();
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let get = |path: &'static str| async move {
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        s.write_all(
            format!("GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").as_bytes(),
        )
        .await
        .unwrap();
        let mut buf = Vec::new();
        s.read_to_end(&mut buf).await.unwrap();
        String::from_utf8_lossy(&buf).into_owned()
    };
    let page = get("/join").await;
    // Если web/dist собран — отдаём страницу, иначе — понятное сообщение.
    assert!(
        page.starts_with("HTTP/1.1 200") || page.contains("npm run build"),
        "{page}"
    );
    assert!(
        get("/media/..%2Fworld.sqlite")
            .await
            .starts_with("HTTP/1.1 404")
    );
    server.stop().await;
}
