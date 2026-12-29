//! Native Mu host for DockCanvas screens.
//!
//! The Mu widget set (same placements as TV) is served as HTML by the
//! canvas-share screen server and registered per screen (`neo`,
//! `studio-1`, ...). Safari can show it, but Avery's ask is the native
//! app. This host is that app: one NSWindow per display hosting a
//! WKWebView pointed at the registered screen URL. Page hold and
//! one-call switching stay server-side: the served page polls `/state`
//! and follows `select/<screen>/<page>`, exactly as in the browser, so
//! the native window and TV never fight over the held page. HID is
//! native: typing/add-to-do work in the webview on a laptop/desk.
//!
//! Config (env):
//!   CANVAS_MU_URL    full screen URL (wins over the pieces below)
//!   CANVAS_MU_BASE   default http://127.0.0.1:8897
//!   CANVAS_MU_SCREEN default neo
//!   CANVAS_MU_SCREENS comma list (e.g. studio-1,studio-2,studio-3):
//!                     one window per display left-to-right, each with
//!                     its own shell/launcher config for that screen.
//!                     Empty = single-window mode (Neo).
//!   CANVAS_MU_TITLE  default Canvas

mod present;
mod tile;
#[cfg(target_os = "macos")]
mod overlay;

/// Headless present proof (U59a): synthetic NV12 -> wgpu sink ->
/// readback PPM + stats. No screen contact; runs on bob linux
/// (llvmpipe) and macOS. `canvas-mu-host present-proof [out.ppm]`
fn present_proof_cli() -> bool {
    let args: Vec<String> = std::env::args().collect();
    // BGRA variant: Soil tile frames, portrait 1200x1920 (Weeper).
    if args.get(1).map(|a| a.as_str()) == Some("present-proof-bgra") {
        let out = args.get(2).cloned().unwrap_or_else(|| "present-proof-bgra.ppm".into());
        match present::present_proof_bgra(1200, 1920, 60) {
            Ok((rgba, presented, elapsed)) => {
                let mut ppm = format!("P6\n1200 1920\n255\n").into_bytes();
                for px in rgba.chunks_exact(4) { ppm.extend_from_slice(&px[..3]); }
                match std::fs::write(&out, &ppm) {
                    Ok(()) => println!("present-proof-bgra 1200x1920 presented={presented} 60 frames upload+render+readback in {elapsed:.3}s ({:.1} fps sink-side) -> {out}", 60.0/elapsed),
                    Err(e) => eprintln!("present-proof-bgra write {out}: {e}"),
                }
            }
            Err(e) => eprintln!("present-proof-bgra failed: {e}"),
        }
        return true;
    }
    if args.get(1).map(|a| a.as_str()) != Some("present-proof") {
        return false;
    }
    let out = args.get(2).cloned().unwrap_or_else(|| "present-proof.ppm".into());
    match present::present_proof_synthetic(1920, 1080, 60) {
        Ok((rgba, presented, elapsed)) => {
            let mut ppm = format!("P6\n1920 1080\n255\n").into_bytes();
            for px in rgba.chunks_exact(4) { ppm.extend_from_slice(&px[..3]); }
            match std::fs::write(&out, &ppm) {
                Ok(()) => println!("present-proof 1920x1080 presented={presented} 60 frames upload+render+readback in {elapsed:.3}s ({:.1} fps sink-side) -> {out}", 60.0/elapsed),
                Err(e) => eprintln!("present-proof write {out}: {e}"),
            }
        }
        Err(e) => eprintln!("present-proof failed: {e}"),
    }
    true
}

/// Renderer mode per screen (per-tile selection is the same switch at
/// tile granularity once tiles render individually). Avery 2026-12-22:
/// Blitz/wgpu for SSR tiles that need no JS, WKWebView fallback for
/// JS/input tiles and anything Blitz renders wrong. Same Mu HTML both
/// modes; no bespoke tile copies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Renderer {
    Blitz,
    Webview,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Config {
    url: String,
    title: String,
    renderer: Renderer,
    screens: Vec<String>,
    base: String,
}

