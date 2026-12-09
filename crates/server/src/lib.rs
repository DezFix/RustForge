//! Локальный игровой сервер мастера («Врата») и стол.
//!
//! [`Table`] — состояние игры; живёт всё время работы приложения.
//! [`start`] открывает врата: HTTP отдаёт веб-интерфейс игрока и картинки карты (`/media/<имя>`),
//! `/ws` — протокол из `rustforge-protocol`.

#[cfg(feature = "dev-master")]
mod dev;
mod table;
mod web;
mod ws;

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;

use axum::Router;
use axum::extract::ws::WebSocketUpgrade;
use axum::routing::get;
use tokio::net::TcpListener;
use tokio::sync::{oneshot, watch};
use tokio::task::JoinHandle;

pub use table::{
    Admitted, CORE, CORE_SETTINGS, MASTER_COLOR, MASTER_NAME, MAX_FAILURES, META_PICTURE, Outbound,
    SYSTEM, Table, Visibility, view_entry,
};

pub use rustforge_systems::Registry;

/// Открыть мир в его игровой системе. Мир с неустановленной или
/// несовместимой системой открывается только для чтения.
pub fn open_world(
    store: rustforge_storage::Store,
    registry: &Registry,
) -> anyhow::Result<Arc<Table>> {
    let opened = registry.open(&store)?;
    if let Some(reason) = &opened.read_only {
        tracing::warn!("{reason}");
    }
    Table::open_with(store, opened.system, opened.read_only)
}

/// Порт по умолчанию.
pub const DEFAULT_PORT: u16 = 7777;

/// Настройки открытия врат.
#[derive(Debug, Clone)]
pub struct ServerConfig {
    /// 0 — выбрать свободный порт (удобно для тестов).
    pub port: u16,
    /// Пустая строка — без пароля.
    pub password: String,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            port: DEFAULT_PORT,
            password: String::new(),
        }
    }
}

#[derive(Clone)]
struct AppState {
    table: Arc<Table>,
    closing: watch::Receiver<bool>,
}

/// Открытые врата. Закрыть — [`ServerHandle::stop`].
pub struct ServerHandle {
    addr: SocketAddr,
    closing: watch::Sender<bool>,
    shutdown: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

impl ServerHandle {
    /// Фактический адрес (полезно при `port: 0`).
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    /// Закрыть врата и все соединения игроков.
    pub async fn stop(self) {
        self.closing.send_replace(true);
        let _ = self.shutdown.send(());
        let _ = self.task.await;
    }
}

/// Открыть врата на `0.0.0.0:<port>` для стола `table`.
pub async fn start(config: ServerConfig, table: Arc<Table>) -> std::io::Result<ServerHandle> {
    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, config.port)).await?;
    let addr = listener.local_addr()?;
    table.set_password(&config.password);
    let (closing, closing_rx) = watch::channel(false);
    let state = AppState {
        table,
        closing: closing_rx,
    };

    let app = Router::new()
        .route("/ws", get(ws_route))
        .route("/room", get(room_route))
        .route("/media/{name}", get(web::media))
        .route("/plugins/{id}/{*path}", get(plugin_route))
        .route("/upload", axum::routing::post(web::upload_portrait));
    #[cfg(feature = "dev-master")]
    let app = app
        .route("/dev/master", get(dev::master_ws))
        .route("/dev/upload", axum::routing::post(dev::upload))
        .route("/dev/uvtt", axum::routing::post(dev::import_uvtt))
        .route(
            "/dev/sound",
            axum::routing::post(dev::upload_sound)
                .layer(axum::extract::DefaultBodyLimit::max(12 * 1024 * 1024)),
        )
        .route("/dev/sound/{name}", get(dev::sound));
    let app = app.fallback(web::serve).with_state(state);

    let (shutdown, rx) = oneshot::channel::<()>();
    let task = tokio::spawn(async move {
        let server = axum::serve(listener, app).with_graceful_shutdown(async {
            let _ = rx.await;
        });
        if let Err(e) = server.await {
            tracing::error!("сервер остановился с ошибкой: {e}");
        }
    });
    tracing::info!("врата открыты на {addr}");
    Ok(ServerHandle {
        addr,
        closing,
        shutdown,
        task,
    })
}

/// Название мира, система и сцена для экрана входа (до того, как игрок назовётся).
async fn room_route(
    axum::extract::State(state): axum::extract::State<AppState>,
) -> axum::Json<rustforge_protocol::RoomInfo> {
    axum::Json(state.table.room_info())
}

/// Клиентский файл включённого плагина: скрипт для изолированного iframe
/// или его ресурс. Файлы плагинов не секретны, но выключенные не отдаются.
async fn plugin_route(
    axum::extract::State(state): axum::extract::State<AppState>,
    axum::extract::Path((id, path)): axum::extract::Path<(String, String)>,
) -> axum::response::Response {
    use axum::http::{StatusCode, header};
    use axum::response::IntoResponse;
    match state.table.plugin_file(&id, &path) {
        Some(bytes) => {
            let kind = match path.rsplit('.').next() {
                Some("js") => "text/javascript; charset=utf-8",
                Some("json") => "application/json",
                Some("png") => "image/png",
                Some("webp") => "image/webp",
                Some("svg") => "image/svg+xml",
                Some("ogg") => "audio/ogg",
                Some("mp3") => "audio/mpeg",
                _ => "application/octet-stream",
            };
            (
                [
                    (header::CONTENT_TYPE, kind),
                    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
                ],
                bytes,
            )
                .into_response()
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn ws_route(
    ws: WebSocketUpgrade,
    axum::extract::State(state): axum::extract::State<AppState>,
    headers: axum::http::HeaderMap,
) -> axum::response::Response {
    ws::upgrade(ws, state.table, state.closing, headers)
}
