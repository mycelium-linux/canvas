//! FireTV Iroh overlay join bridge.
//!
//! The Java `VpnService` owns the Android TUN file descriptor and presents it
//! to this in-process native library. One IPv6 packet travels per iroh QUIC
//! datagram on the existing `iroh-tun/1` ALPN, so the TV is a normal overlay
//! peer rather than a LAN proxy. Gateway selection probes each configured peer
//! with ICMPv6 echo over the overlay and picks the lowest live RTT.
use std::collections::HashMap;
use std::net::{Ipv6Addr, SocketAddr};
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use jni::JavaVM;
use std::time::{Duration, Instant};

use iroh::endpoint::{presets, Connection};
use iroh::TransportAddr;
use iroh::{Endpoint, EndpointAddr, EndpointId};
use jni::objects::{JClass, JString};
use jni::sys::jstring;
use serde::Deserialize;
use tokio::sync::mpsc;

const ALPN: &[u8] = b"iroh-tun/1";
const PROBE_ID: u16 = 0xca7e;
const PROBE_EVERY: Duration = Duration::from_millis(700);
const PEER_STALE: Duration = Duration::from_millis(3500);

static RUNNING: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);
static STATUS: OnceLock<Mutex<String>> = OnceLock::new();
static JVM: OnceLock<JavaVM> = OnceLock::new();
static BRIDGE_CLASS: OnceLock<jni::objects::GlobalRef> = OnceLock::new();

fn status_slot() -> &'static Mutex<String> {
    STATUS.get_or_init(|| Mutex::new("{}".to_owned()))
}
fn set_status(value: serde_json::Value) {
    if let Ok(mut guard) = status_slot().lock() {
        *guard = value.to_string();
    }
}

#[derive(Clone, Deserialize)]
struct PeerConfig {
    name: String,
    endpoint_id: String,
    address: String,
    gateway_overlay: String,
}
#[derive(Clone, Deserialize)]
struct Config {
    secret: String,
    peers: Vec<PeerConfig>,
}

fn parse_secret(hex: &str) -> Result<iroh::SecretKey, String> {
    if hex.len() != 64 {
        return Err("secret must be 64 hex characters".into());
    }
    let mut bytes = [0u8; 32];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).map_err(|e| e.to_string())?;
    }
    Ok(iroh::SecretKey::from_bytes(&bytes))
}

fn overlay_address(node_id: &str) -> Result<Ipv6Addr, String> {
    if node_id.len() < 16 {
        return Err("node id too short".into());
    }
    let low = u64::from_str_radix(&node_id[node_id.len() - 16..], 16)
        .map_err(|e| format!("node id tail: {e}"))?;
    let mut octets = [0u8; 16];
    octets[..6].copy_from_slice(&[0xfd, 0x7a, 0x11, 0x5c, 0xa1, 0xf0]);
    octets[8..].copy_from_slice(&low.to_be_bytes());
    Ok(Ipv6Addr::from(octets))
}

