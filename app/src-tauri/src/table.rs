//! Стол в окне мастера: тот же протокол, что у игроков, но по каналу Tauri.
//!
//! Окно шлёт намерения командой `table_send`, а события получает из
//! `table://msg` — уже отфильтрованные для мастера (см. `worlds.rs`).

use rustforge_protocol::{ClientMsg, MASTER_ID, MapImage, TableView};
use tauri::State;
use tauri::ipc::{InvokeBody, Request, Response};

use crate::worlds::Worlds;

/// Предел размера картинки.
const MAX_IMAGE_BYTES: usize = 40 * 1024 * 1024;
/// Картинка в Universal VTT лежит в base64 — файл на треть больше картинки.
const MAX_UVTT_BYTES: usize = 60 * 1024 * 1024;

/// Снимок стола: сцена `scene_id` (или активная).
#[tauri::command]
pub fn table_snapshot(worlds: State<'_, Worlds>, scene_id: Option<String>) -> TableView {
    worlds.current().snapshot(MASTER_ID, scene_id.as_deref())
}

#[tauri::command]
pub fn table_send(worlds: State<'_, Worlds>, msg: ClientMsg) {
    worlds.current().act(MASTER_ID, msg);
}

/// Загрузить картинку в мир. Тело — сырые байты, расширение — в заголовке `x-ext`.
/// Если указан заголовок `x-scene` — картинка становится картой этой сцены.
#[tauri::command]
pub fn upload_image(worlds: State<'_, Worlds>, request: Request<'_>) -> Result<MapImage, String> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("Ожидались байты картинки.".into());
    };
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err("Картинка больше 40 МБ.".into());
    }
    let header = |name: &str| {
        request
            .headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
    };
    let ext = header("x-ext")
        .unwrap_or_else(|| "png".into())
        .to_ascii_lowercase();
    let size =
        imagesize::blob_size(bytes).map_err(|_| "Не удалось прочитать картинку.".to_owned())?;
    let table = worlds.current();
    let asset = table
        .put_asset(bytes, &ext)
        .map_err(|e| format!("Не удалось сохранить картинку: {e}"))?;
    let image = MapImage {
        asset,
        width: size.width as u32,
        height: size.height as u32,
        still: None,
    };
    if let Some(scene) = header("x-scene") {
        table.set_map(&scene, image.clone())?;
    }
    Ok(image)
}

/// Импорт карты Universal VTT (`.dd2vtt`, `.uvtt`) на сцену из заголовка `x-scene`.
/// Возвращает строку для мастера: сколько стен, дверей и света пришло.
#[tauri::command]
pub fn import_uvtt(worlds: State<'_, Worlds>, request: Request<'_>) -> Result<String, String> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("Ожидались байты файла карты.".into());
    };
    if bytes.len() > MAX_UVTT_BYTES {
        return Err("Файл карты больше 60 МБ.".into());
    }
    let scene = request
        .headers()
        .get("x-scene")
        .and_then(|v| v.to_str().ok())
        .ok_or("Не указана сцена.")?;
    let done = worlds.current().import_uvtt(scene, bytes)?;
    Ok(done.summary())
}

/// Видео анимированной карты; его кадр окно мастера уже загрузило картинкой
/// и назвало в заголовке `x-still`.
#[tauri::command]
pub fn upload_video(worlds: State<'_, Worlds>, request: Request<'_>) -> Result<MapImage, String> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("Ожидались байты видео.".into());
    };
    let still = request
        .headers()
        .get("x-still")
        .and_then(|v| v.to_str().ok())
        .ok_or("Не указан кадр видео.")?;
    worlds.current().put_video(bytes, still)
}

#[tauri::command]
pub fn upload_sound(worlds: State<'_, Worlds>, request: Request<'_>) -> Result<String, String> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("Ожидались байты звука.".into());
    };
    worlds.current().put_sound(bytes).map_err(|e| e.to_string())
}

/// Байты ассета мира (окно мастера не ходит за ними по HTTP).
#[tauri::command]
pub fn media(worlds: State<'_, Worlds>, name: String) -> Result<Response, String> {
    let table = worlds.current();
    // Карта под туманом: мастер смотрит глазами героя.
    if let Some(bytes) = table.fog_map(&name) {
        return Ok(Response::new(bytes));
    }
    let path = table.asset_path(&name).ok_or("Файл не найден.")?;
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    Ok(Response::new(bytes))
}
