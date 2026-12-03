//! Приложение мастера: окно (Tauri) + миры + стол + локальный сервер «Врата».

mod gate;
mod table;
mod worlds;

use tauri::Manager;

pub fn run() {
    tracing_subscriber::fmt().init();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let worlds = worlds::Worlds::init(app.handle())?;
            app.manage(worlds);
            app.manage(gate::Gate::default());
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
            table::media,
            worlds::worlds_list,
            worlds::world_create,
            worlds::world_open,
            worlds::world_delete,
            worlds::world_export,
            worlds::world_import,
        ])
        .run(tauri::generate_context!())
        .expect("не удалось запустить приложение");
}
