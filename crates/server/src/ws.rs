//! WebSocket-соединение игрока.

use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::HeaderMap;
use axum::http::header::USER_AGENT;
use axum::response::Response;
use futures_util::{SinkExt, StreamExt};
use rustforge_protocol::{ClientMsg, RejectReason, ServerMsg};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::watch;

use crate::table::Table;

/// Сколько ждём первое сообщение (`join`/`resume`).
const HELLO_TIMEOUT: Duration = Duration::from_secs(10);
/// Как часто проверяем связь.
const PING_EVERY: Duration = Duration::from_secs(5);
/// Без ответа на ping дольше этого — считаем соединение мёртвым.
const DEAD_AFTER: Duration = Duration::from_secs(16);
/// Сообщения игрока маленькие; большие — признак ошибки или злого умысла.
const MAX_MESSAGE: usize = 64 * 1024;

pub fn upgrade(
    ws: WebSocketUpgrade,
    table: Arc<Table>,
    closing: watch::Receiver<bool>,
    headers: HeaderMap,
) -> Response {
    let ua = headers
        .get(USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let client = describe_client(ua);
    ws.max_message_size(MAX_MESSAGE)
        .on_upgrade(move |socket| handle(socket, table, closing, client))
}

async fn handle(
    mut socket: WebSocket,
    table: Arc<Table>,
    mut closing: watch::Receiver<bool>,
    client: String,
) {
    // Подписываемся до входа, чтобы не пропустить события между снимком и циклом.
    let mut events = table.subscribe();
    let hello = tokio::time::timeout(HELLO_TIMEOUT, next_msg(&mut socket)).await;
    let admitted = match hello {
        Ok(Some(ClientMsg::Join { name, password })) => table.join(&name, &password, &client),
        Ok(Some(ClientMsg::Resume { token })) => table.resume(&token, &client),
        _ => Err(RejectReason::Protocol),
    };
    let admitted = match admitted {
        Ok(a) => a,
        Err(reason) => {
            let _ = send(&mut socket, &ServerMsg::Rejected { reason }).await;
            let _ = socket.close().await;
            return;
        }
    };
    let id = admitted.player.id.clone();
    let conn = admitted.conn;
    tracing::info!("за стол сел {} ({client})", admitted.player.name);

    let welcome = ServerMsg::Welcome {
        player: admitted.player,
        token: admitted.token,
        room: table.room_info(),
    };
    let snapshot = ServerMsg::Snapshot {
        table: Box::new(table.snapshot(&id, None)),
    };
    if send(&mut socket, &welcome).await.is_err() || send(&mut socket, &snapshot).await.is_err() {
        table.leave(&id, conn);
        return;
    }

    let (mut tx, mut rx) = socket.split();
    let mut ping = tokio::time::interval(PING_EVERY);
    let mut nonce: u32 = 0;
    let mut sent_at: Option<Instant> = None;
    let mut last_seen = Instant::now();

    loop {
        tokio::select! {
            _ = ping.tick() => {
                if !table.is_current(&id, conn) || last_seen.elapsed() > DEAD_AFTER {
                    break;
                }
                nonce = nonce.wrapping_add(1);
                sent_at = Some(Instant::now());
                if tx.send(text(&ServerMsg::Ping { nonce })).await.is_err() {
                    break;
                }
            }
            ev = events.recv() => {
                let out = match ev {
                    Ok(ev) => table.view(&ev, &id),
                    // Отстали — проще прислать состояние целиком.
                    Err(RecvError::Lagged(_)) => Some(ServerMsg::Snapshot { table: Box::new(table.snapshot(&id, None)) }),
                    Err(RecvError::Closed) => break,
                };
                if let Some(msg) = out
                    && tx.send(text(&msg)).await.is_err()
                {
                    break;
                }
            }
            msg = rx.next() => match msg {
                Some(Ok(Message::Text(raw))) => {
                    last_seen = Instant::now();
                    match serde_json::from_str::<ClientMsg>(&raw) {
                        Ok(ClientMsg::Pong { nonce: n }) => {
                            if n == nonce && let Some(t) = sent_at.take() {
                                let ms = u32::try_from(t.elapsed().as_millis()).unwrap_or(u32::MAX);
                                table.set_ping(&id, conn, ms);
                            }
                        }
                        Ok(msg) => table.act(&id, msg),
                        Err(e) => tracing::debug!("непонятное сообщение от {id}: {e}"),
                    }
                }
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                Some(Ok(_)) => last_seen = Instant::now(),
            },
            _ = closing.changed() => {
                let _ = tx.send(Message::Close(None)).await;
                break;
            }
        }
    }
    table.leave(&id, conn);
    tracing::info!("игрок {id} вышел");
}

fn text(msg: &ServerMsg) -> Message {
    Message::Text(encode(msg).into())
}

async fn next_msg(socket: &mut WebSocket) -> Option<ClientMsg> {
    while let Some(Ok(msg)) = socket.recv().await {
        match msg {
            Message::Text(text) => return serde_json::from_str(&text).ok(),
            Message::Close(_) => return None,
            _ => {}
        }
    }
    None
}

async fn send(socket: &mut WebSocket, msg: &ServerMsg) -> Result<(), axum::Error> {
    socket.send(Message::Text(encode(msg).into())).await
}

fn encode(msg: &ServerMsg) -> String {
    serde_json::to_string(msg).expect("ServerMsg всегда сериализуется")
}

/// «Chrome · Windows», «Safari · iPad» — для списка игроков у мастера.
pub fn describe_client(ua: &str) -> String {
    let browser = if ua.contains("Edg/") {
        "Edge"
    } else if ua.contains("OPR/") {
        "Opera"
    } else if ua.contains("Firefox/") || ua.contains("FxiOS") {
        "Firefox"
    } else if ua.contains("Chrome/") || ua.contains("CriOS") {
        "Chrome"
    } else if ua.contains("Safari/") {
        "Safari"
    } else {
        "Браузер"
    };
    let device = if ua.contains("iPad") {
        "iPad"
    } else if ua.contains("iPhone") {
        "iPhone"
    } else if ua.contains("Android") {
        "Android"
    } else if ua.contains("Windows") {
        "Windows"
    } else if ua.contains("Mac OS X") {
        "macOS"
    } else if ua.contains("Linux") {
        "Linux"
    } else {
        ""
    };
    if device.is_empty() {
        browser.to_owned()
    } else {
        format!("{browser} · {device}")
    }
}

#[cfg(test)]
mod tests {
    use super::describe_client;

    #[test]
    fn describes_common_browsers() {
        let chrome = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36";
        assert_eq!(describe_client(chrome), "Chrome · Windows");
        let ipad = "Mozilla/5.0 (iPad; CPU OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1";
        assert_eq!(describe_client(ipad), "Safari · iPad");
        assert_eq!(describe_client(""), "Браузер");
    }
}
