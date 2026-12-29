//! DockCanvas embed tile seam (U59a host, 2026-12-28; Avery approved
//! Moonlight wgpu embed in DockCanvas Studio).
//!
//! The Mu page reserves a tile rect and posts a typed intent; the
//! host owns the native tile overlay NSView over the WKWebView at
//! that rect, focus/input routing, and the tile process lifecycle.
//! Tile kinds share one surface protocol:
//!   - `moonlight`: GPL canvas-moonlight tile process; decoded NV12
//!     frames arrive as IOSurface ids, host composites via wgpu
//!     (overlay.rs + present.rs). Host never links moonlight-common-c.
//!   - `selector`: wgpu/Rapier carousel engine, same protocol;
//!     launch intent swaps carousel -> moonlight in the same rect.
//!   - `soil`: a Soil Spore (GPUI/wasm, e.g. Weeper) run by the soil
//!     host with `--surface tile`; frames arrive as single-plane
//!     BGRA IOSurface ids, host composites via wgpu exactly like
//!     Moonlight NV12. No HTML/webview fallback: if the soil binary
//!     or frame path is missing the overlay shows its honest error
//!     state, never a substitute page.
//!
//! Transport: JSON-lines on 127.0.0.1:$CANVAS_TILE_PORT (default
//! 8919). One message per line, one JSON reply per line:
//!   intent  {"kind":"moonlight","action":"launch","screen":"studio-1",
//!            "app":"RetroArch Freedoom (open source)","codec":"hevc",
//!            "x":120,"y":80,"w":1492,"h":868}
//!   intent  {"kind":"selector","action":"show","screen":"studio-1",...rect}
//!   intent  {"kind":"soil","action":"show","screen":"studio-2",
//!            "app":"<spore-dir>","appdata":"<appdata-root>",
//!            "origin":"http://127.0.0.1:23373","x":0,"y":0,"w":1200,"h":1920}
//!   frame   {"kind":"soil","action":"frame","screen":"studio-2",
//!            "iosurface_id":N,"number":n,"w":1200,"h":1920,"format":"bgra"}
//!   intent  {"kind":"moonlight","action":"cancel"}
//!   frame   {"kind":"moonlight","action":"frame","screen":"studio-1",
//!            "iosurface_id":N,"number":n,"w":1920,"h":1080,
//!            "format":"nv12","host_latency_ms":8.1}
//!   stats   {"kind":"moonlight","action":"stats","screen":"studio-1",
//!            "fps":59.9,"host_latency_ms":8.1}
//! Rect is Mu-page CSS px, top-left origin; overlay.rs converts to
//! NSView bottom-left points. Frame/stats never block: frames land
//! in a drop-oldest slot the overlay drains on the main thread.
//!
//! Supervisor env: CANVAS_TILE_MOONLIGHT_BIN, CANVAS_TILE_SELECTOR_BIN,
//! CANVAS_TILE_SOIL_BIN, SUNSHINE_HOST (default agora LAN 192.168.2.67).
//! Launch spawns:
//!   $CANVAS_TILE_MOONLIGHT_BIN tile $SUNSHINE_HOST <app> --screen <screen>
//!       [--codec hevc]
//! Selector show spawns `$CANVAS_TILE_SELECTOR_BIN --windowed-host`
//! (unchanged Dec 26 behavior). Soil show/launch spawns:
//!   $CANVAS_TILE_SOIL_BIN spore run <app=spore-dir> --surface tile
//!       --size <rect-w>x<rect-h> [--appdata-root <appdata>]
//!       [--allow-origin <origin>]
//! with CANVAS_TILE_SCREEN=<screen> and CANVAS_TILE_PORT in its env
//! (the soil tile presenter emits frame lines back to this hub).
//! Cancel kills the tile + hides the overlay. Input (key/mouse
//! JSON-lines) is written to tile stdin, shaped per kind: Moonlight
//! gets VK/relative-mouse lines, Soil gets named-key/absolute-pointer
//! lines in surface pixels (see soil_*_input_json).

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileKind {
    Moonlight,
    Selector,
    Soil,
}