fn checksum(data: &[u8]) -> u16 {
    let mut sum = 0u32;
    for chunk in data.chunks(2) {
        sum += u32::from(u16::from_be_bytes([chunk[0], *chunk.get(1).unwrap_or(&0)]));
    }
    while sum >> 16 != 0 {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    !(sum as u16)
}

/// Build IPv6 + ICMPv6 echo request from our overlay address to the gateway's
/// own overlay address. The gateway kernel answers it, so this probes the full
/// TV->gateway->TV overlay path without involving DNS or any application.
fn icmp_echo_request(src: Ipv6Addr, dst: Ipv6Addr, seq: u16, now: Instant) -> Vec<u8> {
    let payload = now.elapsed().as_nanos() as u64;
    let mut packet = vec![0u8; 40 + 8 + 8];
    packet[0] = 0x60;
    packet[4..6].copy_from_slice(&16u16.to_be_bytes());
    packet[6] = 58; // ICMPv6
    packet[7] = 64; // hop limit
    packet[8..24].copy_from_slice(&src.octets());
    packet[24..40].copy_from_slice(&dst.octets());
    packet[40] = 128; // echo request
    packet[44..46].copy_from_slice(&PROBE_ID.to_be_bytes());
    packet[46..48].copy_from_slice(&seq.to_be_bytes());
    packet[48..56].copy_from_slice(&payload.to_be_bytes());
    // IPv6 pseudo-header for ICMPv6 checksum.
    let mut pseudo = Vec::with_capacity(40 + payload_len(&packet));
    pseudo.extend_from_slice(&src.octets());
    pseudo.extend_from_slice(&dst.octets());
    pseudo.extend_from_slice(&(payload_len(&packet) as u32).to_be_bytes());
    pseudo.extend_from_slice(&[0, 0, 0, 58]);
    pseudo.extend_from_slice(&packet[40..]);
    let sum = checksum(&pseudo);
    packet[42..44].copy_from_slice(&sum.to_be_bytes());
    packet
}
fn payload_len(packet: &[u8]) -> usize {
    packet.len().saturating_sub(40)
}

fn icmp_echo_reply_seq(packet: &[u8]) -> Option<u16> {
    if packet.len() < 48 || (packet[0] >> 4) != 6 || packet[6] != 58 {
        return None;
    }
    if packet[40] != 129 {
        return None;
    }
    if u16::from_be_bytes([packet[44], packet[45]]) != PROBE_ID {
        return None;
    }
    Some(u16::from_be_bytes([packet[46], packet[47]]))
}


/// Give Android's VpnService a chance to mark the app's underlay UDP sockets
/// as protected so iroh's QUIC packets do not get routed back into the TUN.
fn protect_underlay_sockets() {
    let Some(vm) = JVM.get() else { return };
    let Ok(mut env) = vm.attach_current_thread() else { return };
    let Ok(entries) = std::fs::read_dir("/proc/self/fd") else { return };
    let mut fds = Vec::new();
    for entry in entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else { continue };
        let Ok(fd) = name.parse::<i32>() else { continue };
        if fd <= 2 {
            continue;
        }
        let Ok(target) = std::fs::read_link(entry.path()) else { continue };
        if target.to_string_lossy().starts_with("socket:") {
            fds.push(fd);
        }
    }
    let Some(class) = BRIDGE_CLASS.get() else { return };
    for fd in fds {
        let _ = env.call_static_method(
            class,
            "protectFd",
            "(I)Z",
            &[jni::objects::JValue::Int(fd)],
        );
    }
}

const FRAG_MAGIC: &[u8; 4] = &[0x00, b'I', b'T', b'F'];
const FRAG_HEADER: usize = 16;
const FRAG_VERSION: u8 = 1;
const MAX_REASSEMBLY: usize = 64;
const MAX_PARTIALS: usize = 32;
const MAX_FRAGMENTS: u16 = 256;
const REASSEMBLY_TIMEOUT: Duration = Duration::from_secs(5);
const FRAGMENT_CARRIER: usize = 1000;
const LEGACY_RAW_CARRIER: usize = 1100;
static FRAG_ID: AtomicU32 = AtomicU32::new(1);

