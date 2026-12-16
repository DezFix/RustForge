//! Встроенный веб-интерфейс (`web/dist`), вшитый в бинарник.

use axum::http::{StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "../../web/dist"]
#[allow_missing = true]
struct Assets;

pub async fn serve(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if let Some(resp) = file(path) {
        return resp;
    }
    // Маршруты SPA (/join, /play…) — отдаём index.html; несуществующие файлы — 404.
    if !path.contains('.')
        && let Some(resp) = file("index.html")
    {
        return resp;
    }
    if Assets::get("index.html").is_none() {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "Веб-интерфейс не собран: выполните `npm run build` в папке web/.",
        )
            .into_response();
    }
    StatusCode::NOT_FOUND.into_response()
}

fn file(path: &str) -> Option<Response> {
    let path = if path.is_empty() { "index.html" } else { path };
    let asset = Assets::get(path)?;
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    // Файлы из assets/ содержат хэш в имени — их можно кэшировать навсегда.
    let cache = if path.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    Some(
        (
            [
                (header::CONTENT_TYPE, mime.as_ref().to_owned()),
                (header::CACHE_CONTROL, cache.to_owned()),
            ],
            asset.data.into_owned(),
        )
            .into_response(),
    )
}

/// Картинки мира (карты): `/media/<хэш>.<расширение>`.
pub async fn media(
    axum::extract::State(state): axum::extract::State<crate::AppState>,
    axum::extract::Path(name): axum::extract::Path<String>,
    headers: axum::http::HeaderMap,
) -> Response {
    if rustforge_storage::is_sound_asset(&name) {
        let session = headers
            .get("x-session")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default();
        return sound_response(state.table.sound_asset_for(session, &name)).await;
    }
    // Карта под туманом: закрытое игрокам не уходит даже картинкой.
    if name.starts_with(crate::table::FOG_MAP_PREFIX) {
        let table = state.table.clone();
        let bytes = tokio::task::spawn_blocking(move || table.fog_map(&name))
            .await
            .ok()
            .flatten();
        return match bytes {
            Some(bytes) => (
                [
                    (header::CONTENT_TYPE, "image/jpeg".to_owned()),
                    (
                        header::CACHE_CONTROL,
                        "public, max-age=31536000, immutable".to_owned(),
                    ),
                ],
                bytes,
            )
                .into_response(),
            None => StatusCode::NOT_FOUND.into_response(),
        };
    }
    let Some(path) = state.table.asset_path(&name) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if rustforge_storage::is_video_asset(&name) {
        let range = headers.get(header::RANGE).and_then(|v| v.to_str().ok());
        return video_response(&path, range).await;
    }
    match tokio::fs::read(&path).await {
        Ok(bytes) => {
            let mime = mime_guess::from_path(&path).first_or_octet_stream();
            (
                [
                    (header::CONTENT_TYPE, mime.as_ref().to_owned()),
                    // Имя — хэш содержимого: файл по этому адресу никогда не меняется.
                    (
                        header::CACHE_CONTROL,
                        "public, max-age=31536000, immutable".to_owned(),
                    ),
                ],
                bytes,
            )
                .into_response()
        }
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Сколько видео отдаётся за один запрос: браузер просит дальше сам.
const VIDEO_CHUNK: u64 = 4 * 1024 * 1024;

/// Видео отдаётся кусками (`Range`): без этого его нельзя крутить по кругу.
async fn video_response(path: &std::path::Path, range: Option<&str>) -> Response {
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    let Ok(mut file) = tokio::fs::File::open(path).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(total) = file.metadata().await.map(|m| m.len()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let asked = range
        .and_then(|r| r.strip_prefix("bytes="))
        .and_then(|r| r.split_once('-'))
        .and_then(|(from, to)| Some((from.parse::<u64>().ok()?, to.parse::<u64>().ok())));
    let (from, to) = match asked {
        Some((from, to)) => (
            from,
            to.unwrap_or(u64::MAX)
                .min(from.saturating_add(VIDEO_CHUNK - 1))
                .min(total.saturating_sub(1)),
        ),
        None => (0, total.saturating_sub(1)),
    };
    if from > to || from >= total {
        return (
            StatusCode::RANGE_NOT_SATISFIABLE,
            [(header::CONTENT_RANGE, format!("bytes */{total}"))],
        )
            .into_response();
    }
    let mut bytes = Vec::new();
    let read = async {
        file.seek(std::io::SeekFrom::Start(from)).await?;
        file.take(to - from + 1).read_to_end(&mut bytes).await
    };
    if read.await.is_err() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    let mut response = (
        [
            (header::CONTENT_TYPE, mime.to_string()),
            (header::ACCEPT_RANGES, "bytes".to_owned()),
            (
                header::CACHE_CONTROL,
                "public, max-age=31536000, immutable".to_owned(),
            ),
        ],
        bytes,
    )
        .into_response();
    if asked.is_some() {
        *response.status_mut() = StatusCode::PARTIAL_CONTENT;
        if let Ok(v) = format!("bytes {from}-{to}/{total}").parse() {
            response.headers_mut().insert(header::CONTENT_RANGE, v);
        }
    }
    response
}

pub(crate) async fn sound_response(path: Option<std::path::PathBuf>) -> Response {
    let Some(path) = path else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match tokio::fs::read(&path).await {
        Ok(bytes) => (
            [
                (
                    header::CONTENT_TYPE,
                    mime_guess::from_path(&path)
                        .first_or_octet_stream()
                        .to_string(),
                ),
                (header::CACHE_CONTROL, "private, no-store".to_owned()),
            ],
            bytes,
        )
            .into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Сколько может весить загруженный портрет (клиент присылает уже обрезанный круг).
const MAX_PORTRAIT_BYTES: usize = 2 * 1024 * 1024;

/// Формат картинки по первым байтам: игрок может прислать что угодно.
fn image_ext(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

/// Загрузка своего портрета игроком: `POST /upload`, токен сессии в `x-session`.
/// Ответ — имя ассета (JSON-строка).
pub async fn upload_portrait(
    axum::extract::State(state): axum::extract::State<crate::AppState>,
    headers: axum::http::HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let token = headers
        .get("x-session")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    if state.table.player_by_token(token).is_none() {
        return (StatusCode::UNAUTHORIZED, "Нужно войти в игру.").into_response();
    }
    if body.len() > MAX_PORTRAIT_BYTES {
        return (StatusCode::PAYLOAD_TOO_LARGE, "Картинка больше 2 МБ.").into_response();
    }
    let Some(ext) = image_ext(&body) else {
        return (
            StatusCode::BAD_REQUEST,
            "Нужна картинка PNG, JPEG или WebP.",
        )
            .into_response();
    };
    match state.table.put_asset(&body, ext) {
        Ok(asset) => axum::Json(asset).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}
