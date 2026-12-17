//! «Врата» в окне мастера: запуск/остановка локального сервера, адреса в сети, QR-код.

use std::io::ErrorKind;
use std::net::IpAddr;

use std::sync::Arc;

use rustforge_protocol::{GateStatus, NetInterface};
use rustforge_server::{DEFAULT_PORT, ServerConfig, ServerHandle, Table};
use tauri::State;
use tokio::sync::Mutex;

use crate::worlds::Worlds;

/// Событие для окна мастера: новый список игроков онлайн.
pub const PLAYERS_EVENT: &str = "gate://players";

pub struct Gate {
    inner: Mutex<Inner>,
}

struct Inner {
    server: Option<ServerHandle>,
    port: u16,
    password: String,
}

impl Default for Gate {
    fn default() -> Self {
        Self {
            inner: Mutex::new(Inner {
                server: None,
                port: DEFAULT_PORT,
                password: String::new(),
            }),
        }
    }
}

impl Inner {
    fn status(&self, table: &Table) -> GateStatus {
        let port = match &self.server {
            Some(s) => s.local_addr().port(),
            None => self.port,
        };
        let players = table.online().borrow().clone();
        GateStatus {
            running: self.server.is_some(),
            port,
            password: self.password.clone(),
            interfaces: interfaces(),
            players,
        }
    }
}

#[tauri::command]
pub async fn gate_status(
    gate: State<'_, Gate>,
    worlds: State<'_, Worlds>,
) -> Result<GateStatus, String> {
    Ok(gate.inner.lock().await.status(&worlds.current()))
}

#[tauri::command]
pub async fn gate_open(
    gate: State<'_, Gate>,
    worlds: State<'_, Worlds>,
    port: u16,
    password: String,
) -> Result<GateStatus, String> {
    let table = worlds.current();
    let mut inner = gate.inner.lock().await;
    if inner.server.is_some() {
        return Ok(inner.status(&table));
    }
    if port < 1024 {
        return Err("Порт должен быть от 1024 до 65535.".into());
    }
    let password = password.trim().to_owned();
    inner.server = Some(start(port, &password, Arc::clone(&table)).await?);
    inner.port = port;
    inner.password = password;
    Ok(inner.status(&table))
}

#[tauri::command]
pub async fn gate_close(
    gate: State<'_, Gate>,
    worlds: State<'_, Worlds>,
) -> Result<GateStatus, String> {
    let mut inner = gate.inner.lock().await;
    if let Some(server) = inner.server.take() {
        server.stop().await;
    }
    Ok(inner.status(&worlds.current()))
}

impl Gate {
    /// Открыт другой мир: если врата были открыты — переоткрыть их для него.
    pub async fn reopen_with(&self, table: Arc<Table>) -> Result<(), String> {
        let mut inner = self.inner.lock().await;
        if let Some(server) = inner.server.take() {
            server.stop().await;
            let (port, password) = (inner.port, inner.password.clone());
            inner.server = Some(start(port, &password, table).await?);
        }
        Ok(())
    }
}

async fn start(port: u16, password: &str, table: Arc<Table>) -> Result<ServerHandle, String> {
    let config = ServerConfig {
        port,
        password: password.to_owned(),
    };
    rustforge_server::start(config, table)
        .await
        .map_err(|e| match e.kind() {
            ErrorKind::AddrInUse => {
                format!("Порт {port} занят другой программой — выберите другой.")
            }
            ErrorKind::PermissionDenied => format!("Нет доступа к порту {port}."),
            _ => format!("Не удалось открыть врата: {e}"),
        })
}

/// QR-код ссылки в виде SVG (цвета — под пергамент).
#[tauri::command]
pub fn qr_svg(text: String) -> Result<String, String> {
    use qrcode::render::svg;
    let code = qrcode::QrCode::new(text.as_bytes()).map_err(|e| e.to_string())?;
    Ok(code
        .render::<svg::Color>()
        .quiet_zone(false)
        .dark_color(svg::Color("#1a1208"))
        .light_color(svg::Color("#f3e7cd"))
        .build())
}

/// Адрес адаптера, через который идёт выход в сеть (основной шлюз).
/// UDP-сокет только выбирает маршрут: пакеты не отправляются.
fn primary_ip() -> Option<std::net::Ipv4Addr> {
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("8.8.8.8:80").ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(v4) if !v4.is_unspecified() && !v4.is_loopback() => Some(v4),
        _ => None,
    }
}

