//! Обновление приложения мастера: проверка новой версии на GitHub Releases
//! (подписанный `latest.json`), копия всех миров и установка одной кнопкой.

use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_updater::UpdaterExt;

use crate::worlds::Worlds;

/// Что показать мастеру о новой версии.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub current: String,
    pub notes: Option<String>,
}

async fn find(app: &AppHandle) -> Result<Option<tauri_plugin_updater::Update>, String> {
    app.updater()
        .map_err(|e| format!("Обновления недоступны: {e}"))?
        .check()
        .await
        .map_err(|e| format!("Не удалось проверить обновления: {e}"))
}

/// Есть ли новая версия. Без сети или без релизов — просто `None`.
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Option<UpdateInfo> {
    match find(&app).await {
        Ok(update) => update.map(|u| UpdateInfo {
            version: u.version.clone(),
            current: u.current_version.clone(),
            notes: u.body.clone().filter(|n| !n.trim().is_empty()),
        }),
        Err(e) => {
            tracing::warn!("{e}");
            None
        }
    }
}

/// Сохранить копию всех миров, скачать и поставить новую версию.
/// Установщик закрывает приложение сам; если нет — перезапускаем.
#[tauri::command]
pub async fn update_install(app: AppHandle, worlds: State<'_, Worlds>) -> Result<(), String> {
    let update = find(&app).await?.ok_or("Новой версии нет.")?;
    let dir = worlds.backup_all(&update.version).await?;
    tracing::info!("миры сохранены перед обновлением: {}", dir.display());
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| format!("Не удалось обновить: {e}. Копия миров: {}", dir.display()))?;
    app.restart();
}