fn send_ip_packet(conn: &Connection, packet: &[u8], max: usize) -> Result<(), String> {
    let carrier = max.min(FRAGMENT_CARRIER);
    if carrier <= FRAG_HEADER + 1 {
        return Err(format!("datagram carrier too small: {carrier}"));
    }
    let raw_limit = max.min(LEGACY_RAW_CARRIER);
    if packet.len() <= raw_limit {
        return conn
            .send_datagram(bytes::Bytes::copy_from_slice(packet))
            .map_err(|error| error.to_string());
    }
    for frame in fragment_frames(packet, carrier)? {
        conn.send_datagram(bytes::Bytes::from(frame))
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn fragment_frames(packet: &[u8], max: usize) -> Result<Vec<Vec<u8>>, String> {
    if packet.len() <= max {
        return Ok(vec![packet.to_vec()]);
    }
    let chunk = max.saturating_sub(FRAG_HEADER);
    if chunk == 0 {
        return Err(format!("datagram carrier too small: {max}"));
    }
    let total = packet.len().div_ceil(chunk);
    if total > MAX_FRAGMENTS as usize || total > u16::MAX as usize || packet.len() > u16::MAX as usize {
        return Err(format!("packet too large to fragment: {}", packet.len()));
    }
    let id = FRAG_ID.fetch_add(1, Ordering::Relaxed);
    let mut frames = Vec::with_capacity(total);
    for (index, part) in packet.chunks(chunk).enumerate() {
        let mut frame = Vec::with_capacity(FRAG_HEADER + part.len());
        frame.extend_from_slice(FRAG_MAGIC);
        frame.push(FRAG_VERSION);
        frame.push(0);
        frame.extend_from_slice(&(index as u16).to_be_bytes());
        frame.extend_from_slice(&(total as u16).to_be_bytes());
        frame.extend_from_slice(&(packet.len() as u16).to_be_bytes());
        frame.extend_from_slice(&id.to_be_bytes());
        frame.extend_from_slice(part);
        frames.push(frame);
    }
    Ok(frames)
}

struct Partial {
    total: u16,
    length: u16,
    parts: Vec<Option<Vec<u8>>>,
    received: usize,
    started: Instant,
}

struct Reassembler {
    partials: HashMap<u32, Partial>,
}

impl Reassembler {
    fn new() -> Self {
        Self { partials: HashMap::new() }
    }

    fn accept(&mut self, datagram: &[u8], max: usize, now: Instant) -> Option<Vec<u8>> {
        if !datagram.starts_with(FRAG_MAGIC) {
            return Some(datagram.to_vec());
        }
        if datagram.len() < FRAG_HEADER || datagram[4] != FRAG_VERSION {
            return None;
        }
        let index = u16::from_be_bytes([datagram[6], datagram[7]]) as usize;
        let total = u16::from_be_bytes([datagram[8], datagram[9]]);
        let length = u16::from_be_bytes([datagram[10], datagram[11]]);
        let id = u32::from_be_bytes([datagram[12], datagram[13], datagram[14], datagram[15]]);
        let max = max.min(FRAGMENT_CARRIER);
        let part = &datagram[FRAG_HEADER..];
        if total == 0 || index >= total as usize || length == 0 {
            return None;
        }
        if length as usize > MAX_REASSEMBLY * max {
            return None;
        }
        let chunk = max.saturating_sub(FRAG_HEADER);
        if chunk == 0 || total as usize > (length as usize).div_ceil(chunk) {
            return None;
        }
        self.partials.retain(|_, value| now.duration_since(value.started) <= REASSEMBLY_TIMEOUT);
        if !self.partials.contains_key(&id) {
            if self.partials.len() >= MAX_PARTIALS {
                if let Some(oldest) = self.partials.iter().min_by_key(|(_, v)| v.started).map(|(k, _)| *k) {
                    self.partials.remove(&oldest);
                }
            }
            self.partials.insert(id, Partial {
                total,
                length,
                parts: vec![None; total as usize],
                received: 0,
                started: now,
            });
        }
        let partial = self.partials.get_mut(&id)?;
        if partial.total != total || partial.length != length || part.len() > max {
            self.partials.remove(&id);
            return None;
        }
        if partial.parts[index].is_none() {
            partial.parts[index] = Some(part.to_vec());
            partial.received += 1;
        }
        if partial.received == partial.total as usize {
            let mut packet = Vec::with_capacity(partial.length as usize);
            for part in partial.parts.iter() {
                packet.extend_from_slice(part.as_deref()?);
            }
            if packet.len() != partial.length as usize {
                self.partials.remove(&id);
                return None;
            }
            self.partials.remove(&id);
            return Some(packet);
        }
        None
    }
}

fn write_tun(fd: i32, packet: &[u8]) {
    if packet.is_empty() {
        return;
    }
    unsafe {
        let _ = libc::write(fd, packet.as_ptr() as *const libc::c_void, packet.len());
    }
}

#[derive(Clone)]
enum Event {
    Datagram(Vec<u8>),
    Up { name: String },
    Down { name: String, reason: String },
}

struct Peer {
    name: String,
    gateway: Ipv6Addr,
    tx: mpsc::Sender<Vec<u8>>,
    up: bool,
    rtt_ms: Option<f64>,
    last_reply: Option<Instant>,
}

async fn peer_task(
    endpoint: Endpoint,
    cfg: PeerConfig,
    mut out_rx: mpsc::Receiver<Vec<u8>>,
    events: mpsc::Sender<Event>,
) {
    let peer_id = match EndpointId::from_str(&cfg.endpoint_id) {
        Ok(id) => id,
        Err(error) => {
            let _ = events
                .send(Event::Down {
                    name: cfg.name,
                    reason: format!("bad endpoint id: {error}"),
                })
                .await;
            return;
        }
    };
    let socket = if cfg.address.trim().is_empty() {
        None
    } else {
        match SocketAddr::from_str(cfg.address.trim()) {
            Ok(addr) => Some(addr),
            Err(error) => {
                let _ = events
                    .send(Event::Down {
                        name: cfg.name,
                        reason: format!("bad address: {error}"),
                    })
                    .await;
                return;
            }
        }
    };
    loop {
        if STOP.load(Ordering::Relaxed) {
            return;
        }
        let addr = match socket {
            Some(socket) => EndpointAddr::from_parts(peer_id, [TransportAddr::Ip(socket)]),
            None => EndpointAddr::from_parts(peer_id, []),
        };
        let connect = tokio::time::timeout(
            Duration::from_secs(3),
            endpoint.connect(addr, ALPN),
        )
        .await;
        let conn: Connection = match connect {
            Ok(Ok(conn)) => conn,
            Ok(Err(error)) => {
                let _ = events
                    .send(Event::Down {
                        name: cfg.name.clone(),
                        reason: format!("connect: {error}"),
                    })
                    .await;
                tokio::time::sleep(Duration::from_millis(500)).await;
                continue;
            }
            Err(_) => {
                let _ = events
                    .send(Event::Down {
                        name: cfg.name.clone(),
                        reason: "connect timeout".into(),
                    })
                    .await;
                continue;
            }
        };
        let _ = events
            .send(Event::Up {
                name: cfg.name.clone(),
            })
            .await;
        let reader = conn.clone();
        let writer = conn.clone();
        let mut reassembler = Reassembler::new();
        loop {
            if STOP.load(Ordering::Relaxed) {
                return;
            }
            tokio::select! {
                maybe = out_rx.recv() => {
                    match maybe {
                        Some(packet) => {
                            let max = writer.max_datagram_size().unwrap_or(1200);
                            if let Err(error) = send_ip_packet(&writer, &packet, max) {
                                let _ = events.send(Event::Down { name: cfg.name.clone(), reason: format!("send: {error}") }).await;
                                break;
                            }
                        }
                        None => return,
                    }
                }
                result = reader.read_datagram() => {
                    match result {
                        Ok(datagram) => {
                            let max = reader.max_datagram_size().unwrap_or(1200);
                            if let Some(packet) = reassembler.accept(&datagram, max, Instant::now()) {
                                let _ = events.send(Event::Datagram(packet)).await;
                            }
                        }
                        Err(error) => {
                            let _ = events.send(Event::Down { name: cfg.name.clone(), reason: format!("read: {error}") }).await;
                            break;
                        }
                    }
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

async fn run_overlay(config: Config, fd: i32, mut tun_rx: mpsc::Receiver<Vec<u8>>) {
    let secret = match parse_secret(&config.secret) {
        Ok(secret) => secret,
        Err(error) => {
            set_status(serde_json::json!({"ok": false, "error": error}));
            return;
        }
    };
    let endpoint_id = secret.public().to_string();
    let overlay = match overlay_address(&endpoint_id) {
        Ok(address) => address,
        Err(error) => {
            set_status(serde_json::json!({"ok": false, "error": error}));
            return;
        }
    };
    let endpoint = match Endpoint::builder(presets::N0)
        .alpns(vec![ALPN.to_vec()])
        .secret_key(secret)
        .bind()
        .await
    {
        Ok(endpoint) => endpoint,
        Err(error) => {
            set_status(serde_json::json!({"ok": false, "error": format!("bind: {error}"), "endpoint_id": endpoint_id, "overlay_address": overlay.to_string()}));
            return;
        }
    };
    protect_underlay_sockets();
    let (events_tx, mut events_rx) = mpsc::channel::<Event>(256);
    let mut peers = Vec::new();
    for cfg in &config.peers {
        let gateway = match Ipv6Addr::from_str(&cfg.gateway_overlay) {
            Ok(value) => value,
            Err(_) => continue,
        };
        let (tx, rx) = mpsc::channel::<Vec<u8>>(128);
        tokio::spawn(peer_task(
            endpoint.clone(),
            cfg.clone(),
            rx,
            events_tx.clone(),
        ));
        peers.push(Peer {
            name: cfg.name.clone(),
            gateway,
            tx,
            up: false,
            rtt_ms: None,
            last_reply: None,
        });
    }
    let mut pending: HashMap<u16, (usize, Instant)> = HashMap::new();
    let mut current_gateway: Option<usize> = None;
    let mut seq: u16 = 1;
    let mut last_probe = Instant::now() - PROBE_EVERY;
    let mut packets_out: u64 = 0;
    let mut packets_in: u64 = 0;
    let mut last_status = Instant::now();
    loop {
        if STOP.load(Ordering::Relaxed) {
            break;
        }
        let now = Instant::now();
        if now.duration_since(last_probe) >= PROBE_EVERY {
            last_probe = now;
            for (index, peer) in peers.iter().enumerate() {
                if !peer.up {
                    continue;
                }
                let probe = icmp_echo_request(overlay, peer.gateway, seq, now);
                if peer.tx.try_send(probe).is_ok() {
                    pending.insert(seq, (index, now));
                }
                seq = seq.wrapping_add(1).max(1);
            }
            pending.retain(|_, (_, sent)| now.duration_since(*sent) < PEER_STALE);
        }
        let alive = |peer: &Peer| {
            peer.up
                && peer
                    .last_reply
                    .is_some_and(|at| now.duration_since(at) <= PEER_STALE)
        };
        let best = peers
            .iter()
            .enumerate()
            .filter(|(_, peer)| alive(peer))
            .min_by(|(_, left), (_, right)| {
                left.rtt_ms
                    .unwrap_or(f64::MAX)
                    .total_cmp(&right.rtt_ms.unwrap_or(f64::MAX))
            })
            .map(|(index, _)| index);
        // Sticky gateway: keep the current healthy gateway unless another
        // healthy peer is more than 2 ms faster. This avoids flapping when
        // two gateways have similar RTTs or one probe spikes.
        let chosen = match current_gateway.filter(|&index| alive(&peers[index])) {
            Some(current) if current != best.unwrap_or(current) => {
                let current_rtt = peers[current].rtt_ms.unwrap_or(f64::MAX);
                let best_rtt = best
                    .and_then(|index| peers[index].rtt_ms)
                    .unwrap_or(f64::MAX);
                if best_rtt + 2.0 < current_rtt {
                    best
                } else {
                    Some(current)
                }
            }
            Some(current) => Some(current),
            None => best,
        };
        current_gateway = chosen;
        tokio::select! {
            maybe = tun_rx.recv() => {
                match maybe {
                    Some(packet) => {
                        if let Some(index) = chosen
                            .or_else(|| peers.iter().position(|peer| peer.up))
                        {
                            if peers[index].tx.try_send(packet).is_ok() {
                                packets_out += 1;
                            }
                        }
                    }
                    None => break,
                }
            }
            maybe = events_rx.recv() => {
                match maybe {
                    Some(Event::Datagram(packet)) => {
                        if let Some(reply_seq) = icmp_echo_reply_seq(&packet) {
                            if let Some((index, sent)) = pending.remove(&reply_seq) {
                                let received = Instant::now();
                                let rtt = received.duration_since(sent).as_secs_f64() * 1000.0;
                                if let Some(peer) = peers.get_mut(index) {
                                    let smoothed = match peer.rtt_ms {
                                        Some(old) => old * 0.7 + rtt * 0.3,
                                        None => rtt,
                                    };
                                    peer.rtt_ms = Some(smoothed);
                                    peer.last_reply = Some(received);
                                    peer.up = true;
                                }
                            }
                        } else {
                            packets_in += 1;
                            write_tun(fd, &packet);
                        }
                    }
                    Some(Event::Up { name }) => {
                        if let Some(peer) = peers.iter_mut().find(|peer| peer.name == name) {
                            peer.up = true;
                        }
                    }
                    Some(Event::Down { name, .. }) => {
                        if let Some(peer) = peers.iter_mut().find(|peer| peer.name == name) {
                            peer.up = false;
                            peer.last_reply = None;
                            peer.rtt_ms = None;
                        }
                    }
                    None => break,
                }
            }
            _ = tokio::time::sleep(Duration::from_millis(100)) => {}
        }
        if last_status.elapsed() >= Duration::from_millis(500) {
            last_status = Instant::now();
            protect_underlay_sockets();
            let chosen_name = chosen.map(|i| peers[i].name.clone());
            let chosen_rtt = chosen.and_then(|i| peers[i].rtt_ms);
            let peer_json: Vec<serde_json::Value> = peers
                .iter()
                .map(|peer| {
                    serde_json::json!({
                        "name": peer.name,
                        "up": peer.up,
                        "rtt_ms": peer.rtt_ms,
                        "alive": peer.last_reply.is_some_and(|at| Instant::now().duration_since(at) <= PEER_STALE),
                    })
                })
                .collect();
            set_status(serde_json::json!({
                "ok": true,
                "endpoint_id": endpoint_id,
                "overlay_address": overlay.to_string(),
                "gateway": chosen_name,
                "gateway_rtt_ms": chosen_rtt,
                "dns_server": "fd7a:115c:a1f0::53",
                "packets_in": packets_in,
                "packets_out": packets_out,
                "peers": peer_json,
            }));
        }
    }
    set_status(serde_json::json!({
        "ok": true,
        "stopped": true,
        "endpoint_id": endpoint_id,
        "overlay_address": overlay.to_string(),
    }));
}

fn java_string(env: &mut jni::JNIEnv, value: String) -> jstring {
    env.new_string(value)
        .map(|value| value.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_dev_fpl_canvas_OverlayBridge_nativeInfo(
    mut env: jni::JNIEnv,
    _class: JClass,
    secret_hex: JString,
) -> jstring {
    let secret_hex: String = match env.get_string(&secret_hex) {
        Ok(value) => value.into(),
        Err(error) => return java_string(&mut env, serde_json::json!({"ok": false, "error": error.to_string()}).to_string()),
    };
    let value = (|| -> Result<serde_json::Value, String> {
        let secret = parse_secret(&secret_hex)?;
        let endpoint_id = secret.public().to_string();
        let overlay = overlay_address(&endpoint_id)?;
        Ok(serde_json::json!({
            "ok": true,
            "endpoint_id": endpoint_id,
            "overlay_address": overlay.to_string(),
            "dns_server": "fd7a:115c:a1f0::53",
        }))
    })()
    .unwrap_or_else(|error| serde_json::json!({"ok": false, "error": error}));
    java_string(&mut env, value.to_string())
}

#[no_mangle]
pub extern "system" fn Java_dev_fpl_canvas_OverlayBridge_nativeStart(
    mut env: jni::JNIEnv,
    _class: JClass,
    fd: jni::sys::jint,
    config_json: JString,
) -> jstring {
    if let Ok(global) = env.new_global_ref(&_class) {
        let _ = BRIDGE_CLASS.set(global);
    }
    let config_json: String = match env.get_string(&config_json) {
        Ok(value) => value.into(),
        Err(error) => return java_string(&mut env, serde_json::json!({"ok": false, "error": error.to_string()}).to_string()),
    };
    let config: Config = match serde_json::from_str(&config_json) {
        Ok(config) => config,
        Err(error) => return java_string(&mut env, serde_json::json!({"ok": false, "error": format!("config: {error}")}).to_string()),
    };
    let secret = match parse_secret(&config.secret) {
        Ok(secret) => secret,
        Err(error) => return java_string(&mut env, serde_json::json!({"ok": false, "error": error}).to_string()),
    };
    let endpoint_id = secret.public().to_string();
    let overlay = match overlay_address(&endpoint_id) {
        Ok(address) => address,
        Err(error) => return java_string(&mut env, serde_json::json!({"ok": false, "error": error}).to_string()),
    };
    if let Ok(vm) = env.get_java_vm() {
        let _ = JVM.set(vm);
    }
    if RUNNING.swap(true, Ordering::SeqCst) {
        return java_string(&mut env, serde_json::json!({"ok": false, "error": "overlay already running"}).to_string());
    }
    STOP.store(false, Ordering::SeqCst);
    set_status(serde_json::json!({
        "ok": true,
        "starting": true,
        "endpoint_id": endpoint_id,
        "overlay_address": overlay.to_string(),
        "dns_server": "fd7a:115c:a1f0::53",
    }));
    let fd = fd as i32;
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL, 0);
        if flags >= 0 {
            libc::fcntl(fd, libc::F_SETFL, flags & !libc::O_NONBLOCK);
        }
    }
    let (tun_tx, tun_rx) = mpsc::channel::<Vec<u8>>(256);
    std::thread::spawn(move || {
        let mut buffer = [0u8; 2048];
        loop {
            if STOP.load(Ordering::Relaxed) {
                break;
            }
            let mut poll_fd = libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            };
            let ready = unsafe { libc::poll(&mut poll_fd, 1, 100) };
            if ready <= 0 {
                continue;
            }
            let count = unsafe {
                libc::read(
                    fd,
                    buffer.as_mut_ptr() as *mut libc::c_void,
                    buffer.len(),
                )
            };
            if count > 0 {
                if tun_tx
                    .blocking_send(buffer[..count as usize].to_vec())
                    .is_err()
                {
                    break;
                }
            } else if count < 0 {
                let error = std::io::Error::last_os_error();
                if error.kind() == std::io::ErrorKind::WouldBlock {
                    continue;
                }
                break;
            } else {
                break;
            }
        }
    });
    let run_config = config.clone();
    let secret_for_thread = config.secret.clone();
    std::thread::spawn(move || {
        let _ = secret_for_thread;
        let runtime = match tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(error) => {
                set_status(serde_json::json!({"ok": false, "error": format!("runtime: {error}")}));
                RUNNING.store(false, Ordering::SeqCst);
                return;
            }
        };
        runtime.block_on(run_overlay(run_config, fd, tun_rx));
        RUNNING.store(false, Ordering::SeqCst);
    });
    java_string(
        &mut env,
        serde_json::json!({
            "ok": true,
            "starting": true,
            "endpoint_id": endpoint_id,
            "overlay_address": overlay.to_string(),
            "dns_server": "fd7a:115c:a1f0::53",
        })
        .to_string(),
    )
}

#[no_mangle]
pub extern "system" fn Java_dev_fpl_canvas_OverlayBridge_nativeStop(
    mut env: jni::JNIEnv,
    _class: JClass,
) -> jstring {
    STOP.store(true, Ordering::SeqCst);
    java_string(&mut env, serde_json::json!({"ok": true, "stopping": true}).to_string())
}

#[no_mangle]
pub extern "system" fn Java_dev_fpl_canvas_OverlayBridge_nativeStatus(
    mut env: jni::JNIEnv,
    _class: JClass,
) -> jstring {
    let value = status_slot()
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_else(|_| "{}".into());
    java_string(&mut env, value)
}
