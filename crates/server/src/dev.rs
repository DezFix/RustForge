//! Только для разработки (feature `dev-master`): «мастер в браузере».
//!
//! Окно мастера общается со столом через Tauri; чтобы отлаживать его в обычном
//! браузере, здесь есть тот же канал поверх WebSocket и загрузка картинок по HTTP.
//! В релизную сборку приложения не входит.

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use futures_util::{SinkExt, StreamExt};
use rustforge_protocol::{ClientMsg, MASTER_ID, MapImage};
use serde::Deserialize;
use serde_json::json;

use crate::AppState;
use crate::table::Table;

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase")]
enum DevCmd {
    Snapshot {
        id: u32,
        #[serde(rename = "sceneId")]
        scene_id: Option<String>,
    },
    Send {
        msg: Box<ClientMsg>,
    },
}

pub async fn master_ws(ws: WebSocketUpgrade, State(state): State<AppState>) -> Response {
    ws.on_upgrade(move |socket| run(socket, state.table))
}

async fn run(socket: WebSocket, table: Arc<Table>) {
    let (mut tx, mut rx) = socket.split();
    let mut events = table.subscribe();
    let mut online = table.online();
    let text = |v: serde_json::Value| Message::Text(v.to_string().into());
    let _ = tx
        .send(text(
            json!({ "event": "gate://players", "payload": *online.borrow() }),
        ))
        .await;
    loop {
        tokio::select! {
            ev = events.recv() => match ev {
                Ok(ev) => if let Some(msg) = ev.for_master()
                    && tx.send(text(json!({ "event": "table://msg", "payload": msg }))).await.is_err() {
                    break;
                },
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                    let _ = tx.send(text(json!({ "event": "table://msg", "payload": { "type": "resync" } }))).await;
                }
                Err(_) => break,
            },
            changed = online.changed() => {
                if changed.is_err() { break; }
                let list = online.borrow_and_update().clone();
                let _ = tx.send(text(json!({ "event": "gate://players", "payload": list }))).await;
            }
            msg = rx.next() => match msg {
                Some(Ok(Message::Text(raw))) => match serde_json::from_str::<DevCmd>(&raw) {
                    Ok(DevCmd::Snapshot { id, scene_id }) => {
                        let view = table.snapshot(MASTER_ID, scene_id.as_deref());
                        let _ = tx.send(text(json!({ "id": id, "result": view }))).await;
                    }
                    Ok(DevCmd::Send { msg }) => table.act(MASTER_ID, *msg),
                    Err(e) => tracing::warn!("dev-master: непонятная команда: {e}"),
                },
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                _ => {}
            },
        }
    }
}

#[derive(Deserialize)]
pub struct UploadQuery {
    scene: Option<String>,
}

pub async fn upload(
    State(state): State<AppState>,
    Query(q): Query<UploadQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let ext = headers
        .get("x-ext")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("png")
        .to_ascii_lowercase();
    let result = (|| -> Result<MapImage, String> {
        let size = imagesize::blob_size(&body).map_err(|_| "Не удалось прочитать картинку.")?;
        let asset = state
            .table
            .put_asset(&body, &ext)
            .map_err(|e| e.to_string())?;
        let image = MapImage {
            asset,
            width: size.width as u32,
            height: size.height as u32,
            still: None,
        };
        if let Some(scene) = &q.scene {
            state.table.set_map(scene, image.clone())?;
        }
        Ok(image)
    })();
    match result {
        Ok(img) => axum::Json(img).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, e).into_response(),
    }
}

pub async fn import_uvtt(
    State(state): State<AppState>,
    Query(q): Query<UploadQuery>,
    body: Bytes,
) -> Response {
    let scene = q.scene.unwrap_or_default();
    match state.table.import_uvtt(&scene, &body) {
        Ok(done) => axum::Json(done.summary()).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, e).into_response(),
    }
}

pub async fn upload_video(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let still = headers
        .get("x-still")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    match state.table.put_video(&body, still) {
        Ok(image) => axum::Json(image).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, e).into_response(),
    }
}

pub async fn upload_sound(State(state): State<AppState>, body: Bytes) -> Response {
    match state.table.put_sound(&body) {
        Ok(asset) => axum::Json(asset).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

pub async fn sound(
    State(state): State<AppState>,
    axum::extract::Path(name): axum::extract::Path<String>,
) -> Response {
    let path = rustforge_storage::is_sound_asset(&name)
        .then(|| state.table.asset_path(&name))
        .flatten();
    crate::web::sound_response(path).await
}
