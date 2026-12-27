//! Приложение мастера: окно (Tauri) + миры + стол + локальный сервер «Врата».

mod gate;
mod moving;
mod sharing;
mod table;
mod updates;
mod worlds;

use tauri::Manager;

pub fn run() {
    tracing_subscriber::fmt().init();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let worlds = worlds::Worlds::init(app.handle())?;
            app.manage(worlds);
            app.manage(gate::Gate::default());
            app.manage(sharing::Sharing::default());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            gate::gate_status,
            gate::gate_open,
            gate::gate_close,
            gate::qr_svg,
            table::table_snapshot,
            table::table_send,
            table::upload_image,
            table::import_uvtt,
            table::upload_sound,
            table::upload_video,
            table::media,
            worlds::worlds_list,
            worlds::storage_info,
            worlds::storage_open,
            worlds::storage_move,
            worlds::storage_move_default,
            worlds::storage_keep,
            worlds::storage_usage,
            worlds::storage_target,
            worlds::world_backups,
            worlds::world_restore,
            worlds::world_from_backup,
            worlds::world_drop_blank,
            worlds::example_ready,
            worlds::world_example,
            worlds::prefs_get,
            worlds::prefs_set,
            worlds::world_create,
            worlds::world_open,
            worlds::world_delete,
            worlds::world_export,
            worlds::world_import,
            worlds::world_picture,
            worlds::systems_list,
            worlds::system_install,
            worlds::system_remove,
            sharing::share_start,
            sharing::share_stop,
            sharing::share_discover,
            sharing::share_import,
            updates::update_check,
            updates::update_install,
        ])
        .run(tauri::generate_context!())
        .expect("не удалось запустить приложение");
}
