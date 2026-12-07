//! Временная публикация архивов между приложениями мастеров в локальной IPv4-сети.

use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use rustforge_protocol::{LanOffer, MASTER_ID, WorldInfo};
use rustforge_storage::MAX_ARCHIVE_SIZE;
use socket2::SockRef;
use tauri::State;
use tauri::async_runtime::JoinHandle;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpSocket, TcpStream, UdpSocket};
use tokio::sync::Mutex;
use tokio::task::JoinSet;
use tokio::time::{Instant, timeout, timeout_at};

use crate::worlds::Worlds;

const DISCOVERY_PORT: u16 = 47777;
const DISCOVER: &[u8] = b"RustForge/1 discover";
const DISCOVERY_TIME: Duration = Duration::from_millis(900);
const REQUEST_TIME: Duration = Duration::from_secs(5);
const TRANSFER_TIME: Duration = Duration::from_secs(300);

#[derive(Default)]
pub struct Sharing {
    running: Mutex<Option<JoinHandle<()>>>,
}

#[tauri::command]
pub async fn share_start(
    worlds: State<'_, Worlds>,
    sharing: State<'_, Sharing>,
    campaign_id: Option<String>,
) -> Result<LanOffer, String> {
    let mut running = sharing.running.lock().await;
    if running
        .as_ref()
        .is_some_and(|task| !task.inner().is_finished())
    {
        return Err("Сначала закройте текущий обмен.".into());
    }
    if local_addresses().is_empty() {
        return Err("Не найден локальный IPv4-адрес для обмена.".into());
    }
    let table = worlds.current();
    let library = table
        .snapshot(MASTER_ID, None)
        .library
        .ok_or("Библиотека мира недоступна.")?;
    let name = match &campaign_id {
        Some(id) => {
            library
                .campaigns
                .into_iter()
                .find(|c| &c.id == id)
                .ok_or("Такой кампании нет.")?
                .name
        }
        None => library.world_name,
    };
    let campaign = campaign_id.is_some();
    let archive = tauri::async_runtime::spawn_blocking(move || -> Result<_> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("archive.zip");
        table.with_store(|store| match campaign_id {
            Some(id) => rustforge_storage::export_campaign(store, &id, &path),
            None => rustforge_storage::export_shared_world(store, &path),
        })?;
        Ok(tmp)
    })
    .await
    .map_err(message)?
    .map_err(message)?;
    let (udp, tcp) = listeners().await.map_err(message)?;
    let offer = LanOffer {
        id: uuid::Uuid::new_v4().simple().to_string(),
        name: name.chars().take(60).collect(),
        campaign,
        host: String::new(),
        port: tcp.local_addr().map_err(message)?.port(),
    };
    let published = offer.clone();
    *running = Some(tauri::async_runtime::spawn(async move {
        if let Err(error) = serve(udp, tcp, archive, offer).await {
            tracing::warn!("обмен по локальной сети остановлен: {error:#}");
        }
    }));
    Ok(published)
}

#[tauri::command]
pub async fn share_stop(sharing: State<'_, Sharing>) -> Result<(), String> {
    if let Some(task) = sharing.running.lock().await.take() {
        task.abort();
        let _ = task.await;
    }
    Ok(())
}

#[tauri::command]
pub async fn share_discover() -> Result<Vec<LanOffer>, String> {
    discover().await.map_err(message)
}

#[tauri::command]
pub async fn share_import(worlds: State<'_, Worlds>, offer: LanOffer) -> Result<WorldInfo, String> {
    let tmp = tempfile::tempdir().map_err(message)?;
    let path = tmp.path().join("archive.zip");
    receive(&offer, &path).await.map_err(message)?;
    worlds.import_archive(path).await
}

async fn listeners() -> Result<(UdpSocket, TcpListener)> {
    let udp = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, DISCOVERY_PORT))
        .await
        .context("порт обнаружения обмена недоступен")?;
    let tcp = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).await?;
    // Трафик обмена может пройти только один сетевой сегмент.
    udp.set_ttl(1)?;
    tcp.set_ttl(1)?;
    Ok((udp, tcp))
}

