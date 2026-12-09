//! Приложение мастера: окно (Tauri) + миры + стол + локальный сервер «Врата».

mod gate;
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
            table::media,
            worlds::worlds_list,
            worlds::world_create,
            worlds::world_open,
            worlds::world_delete,
            worlds::world_export,
            worlds::world_import,
            worlds::world_picture,
            worlds::systems_list,
            worlds::system_install,
            worlds::system_remove,
            worlds::modules_list,
            worlds::module_install,
            worlds::module_remove,
            worlds::plugin_file,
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