impl TileKind {
    pub fn as_str(self) -> &'static str {
        match self {
            TileKind::Moonlight => "moonlight",
            TileKind::Selector => "selector",
            TileKind::Soil => "soil",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileAction {
    Show,
    Hide,
    Launch,
    Cancel,
    Frame,
    Stats,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TileRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TileIntent {
    pub kind: TileKind,
    pub action: TileAction,
    pub screen: String,
    pub app: Option<String>,
    pub codec: Option<String>,
    /// Soil only: `--appdata-root` for the spawned Spore run.
    pub appdata: Option<String>,
    /// Soil only: one `--allow-origin` for the spawned Spore run.
    pub origin: Option<String>,
    pub rect: Option<TileRect>,
}

/// One decoded frame handed over by IOSurface id: NV12 `420f` from
/// VideoToolbox (Moonlight) or single-plane BGRA (Soil tile). Both
/// are composited by overlay.rs; any other format is an honest
/// error there, never a substitute frame.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameMsg {
    pub screen: String,
    pub iosurface_id: u32,
    pub number: i64,
    pub w: u32,
    pub h: u32,
    pub format: String,
    pub host_latency_ms: f64,
    pub received: Instant,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TileStats {
    pub fps: f64,
    pub host_latency_ms: f64,
}

fn str_field<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!("\"{key}\"");
    let i = json.find(&pat)? + pat.len();
    let rest = json[i..].trim_start().strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    // App names carry no escapes in the fixed host-generated shape;
    // stop at the closing quote (escaped quotes are not supported).
    let end = rest.find('"')?;
    Some(&rest[..end])
}

fn num_field(json: &str, key: &str) -> Option<f64> {
    let pat = format!("\"{key}\"");
    let i = json.find(&pat)? + pat.len();
    let rest = json[i..].trim_start().strip_prefix(':')?.trim_start();
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == 'e' || c == 'E' || c == '+'))
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}

/// Parse one tile intent JSON object. Hand parser on purpose: the
/// host crate stays serde-free; intents are flat, fixed shape.
pub fn parse_intent(json: &str) -> Result<TileIntent, String> {
    let kind = match str_field(json, "kind") {
        Some("moonlight") => TileKind::Moonlight,
        Some("selector") => TileKind::Selector,
        Some("soil") => TileKind::Soil,
        other => return Err(format!("tile kind {other:?}")),
    };
    let action = match str_field(json, "action") {
        Some("show") => TileAction::Show,
        Some("hide") => TileAction::Hide,
        Some("launch") => TileAction::Launch,
        Some("cancel") => TileAction::Cancel,
        Some("frame") => TileAction::Frame,
        Some("stats") => TileAction::Stats,
        other => return Err(format!("tile action {other:?}")),
    };
    let rect = match (
        num_field(json, "x"),
        num_field(json, "y"),
        num_field(json, "w"),
        num_field(json, "h"),
    ) {
        (Some(x), Some(y), Some(w), Some(h)) if w > 0.0 && h > 0.0 => {
            Some(TileRect { x, y, w, h })
        }
        _ => None,
    };
    if matches!(action, TileAction::Show | TileAction::Launch) && rect.is_none() {
        return Err("show/launch intent needs a positive rect".into());
    }
    if action == TileAction::Launch && str_field(json, "app").is_none() {
        return Err("launch intent needs an app".into());
    }
    if kind == TileKind::Soil
        && matches!(action, TileAction::Show | TileAction::Launch)
        && str_field(json, "app").is_none()
    {
        return Err("soil show/launch intent needs app=<spore-dir>".into());
    }
    Ok(TileIntent {
        kind,
        action,
        screen: str_field(json, "screen").unwrap_or("").to_string(),
        app: str_field(json, "app").map(|s| s.to_string()),
        codec: str_field(json, "codec").map(|s| s.to_string()),
        appdata: str_field(json, "appdata").map(|s| s.to_string()),
        origin: str_field(json, "origin").map(|s| s.to_string()),
        rect,
    })
}

/// Parse a frame message. w/h here are frame pixels, not a rect.
pub fn parse_frame(json: &str) -> Result<FrameMsg, String> {
    let iosurface_id = num_field(json, "iosurface_id")
        .filter(|v| *v > 0.0 && *v <= u32::MAX as f64)
        .ok_or("frame needs positive iosurface_id")? as u32;
    let w = num_field(json, "w").filter(|v| *v > 0.0).ok_or("frame needs w")? as u32;
    let h = num_field(json, "h").filter(|v| *v > 0.0).ok_or("frame needs h")? as u32;
    Ok(FrameMsg {
        screen: str_field(json, "screen").unwrap_or("").to_string(),
        iosurface_id,
        number: num_field(json, "number").unwrap_or(0.0) as i64,
        w,
        h,
        format: str_field(json, "format").unwrap_or("nv12").to_string(),
        host_latency_ms: num_field(json, "host_latency_ms").unwrap_or(0.0),
        received: Instant::now(),
    })
}

pub fn parse_stats(json: &str) -> TileStats {
    TileStats {
        fps: num_field(json, "fps").unwrap_or(0.0),
        host_latency_ms: num_field(json, "host_latency_ms").unwrap_or(0.0),
    }
}

#[derive(Debug, Default, Clone)]
pub struct TileState {
    pub visible: bool,
    pub kind: Option<TileKind>,
    pub screen: String,
    pub app: Option<String>,
    pub rect: Option<TileRect>,
    pub tile_pid: Option<u32>,
    pub last_stats: String,
    /// Honest error shown in the overlay (missing binary, spawn
    /// failure). Cleared on the next successful show/launch/frame.
    pub error: Option<String>,
}