fn config_from_env(get: impl Fn(&str) -> Option<String>) -> Config {
    let url = match get("CANVAS_MU_URL") {
        Some(u) if !u.trim().is_empty() => u,
        _ => {
            let base = get("CANVAS_MU_BASE")
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "http://127.0.0.1:8897".to_string());
            let screen = get("CANVAS_MU_SCREEN")
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "neo".to_string());
            format!("{}/?screen={}", base.trim_end_matches('/'), screen)
        }
    };
    let title = get("CANVAS_MU_TITLE")
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Canvas".to_string());
    // Default webview until the Blitz spike proves Mission fidelity;
    // CANVAS_MU_RENDERER=blitz opts in per screen.
    let renderer = match get("CANVAS_MU_RENDERER").as_deref() {
        Some("blitz") => Renderer::Blitz,
        _ => Renderer::Webview,
    };
    let base = get("CANVAS_MU_BASE")
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "http://127.0.0.1:8897".to_string())
        .trim_end_matches('/')
        .to_string();
    let screens = get("CANVAS_MU_SCREENS")
        .map(|v| {
            v.split(',')
                .map(|x| x.trim().to_string())
                .filter(|x| !x.is_empty())
                .collect()
        })
        .unwrap_or_default();
    Config { url, title, renderer, screens, base }
}

/// Env getter with CANVAS_MU_SCREEN pinned to one display's screen, so
/// each window's shell/launcher/home/desktops target its own screen.
#[cfg(target_os = "macos")]
fn screen_env(screen: &str) -> impl Fn(&str) -> Option<String> + '_ {
    move |k: &str| {
        if k == "CANVAS_MU_SCREEN" {
            Some(screen.to_string())
        } else {
            std::env::var(k).ok()
        }
    }
}

/// Pull-through cache for Mu assets (background first): fetch from the
/// VFS-backed origin on first need, cache under ~/Library/Caches, serve
/// from cache thereafter with conditional revalidation (ETag /
/// Last-Modified via curl). Origin hiccups fall back to the cached copy.
/// Origin: CANVAS_MU_BG_URL, default the canvas-share mirror of
/// vfs://mycelium/projects/canvas/backgrounds/mission.jpg.
#[cfg(target_os = "macos")]
fn pull_through_background() -> Option<std::path::PathBuf> {
    let origin = std::env::var("CANVAS_MU_BG_URL")
        .unwrap_or_else(|_| "http://127.0.0.1:8897/backgrounds/mission.jpg".to_string());
    let home = std::env::var("HOME").ok()?;
    let dir = std::path::PathBuf::from(home).join("Library/Caches/dev.fpl.canvas.mu");
    std::fs::create_dir_all(&dir).ok()?;
    let file = dir.join("mission.jpg");
    let etag_file = dir.join("mission.etag");
    let mut cmd = std::process::Command::new("/usr/bin/curl");
    cmd.args(["-sS", "--max-time", "10", "-o"])
        .arg(dir.join("mission.jpg.tmp"))
        .args(["-D", "-"]);
    if file.exists() {
        if let Ok(etag) = std::fs::read_to_string(&etag_file) {
            cmd.args(["-H", &format!("If-None-Match: {}", etag.trim())]);
        }
    }
    cmd.arg(&origin);
    match cmd.output() {
        Ok(out) => {
            let headers = String::from_utf8_lossy(&out.stdout).to_string();
            if headers.contains(" 304") && file.exists() {
                eprintln!("canvas-mu-host: background cache hit (304 revalidated) {}", file.display());
                let _ = std::fs::remove_file(dir.join("mission.jpg.tmp"));
            } else if headers.contains(" 200") {
                if let Some(line) = headers.lines().find(|l| l.to_lowercase().starts_with("etag:")) {
                    let _ = std::fs::write(&etag_file, line[5..].trim());
                }
                let _ = std::fs::rename(dir.join("mission.jpg.tmp"), &file);
                eprintln!("canvas-mu-host: background cache miss, pulled {} -> {}", origin, file.display());
            } else if file.exists() {
                eprintln!("canvas-mu-host: background origin unavailable, serving cache {}", file.display());
            }
        }
        Err(e) => eprintln!("canvas-mu-host: background fetch failed ({e}), cache fallback"),
    }
    file.exists().then_some(file)
}