/// IPv4-адреса ПК: сначала адаптер с выходом в сеть (через шлюз), затем
/// сети для игры (Radmin VPN, ZeroTier, Hamachi), другие локальные, раздача
/// интернета с этого ПК и служебные адаптеры (WSL, Hyper-V…) — в конце.
fn interfaces() -> Vec<NetInterface> {
    let Ok(list) = local_ip_address::list_afinet_netifas() else {
        return Vec::new();
    };
    let primary = primary_ip();
    let mut out: Vec<(u8, NetInterface)> = list
        .into_iter()
        .filter_map(|(name, ip)| match ip {
            IpAddr::V4(v4) if !v4.is_loopback() && !v4.is_link_local() => {
                let (rank, label) = if Some(v4) == primary {
                    (0, "Основная сеть (Wi‑Fi или кабель роутера)")
                } else {
                    classify(&name, v4.octets())
                };
                Some((
                    rank,
                    NetInterface {
                        name,
                        ip: v4.to_string(),
                        label: label.to_owned(),
                    },
                ))
            }
            _ => None,
        })
        .collect();
    out.sort_by_key(|(rank, _)| *rank);
    out.dedup_by(|a, b| a.1.ip == b.1.ip);
    out.into_iter().map(|(_, i)| i).collect()
}

/// Что это за сеть: порядок в списке и подпись для мастера.
fn classify(name: &str, octets: [u8; 4]) -> (u8, &'static str) {
    let n = name.to_lowercase();
    if n.contains("radmin") || octets[0] == 26 {
        return (1, "Radmin VPN");
    }
    if n.contains("zerotier") {
        return (2, "ZeroTier");
    }
    if n.contains("hamachi") || octets[0] == 25 {
        return (2, "Hamachi");
    }
    if n.contains("tailscale") || (octets[0] == 100 && (64..128).contains(&octets[1])) {
        return (2, "Tailscale");
    }
    // 192.168.137.x — «Мобильный хот-спот» Windows: сеть, которую раздаёт сам ПК.
    if octets[..3] == [192, 168, 137] || n.ends_with('*') || n.contains("* ") {
        return (4, "Раздача интернета с этого ПК (точка доступа)");
    }
    if is_virtual(&n) {
        return (5, "Служебный адаптер — игроки сюда не попадут");
    }
    (3, "Локальная сеть")
}

fn is_virtual(name: &str) -> bool {
    let n = name.to_lowercase();
    [
        "vethernet",
        "virtual",
        "vmware",
        "virtualbox",
        "wsl",
        "hyper-v",
        "docker",
        "loopback",
        "vpn",
        "tap",
        "bluetooth",
    ]
    .iter()
    .any(|k| n.contains(k))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qr_is_svg() {
        let svg = qr_svg("http://192.168.1.42:7777".into()).unwrap();
        assert!(svg.contains("<svg") && svg.contains("#1a1208"));
    }

    #[test]
    fn virtual_adapters_go_last() {
        assert!(is_virtual("vEthernet (WSL)"));
        assert!(!is_virtual("Wi-Fi"));
        assert!(!is_virtual("Ethernet"));
    }

    #[test]
    fn game_networks_are_labeled() {
        assert_eq!(classify("Radmin VPN", [26, 1, 2, 3]), (1, "Radmin VPN"));
        assert_eq!(classify("Ethernet 3", [26, 1, 2, 3]).1, "Radmin VPN");
        assert_eq!(
            classify("ZeroTier One [abcd]", [10, 147, 0, 2]).1,
            "ZeroTier"
        );
        assert_eq!(classify("Hamachi", [25, 9, 9, 9]).1, "Hamachi");
        assert_eq!(classify("Wi-Fi", [192, 168, 1, 5]), (3, "Локальная сеть"));
        assert_eq!(classify("vEthernet (WSL)", [172, 20, 0, 1]).0, 5);
        // Раздача Windows ниже обычной сети и Radmin VPN.
        let hotspot = classify("Подключение по локальной сети* 2", [192, 168, 137, 1]);
        assert!(hotspot.0 > classify("Radmin VPN", [26, 1, 2, 3]).0);
        assert!(hotspot.0 > classify("Ethernet", [192, 168, 3, 20]).0);
    }
}
