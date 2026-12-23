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
    fn base_and_screen_compose_without_double_slash() {
        let c = config_from_env(env(&[
            ("CANVAS_MU_BASE", "http://127.0.0.1:8897/"),
            ("CANVAS_MU_SCREEN", "studio-1"),
        ]));
        assert_eq!(c.url, "http://127.0.0.1:8897/?screen=studio-1");
    }
}