/// Launcher overlay script with catalog + audience substituted.
/// Catalog: CANVAS_LAUNCHER_CATALOG file (JSON AppEntry array, see
/// canvas-core launcher) wins; otherwise a small honest default of
/// verified Mu pages plus named spores in their known state — never
/// fixture tiles pretending to be installed apps.
/// Audience: CANVAS_LAUNCHER_AUDIENCE=private|shared|tv (default
/// private on a personal laptop/desk; shared/TV hide private apps,
/// TV cannot open the launcher at all).
fn launcher_script(get: impl Fn(&str) -> Option<String>) -> String {
    let catalog = get("CANVAS_LAUNCHER_CATALOG")
        .and_then(|path| std::fs::read_to_string(path).ok())
        .filter(|s| s.trim_start().starts_with('['))
        .unwrap_or_else(|| {
            let base = get("CANVAS_MU_BASE")
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "http://127.0.0.1:8897".to_string());
            let base = base.trim_end_matches('/');
            let screen = get("CANVAS_MU_SCREEN")
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "neo".to_string());
            format!(
                r#"[
 {{"id":"canvas.mission","name":"Mission","summary":"Mission control","surface":"mu","health":"healthy","running":true,"private":false,"target":"{base}/mission-{screen}?screen={screen}"}},
 {{"id":"canvas.fpl","name":"FPL","summary":"FPL desktop","surface":"mu","health":"healthy","running":false,"private":false,"target":"{base}/fpl-{screen}?screen={screen}"}},
 {{"id":"dev.fungos.deadwax","name":"Deadwax","summary":"Music / now playing · canvas on Studio","surface":"mu","health":"healthy","running":true,"private":true,"host":"Studio","target":"{base}/deadwax?screen={screen}"}},
 {{"id":"dev.fungos.scribe-ui","name":"Scribe","summary":"Conversations · web UI running, scribe.myc route 502","surface":"web","health":"degraded","running":true,"private":true,"host":"Studio/Neo","target":"http://127.0.0.1:8088/"}},
 {{"id":"dev.fungos.weeper","name":"Weeper","summary":"Beeper client · native only, no canvas surface yet","surface":"native","health":"degraded","running":false,"private":true,"host":"Studio/Neo","target":""}},
 {{"id":"dev.fpl.synesthesia","name":"Synesthesia","summary":"Modular / PedalKernel · spore not installed yet","surface":"web","health":"missing","running":false,"private":true,"host":"Studio daemon","target":""}},
 {{"id":"fpl.twenty","name":"Twenty","summary":"CRM · signed + active","surface":"web","health":"healthy","running":true,"private":true,"host":"batty","target":"https://twenty.fpl.dev/"}},
 {{"id":"dev.fungos.prometheus","name":"Prometheus","summary":"Fleet metrics","surface":"web","health":"healthy","running":true,"private":false,"host":"agora/pris/batty","target":"https://prom.myc/"}},
 {{"id":"dev.fungos.files","name":"Files","summary":"VFS files","surface":"web","health":"healthy","running":true,"private":true,"host":"agora","target":"https://files.myc/"}},
 {{"id":"dev.fungos.vnc","name":"VNC","summary":"Remote desktop · owner only","surface":"web","health":"healthy","running":true,"private":true,"host":"agora","target":""}},
 {{"id":"dev.fungos.marbles","name":"Marbles","summary":"Boards · native, unsigned/inactive","surface":"native","health":"degraded","running":false,"private":true,"host":"Studio/agora","target":""}},
 {{"id":"dev.fungos.terminal","name":"Terminal","summary":"Fleet terminal · fpl-mux agora/pris/batty + S22 serial","surface":"web","health":"healthy","running":true,"private":true,"host":"agora/pris/batty/Neo-serial","target":"http://127.0.0.1:8899/"}},
 {{"id":"dev.fungos.store","name":"Store","summary":"Spore store","surface":"mu","health":"healthy","running":false,"private":false,"host":"Studio/agora","target":""}},
 {{"id":"dev.fungos.inbox","name":"Inbox","summary":"Unibus inbox","surface":"mu","health":"healthy","running":false,"private":true,"host":"Studio/agora","target":""}}
]"#
            )
        });
    let audience = audience(&get);
    include_str!("launcher.js")
        .replace("__CANVAS_LAUNCHER_CATALOG__", &catalog)
        .replace("__CANVAS_LAUNCHER_AUDIENCE__", &format!("\"{audience}\""))
}

/// Audience shared by launcher + DE shell: private|shared|tv.
fn audience(get: &impl Fn(&str) -> Option<String>) -> &'static str {
    match get("CANVAS_LAUNCHER_AUDIENCE").as_deref() {
        Some("shared") => "shared",
        Some("tv") => "tv",
        _ => "private",
    }
}

fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// DE top-shell script (shell.js) with config substituted. Persistent
/// bar + back stack + shortcuts + session restore across every surface
/// in this webview; navigates this window only, never select+poll.
/// Env: CANVAS_SHELL=0 disables; CANVAS_SHELL_TERMINAL / _AGENTS /
/// _DIRECTORS override surface URLs; CANVAS_SHELL_DESKTOPS is a comma
/// list of desktop ids (default the 7 *-neo desktops, Cmd-1..7);
/// CANVAS_SHELL_RESTORE=0 or an explicit CANVAS_MU_URL disables
/// last-surface restore on relaunch. CANVAS_SHELL_GRADE
/// (tests|built|ran|e2e) + CANVAS_SHELL_BACKING (live|fixture|cached|
/// stale) badge the shell honestly; CANVAS_SHELL_BACKGROUNDS is a
/// JSON object {desktop:{url,scope}} for personalized shell
/// backgrounds (personal scope never resolves on shared/tv, enforced
/// in shell.js). `nonce` is per-launch so the
/// shell can tell a fresh launch from in-session navigation.
fn shell_script(get: impl Fn(&str) -> Option<String>, nonce: &str) -> Option<String> {
    if get("CANVAS_SHELL").as_deref() == Some("0") {
        return None;
    }
    let base = get("CANVAS_MU_BASE")
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "http://127.0.0.1:8897".to_string());
    let base = base.trim_end_matches('/');
    let screen = get("CANVAS_MU_SCREEN")
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "neo".to_string());
    let terminal = get("CANVAS_SHELL_TERMINAL")
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "http://127.0.0.1:8899/".to_string());
    let agents = get("CANVAS_SHELL_AGENTS")
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "http://127.0.0.1:8901/".to_string());
    let directors = get("CANVAS_SHELL_DIRECTORS")
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "http://127.0.0.1:8901/api/directors".to_string());
    // Restore only fires on the screen-root URL, so an explicit
    // CANVAS_MU_URL to a specific surface is never overridden.
    let restore = get("CANVAS_SHELL_RESTORE").as_deref() != Some("0");
    let desktop_ids: Vec<String> = get("CANVAS_SHELL_DESKTOPS")
        .map(|s| {
            s.split(',')
                .map(|d| d.trim().to_string())
                .filter(|d| !d.is_empty())
                .collect()
        })
        .filter(|v: &Vec<String>| !v.is_empty())
        .unwrap_or_else(|| {
            ["mission", "fpl", "personal", "mycelium", "wagar", "puget", "ohm"]
                .iter()
                .map(|s| s.to_string())
                .collect()
        });
    let desktops = desktop_ids
        .iter()
        .map(|id| {
            let name = if id == "fpl" {
                "FPL".to_string()
            } else {
                let mut c = id.chars();
                match c.next() {
                    Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                    None => id.clone(),
                }
            };
            format!(
                "{{\"id\":\"{}\",\"name\":\"{}\",\"target\":\"{}/{}-{}?screen={}\",\"private\":{}}}",
                json_escape(id),
                json_escape(&name),
                json_escape(base),
                json_escape(id),
                json_escape(&screen),
                json_escape(&screen),
                id == "personal"
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let grade_env = get("CANVAS_SHELL_GRADE");
    let grade = match grade_env.as_deref() {
        Some(g @ ("tests" | "built" | "ran" | "e2e")) => g,
        _ => "tests",
    };
    let backing_env = get("CANVAS_SHELL_BACKING");
    let backing = match backing_env.as_deref() {
        Some(b @ ("live" | "fixture" | "cached" | "stale")) => b,
        _ => "live",
    };
    // Backgrounds JSON is operator-supplied config; accept only a
    // JSON object shape, else fall back to none (dark shell).
    let backgrounds = get("CANVAS_SHELL_BACKGROUNDS")
        .map(|v| v.trim().to_string())
        .filter(|v| v.starts_with('{') && v.ends_with('}'))
        .unwrap_or_else(|| "{}".to_string());
    let config = format!(
        "{{\"base\":\"{}\",\"screen\":\"{}\",\"audience\":\"{}\",\"terminal\":\"{}\",\"agents\":\"{}\",\"directors\":\"{}\",\"nonce\":\"{}\",\"restore\":{},\"grade\":\"{}\",\"backing\":\"{}\",\"backgrounds\":{},\"home\":\"{}/mission-{}?screen={}\",\"desktops\":[{}]}}",
        json_escape(base),
        json_escape(&screen),
        audience(&get),
        json_escape(&terminal),
        json_escape(&agents),
        json_escape(&directors),
        json_escape(nonce),
        restore,
        grade,
        backing,
        backgrounds,
        json_escape(base),
        json_escape(&screen),
        json_escape(&screen),
        desktops
    );
    Some(include_str!("shell.js").replace("__CANVAS_SHELL_CONFIG__", &config))
}

/// Dark per-role fallback shown by the navigation delegate when a load
/// fails (U56: dataless page files on Studio reset the connection and
/// WKWebView painted its white error page). Never white; retries the
/// screen URL itself so recovery needs no host timer.
fn fallback_html(screen: &str, url: &str) -> String {
    let role = match screen {
        "studio-1" => "Studio 1 · Focus",
        "studio-2" => "Studio 2 · Companion",
        "studio-3" => "Studio 3 · Overview",
        other => other,
    };
    format!(
        "<!doctype html><html><head><meta charset=utf-8><style>\
         html,body{{background:#000;color:#9fd8e8;margin:0;height:100%;\
         font-family:-apple-system,sans-serif;display:flex;align-items:center;\
         justify-content:center}}\
         .ring{{width:72px;height:72px;border-radius:50%;\
         border:2px solid rgba(0,229,255,.25);border-top-color:#00e5ff;\
         margin:0 auto 18px;animation:s 2.4s linear infinite}}\
         @keyframes s{{to{{transform:rotate(360deg)}}}}\
         .t{{text-align:center;font-size:15px;letter-spacing:.14em}}\
         .s{{text-align:center;font-size:12px;opacity:.55;margin-top:6px;\
         letter-spacing:.08em}}</style></head><body><div>\
         <div class=ring></div><div class=t>{role}</div>\
         <div class=s>reconnecting…</div></div>\
         <script>setTimeout(function(){{location.href={url:?}}},4000)</script>\
         </body></html>"
    )
}

#[cfg(target_os = "macos")]
mod nav_delegate {
    use super::fallback_html;
    use objc2::rc::Retained;
    use objc2::{declare_class, mutability, ClassType, DeclaredClass};
    use objc2_foundation::{NSError, NSObject, NSObjectProtocol, NSString, NSURL};
    use objc2_web_kit::{WKNavigation, WKNavigationDelegate, WKWebView};
    use std::cell::Cell;

    pub struct Ivars {
        pub screen: String,
        pub url: String,
        failures: Cell<u32>,
    }

    declare_class!(
        pub struct NavDelegate;

        unsafe impl ClassType for NavDelegate {
            type Super = NSObject;
            type Mutability = mutability::InteriorMutable;
            const NAME: &'static str = "CanvasNavDelegate";
        }

        impl DeclaredClass for NavDelegate {
            type Ivars = Ivars;
        }

        unsafe impl NSObjectProtocol for NavDelegate {}

        unsafe impl WKNavigationDelegate for NavDelegate {
            #[method(webView:didFailProvisionalNavigation:withError:)]
            unsafe fn webView_didFailProvisionalNavigation_withError(
                &self,
                web_view: &WKWebView,
                _navigation: Option<&WKNavigation>,
                error: &NSError,
            ) {
                self.on_fail(web_view, error);
            }

            #[method(webView:didFailNavigation:withError:)]
            unsafe fn webView_didFailNavigation_withError(
                &self,
                web_view: &WKWebView,
                _navigation: Option<&WKNavigation>,
                error: &NSError,
            ) {
                self.on_fail(web_view, error);
            }

            #[method(webViewWebContentProcessDidTerminate:)]
            unsafe fn webViewWebContentProcessDidTerminate(&self, web_view: &WKWebView) {
                eprintln!(
                    "canvas-mu-host: web content process terminated {}; reloading {}",
                    self.ivars().screen,
                    self.ivars().url
                );
                self.show_fallback(web_view);
            }
        }
    );

    impl NavDelegate {
        pub fn new(screen: String, url: String) -> Retained<Self> {
            let this = Self::alloc().set_ivars(Ivars {
                screen,
                url,
                failures: Cell::new(0),
            });
            unsafe { objc2::msg_send_id![super(this), init] }
        }

        fn on_fail(&self, web_view: &WKWebView, error: &NSError) {
            // -999 = cancelled (superseded navigation); not a failure.
            if error.code() == -999 {
                return;
            }
            let n = self.ivars().failures.get() + 1;
            self.ivars().failures.set(n);
            eprintln!(
                "canvas-mu-host: navigation failed {} (#{n}) code={} {}; dark fallback",
                self.ivars().screen,
                error.code(),
                error.localizedDescription()
            );
            self.show_fallback(web_view);
        }

        fn show_fallback(&self, web_view: &WKWebView) {
            let html = fallback_html(&self.ivars().screen, &self.ivars().url);
            let base = unsafe { NSURL::URLWithString(&NSString::from_str(&self.ivars().url)) };
            unsafe {
                web_view.loadHTMLString_baseURL(&NSString::from_str(&html), base.as_deref())
            };
        }
    }
}

#[cfg(target_os = "macos")]
fn main() {
    use objc2::rc::Retained;
        use objc2_app_kit::{
        NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSView,
        NSWindow, NSWindowStyleMask,
    };
    use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize, NSString, NSURLRequest, NSURL};
    use objc2_web_kit::{WKWebView, WKWebViewConfiguration};

    if present_proof_cli() { return; }
    let cfg = config_from_env(|k| std::env::var(k).ok());
    // U59a tile embed: intent server 127.0.0.1:8919 + per-window
    // overlay (overlay.rs). Hidden until a moonlight launch intent.
    let tile_hub = std::sync::Arc::new(tile::TileHub::new());
    {
        let hub = std::sync::Arc::clone(&tile_hub);
        std::thread::spawn(move || tile::serve(hub));
    }
    let bg_cache = pull_through_background();
    if cfg.renderer == Renderer::Blitz {
        eprintln!("canvas-mu-host: blitz mode requested; spike not yet landed, falling back to webview");
    }
    let mtm = MainThreadMarker::new().expect("main thread");
    let app = NSApplication::sharedApplication(mtm);
    unsafe { app.setActivationPolicy(NSApplicationActivationPolicy::Regular);

    // Displays left-to-right by frame origin (Studio: studio-1,
    // studio-2 main, studio-3 vertical). Single-window mode keeps the
    // Neo laptop stage geometry.
    let mut displays: Vec<NSRect> = objc2_app_kit::NSScreen::screens(mtm)
        .iter()
        .map(|d| d.visibleFrame())
        .collect();
    displays.sort_by(|a, b| {
        a.origin
            .x
            .partial_cmp(&b.origin.x)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    eprintln!("canvas-mu-host: {} displays", displays.len());
    for f in &displays {
        eprintln!(
            "  display origin=({},{}) size={}x{}",
            f.origin.x, f.origin.y, f.size.width, f.size.height
        );
    }
    let style = NSWindowStyleMask::Titled
        | NSWindowStyleMask::Closable
        | NSWindowStyleMask::Miniaturizable
        | NSWindowStyleMask::Resizable;
    // (screen, url, title, frame, center?) per window.
    let mut jobs: Vec<(String, String, String, NSRect, bool)> = Vec::new();
    if cfg.screens.is_empty() {
        let screen = std::env::var("CANVAS_MU_SCREEN")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "neo".to_string());
        jobs.push((
            screen,
            cfg.url.clone(),
            cfg.title.clone(),
            NSRect::new(NSPoint::new(80.0, 80.0), NSSize::new(1204.0, 753.0)),
            true,
        ));
    } else {
        for (i, screen) in cfg.screens.iter().enumerate() {
            let frame = displays.get(i).copied().unwrap_or_else(|| {
                NSRect::new(NSPoint::new(80.0, 80.0), NSSize::new(1204.0, 753.0))
            });
            jobs.push((
                screen.clone(),
                format!("{}/?screen={}", cfg.base, screen),
                format!("{} {}", cfg.title, screen),
                frame,
                false,
            ));
        }
    }
    for (screen, url_s, title, frame, center) in jobs {
        let window: Retained<NSWindow> = NSWindow::initWithContentRect_styleMask_backing_defer(
            mtm.alloc(),
            frame,
            style,
            NSBackingStoreType::NSBackingStoreBuffered,
            false,
        );
        window.setTitle(&NSString::from_str(&title));
        window.setBackgroundColor(Some(&objc2_app_kit::NSColor::blackColor()));
        window.setReleasedWhenClosed(false);
        let config = WKWebViewConfiguration::new();
        if let Some(path) = &bg_cache {
            let css = format!(
                "html,body{{background:#000 url('file://{}') center/cover fixed no-repeat !important;}}",
                path.display()
            );
            let js = format!(
                "var s=document.createElement('style');s.textContent={:?};document.documentElement.appendChild(s);",
                css
            );
            let script = unsafe {
                objc2_web_kit::WKUserScript::initWithSource_injectionTime_forMainFrameOnly(
                    mtm.alloc(),
                    &NSString::from_str(&js),
                    objc2_web_kit::WKUserScriptInjectionTime::AtDocumentStart,
                    true,
                )
            };
            unsafe { config.userContentController().addUserScript(&script) };
        }
        // Launcher + DE shell, per-screen config (home/desktops/badge
        // target this display's registered screen only).
        {
            let js = launcher_script(screen_env(&screen));
            let script = unsafe {
                objc2_web_kit::WKUserScript::initWithSource_injectionTime_forMainFrameOnly(
                    mtm.alloc(),
                    &NSString::from_str(&js),
                    objc2_web_kit::WKUserScriptInjectionTime::AtDocumentStart,
                    true,
                )
            };
            unsafe { config.userContentController().addUserScript(&script) };
        }
        {
            let nonce = format!(
                "{}-{}-{}",
                std::process::id(),
                screen,
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0)
            );
            if let Some(js) = shell_script(screen_env(&screen), &nonce) {
                let script = unsafe {
                    objc2_web_kit::WKUserScript::initWithSource_injectionTime_forMainFrameOnly(
                        mtm.alloc(),
                        &NSString::from_str(&js),
                        objc2_web_kit::WKUserScriptInjectionTime::AtDocumentStart,
                        true,
                    )
                };
                config.userContentController().addUserScript(&script);
                eprintln!("canvas-mu-host: DE shell injected {screen} (nonce {nonce})");
            }
        }
        let webview: Retained<WKWebView> =
            WKWebView::initWithFrame_configuration(mtm.alloc(), frame, &config);
        webview.setAutoresizingMask(
            objc2_app_kit::NSAutoresizingMaskOptions::NSViewWidthSizable
                | objc2_app_kit::NSAutoresizingMaskOptions::NSViewHeightSizable,
        );
        webview.setUnderPageBackgroundColor(Some(&objc2_app_kit::NSColor::blackColor()));
        // U56 host layer: failed loads show the dark per-role fallback
        // and retry, never WebKit's white error page. Delegate is
        // weak in WKWebView; leak it with the window/webview below.
        let delegate = nav_delegate::NavDelegate::new(screen.clone(), url_s.clone());
        unsafe {
            webview.setNavigationDelegate(Some(objc2::runtime::ProtocolObject::from_ref(
                &*delegate,
            )))
        };
        std::mem::forget(delegate);
        let url = NSURL::URLWithString(&NSString::from_str(&url_s)).expect("valid screen url");
        let request = NSURLRequest::requestWithURL(&url);
        webview.loadRequest(&request);
        // U59a: container holds Mu webview + tile overlay above it.
        // Overlay frame starts as the window frame, hidden; tick
        // moves it to the intent rect on launch. Nav delegate,
        // fullscreen, and shell behavior are unchanged.
        let container: Retained<NSView> = NSView::initWithFrame(mtm.alloc(), frame);
        container.setAutoresizingMask(
            objc2_app_kit::NSAutoresizingMaskOptions::NSViewWidthSizable
                | objc2_app_kit::NSAutoresizingMaskOptions::NSViewHeightSizable,
        );
        container.addSubview(&webview);
        let tile_view = overlay::TileView::new(
            mtm,
            std::sync::Arc::clone(&tile_hub),
            screen.clone(),
            frame,
        );
        container.addSubview(&tile_view);
        eprintln!("canvas-mu-host: tile overlay ready {screen} (hidden)");
        window.setContentView(Some(&container));
        std::mem::forget(container);
        std::mem::forget(tile_view);
        if center {
            window.makeKeyAndOrderFront(None);
            window.center();
        } else {
            window.setFrame_display(frame, true);
            window.setCollectionBehavior(
                objc2_app_kit::NSWindowCollectionBehavior::CanJoinAllSpaces
                    | objc2_app_kit::NSWindowCollectionBehavior::FullScreenPrimary,
            );
            window.orderFrontRegardless();
            // U56b: multi-screen desks are true fullscreen per display
            // (Dec 23 state). A windowed relaunch left studio-2's
            // portrait window in an inactive Space, absent from
            // /screens. CANVAS_MU_FULLSCREEN=0 opts out.
            if std::env::var("CANVAS_MU_FULLSCREEN").as_deref() != Ok("0") {
                window.toggleFullScreen(None);
            }
        }
        eprintln!("canvas-mu-host: window {title} -> {url_s}");
        std::mem::forget(window);
        std::mem::forget(webview);
    }
    app.activate();
    app.run(); }
}

#[cfg(not(target_os = "macos"))]
fn main() {
    if present_proof_cli() { return; }
    eprintln!("canvas-mu-host is a macOS native host; nothing to run here");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: std::collections::HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |k| map.get(k).cloned()
    }

    #[test]
    fn defaults_to_neo_screen_on_local_share() {
        let c = config_from_env(env(&[]));
        assert_eq!(c.url, "http://127.0.0.1:8897/?screen=neo");
        assert_eq!(c.title, "Canvas");
    }

    #[test]
    fn renderer_defaults_webview_blitz_opt_in() {
        assert_eq!(config_from_env(env(&[])).renderer, Renderer::Webview);
        assert_eq!(
            config_from_env(env(&[("CANVAS_MU_RENDERER", "blitz")])).renderer,
            Renderer::Blitz
        );
    }

    #[test]
    fn screens_parse_multi_display() {
        let c = config_from_env(env(&[("CANVAS_MU_SCREENS", "studio-1, studio-2,studio-3")]));
        assert_eq!(c.screens, vec!["studio-1", "studio-2", "studio-3"]);
        assert_eq!(c.base, "http://127.0.0.1:8897");
        assert!(config_from_env(env(&[])).screens.is_empty());
    }

    #[test]
    fn full_url_wins() {
        let c = config_from_env(env(&[("CANVAS_MU_URL", "https://canvas.myc/?screen=tv")]));
        assert_eq!(c.url, "https://canvas.myc/?screen=tv");
    }

    #[test]
    fn launcher_default_catalog_names_spores_honestly() {
        let js = launcher_script(env(&[]));
        for name in ["Deadwax", "Scribe", "Weeper", "Synesthesia"] {
            assert!(js.contains(name), "{name}");
        }
        assert!(js.contains("\"health\":\"missing\""));
        assert!(!js.contains("__CANVAS_LAUNCHER_"));
        assert!(js.contains("\"private\""));
    }

    #[test]
    fn launcher_audience_tv_and_shared() {
        assert!(launcher_script(env(&[("CANVAS_LAUNCHER_AUDIENCE", "tv")])).contains("\"tv\""));
        assert!(
            launcher_script(env(&[("CANVAS_LAUNCHER_AUDIENCE", "shared")])).contains("\"shared\"")
        );
        // Unknown audience fails to private only on personal host default;
        // shared surfaces must set it explicitly (documented in fn).
        assert!(launcher_script(env(&[("CANVAS_LAUNCHER_AUDIENCE", "bogus")])).contains("\"private\""));
    }

    #[test]
    fn shell_script_config_and_desktops() {
        let js = shell_script(env(&[]), "nonce-1").expect("shell on by default");
        assert!(!js.contains("__CANVAS_SHELL_CONFIG__"));
        for needle in [
            "\"screen\":\"neo\"",
            "\"audience\":\"private\"",
            "\"nonce\":\"nonce-1\"",
            "\"restore\":true",
            "\"grade\":\"tests\"",
            "\"backing\":\"live\"",
            "\"backgrounds\":{}",
            "\"id\":\"mission\"",
            "\"name\":\"FPL\"",
            "/personal-neo?screen=neo\",\"private\":true",
            "\"terminal\":\"http://127.0.0.1:8899/\"",
            "\"agents\":\"http://127.0.0.1:8901/\"",
            "canvas-shell paint",
        ] {
            assert!(js.contains(needle), "{needle}");
        }
    }

    #[test]
    fn shell_disable_restore_and_audience() {
        assert!(shell_script(env(&[("CANVAS_SHELL", "0")]), "n").is_none());
        let no_restore = shell_script(env(&[("CANVAS_SHELL_RESTORE", "0")]), "n").unwrap();
        assert!(no_restore.contains("\"restore\":false"));
        let tv = shell_script(env(&[("CANVAS_LAUNCHER_AUDIENCE", "tv")]), "n").unwrap();
        assert!(tv.contains("\"audience\":\"tv\""));
        let custom = shell_script(
            env(&[("CANVAS_SHELL_DESKTOPS", "mission,fpl"), ("CANVAS_MU_SCREEN", "studio-1")]),
            "n",
        )
        .unwrap();
        assert!(custom.contains("/fpl-studio-1?screen=studio-1"));
        let graded = shell_script(
            env(&[
                ("CANVAS_SHELL_GRADE", "ran"),
                ("CANVAS_SHELL_BACKING", "fixture"),
                ("CANVAS_SHELL_BACKGROUNDS", "{\"personal\":{\"url\":\"boat.jpg\"}}"),
            ]),
            "n",
        )
        .unwrap();
        assert!(graded.contains("\"grade\":\"ran\""));
        assert!(graded.contains("\"backing\":\"fixture\""));
        assert!(graded.contains("boat.jpg"));
        let bogus = shell_script(
            env(&[("CANVAS_SHELL_GRADE", "live!!"), ("CANVAS_SHELL_BACKGROUNDS", "[]")]),
            "n",
        )
        .unwrap();
        assert!(bogus.contains("\"grade\":\"tests\""));
        assert!(bogus.contains("\"backgrounds\":{}"));
        assert!(!custom.contains("\"id\":\"ohm\""));
    }

    #[test]
    fn fallback_is_dark_per_role_and_retries() {
        let html = fallback_html("studio-2", "http://127.0.0.1:8897/?screen=studio-2");
        assert!(html.contains("background:#000"));
        assert!(html.contains("Studio 2 · Companion"));
        assert!(html.contains("location.href=\"http://127.0.0.1:8897/?screen=studio-2\""));
        assert!(!html.contains("#fff"));
        assert!(fallback_html("studio-1", "u").contains("Studio 1 · Focus"));
        assert!(fallback_html("studio-3", "u").contains("Studio 3 · Overview"));
    }

    #[test]
    fn base_and_screen_compose_without_double_slash() {
        let c = config_from_env(env(&[
            ("CANVAS_MU_BASE", "http://127.0.0.1:8897/"),
            ("CANVAS_MU_SCREEN", "studio-1"),
        ]));
        assert_eq!(c.url, "http://127.0.0.1:8897/?screen=studio-1");
    }
}