impl TileState {
    pub fn apply(&mut self, intent: &TileIntent) {
        match intent.action {
            TileAction::Show | TileAction::Launch => {
                self.visible = true;
                self.kind = Some(intent.kind);
                self.screen = intent.screen.clone();
                if intent.app.is_some() {
                    self.app = intent.app.clone();
                }
                self.rect = intent.rect;
                self.error = None;
            }
            TileAction::Hide | TileAction::Cancel => {
                self.visible = false;
                self.app = None;
                self.error = None;
            }
            TileAction::Frame | TileAction::Stats => {}
        }
    }
    pub fn to_json(&self) -> String {
        format!(
            "{{\"visible\":{},\"kind\":{},\"screen\":\"{}\",\"app\":{},\"pid\":{},\"error\":{}}}",
            self.visible,
            match self.kind {
                Some(k) => format!("\"{}\"", k.as_str()),
                None => "null".into(),
            },
            self.screen.replace('"', ""),
            match &self.app {
                Some(a) => format!("\"{}\"", a.replace('"', "")),
                None => "null".into(),
            },
            match self.tile_pid {
                Some(p) => p.to_string(),
                None => "null".into(),
            },
            match &self.error {
                Some(e) => format!("\"{}\"", e.replace('"', "'")),
                None => "null".into(),
            }
        )
    }
}

/// Args for a supervised spawn, or None when the intent spawns
/// nothing. Pure, so the spawn contract is unit-tested.
pub fn spawn_args(intent: &TileIntent, sunshine_host: &str) -> Option<(&'static str, Vec<String>)> {
    match (intent.kind, intent.action) {
        (TileKind::Moonlight, TileAction::Launch) => {
            let mut args = vec![
                "tile".to_string(),
                sunshine_host.to_string(),
                intent.app.clone().unwrap_or_default(),
                "--screen".to_string(),
                intent.screen.clone(),
            ];
            if let Some(codec) = &intent.codec {
                if codec == "hevc" {
                    args.push("--codec".into());
                    args.push("hevc".into());
                }
            }
            Some(("CANVAS_TILE_MOONLIGHT_BIN", args))
        }
        (TileKind::Selector, TileAction::Show) => {
            Some(("CANVAS_TILE_SELECTOR_BIN", vec!["--windowed-host".into()]))
        }
        (TileKind::Soil, TileAction::Show | TileAction::Launch) => {
            let rect = intent.rect?;
            let mut args = vec![
                "spore".to_string(),
                "run".to_string(),
                intent.app.clone().unwrap_or_default(),
                "--surface".to_string(),
                "tile".to_string(),
                "--size".to_string(),
                format!("{}x{}", rect.w.round() as i64, rect.h.round() as i64),
            ];
            if let Some(appdata) = &intent.appdata {
                args.push("--appdata-root".into());
                args.push(appdata.clone());
            }
            if let Some(origin) = &intent.origin {
                args.push("--allow-origin".into());
                args.push(origin.clone());
            }
            Some(("CANVAS_TILE_SOIL_BIN", args))
        }
        _ => None,
    }
}

/// Shared tile hub: intent state + drop-oldest frame slot + stats +
/// supervised child (killable) + its stdin for input forwarding.
/// Every lock is held only for a field swap; the intent server and
/// the decoder-facing frame path never wait on GPU/main-thread work.
pub struct TileHub {
    pub state: Mutex<TileState>,
    frame: Mutex<Option<FrameMsg>>,
    pub frames_received: Mutex<u64>,
    pub frames_dropped: Mutex<u64>,
    pub stats: Mutex<TileStats>,
    pub last_frame_at: Mutex<Option<Instant>>,
    child: Mutex<Option<Child>>,
    stdin: Mutex<Option<ChildStdin>>,
}

impl Default for TileHub {
    fn default() -> Self {
        Self::new()
    }
}

impl TileHub {
    pub fn new() -> Self {
        TileHub {
            state: Mutex::new(TileState::default()),
            frame: Mutex::new(None),
            frames_received: Mutex::new(0),
            frames_dropped: Mutex::new(0),
            stats: Mutex::new(TileStats::default()),
            last_frame_at: Mutex::new(None),
            child: Mutex::new(None),
            stdin: Mutex::new(None),
        }
    }

    /// Drop-oldest: a newer frame replaces an unconsumed one.
    pub fn push_frame(&self, frame: FrameMsg) {
        *self.last_frame_at.lock().unwrap() = Some(frame.received);
        if frame.host_latency_ms > 0.0 {
            self.stats.lock().unwrap().host_latency_ms = frame.host_latency_ms;
        }
        *self.frames_received.lock().unwrap() += 1;
        let mut slot = self.frame.lock().unwrap();
        if slot.is_some() {
            *self.frames_dropped.lock().unwrap() += 1;
        }
        *slot = Some(frame);
    }

    pub fn take_frame(&self) -> Option<FrameMsg> {
        self.frame.lock().unwrap().take()
    }

    pub fn frame_age_ms(&self) -> Option<u128> {
        self.last_frame_at
            .lock()
            .unwrap()
            .map(|t| t.elapsed().as_millis())
    }

