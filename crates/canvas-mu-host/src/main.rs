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
//!   CANVAS_MU_TITLE  default Canvas

mod target_id;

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
    Config { url, title, renderer }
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
    // Semantic target-ids first: launcher + shell stamp data-target-id
    // from window.__canvasTargetIds (Canvas 100x T1).
    let script = format!("{}\n{}", include_str!("target-ids.js"), include_str!("launcher.js"));
    script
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
    Some(
        format!("{}\n{}", include_str!("target-ids.js"), include_str!("shell.js"))
            .replace("__CANVAS_SHELL_CONFIG__", &config),
    )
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

    let cfg = config_from_env(|k| std::env::var(k).ok());
    let bg_cache = pull_through_background();
    if cfg.renderer == Renderer::Blitz {
        eprintln!("canvas-mu-host: blitz mode requested; spike not yet landed, falling back to webview");
    }
    let mtm = MainThreadMarker::new().expect("main thread");
    let app = NSApplication::sharedApplication(mtm);
    unsafe { app.setActivationPolicy(NSApplicationActivationPolicy::Regular);

    // Laptop stage: half the 2408x1506 Retina panel, matching the
    // registered neo screen render size.
    let frame = NSRect::new(NSPoint::new(80.0, 80.0), NSSize::new(1204.0, 753.0));
    let style = NSWindowStyleMask::Titled
        | NSWindowStyleMask::Closable
        | NSWindowStyleMask::Miniaturizable
        | NSWindowStyleMask::Resizable;
    let window: Retained<NSWindow> = {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            mtm.alloc(),
            frame,
            style,
            NSBackingStoreType::NSBackingStoreBuffered,
            false,
        )
    };
    window.setTitle(&NSString::from_str(&cfg.title));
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
    // Spore launcher overlay (Cmd-K / corner button), same injection
    // path as the background so it exists before first paint — no
    // white flash, no extra webview (~55-60MB saved vs dedicated).
    {
        let js = launcher_script(|k| std::env::var(k).ok());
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
    // DE top shell, same injection path: persistent bar/back/shortcuts
    // on Mu pages, terminal, and agent surfaces alike.
    {
        let nonce = format!(
            "{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        if let Some(js) = shell_script(|k| std::env::var(k).ok(), &nonce) {
            let script = unsafe {
                objc2_web_kit::WKUserScript::initWithSource_injectionTime_forMainFrameOnly(
                    mtm.alloc(),
                    &NSString::from_str(&js),
                    objc2_web_kit::WKUserScriptInjectionTime::AtDocumentStart,
                    true,
                )
            };
            config.userContentController().addUserScript(&script);
            eprintln!("canvas-mu-host: DE shell injected (nonce {nonce})");
        }
    }
    let webview: Retained<WKWebView> = {
        WKWebView::initWithFrame_configuration(mtm.alloc(), frame, &config)
    };
    // Fill the window on resize.
    webview.setAutoresizingMask(
        objc2_app_kit::NSAutoresizingMaskOptions::NSViewWidthSizable
            | objc2_app_kit::NSAutoresizingMaskOptions::NSViewHeightSizable,
    );
    webview.setUnderPageBackgroundColor(Some(&objc2_app_kit::NSColor::blackColor()));
    let url = NSURL::URLWithString(&NSString::from_str(&cfg.url))
        .expect("valid CANVAS_MU_URL");
    let request = NSURLRequest::requestWithURL(&url);
    webview.loadRequest(&request);

    let content: &NSView = &webview;
    window.setContentView(Some(content));
    window.makeKeyAndOrderFront(None);
    window.center();
    app.activate();
    // Keep the window + webview alive for the app's lifetime.
    std::mem::forget(window);
    std::mem::forget(webview);
    app.run(); }
}

#[cfg(not(target_os = "macos"))]
fn main() {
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
    fn base_and_screen_compose_without_double_slash() {
        let c = config_from_env(env(&[
            ("CANVAS_MU_BASE", "http://127.0.0.1:8897/"),
            ("CANVAS_MU_SCREEN", "studio-1"),
        ]));
        assert_eq!(c.url, "http://127.0.0.1:8897/?screen=studio-1");
    }
}