async fn serve(
    udp: UdpSocket,
    tcp: TcpListener,
    archive: tempfile::TempDir,
    offer: LanOffer,
) -> Result<()> {
    let response = serde_json::to_vec(&offer)?;
    let mut packet = [0; 64];
    let archive = std::sync::Arc::new(archive);
    let mut transfers = JoinSet::new();
    loop {
        tokio::select! {
            request = udp.recv_from(&mut packet) => {
                let (size, peer) = request?;
                if is_local(peer.ip()) && &packet[..size] == DISCOVER {
                    let _ = udp.send_to(&response, peer).await;
                }
            }
            accepted = tcp.accept() => {
                let (socket, peer) = accepted?;
                if is_local(peer.ip()) && transfers.len() < 4 {
                    let archive = archive.clone();
                    let id = offer.id.clone();
                    transfers.spawn(async move {
                        let path = archive.path().join("archive.zip");
                        let _ = timeout(TRANSFER_TIME, send_archive(socket, &id, &path)).await;
                    });
                }
            }
            _ = transfers.join_next(), if !transfers.is_empty() => {}
        }
    }
}

async fn send_archive(mut socket: TcpStream, id: &str, path: &Path) -> Result<()> {
    socket.set_ttl(1)?;
    let mut key = [0; 32];
    timeout(REQUEST_TIME, socket.read_exact(&mut key)).await??;
    if key.as_slice() != id.as_bytes() {
        bail!("предложение обмена устарело");
    }
    let mut file = tokio::fs::File::open(path).await?;
    socket.write_u64(file.metadata().await?.len()).await?;
    tokio::io::copy(&mut file, &mut socket).await?;
    Ok(())
}

async fn discover() -> Result<Vec<LanOffer>> {
    let mut queries = JoinSet::new();
    for local in local_addresses() {
        queries.spawn(discover_on(local));
    }
    if queries.is_empty() {
        bail!("не найден локальный IPv4-адрес для обмена");
    }
    let mut offers = Vec::new();
    let mut ids = HashSet::new();
    let mut found_interface = false;
    while let Some(result) = queries.join_next().await {
        if let Ok(Ok(results)) = result {
            found_interface = true;
            for offer in results {
                if ids.insert(offer.id.clone()) {
                    offers.push(offer);
                }
            }
        }
    }
    if !found_interface {
        bail!("не удалось отправить запрос в локальную сеть");
    }
    offers.sort_by(|a, b| a.name.cmp(&b.name).then(a.host.cmp(&b.host)));
    Ok(offers)
}

async fn discover_on(local: Ipv4Addr) -> Result<Vec<LanOffer>> {
    let socket = UdpSocket::bind((local, 0)).await?;
    socket.set_broadcast(true)?;
    socket.set_ttl(1)?;
    socket
        .send_to(DISCOVER, (Ipv4Addr::BROADCAST, DISCOVERY_PORT))
        .await?;
    let deadline = Instant::now() + DISCOVERY_TIME;
    let mut packet = [0; 1024];
    let mut offers = Vec::new();
    while let Ok(response) = timeout_at(deadline, socket.recv_from(&mut packet)).await {
        let (size, peer) = response?;
        if is_local(peer.ip())
            && peer.port() == DISCOVERY_PORT
            && let Ok(mut offer) = serde_json::from_slice::<LanOffer>(&packet[..size])
            && valid_offer(&offer)
        {
            offer.host = peer.ip().to_string();
            offers.push(offer);
            if offers.len() >= 64 {
                break;
            }
        }
    }
    Ok(offers)
}

async fn receive(offer: &LanOffer, path: &Path) -> Result<()> {
    let ip = offer.host.parse::<IpAddr>()?;
    if !is_local(ip) || !valid_offer(offer) {
        bail!("неверный адрес или ключ локального обмена");
    }
    let socket = TcpSocket::new_v4()?;
    SockRef::from(&socket).set_ttl_v4(1)?;
    let peer = SocketAddr::new(ip, offer.port);
    let stream = timeout(REQUEST_TIME, socket.connect(peer))
        .await
        .context("мастер не ответил")?
        .context("не удалось подключиться к мастеру")?;
    download(stream, &offer.id, path).await
}