    /// Forward one input JSON line to the tile's stdin. Best-effort:
    /// a dead tile drops input, never blocks the caller on a full
    /// pipe for more than the write itself (lines are tiny).
    pub fn send_input(&self, line: &str) {
        if let Some(stdin) = self.stdin.lock().unwrap().as_mut() {
            let _ = writeln!(stdin, "{line}");
            let _ = stdin.flush();
        }
    }

    fn kill_child(&self) {
        *self.stdin.lock().unwrap() = None;
        if let Some(mut child) = self.child.lock().unwrap().take() {
            let _ = child.kill();
            // Reap off-thread so cancel never stalls the intent reply.
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        self.state.lock().unwrap().tile_pid = None;
    }

    /// Cancel: kill tile, hide overlay, drop pending frame.
    pub fn cancel(&self) {
        self.kill_child();
        *self.frame.lock().unwrap() = None;
        *self.last_frame_at.lock().unwrap() = None;
        let mut st = self.state.lock().unwrap();
        st.visible = false;
        st.app = None;
        st.error = None;
    }

    fn supervise(&self, intent: &TileIntent) -> Result<(), String> {
        let sunshine = std::env::var("SUNSHINE_HOST").unwrap_or_else(|_| "192.168.2.67".into());
        let Some((env_key, args)) = spawn_args(intent, &sunshine) else {
            return Ok(());
        };
        let bin = std::env::var(env_key)
            .map_err(|_| format!("{env_key} not set; tile binary not installed"))?;
        // One tile at a time: a launch/show replaces the old tile.
        self.kill_child();
        let mut child = Command::new(&bin)
            .args(&args)
            .env("CANVAS_TILE_EMBED", "dockcanvas")
            .env("CANVAS_TILE_SCREEN", &intent.screen)
            .env(
                "CANVAS_TILE_PORT",
                std::env::var("CANVAS_TILE_PORT").unwrap_or_else(|_| "8919".into()),
            )
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| format!("spawn {bin}: {e}"))?;
        let stdin = child.stdin.take();
        let pid = child.id();
        *self.stdin.lock().unwrap() = stdin;
        *self.child.lock().unwrap() = Some(child);
        *self.last_frame_at.lock().unwrap() = None;
        self.state.lock().unwrap().tile_pid = Some(pid);
        eprintln!("canvas-mu-host tile: spawned {:?} pid {pid} ({bin} {})", intent.kind, args.join(" "));
        Ok(())
    }

    /// Handle one JSON line; returns the reply line. Pure of sockets
    /// so tests drive it directly.
    pub fn handle_line(&self, json: &str) -> String {
        let intent = match parse_intent(json) {
            Ok(i) => i,
            Err(e) => return format!("{{\"error\":\"{}\"}}", e.replace('"', "'")),
        };
        match intent.action {
            TileAction::Frame => match parse_frame(json) {
                Ok(frame) => {
                    self.push_frame(frame);
                    format!(
                        "{{\"ok\":true,\"received\":{},\"dropped\":{}}}",
                        self.frames_received.lock().unwrap(),
                        self.frames_dropped.lock().unwrap()
                    )
                }
                Err(e) => format!("{{\"error\":\"{}\"}}", e.replace('"', "'")),
            },
            TileAction::Stats => {
                let s = parse_stats(json);
                *self.stats.lock().unwrap() = s;
                self.state.lock().unwrap().last_stats = json.to_string();
                "{\"ok\":true}".into()
            }
            TileAction::Cancel => {
                self.cancel();
                self.state.lock().unwrap().to_json()
            }
            TileAction::Hide => {
                self.state.lock().unwrap().apply(&intent);
                self.state.lock().unwrap().to_json()
            }
            TileAction::Show | TileAction::Launch => {
                // Apply first so the overlay shows the honest error
                // state at the reserved rect when spawn fails
                // (missing binary = dark cyan error, never fake).
                self.state.lock().unwrap().apply(&intent);
                match self.supervise(&intent) {
                    Ok(()) => self.state.lock().unwrap().to_json(),
                    Err(e) => {
                        self.state.lock().unwrap().error = Some(e.clone());
                        format!("{{\"error\":\"{}\"}}", e.replace('"', "'"))
                    }
                }
            }
        }
    }
}

/// Tile intent server thread. One JSON message per line, one JSON
/// reply per line. Loopback only; a thread per connection so a
/// chatty frame sender never head-of-line blocks intents.
pub fn serve(hub: Arc<TileHub>) {
    let port: u16 = std::env::var("CANVAS_TILE_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8919);
    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("canvas-mu-host tile: bind 127.0.0.1:{port} failed: {e}");
            return;
        }
    };
    eprintln!("canvas-mu-host tile: intent server 127.0.0.1:{port}");
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let hub = Arc::clone(&hub);
        std::thread::spawn(move || {
            let mut reader = BufReader::new(match stream.try_clone() {
                Ok(s) => s,
                Err(_) => return,
            });
            let mut writer = stream;
            let mut line = String::new();
            while reader.read_line(&mut line).map(|n| n > 0).unwrap_or(false) {
                // Accept bare JSON lines and simple HTTP POST bodies
                // (shell.js fetch) alike: extract the JSON object.
                if let (Some(a), Some(b)) = (line.find('{'), line.rfind('}')) {
                    if b > a {
                        let reply = hub.handle_line(&line[a..=b]);
                        let _ = writeln!(writer, "{reply}");
                    }
                }
                line.clear();
            }
        });
    }
}

