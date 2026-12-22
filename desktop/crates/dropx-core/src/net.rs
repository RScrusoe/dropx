//! Finding this Mac on the local network and checking TCP ports.

use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The last answer. Finding the address spawns `ipconfig`, and the window
/// asks for it many times a second.
static CACHE: OnceLock<Mutex<Option<(Instant, String)>>> = OnceLock::new();
const CACHE_FOR: Duration = Duration::from_secs(30);

/// The Mac's LAN address, cached for a few seconds because finding it means
/// starting processes: en0, then en1, then the routing table, then loopback.
pub fn lan_address() -> String {
    let cell = CACHE.get_or_init(|| Mutex::new(None));
    if let Some((at, address)) = cell.lock().ok().and_then(|c| c.clone())
        && at.elapsed() < CACHE_FOR
    {
        return address;
    }
    let address = find_lan_address();
    if let Ok(mut guard) = cell.lock() {
        *guard = Some((Instant::now(), address.clone()));
    }
    address
}

/// Drops the cached address, e.g. after the server starts on a new network.
pub fn forget_lan_address() {
    if let Some(cell) = CACHE.get()
        && let Ok(mut guard) = cell.lock()
    {
        *guard = None;
    }
}

fn find_lan_address() -> String {
    for interface in ["en0", "en1"] {
        if let Some(ip) = command_output("ipconfig", &["getifaddr", interface]) {
            let ip = ip.trim();
            if !ip.is_empty() {
                return ip.to_string();
            }
        }
    }
    udp_address().unwrap_or_else(|| "127.0.0.1".to_string())
}

fn command_output(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout).ok()
}

/// Asks the routing table which interface would reach the internet; no
/// packet is sent.
fn udp_address() -> Option<String> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("10.255.255.255:1").ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if !ip.is_unspecified() => Some(ip.to_string()),
        _ => None,
    }
}

/// True when something accepts TCP connections on the port.
pub fn listening(port: u16) -> bool {
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&address, Duration::from_millis(500)).is_ok()
}

/// True when the port can be bound for listening.
pub fn port_free(port: u16) -> bool {
    !listening(port) && TcpListener::bind(("0.0.0.0", port)).is_ok()
}