async fn download(mut stream: TcpStream, id: &str, path: &Path) -> Result<()> {
    timeout(TRANSFER_TIME, async {
        stream.write_all(id.as_bytes()).await?;
        let size = timeout(REQUEST_TIME, stream.read_u64()).await??;
        if size == 0 || size > MAX_ARCHIVE_SIZE {
            bail!("неверный размер архива");
        }
        let mut output = tokio::fs::File::create(path).await?;
        let written = tokio::io::copy(&mut stream.take(size), &mut output).await?;
        if written != size {
            bail!("передача архива прервана");
        }
        output.flush().await?;
        Ok(())
    })
    .await
    .context("истекло время передачи архива")?
}

fn local_addresses() -> HashSet<Ipv4Addr> {
    local_ip_address::list_afinet_netifas()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(_, ip)| match ip {
            IpAddr::V4(ip) if is_local(ip.into()) => Some(ip),
            _ => None,
        })
        .collect()
}

fn is_local(ip: IpAddr) -> bool {
    matches!(ip, IpAddr::V4(ip) if ip.is_private() || ip.is_link_local())
}

fn valid_offer(offer: &LanOffer) -> bool {
    offer.port >= 1024
        && (1..=60).contains(&offer.name.chars().count())
        && offer.id.len() == 32
        && offer.id.bytes().all(|b| b.is_ascii_hexdigit())
}

fn message(error: impl std::fmt::Display) -> String {
    format!("Обмен по локальной сети: {error}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "нужны локальный IPv4-интерфейс и UDP broadcast"]
    async fn discovers_and_imports_archive_on_lan_interface() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let shared = tempfile::tempdir()?;
        let name = "Проверка локального обмена";
        {
            let world = rustforge_storage::Store::open(&temp.path().join("source"))?;
            world.set_meta("name", name)?;
            rustforge_storage::export_shared_world(&world, &shared.path().join("archive.zip"))?;
        }

        let (udp, tcp) = listeners().await?;
        let published = LanOffer {
            id: uuid::Uuid::new_v4().simple().to_string(),
            name: name.into(),
            campaign: false,
            host: String::new(),
            port: tcp.local_addr()?.port(),
        };
        let id = published.id.clone();
        let mut server = JoinSet::new();
        server.spawn(serve(udp, tcp, shared, published));

        let offer = discover()
            .await?
            .into_iter()
            .find(|offer| offer.id == id)
            .context("публикация не найдена широковещательным запросом")?;
        let dest = temp.path().join("download.zip");
        receive(&offer, &dest).await?;

        let world = temp.path().join("imported");
        rustforge_storage::import_world(&dest, &world)?;
        let imported = rustforge_storage::Store::open(&world)?;
        assert_eq!(imported.meta("name")?.as_deref(), Some(name));
        server.shutdown().await;
        Ok(())
    }

    #[tokio::test]
    async fn archive_transfer_checks_key_and_downloads_bytes() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let source = tmp.path().join("source.zip");
        let dest = tmp.path().join("copy.zip");
        tokio::fs::write(&source, b"archive bytes").await?;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let addr = listener.local_addr()?;
        let key = "0123456789abcdef0123456789abcdef";
        let server = async {
            let (unauthorized, _) = listener.accept().await?;
            assert!(send_archive(unauthorized, key, &source).await.is_err());
            let (authorized, _) = listener.accept().await?;
            send_archive(authorized, key, &source).await
        };
        let client = async {
            let unauthorized = TcpStream::connect(addr).await?;
            let invalid_key = "00000000000000000000000000000000";
            assert!(download(unauthorized, invalid_key, &dest).await.is_err());
            assert!(!dest.exists());
            let authorized = TcpStream::connect(addr).await?;
            download(authorized, key, &dest).await?;
            assert_eq!(tokio::fs::read(&dest).await?, b"archive bytes");
            Ok(())
        };
        tokio::try_join!(server, client)?;
        Ok(())
    }
}