// ---- Input mapping (macOS keycode -> Windows VK, Moonlight wire) ----

/// macOS virtual keycode -> Windows VK code as moonlight-common-c
/// `LiSendKeyboardEvent` expects. Covers IJKL/Z/X/A/S/Q/W (Avery's
/// left-handed map, KEYMAP-IJKL.md), Enter/Esc, arrows, all letters,
/// digits, and common punctuation. None = do not forward.
pub fn mac_keycode_to_vk(code: u16) -> Option<u16> {
    // VK_A..VK_Z = 0x41..0x5A, VK_0..VK_9 = 0x30..0x39.
    Some(match code {
        0 => 0x41,   // A
        1 => 0x53,   // S
        2 => 0x44,   // D
        3 => 0x46,   // F
        4 => 0x48,   // H
        5 => 0x47,   // G
        6 => 0x5A,   // Z
        7 => 0x58,   // X
        8 => 0x43,   // C
        9 => 0x56,   // V
        11 => 0x42,  // B
        12 => 0x51,  // Q
        13 => 0x57,  // W
        14 => 0x45,  // E
        15 => 0x52,  // R
        16 => 0x59,  // Y
        17 => 0x54,  // T
        18 => 0x31,  // 1
        19 => 0x32,  // 2
        20 => 0x33,  // 3
        21 => 0x34,  // 4
        22 => 0x36,  // 6
        23 => 0x35,  // 5
        24 => 0xBB,  // = VK_OEM_PLUS
        25 => 0x39,  // 9
        26 => 0x37,  // 7
        27 => 0xBD,  // - VK_OEM_MINUS
        28 => 0x38,  // 8
        29 => 0x30,  // 0
        30 => 0xDD,  // ] VK_OEM_6
        31 => 0x4F,  // O
        32 => 0x55,  // U
        33 => 0xDB,  // [ VK_OEM_4
        34 => 0x49,  // I (IJKL up)
        35 => 0x50,  // P
        36 => 0x0D,  // Return VK_RETURN
        37 => 0x4C,  // L (IJKL right)
        38 => 0x4A,  // J (IJKL left)
        39 => 0xDE,  // ' VK_OEM_7
        40 => 0x4B,  // K (IJKL down)
        41 => 0xBA,  // ; VK_OEM_1
        42 => 0xDC,  // \ VK_OEM_5
        43 => 0xBC,  // , VK_OEM_COMMA
        44 => 0xBF,  // / VK_OEM_2
        45 => 0x4E,  // N
        46 => 0x4D,  // M
        47 => 0xBE,  // . VK_OEM_PERIOD
        48 => 0x09,  // Tab VK_TAB
        49 => 0x20,  // Space VK_SPACE
        50 => 0xC0,  // ` VK_OEM_3
        51 => 0x08,  // Delete VK_BACK
        53 => 0x1B,  // Escape VK_ESCAPE (host consumes: hide+cancel)
        56 => 0xA0,  // Shift L VK_LSHIFT
        57 => 0x14,  // Caps VK_CAPITAL
        58 => 0xA4,  // Option L VK_LMENU
        59 => 0xA2,  // Control L VK_LCONTROL
        60 => 0xA1,  // Shift R VK_RSHIFT (Select in IJKL map)
        61 => 0xA5,  // Option R VK_RMENU
        62 => 0xA3,  // Control R VK_RCONTROL
        117 => 0x2E, // Fwd delete VK_DELETE
        123 => 0x25, // Left VK_LEFT
        124 => 0x27, // Right VK_RIGHT
        125 => 0x28, // Down VK_DOWN
        126 => 0x26, // Up VK_UP
        _ => return None,
    })
}

/// NSEvent modifierFlags -> Moonlight modifier bits
/// (moonlight-common-c: SHIFT 0x01, CTRL 0x02, ALT 0x04, META 0x08).
pub fn modifiers_to_moonlight(ns_flags: u64) -> u8 {
    let mut m = 0u8;
    if ns_flags & (1 << 17) != 0 {
        m |= 0x01; // NSEventModifierFlagShift
    }
    if ns_flags & (1 << 18) != 0 {
        m |= 0x02; // Control
    }
    if ns_flags & (1 << 19) != 0 {
        m |= 0x04; // Option
    }
    if ns_flags & (1 << 20) != 0 {
        m |= 0x08; // Command
    }
    m
}

/// Key input line for tile stdin. action: 1 = down, 0 = up
/// (moonlight-common-c KEY_ACTION_DOWN/UP).
pub fn key_input_json(vk: u16, down: bool, modifiers: u8) -> String {
    format!(
        "{{\"type\":\"key\",\"code\":{vk},\"action\":{},\"modifiers\":{modifiers}}}",
        if down { 1 } else { 0 }
    )
}

