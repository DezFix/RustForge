//! Отладочный запуск «Врат» без окна мастера:
//! `cargo run -p rustforge-server --example gate -- [пароль] [порт] [папка мира]`.
//!
//! Мастер в этом режиме — консоль:
//! - печатает всё, что видит мастер;
//! - читает со stdin строки-команды от имени мастера:
//!   JSON-намерение (`{"type":"createToken",...}`) или `map <путь к картинке>`.

use std::io::BufRead;

use rustforge_protocol::{ClientMsg, MASTER_ID, MapImage};
use rustforge_server::{DEFAULT_PORT, Registry, ServerConfig, Table, open_world, start};
use rustforge_storage::Store;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let password = args.next().unwrap_or_default();
    let port = args
        .next()
        .and_then(|p| p.parse().ok())
        .unwrap_or(DEFAULT_PORT);
    let dir = args.next().unwrap_or_else(|| "target/debug-world".into());
    // Системы: папки из `systems/` (или $RUSTFORGE_SYSTEMS) и D&D 5e, чей
    // `rules.wasm` собирается здесь же из исходников в `target/debug-systems`.
    // Новый мир получает систему из $RUSTFORGE_SYSTEM (по умолчанию dnd5e).
    let mut registry = Registry::new();
    let systems = std::env::var("RUSTFORGE_SYSTEMS").unwrap_or_else(|_| "systems".into());
    registry.scan(systems.as_ref());
    // В исходниках у D&D 5e нет `rules.wasm`: пакет собирается отдельно.
    registry.broken.retain(|(path, _)| !path.ends_with("dnd5e"));
    let dnd5e = rustforge_systems::dev::dnd5e_package_dir("target/debug-systems/dnd5e".as_ref());
    registry.install(&dnd5e)?;
    for (path, reason) in &registry.broken {
        println!("система {} не загружена: {reason}", path.display());
    }
    let store = Store::open(dir.as_ref())?;
    if let Ok(id) = std::env::var("RUSTFORGE_SYSTEM")
        && store.meta("system_id")?.is_none()
    {
        registry.assign(&store, &id)?;
    }
    let table = open_world(store, &registry)?;
    let mut events = table.subscribe();
    let watched = table.clone();
    let server = start(ServerConfig { port, password }, table.clone()).await?;
    println!(
        "врата открыты: http://127.0.0.1:{} (мир: {dir})",
        server.local_addr().port()
    );

    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let line = line.trim();
            if let Some(path) = line.strip_prefix("map ") {
                match load_map(&table, path.trim()) {
                    Ok(()) => println!("карта загружена"),
                    Err(e) => println!("ошибка карты: {e:#}"),
                }
            } else if !line.is_empty() {
                match serde_json::from_str::<ClientMsg>(line) {
                    Ok(msg) => table.act(MASTER_ID, msg),
                    Err(e) => println!("непонятная команда: {e}"),
                }
            }
        }
    });

    let watched = std::sync::Arc::downgrade(&watched);
    std::thread::spawn(move || {
        while let Some(table) = watched.upgrade() {
            table.sync_media();
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
    });

    while let Ok(ev) = events.recv().await {
        if let Some(msg) = ev.for_master() {
            println!("{}", serde_json::to_string(&msg)?);
        }
    }
    Ok(())
}

fn load_map(table: &Table, path: &str) -> anyhow::Result<()> {
    let bytes = std::fs::read(path)?;
    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png");
    let size = imagesize::blob_size(&bytes)?;
    let asset = table.put_asset(&bytes, ext)?;
    let scene = table.snapshot(MASTER_ID, None).content.scene.id;
    table
        .set_map(
            &scene,
            MapImage {
                asset,
                width: size.width as u32,
                height: size.height as u32,
                still: None,
            },
        )
        .map_err(anyhow::Error::msg)
}