/// Mouse input line for tile stdin. x/y are tile-rect points with
/// top-left origin (converted by overlay), w/h the rect size, so the
/// tile can scale to stream pixels. button: Moonlight BUTTON_LEFT=1,
/// MIDDLE=2, RIGHT=3; action "move"|"down"|"up".
pub fn mouse_input_json(action: &str, dx: f64, dy: f64, _w: f64, _h: f64, button: u8) -> String {
    // Tile stdin contract (canvas-moonlight tile.rs): relative move +
    // button events. Overlay converts absolute rect points to deltas.
    match action {
        "down" => format!("{{\"type\":\"mouse_button\",\"button\":{button},\"action\":1}}"),
        "up" => format!("{{\"type\":\"mouse_button\",\"button\":{button},\"action\":0}}"),
        _ => format!(
            "{{\"type\":\"mouse_move\",\"dx\":{},\"dy\":{}}}",
            dx.round() as i64,
            dy.round() as i64
        ),
    }
}

/// macOS virtual keycode -> key name the Soil guest input contract
/// uses (`soil:present/input`, winit-style names the window surface
/// already produces). None = do not forward. Esc is host-consumed
/// (cancel) and never reaches here.
pub fn mac_keycode_to_key_name(code: u16) -> Option<&'static str> {
    Some(match code {
        0 => "a", 1 => "s", 2 => "d", 3 => "f", 4 => "h", 5 => "g",
        6 => "z", 7 => "x", 8 => "c", 9 => "v", 11 => "b", 12 => "q",
        13 => "w", 14 => "e", 15 => "r", 16 => "y", 17 => "t",
        18 => "1", 19 => "2", 20 => "3", 21 => "4", 22 => "6",
        23 => "5", 24 => "=", 25 => "9", 26 => "7", 27 => "-",
        28 => "8", 29 => "0", 30 => "]", 31 => "o", 32 => "u",
        33 => "[", 34 => "i", 35 => "p", 36 => "enter", 37 => "l",
        38 => "j", 39 => "'", 40 => "k", 41 => ";", 42 => "\\",
        43 => ",", 44 => "/", 45 => "n", 46 => "m", 47 => ".",
        48 => "tab", 49 => "space", 50 => "`", 51 => "backspace",
        56 | 60 => "shift", 57 => "capslock", 58 | 61 => "alt",
        59 | 62 => "control", 55 | 54 => "meta",
        117 => "delete", 123 => "arrow-left", 124 => "arrow-right",
        125 => "arrow-down", 126 => "arrow-up",
        115 => "home", 119 => "end", 116 => "page-up", 121 => "page-down",
        _ => return None,
    })
}

/// Key input line for a Soil tile's stdin. Modifier bits are the
/// Moonlight-shaped bits from modifiers_to_moonlight (shift1/ctrl2/
/// alt4/meta8); the soil side expands them to named booleans.
pub fn soil_key_input_json(key: &str, down: bool, modifiers: u8) -> String {
    format!(
        "{{\"type\":\"key\",\"key\":\"{key}\",\"pressed\":{},\"shift\":{},\"control\":{},\"alt\":{},\"meta\":{}}}",
        down,
        modifiers & 0x01 != 0,
        modifiers & 0x02 != 0,
        modifiers & 0x04 != 0,
        modifiers & 0x08 != 0,
    )
}

/// Pointer input line for a Soil tile's stdin: absolute position in
/// surface (frame) pixels, top-left origin — the units
/// `soil:present/surface.size` reports. button: 1 left, 2 middle,
/// 3 right (same numbering as the Moonlight lines); action
/// "move"|"down"|"up".
pub fn soil_mouse_input_json(action: &str, x: f64, y: f64, button: u8) -> String {
    format!(
        "{{\"type\":\"mouse\",\"action\":\"{action}\",\"x\":{:.1},\"y\":{:.1},\"button\":{button}}}",
        x, y
    )
}

/// Scroll input line for a Soil tile's stdin (positive lines =
/// towards earlier content, matching soil InputEvent::Scrolled).
pub fn soil_scroll_input_json(x: f64, y: f64, lines: f64) -> String {
    format!(
        "{{\"type\":\"scroll\",\"x\":{:.1},\"y\":{:.1},\"lines\":{:.2}}}",
        x, y, lines
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_moonlight_launch_with_codec() {
        let i = parse_intent(
            r#"{"kind":"moonlight","action":"launch","screen":"studio-1","app":"RetroArch Freedoom (open source)","codec":"hevc","x":120,"y":80,"w":1492,"h":868}"#,
        )
        .unwrap();
        assert_eq!(i.kind, TileKind::Moonlight);
        assert_eq!(i.action, TileAction::Launch);
        assert_eq!(i.rect.unwrap().w, 1492.0);
        assert_eq!(i.codec.as_deref(), Some("hevc"));
        let (env, args) = spawn_args(&i, "192.168.2.67").unwrap();
        assert_eq!(env, "CANVAS_TILE_MOONLIGHT_BIN");
        assert_eq!(
            args,
            vec!["tile", "192.168.2.67", "RetroArch Freedoom (open source)", "--screen", "studio-1", "--codec", "hevc"]
        );
    }

    #[test]
    fn spawn_args_no_codec_and_selector_unchanged() {
        let i = parse_intent(
            r#"{"kind":"moonlight","action":"launch","screen":"studio-2","app":"2048","x":0,"y":0,"w":800,"h":600}"#,
        )
        .unwrap();
        let (_, args) = spawn_args(&i, "agora").unwrap();
        assert_eq!(args, vec!["tile", "agora", "2048", "--screen", "studio-2"]);
        let s = parse_intent(
            r#"{"kind":"selector","action":"show","screen":"studio-1","x":0,"y":25,"w":1920,"h":1175}"#,
        )
        .unwrap();
        let (env, args) = spawn_args(&s, "agora").unwrap();
        assert_eq!(env, "CANVAS_TILE_SELECTOR_BIN");
        assert_eq!(args, vec!["--windowed-host"]);
        assert!(parse_intent(r#"{"kind":"moonlight","action":"launch","x":0,"y":0,"w":1,"h":1}"#).is_err());
        assert!(parse_intent(r#"{"kind":"vnc","action":"show","x":0,"y":0,"w":1,"h":1}"#).is_err());
    }

    #[test]
    fn parse_frame_and_stats() {
        let f = parse_frame(
            r#"{"kind":"moonlight","action":"frame","screen":"studio-1","iosurface_id":4242,"number":17,"w":1920,"h":1080,"format":"nv12","host_latency_ms":8.1}"#,
        )
        .unwrap();
        assert_eq!(f.iosurface_id, 4242);
        assert_eq!(f.number, 17);
        assert_eq!((f.w, f.h), (1920, 1080));
        assert!((f.host_latency_ms - 8.1).abs() < 1e-9);
        assert!(parse_frame(r#"{"action":"frame","w":1920,"h":1080}"#).is_err());
        let s = parse_stats(r#"{"kind":"moonlight","action":"stats","fps":59.9,"host_latency_ms":8.1}"#);
        assert!((s.fps - 59.9).abs() < 1e-9);
    }

    #[test]
    fn hub_frame_drop_oldest_and_cancel() {
        let hub = TileHub::new();
        let mk = |n: i64| {
            format!(
                r#"{{"kind":"moonlight","action":"frame","screen":"studio-1","iosurface_id":{},"number":{n},"w":1920,"h":1080,"format":"nv12","host_latency_ms":8.0}}"#,
                1000 + n
            )
        };
        assert!(hub.handle_line(&mk(1)).contains("\"dropped\":0"));
        assert!(hub.handle_line(&mk(2)).contains("\"dropped\":1"));
        assert_eq!(hub.take_frame().unwrap().number, 2);
        assert!(hub.take_frame().is_none());
        let reply = hub.handle_line(r#"{"kind":"moonlight","action":"cancel"}"#);
        assert!(reply.contains("\"visible\":false"));
    }

    #[test]
    fn hub_missing_binary_is_honest_error_state() {
        // Env is process-global; this asserts the shape only when the
        // var is unset (CI/bob). On a wired host it would spawn.
        if std::env::var("CANVAS_TILE_MOONLIGHT_BIN").is_ok() {
            return;
        }
        let hub = TileHub::new();
        let reply = hub.handle_line(
            r#"{"kind":"moonlight","action":"launch","screen":"studio-1","app":"2048","x":0,"y":0,"w":800,"h":600}"#,
        );
        assert!(reply.contains("CANVAS_TILE_MOONLIGHT_BIN not set"), "{reply}");
        let st = hub.state.lock().unwrap();
        assert!(st.visible, "overlay shows at rect with error state");
        assert!(st.error.is_some());
    }

    #[test]
    fn state_transitions_swap_kind_same_rect() {
        let mut st = TileState::default();
        st.apply(&parse_intent(r#"{"kind":"selector","action":"show","screen":"studio-1","x":0,"y":0,"w":800,"h":600}"#).unwrap());
        assert!(st.visible && st.kind == Some(TileKind::Selector));
        st.apply(&parse_intent(r#"{"kind":"moonlight","action":"launch","screen":"studio-1","app":"2048","x":0,"y":0,"w":800,"h":600}"#).unwrap());
        assert!(st.visible && st.kind == Some(TileKind::Moonlight));
        assert!(st.to_json().contains("\"moonlight\""));
        st.apply(&parse_intent(r#"{"kind":"moonlight","action":"cancel"}"#).unwrap());
        assert!(!st.visible);
    }

    #[test]
    fn parse_soil_show_and_spawn_args() {
        let i = parse_intent(
            r#"{"kind":"soil","action":"show","screen":"studio-2","app":"/Users/x/.local/share/soil-gpui/spore-weeper-combined","appdata":"/Users/x/.local/share/soil-gpui/appdata-weeper","origin":"http://127.0.0.1:23373","x":0,"y":0,"w":1200,"h":1920}"#,
        )
        .unwrap();
        assert_eq!(i.kind, TileKind::Soil);
        let (env, args) = spawn_args(&i, "agora").unwrap();
        assert_eq!(env, "CANVAS_TILE_SOIL_BIN");
        assert_eq!(
            args,
            vec![
                "spore", "run", "/Users/x/.local/share/soil-gpui/spore-weeper-combined",
                "--surface", "tile", "--size", "1200x1920",
                "--appdata-root", "/Users/x/.local/share/soil-gpui/appdata-weeper",
                "--allow-origin", "http://127.0.0.1:23373",
            ]
        );
        // No spore dir = no spawn, honest parse error.
        assert!(parse_intent(
            r#"{"kind":"soil","action":"show","screen":"studio-2","x":0,"y":0,"w":1200,"h":1920}"#
        )
        .is_err());
        // BGRA frame line parses with portrait dims.
        let f = parse_frame(
            r#"{"kind":"soil","action":"frame","screen":"studio-2","iosurface_id":777,"number":3,"w":1200,"h":1920,"format":"bgra"}"#,
        )
        .unwrap();
        assert_eq!((f.w, f.h, f.format.as_str()), (1200, 1920, "bgra"));
    }

    #[test]
    fn soil_input_json_shapes() {
        assert_eq!(mac_keycode_to_key_name(34), Some("i"));
        assert_eq!(mac_keycode_to_key_name(36), Some("enter"));
        assert_eq!(mac_keycode_to_key_name(126), Some("arrow-up"));
        assert_eq!(mac_keycode_to_key_name(999), None);
        assert_eq!(
            soil_key_input_json("i", true, 0x09),
            r#"{"type":"key","key":"i","pressed":true,"shift":true,"control":false,"alt":false,"meta":true}"#
        );
        assert_eq!(
            soil_mouse_input_json("down", 600.0, 960.0, 1),
            r#"{"type":"mouse","action":"down","x":600.0,"y":960.0,"button":1}"#
        );
        assert!(soil_scroll_input_json(10.0, 20.0, 3.0).contains("\"lines\":3.00"));
    }

    #[test]
    fn hub_missing_soil_binary_is_honest_error_state() {
        if std::env::var("CANVAS_TILE_SOIL_BIN").is_ok() {
            return;
        }
        let hub = TileHub::new();
        let reply = hub.handle_line(
            r#"{"kind":"soil","action":"show","screen":"studio-2","app":"/tmp/spore","x":0,"y":0,"w":1200,"h":1920}"#,
        );
        assert!(reply.contains("CANVAS_TILE_SOIL_BIN not set"), "{reply}");
        let st = hub.state.lock().unwrap();
        assert!(st.visible && st.kind == Some(TileKind::Soil));
        assert!(st.error.is_some());
    }

    #[test]
    fn keymap_ijkl_and_friends() {
        // IJKL movement (mac 34/38/40/37 -> VK I/J/K/L)
        assert_eq!(mac_keycode_to_vk(34), Some(0x49));
        assert_eq!(mac_keycode_to_vk(38), Some(0x4A));
        assert_eq!(mac_keycode_to_vk(40), Some(0x4B));
        assert_eq!(mac_keycode_to_vk(37), Some(0x4C));
        // Z/X/A/S/Q/W actions
        assert_eq!(mac_keycode_to_vk(6), Some(0x5A));
        assert_eq!(mac_keycode_to_vk(7), Some(0x58));
        assert_eq!(mac_keycode_to_vk(0), Some(0x41));
        assert_eq!(mac_keycode_to_vk(1), Some(0x53));
        assert_eq!(mac_keycode_to_vk(12), Some(0x51));
        assert_eq!(mac_keycode_to_vk(13), Some(0x57));
        // Enter/Esc/arrows/space
        assert_eq!(mac_keycode_to_vk(36), Some(0x0D));
        assert_eq!(mac_keycode_to_vk(53), Some(0x1B));
        assert_eq!(mac_keycode_to_vk(126), Some(0x26));
        assert_eq!(mac_keycode_to_vk(125), Some(0x28));
        assert_eq!(mac_keycode_to_vk(123), Some(0x25));
        assert_eq!(mac_keycode_to_vk(124), Some(0x27));
        assert_eq!(mac_keycode_to_vk(999), None);
        assert_eq!(key_input_json(0x49, true, 0), r#"{"type":"key","code":73,"action":1,"modifiers":0}"#);
        assert_eq!(key_input_json(0x49, false, 1), r#"{"type":"key","code":73,"action":0,"modifiers":1}"#);
        assert_eq!(modifiers_to_moonlight((1 << 17) | (1 << 20)), 0x09);
        assert!(mouse_input_json("down", 0.0, 0.0, 800.0, 600.0, 1).contains("\"type\":\"mouse_button\""));
        assert!(mouse_input_json("move", 3.0, -2.0, 800.0, 600.0, 0).contains("\"dx\":3"));
    }
}
