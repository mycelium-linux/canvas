//! Loopback-only mobile canary for the Hysteresis attention views.
//!
//! Identity is FPL SSO (`https://sso.fpl.dev`), not a tailnet or cookie-only
//! assumption. The host performs the authorization-code + PKCE exchange,
//! validates the principal through userinfo, enforces the configured scope ACL
//! server-side, and only then asks the Soil Mu renderer for HTML. The Rust host
//! owns auth/ACL and argv transport; layout and text are Soil.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MU_TEMPLATE: &str = include_str!("../../../canvas-web/mobile/mu_mobile.soil");
const LIVE_JS: &str = include_str!("../../../canvas-web/mobile/live.js");
const MU_SURFACE_HTML: &str = include_str!("../../../canvas-web/mobile/mu_surface_page.html");
const MU_SURFACE_JS: &str = include_str!("../../../canvas-web/mobile/mu_surface_page.js");
const MU_WIDGET_HTML: &str = include_str!("../../../canvas-web/mobile/mu_widget_page.html");
const MU_WIDGET_JS: &str = include_str!("../../../canvas-web/mobile/mu_widget_page.js");
const BRIEFING_HTML: &str = include_str!("../../../canvas-web/mobile/briefing_page.html");
const VIEW_FILES: &[(&str, &str)] = &[
    ("mission_control", "mission-control.json"),
    ("desktop", "desktop.json"),
    ("project", "project.json"),
    ("resource", "resource.json"),
];
const DEFAULT_RENDER_SPORE: &str = "hysteresis-render";
const SOIL_RENDER_SOURCES: &[&str] = &[
    "core/prelude.soil",
    "core/ui.soil",
    "std/bindings/wasi-cli.soil",
];

#[derive(Debug, Clone, Deserialize)]
struct ScopePolicy {
    #[serde(default)]
    allowed_emails: Vec<String>,
    #[serde(default)]
    allowed_companies: Vec<String>,
    #[serde(default)]
    allowed_teams: Vec<String>,
    #[serde(default)]
    resource_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct Config {
    issuer: String,
    client_id: String,
    client_secret: String,
    redirect_uri: String,
    #[serde(default = "default_cookie")]
    cookie_name: String,
    #[serde(default = "default_ttl")]
    session_ttl_secs: u64,
    #[serde(default)]
    scopes: BTreeMap<String, ScopePolicy>,
}

fn default_cookie() -> String {
    "canvas_sid".into()
}

fn default_ttl() -> u64 {
    3600
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Session {
    email: String,
    subject: String,
    claims: Value,
    expires_at: u64,
}

#[derive(Debug, Clone)]
struct Pending {
    verifier: String,
    scope: String,
    created_at: u64,
}

const CACHE_FRESH_MS: u64 = 15_000;
const CACHE_MAX_ENTRIES: usize = 64;

#[derive(Clone, Serialize, Deserialize)]
struct CacheEntry {
    value: Value,
    fetched_at_ms: u64,
}

#[derive(Debug, Clone)]
struct RenderConfig {
    /// Loam executable resolved from CLI/env/PATH; never a hardcoded worktree path.
    loam: PathBuf,
    /// Optional explicit Loam package root; None uses Loam's configured roots.
    loam_root: Option<PathBuf>,
    /// Installed compiled Soil Wasm render spore/command run by Loam.
    render_spore: String,
    /// Self-hosted Soil compiler Wasm artifact expected for offline compilation.
    /// It is diagnostic only: the render path never shells out to a compiler.
    compiler_wasm: PathBuf,
}

impl RenderConfig {
    fn from_env() -> Self {
        let loam = std::env::var_os("HYSTERESIS_LOAM")
            .or_else(|| std::env::var_os("LOAM"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("loam"));
        let loam_root = std::env::var_os("HYSTERESIS_LOAM_ROOT").map(PathBuf::from);
        let render_spore = std::env::var("HYSTERESIS_RENDER_SPORE")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_RENDER_SPORE.to_string());
        Self {
            loam,
            loam_root,
            render_spore,
            compiler_wasm: default_compiler_wasm(),
        }
    }
}

fn default_compiler_wasm() -> PathBuf {
    if let Some(path) = std::env::var_os("SOIL_COMPILER_WASM") {
        return PathBuf::from(path);
    }
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))
        })
        .unwrap_or_else(|| PathBuf::from(".local/share"));
    let bin = data.join("soil/current/bin");
    for name in ["soil-compiler.wasm", "soil-compiler-v0.0.1.wasm"] {
        let candidate = bin.join(name);
        if candidate.is_file() {
            return candidate;
        }
    }
    bin.join("soil-compiler-v0.0.1.wasm")
}

struct State {
    config: Config,
    views: PathBuf,
    soil_root: PathBuf,
    render: RenderConfig,
    bundle_cmd: Option<PathBuf>,
    briefing_dir: PathBuf,
    backgrounds_dir: PathBuf,
    cache: Mutex<HashMap<String, CacheEntry>>,
    cache_path: PathBuf,
    inflight: Mutex<HashSet<String>>,
    refresh_locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    sessions: Mutex<HashMap<String, Session>>,
    sessions_path: PathBuf,
    pending: Mutex<HashMap<String, Pending>>,
    allow_test_session: bool,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut bind = "127.0.0.1:8897".to_string();
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let mut config_path = home.join(".config/canvas-hysteresis/canary.json");
    let mut views = home.join(".config/dock/canvas/views/hysteresis");
    let mut soil_root = std::env::var_os("SOIL_ROOT")
        .or_else(|| std::env::var_os("HYSTERESIS_SOIL_ROOT"))
        .map(PathBuf::from);
    let mut render = RenderConfig::from_env();
    let mut allow_test_session = false;
    let mut bundle_cmd: Option<PathBuf> = std::env::var_os("HYSTERESIS_BUNDLE_CMD").map(PathBuf::from);
    let mut briefing_dir = std::env::var_os("CANVAS_BRIEFING_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share/canvas-briefing"));
    // Desktop backgrounds are canonical in VFS (vfs://fpl/canvas/backgrounds/);
    // hysteresis serves that exact path so TV/desktop hosts fetch by VFS name.
    // Files are materialized into this dir by the VFS sync/publisher lane.
    let mut backgrounds_dir = std::env::var_os("CANVAS_BACKGROUNDS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share/canvas-backgrounds"));

    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--bind" => {
                index += 1;
                bind = args.get(index).ok_or("--bind requires an address")?.clone();
            }
            "--config" => {
                index += 1;
                config_path = PathBuf::from(args.get(index).ok_or("--config requires a path")?);
            }
            "--views" => {
                index += 1;
                views = PathBuf::from(args.get(index).ok_or("--views requires a path")?);
            }
            "--soil-root" => {
                index += 1;
                soil_root = Some(PathBuf::from(
                    args.get(index).ok_or("--soil-root requires a path")?,
                ));
            }
            "--render-spore" => {
                index += 1;
                render.render_spore = args
                    .get(index)
                    .ok_or("--render-spore requires a command name")?
                    .clone();
            }
            "--loam" => {
                index += 1;
                render.loam = PathBuf::from(args.get(index).ok_or("--loam requires a path")?);
            }
            "--loam-root" => {
                index += 1;
                render.loam_root = Some(PathBuf::from(
                    args.get(index).ok_or("--loam-root requires a path")?,
                ));
            }
            "--compiler-wasm" => {
                index += 1;
                render.compiler_wasm = PathBuf::from(
                    args.get(index).ok_or("--compiler-wasm requires a path")?,
                );
            }
            "--bundle-cmd" => {
                index += 1;
                bundle_cmd = Some(PathBuf::from(args.get(index).ok_or("--bundle-cmd requires a path")?));
            }
            "--briefing-dir" => {
                index += 1;
                briefing_dir = PathBuf::from(args.get(index).ok_or("--briefing-dir requires a path")?);
            }
            "--backgrounds-dir" => {
                index += 1;
                backgrounds_dir =
                    PathBuf::from(args.get(index).ok_or("--backgrounds-dir requires a path")?);
            }
            "--allow-test-session" => allow_test_session = true,
            other => return Err(format!("unknown argument {other}").into()),
        }
        index += 1;
    }
    if !bind.starts_with("127.0.0.1:") && !bind.starts_with("localhost:") {
        return Err("refusing non-loopback bind; Frontdoor owns ingress".into());
    }

    let config_text = fs::read_to_string(&config_path)
        .map_err(|error| format!("cannot read {}: {error}", config_path.display()))?;
    let config: Config = serde_json::from_str(&config_text)
        .map_err(|error| format!("invalid {}: {error}", config_path.display()))?;
    if config.scopes.is_empty() {
        return Err("canary config has no scope ACLs".into());
    }

    let soil_root = soil_root.ok_or(
        "--soil-root, SOIL_ROOT, or HYSTERESIS_SOIL_ROOT is required; hardcoded worktree paths are not used",
    )?;

    let cache_path = home.join(".cache/canvas-hysteresis/mobile-cache.json");
    if let Some(parent) = cache_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let initial_cache: HashMap<String, CacheEntry> = fs::read_to_string(&cache_path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    let sessions_path = home.join(".cache/canvas-hysteresis/sessions.json");
    let initial_sessions: HashMap<String, Session> = fs::read_to_string(&sessions_path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    let now_ms = now_secs();
    let initial_sessions: HashMap<String, Session> = initial_sessions
        .into_iter()
        .filter(|(_, session)| session.expires_at > now_ms)
        .collect();
    let state = Arc::new(State {
        config,
        views,
        soil_root,
        render,
        bundle_cmd,
        briefing_dir,
        backgrounds_dir,
        cache: Mutex::new(initial_cache),
        cache_path,
        inflight: Mutex::new(HashSet::new()),
        refresh_locks: Mutex::new(HashMap::new()),
        sessions: Mutex::new(initial_sessions),
        sessions_path,
        pending: Mutex::new(HashMap::new()),
        allow_test_session,
    });

    let listener = TcpListener::bind(&bind)?;
    println!(
        "canvas-mobile-canary (FPL SSO + Soil Mu) listening on http://{bind} auth={} test_session={allow_test_session}",
        state.config.issuer
    );
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let state = state.clone();
                std::thread::spawn(move || {
                    let _ = handle(stream, state);
                });
            }
            Err(error) => eprintln!("accept: {error}"),
        }
    }
    Ok(())
}

fn handle(mut stream: TcpStream, state: Arc<State>) -> Result<(), Box<dyn std::error::Error>> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let peer_is_loopback = stream
        .peer_addr()
        .map(|addr| addr.ip().is_loopback())
        .unwrap_or(false);
    let mut buffer = [0u8; 32768];
    let read = stream.read(&mut buffer)?;
    if read == 0 {
        return Ok(());
    }
    let request = String::from_utf8_lossy(&buffer[..read]);
    let mut lines = request.lines();
    let line = lines.next().unwrap_or_default();
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let target = parts.next().unwrap_or("/");
    let mut headers = HashMap::new();
    for line in lines {
        if line.is_empty() {
            break;
        }
        if let Some((key, value)) = line.split_once(':') {
            headers.insert(key.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }
    if method != "GET" && method != "POST" {
        return respond(&mut stream, 405, "text/plain", b"method not allowed", &[]);
    }
    let (path, query) = split_target(target);
    let cookies = headers
        .get("cookie")
        .map(|value| parse_cookies(value))
        .unwrap_or_default();
    let session = cookies
        .get(&state.config.cookie_name)
        .and_then(|sid| get_session(&state, sid));
    let now = now_secs();

    match path.as_str() {
        "/mu-surface" => respond_html(&mut stream, 200, MU_SURFACE_HTML.to_string()),
        "/mu-surface.js" => respond(&mut stream, 200, "application/javascript; charset=utf-8", MU_SURFACE_JS.as_bytes(), &[]),
        "/mu-widget" => respond_html(&mut stream, 200, MU_WIDGET_HTML.to_string()),
        "/mu-widget.js" => respond(&mut stream, 200, "application/javascript; charset=utf-8", MU_WIDGET_JS.as_bytes(), &[]),
        "/briefing" | "/briefing/page" | "/briefing.html" => respond_html(&mut stream, 200, BRIEFING_HTML.to_string()),
        "/briefing-manifest" | "/briefing/manifest" => {
            let path = state.briefing_dir.join("manifest.json");
            match fs::read(&path) {
                Ok(bytes) => respond(&mut stream, 200, "application/json; charset=utf-8", &bytes, &[]),
                Err(error) => respond(&mut stream, 404, "text/plain", format!("briefing manifest unavailable: {error}").as_bytes(), &[]),
            }
        }
        p if p.starts_with("/vfs/fpl/canvas/backgrounds/") => {
            // Exact VFS path the TV host fetches (DesktopIdentity.backgroundVfsUrl).
            // Allowlist only: no directory traversal, no arbitrary VFS reads.
            let name = &p["/vfs/fpl/canvas/backgrounds/".len()..];
            const ALLOWED: &[&str] = &[
                "fpl.png",
                "mycelium.png",
                "ohm.png",
                "puget.png",
                "puget-mixing-desk.png",
                "personal.png",
            ];
            if !ALLOWED.contains(&name) {
                return respond(&mut stream, 404, "text/plain", b"unknown background", &[]);
            }
            // Puget pointer moved to the mixing-desk file in VFS; serve the
            // materialized puget.png bytes for that name too.
            let file = if name == "puget-mixing-desk.png" { "puget.png" } else { name };
            match fs::read(state.backgrounds_dir.join(file)) {
                Ok(bytes) => respond(&mut stream, 200, "image/png", &bytes, &[]),
                Err(error) => respond(
                    &mut stream,
                    404,
                    "text/plain",
                    format!("background unavailable: {error}").as_bytes(),
                    &[],
                ),
            }
        }
        "/favicon.ico" => respond(&mut stream, 204, "image/x-icon", b"", &[]),
        "/health" => {
            let body = json!({"ok": true, "auth": "FPL SSO", "issuer": state.config.issuer});
            respond_json(&mut stream, 200, &body)
        }
        "/mobile-live.js" => respond(&mut stream, 200, "application/javascript; charset=utf-8", LIVE_JS.as_bytes(), &[]),
        p if p.starts_with("/briefing/audio/") || p.starts_with("/briefing-audio/") => {
            let name = if let Some(name) = p.strip_prefix("/briefing-audio/") { name } else { &p["/briefing/audio/".len()..] };
            if name.is_empty() || name.len() > 128 || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-') {
                return respond(&mut stream, 400, "text/plain", b"invalid audio name", &[]);
            }
            let path = state.briefing_dir.join("audio").join(name);
            match fs::read(&path) {
                Ok(bytes) => {
                    let mime = if name.ends_with(".mp3") { "audio/mpeg" } else { "audio/wav" };
                    respond(&mut stream, 200, mime, &bytes, &[])
                }
                Err(error) => respond(&mut stream, 404, "text/plain", format!("briefing audio unavailable: {error}").as_bytes(), &[]),
            }
        }
        "/auth/login" => {
            let scope = query
                .get("scope")
                .cloned()
                .unwrap_or_else(|| "mission_control".into());
            if !state.config.scopes.contains_key(&scope) {
                return respond_html(
                    &mut stream,
                    400,
                    error_page("Unknown scope", "The requested scope is not configured."),
                );
            }
            let authorize = authorize_url(&state, &scope, now);
            redirect_with_cookie(&mut stream, &authorize, "")
        }
        "/auth/callback" => {
            let Some(code) = query.get("code") else {
                return respond_html(
                    &mut stream,
                    400,
                    error_page("SSO callback failed", "Missing authorization code."),
                );
            };
            let Some(state_param) = query.get("state") else {
                return respond_html(
                    &mut stream,
                    400,
                    error_page("SSO callback failed", "Missing state."),
                );
            };
            let pending = state.pending.lock().unwrap().remove(state_param);
            let Some(pending) = pending else {
                return respond_html(
                    &mut stream,
                    400,
                    error_page("SSO callback failed", "Unknown or expired state."),
                );
            };
            if now.saturating_sub(pending.created_at) > 600 {
                return respond_html(
                    &mut stream,
                    400,
                    error_page("SSO callback failed", "State expired."),
                );
            }
            let principal = match finish_login(&state, code, &pending.verifier) {
                Ok(principal) => principal,
                Err(error) => {
                    return respond_html(
                        &mut stream,
                        502,
                        error_page("SSO token exchange failed", &error),
                    );
                }
            };
            let sid = random_token(32);
            state.sessions.lock().unwrap().insert(
                sid.clone(),
                Session {
                    email: principal.email,
                    subject: principal.subject,
                    claims: principal.claims,
                    expires_at: now + state.config.session_ttl_secs,
                },
            );
            persist_sessions(&state);
            let cookie = format!(
                "{}={sid}; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age={}",
                state.config.cookie_name, state.config.session_ttl_secs
            );
            redirect_with_cookie(
                &mut stream,
                &format!("/?scope={}", urlencode(&pending.scope)),
                &cookie,
            )
        }
        "/logout" => {
            if let Some(sid) = cookies.get(&state.config.cookie_name) {
                state.sessions.lock().unwrap().remove(sid);
                persist_sessions(&state);
            }
            respond(
                &mut stream,
                200,
                "text/html; charset=utf-8",
                signed_out_page().as_bytes(),
                &[format!(
                    "Set-Cookie: {}=; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age=0",
                    state.config.cookie_name
                )],
            )
        }
        "/api/me" => {
            let Some(session) = session else {
                return respond_json(&mut stream, 401, &json!({"error":"unauthorized"}));
            };
            respond_json(
                &mut stream,
                200,
                &json!({
                    "email": session.email,
                    "subject": session.subject,
                    "claims": session.claims,
                    "expires_at": session.expires_at,
                }),
            )
        }
        "/api/views" => {
            let Some(session) = session else {
                return respond_json(&mut stream, 401, &json!({"error":"unauthorized"}));
            };
            let project = query.get("project").map(String::as_str);
            let bundle = authorized_bundle(&state, &session, project, None);
            if bundle.is_empty() {
                return respond_json(
                    &mut stream,
                    403,
                    &json!({"error":"forbidden","detail":"no scope ACL match"}),
                );
            }
            respond_json(&mut stream, 200, &json!({"views": bundle, "missing": []}))
        }
        "/test/session" if state.allow_test_session && peer_is_loopback => {
            let email = query
                .get("email")
                .cloned()
                .unwrap_or_else(|| "test@example.invalid".into());
            let company = query.get("company").cloned().unwrap_or_default();
            let team = query.get("team").cloned().unwrap_or_default();
            let resource = query.get("resource").cloned().unwrap_or_default();
            let scope = query
                .get("scope")
                .cloned()
                .unwrap_or_else(|| "mission_control".into());
            let claims = json!({
                "email": email,
                "companies": if company.is_empty() { vec![] } else { vec![company] },
                "teams": if team.is_empty() { vec![] } else { vec![team] },
                "resources": if resource.is_empty() { vec![] } else { vec![resource] },
                "test_principal": true,
            });
            let sid = random_token(32);
            state.sessions.lock().unwrap().insert(
                sid.clone(),
                Session {
                    email: email.clone(),
                    subject: format!("test:{email}"),
                    claims,
                    expires_at: now + state.config.session_ttl_secs,
                },
            );
            persist_sessions(&state);
            let cookie = format!(
                "{}={sid}; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age={}",
                state.config.cookie_name, state.config.session_ttl_secs
            );
            redirect_with_cookie(
                &mut stream,
                &format!("/?scope={}", urlencode(&scope)),
                &cookie,
            )
        }
        "/" | "/index.html" => {
            let scope = query
                .get("scope")
                .cloned()
                .unwrap_or_else(|| "mission_control".into());
            let Some(session) = session else {
                return redirect_with_cookie(
                    &mut stream,
                    &format!("/auth/login?scope={}", urlencode(&scope)),
                    "",
                );
            };
            if !state.config.scopes.contains_key(&scope)
                || !session_allowed(&state, &session, &scope)
            {
                return respond_html(
                    &mut stream,
                    403,
                    error_page(
                        "Forbidden",
                        &format!("{} is not authorized for {}.", scope, session.email),
                    ),
                );
            }
            let project = query.get("project").map(String::as_str);
            let page = query
                .get("page")
                .cloned()
                .unwrap_or_else(|| "overview".into());
            let bundle = authorized_bundle(&state, &session, project, Some(&scope));
            match render_soil(&state, &scope, &page, &bundle) {
                Ok(html) => respond_html(&mut stream, 200, html),
                Err(error) => {
                    respond_html(&mut stream, 500, error_page("Soil render failed", &error))
                }
            }
        }
        _ => respond(&mut stream, 404, "text/plain", b"not found", &[]),
    }
}

fn authorize_url(state: &State, scope: &str, now: u64) -> String {
    let state_param = random_token(24);
    let verifier = random_token(48);
    let challenge = pkce_challenge(&verifier);
    state.pending.lock().unwrap().insert(
        state_param.clone(),
        Pending {
            verifier,
            scope: scope.to_string(),
            created_at: now,
        },
    );
    format!(
        "{}/authorize?response_type=code&client_id={}&redirect_uri={}&scope={}&state={}&code_challenge={}&code_challenge_method=S256",
        state.config.issuer.trim_end_matches('/'),
        urlencode(&state.config.client_id),
        urlencode(&state.config.redirect_uri),
        urlencode("openid email profile"),
        urlencode(&state_param),
        urlencode(&challenge),
    )
}

fn signed_out_page() -> String {
    "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>Canvas · Signed out</title><style>body{margin:0;min-height:100dvh;display:grid;place-items:center;background:#0b0d10;color:#eef2f5;font:16px -apple-system,BlinkMacSystemFont,system-ui;padding:24px}a{color:#5ce1c2}</style></head><body><main><h1>Signed out</h1><p><a href=\"/\">Return to sign in</a></p></main></body></html>".to_string()
}

struct Principal {
    email: String,
    subject: String,
    claims: Value,
}

fn finish_login(state: &State, code: &str, verifier: &str) -> Result<Principal, String> {
    let token_url = format!("{}/token", state.config.issuer.trim_end_matches('/'));
    let token_body = format!(
        "url = \"{token_url}\"\n\
         silent\n\
         show-error\n\
         fail-with-body\n\
         max-time = 20\n\
         request = \"POST\"\n\
         data = \"grant_type=authorization_code\"\n\
         data = \"code={}\"\n\
         data = \"redirect_uri={}\"\n\
         data = \"client_id={}\"\n\
         data = \"client_secret={}\"\n\
         data = \"code_verifier={}\"\n",
        urlencode(code),
        urlencode(&state.config.redirect_uri),
        urlencode(&state.config.client_id),
        urlencode(&state.config.client_secret),
        urlencode(verifier),
    );
    let token_text = curl_stdin(&token_body)?;
    let token: Value = serde_json::from_str(&token_text)
        .map_err(|error| format!("invalid token response: {error}"))?;
    let access = token
        .get("access_token")
        .and_then(Value::as_str)
        .ok_or("token response has no access_token")?;
    let id_token = token.get("id_token").and_then(Value::as_str);

    let userinfo_url = format!("{}/userinfo", state.config.issuer.trim_end_matches('/'));
    let userinfo_body = format!(
        "url = \"{userinfo_url}\"\n\
         silent\n\
         show-error\n\
         fail-with-body\n\
         max-time = 20\n\
         header = \"Authorization: Bearer {access}\"\n"
    );
    let userinfo_text = curl_stdin(&userinfo_body)?;
    let mut claims: Value = serde_json::from_str(&userinfo_text)
        .map_err(|error| format!("invalid userinfo response: {error}"))?;

    if let Some(id_token) = id_token {
        let id_claims = decode_jwt_payload(id_token)?;
        if let Some(issuer) = id_claims.get("iss").and_then(Value::as_str)
            && issuer.trim_end_matches('/') != state.config.issuer.trim_end_matches('/')
        {
            return Err("id_token issuer mismatch".into());
        }
        if let Some(aud) = id_claims.get("aud") {
            let accepted = aud.as_str() == Some(state.config.client_id.as_str())
                || aud.as_array().is_some_and(|values| {
                    values
                        .iter()
                        .any(|value| value.as_str() == Some(state.config.client_id.as_str()))
                });
            if !accepted {
                return Err("id_token audience mismatch".into());
            }
        }
        if let Some(exp) = id_claims.get("exp").and_then(Value::as_u64)
            && exp <= now_secs()
        {
            return Err("id_token expired".into());
        }
        if claims.get("email").is_none() {
            if let (Some(email), Some(subject)) = (
                id_claims.get("email").and_then(Value::as_str),
                id_claims.get("sub").and_then(Value::as_str),
            ) {
                claims["email"] = json!(email);
                claims["sub"] = json!(subject);
            }
        }
    }

    let email = claims
        .get("email")
        .and_then(Value::as_str)
        .ok_or("userinfo has no email")?
        .to_ascii_lowercase();
    if claims.get("email_verified").and_then(Value::as_bool) == Some(false) {
        return Err("userinfo reports email_verified=false".into());
    }
    let subject = claims
        .get("sub")
        .and_then(Value::as_str)
        .unwrap_or(&email)
        .to_string();
    Ok(Principal {
        email,
        subject,
        claims,
    })
}

fn decode_jwt_payload(token: &str) -> Result<Value, String> {
    let payload = token.split('.').nth(1).ok_or("id_token has no payload")?;
    let bytes = URL_SAFE_NO_PAD
        .decode(payload)
        .map_err(|error| format!("id_token payload is not base64url: {error}"))?;
    serde_json::from_slice(&bytes).map_err(|error| format!("id_token payload is not JSON: {error}"))
}

fn curl_stdin(config: &str) -> Result<String, String> {
    let mut child = Command::new("curl")
        .args(["--config", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("cannot run curl: {error}"))?;
    child
        .stdin
        .as_mut()
        .ok_or("curl stdin unavailable")?
        .write_all(config.as_bytes())
        .map_err(|error| format!("cannot write curl config: {error}"))?;
    let output = child
        .wait_with_output()
        .map_err(|error| format!("curl wait failed: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "curl failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    String::from_utf8(output.stdout).map_err(|error| format!("curl output is not UTF-8: {error}"))
}

fn cache_key(session: &Session, scope: &str, project: Option<&str>) -> String {
    format!("{}|{}|{}", session.email, scope, project.unwrap_or(""))
}

fn cache_lock(state: &State, key: &str) -> Arc<Mutex<()>> {
    let mut locks = state.refresh_locks.lock().unwrap();
    locks.entry(key.to_string()).or_insert_with(|| Arc::new(Mutex::new(()))).clone()
}

fn cached_value(state: &State, key: &str) -> Option<(Value, u64)> {
    let cache = state.cache.lock().unwrap();
    cache.get(key).map(|entry| (entry.value.clone(), entry.fetched_at_ms))
}

fn persist_cache(state: &State) {
    let cache = state.cache.lock().unwrap();
    if let Ok(text) = serde_json::to_string(&*cache) {
        let temporary = state.cache_path.with_extension("tmp");
        if fs::write(&temporary, text).is_ok() {
            let _ = fs::set_permissions(&temporary, std::os::unix::fs::PermissionsExt::from_mode(0o600));
            let _ = fs::rename(&temporary, &state.cache_path);
        }
    }
}

fn persist_sessions(state: &State) {
    let sessions = state.sessions.lock().unwrap();
    if let Ok(text) = serde_json::to_string(&*sessions) {
        let temporary = state.sessions_path.with_extension("tmp");
        if fs::write(&temporary, text).is_ok() {
            let _ = fs::set_permissions(&temporary, std::os::unix::fs::PermissionsExt::from_mode(0o600));
            let _ = fs::rename(&temporary, &state.sessions_path);
        }
    }
}

fn store_cache(state: &State, key: &str, value: Value, fetched_at_ms: u64) {
    {
        let mut cache = state.cache.lock().unwrap();
        if cache.len() >= CACHE_MAX_ENTRIES && !cache.contains_key(key) {
            if let Some(oldest) = cache.iter().min_by_key(|(_, entry)| entry.fetched_at_ms).map(|(key, _)| key.clone()) {
                cache.remove(&oldest);
            }
        }
        cache.insert(key.to_string(), CacheEntry { value, fetched_at_ms });
    }
    persist_cache(state);
}

fn with_cache_meta(mut value: Value, state: &str, fetched_at_ms: u64, age_ms: u64) -> Value {
    if let Some(object) = value.as_object_mut() {
        object.insert("cache".into(), json!({
            "state": state,
            "fetched_at_ms": fetched_at_ms,
            "age_ms": age_ms,
        }));
        object.insert("refresh_label".into(), json!(if state == "stale" {
            "stale · refreshing"
        } else {
            "live · 15s refresh"
        }));
    }
    value
}

fn spawn_refresh(state: Arc<State>, key: String, scope: String, project: Option<String>) {
    std::thread::spawn(move || {
        let lock = cache_lock(&state, &key);
        let _guard = lock.lock().unwrap();
        match run_bundle(&state, &scope, project.as_deref()) {
            Ok(value) => store_cache(&state, &key, value, now_secs() * 1000),
            Err(error) => eprintln!("background bundle {scope}: {error}"),
        }
        state.inflight.lock().unwrap().remove(&key);
    });
}

fn maybe_prewarm_project(state: &Arc<State>, session: &Session, scope: &str) {
    if scope != "desktop" {
        return;
    }
    let project_key = cache_key(session, "project", Some("verk-social-1"));
    if cached_value(state, &project_key).is_some() {
        return;
    }
    let mut inflight = state.inflight.lock().unwrap();
    if inflight.insert(project_key.clone()) {
        drop(inflight);
        spawn_refresh(state.clone(), project_key, "project".to_string(), Some("verk-social-1".to_string()));
    }
}

fn dynamic_view(state: &Arc<State>, session: &Session, scope: &str, project: Option<&str>) -> Result<Value, String> {
    let key = cache_key(session, scope, project);
    let now = now_secs() * 1000;
    if let Some((value, fetched_at)) = cached_value(state, &key) {
        let age = now.saturating_sub(fetched_at);
        if age <= CACHE_FRESH_MS {
            maybe_prewarm_project(state, session, scope);
            return Ok(with_cache_meta(value, "fresh", fetched_at, age));
        }
        let mut inflight = state.inflight.lock().unwrap();
        if inflight.insert(key.clone()) {
            drop(inflight);
            spawn_refresh(state.clone(), key, scope.to_string(), project.map(ToOwned::to_owned));
        }
        return Ok(with_cache_meta(value, "stale", fetched_at, age));
    }
    // Cold miss: one caller builds the key; other callers wait for the same key.
    let lock = cache_lock(state, &key);
    let _guard = lock.lock().unwrap();
    if let Some((value, fetched_at)) = cached_value(state, &key) {
        let age = now.saturating_sub(fetched_at);
        return Ok(with_cache_meta(value, if age <= CACHE_FRESH_MS { "fresh" } else { "stale" }, fetched_at, age));
    }
    let value = run_bundle(state, scope, project)?;
    let fetched_at = now_secs() * 1000;
    store_cache(state, &key, value.clone(), fetched_at);
    maybe_prewarm_project(state, session, scope);
    Ok(with_cache_meta(value, "fresh", fetched_at, 0))
}

fn run_bundle(state: &State, scope: &str, project: Option<&str>) -> Result<Value, String> {
    let Some(command) = state.bundle_cmd.as_ref() else {
        return Err("no bundle command configured".into());
    };
    let child = Command::new(command)
        .arg("--scope")
        .arg(scope)
        .arg("--project")
        .arg(project.unwrap_or("verk-social-1"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("start Hysteresis bundle: {error}"))?;
    let output = child
        .wait_with_output()
        .map_err(|error| format!("wait for Hysteresis bundle: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "Hysteresis bundle failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("invalid Hysteresis bundle JSON: {error}"))
}

fn authorized_bundle(
    state: &Arc<State>,
    session: &Session,
    project: Option<&str>,
    only: Option<&str>,
) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    for (key, file) in VIEW_FILES {
        if only.is_some_and(|requested| requested != *key) {
            continue;
        }
        if !session_allowed(state, session, key) {
            continue;
        }
        if state.bundle_cmd.is_some() && matches!(*key, "desktop" | "project") {
            match dynamic_view(state, session, key, project) {
                Ok(value) => {
                    out.insert((*key).to_string(), value);
                }
                Err(error) => eprintln!("live bundle {key}: {error}"),
            }
            continue;
        }
        match fs::read_to_string(state.views.join(file)) {
            Ok(text) => match serde_json::from_str::<Value>(&text) {
                Ok(value) => {
                    out.insert((*key).to_string(), value);
                }
                Err(error) => eprintln!("invalid view {file}: {error}"),
            },
            Err(error) => eprintln!("missing view {file}: {error}"),
        }
    }
    out
}

fn session_allowed(state: &State, session: &Session, scope: &str) -> bool {
    let Some(policy) = state.config.scopes.get(scope) else {
        return false;
    };
    if policy
        .allowed_emails
        .iter()
        .any(|email| email.eq_ignore_ascii_case(&session.email))
    {
        return true;
    }
    let mut values = Vec::new();
    collect_claim_strings(&session.claims, &mut values);
    let matched = |allowed: &[String]| {
        allowed
            .iter()
            .any(|want| values.iter().any(|value| value.eq_ignore_ascii_case(want)))
    };
    if matched(&policy.allowed_companies) || matched(&policy.allowed_teams) {
        if let Some(resource_id) = &policy.resource_id {
            return matched(std::slice::from_ref(resource_id));
        }
        return true;
    }
    false
}

fn collect_claim_strings(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(text) => out.push(text.clone()),
        Value::Array(items) => {
            for item in items {
                collect_claim_strings(item, out);
            }
        }
        Value::Object(map) => {
            for item in map.values() {
                collect_claim_strings(item, out);
            }
        }
        _ => {}
    }
}

fn soil_source_from(soil_root: &Path) -> Result<String, String> {
    let mut source = String::new();
    for relative in SOIL_RENDER_SOURCES {
        let path = soil_root.join(relative);
        let content = fs::read_to_string(&path)
            .map_err(|error| format!("Soil input missing: {} ({error})", path.display()))?;
        source.push_str(&content);
        if !source.ends_with('\n') {
            source.push('\n');
        }
    }
    let hysteresis = soil_root.join("lib/hysteresis.soil");
    if hysteresis.is_file() {
        let content = fs::read_to_string(&hysteresis)
            .map_err(|error| format!("Soil input unreadable: {} ({error})", hysteresis.display()))?;
        source.push_str(&content);
        if !source.ends_with('\n') {
            source.push('\n');
        }
    }
    source.push_str(MU_TEMPLATE);
    Ok(source)
}

fn render_via_loam(
    config: &RenderConfig,
    source: &str,
    scope: &str,
    page: &str,
    payload: &str,
) -> Result<String, String> {
    let mut command = Command::new(&config.loam);
    command.arg("run");
    if let Some(root) = &config.loam_root {
        command.arg("--root").arg(root);
    }
    command
        .arg(&config.render_spore)
        .arg(scope)
        .arg(page)
        .arg(payload)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|error| {
        format!(
            "loam_not_found: cannot start Loam `{}`: {error}",
            config.loam.display()
        )
    })?;
    // Write on a thread: a Loam that exits early (missing render spore)
    // closes stdin, and a broken pipe there must not mask the typed
    // classification of its stderr below. Writing inline could also
    // deadlock against a child filling its stdout/stderr pipes.
    let mut stdin = child.stdin.take();
    let source = source.to_owned();
    let writer = std::thread::spawn(move || -> Result<(), String> {
        if let Some(stdin) = stdin.as_mut() {
            match stdin.write_all(source.as_bytes()) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => {}
                Err(error) => {
                    return Err(format!(
                        "render_spore_failed: write Soil source to Loam: {error}"
                    ));
                }
            }
        }
        Ok(())
    });
    let output = child
        .wait_with_output()
        .map_err(|error| format!("render_spore_failed: wait for Loam: {error}"))?;
    let write_result = writer
        .join()
        .unwrap_or_else(|_| Err("render_spore_failed: Soil source writer panicked".into()));
    if output.status.success() {
        write_result?;
    }
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let root = config
            .loam_root
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "default Loam roots".to_string());
        if stderr.contains("unknown command") {
            return Err(format!(
                "render_spore_unavailable: Loam render spore `{}` is not installed (loam={}, root={}); install the precompiled Soil Wasm render spore with `loam install`; self-hosted compiler Wasm artifact {} at {}; no native soil-lang compiler is invoked at render time: {stderr}",
                config.render_spore,
                config.loam.display(),
                root,
                if config.compiler_wasm.is_file() { "present" } else { "absent" },
                config.compiler_wasm.display(),
            ));
        }
        return Err(format!(
            "render_spore_failed: Loam render spore `{}` exited with {}: {stderr}",
            config.render_spore, output.status
        ));
    }
    String::from_utf8(output.stdout)
        .map_err(|error| format!("render_spore_failed: Soil output is not UTF-8: {error}"))
}

fn render_soil(
    state: &State,
    scope: &str,
    page: &str,
    bundle: &BTreeMap<String, Value>,
) -> Result<String, String> {
    let source = soil_source_from(&state.soil_root)?;
    let payload = json!({"views": bundle}).to_string();
    render_via_loam(&state.render, &source, scope, page, &payload)
}

fn get_session(state: &State, sid: &str) -> Option<Session> {
    let (session, expired) = {
        let mut sessions = state.sessions.lock().unwrap();
        let session = sessions.get(sid)?.clone();
        if session.expires_at <= now_secs() {
            sessions.remove(sid);
            (None, true)
        } else {
            (Some(session), false)
        }
    };
    if expired {
        persist_sessions(state);
    }
    session
}

fn split_target(target: &str) -> (String, HashMap<String, String>) {
    let (path, raw_query) = target.split_once('?').unwrap_or((target, ""));
    let mut query = HashMap::new();
    for pair in raw_query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        query.insert(percent_decode(key), percent_decode(value));
    }
    (path.to_string(), query)
}

fn parse_cookies(value: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for part in value.split(';') {
        if let Some((key, value)) = part.trim().split_once('=') {
            out.insert(key.trim().into(), value.trim().into());
        }
    }
    out
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("");
                if let Ok(byte) = u8::from_str_radix(hex, 16) {
                    out.push(byte);
                    index += 3;
                } else {
                    out.push(bytes[index]);
                    index += 1;
                }
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn urlencode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn random_token(bytes: usize) -> String {
    let mut buffer = vec![0u8; bytes];
    if let Ok(mut file) = fs::File::open("/dev/urandom") {
        let _ = file.read_exact(&mut buffer);
    }
    buffer.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn pkce_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn redirect_with_cookie(
    stream: &mut TcpStream,
    location: &str,
    cookie: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut headers = vec![format!("Location: {location}")];
    if !cookie.is_empty() {
        headers.push(format!("Set-Cookie: {cookie}"));
    }
    respond(stream, 302, "text/plain", b"", &headers)
}

fn error_page(title: &str, detail: &str) -> String {
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>{title}</title></head><body style=\"font:16px system-ui;background:#0b0d10;color:#eef2f5;padding:24px\"><h1>{title}</h1><p>{detail}</p></body></html>"
    )
}

fn respond_json(
    stream: &mut TcpStream,
    status: u16,
    value: &Value,
) -> Result<(), Box<dyn std::error::Error>> {
    let body = value.to_string();
    respond(
        stream,
        status,
        "application/json; charset=utf-8",
        body.as_bytes(),
        &[],
    )
}

fn respond_html(
    stream: &mut TcpStream,
    status: u16,
    body: String,
) -> Result<(), Box<dyn std::error::Error>> {
    respond(
        stream,
        status,
        "text/html; charset=utf-8",
        body.as_bytes(),
        &[],
    )
}

fn respond(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
    extra_headers: &[String],
) -> Result<(), Box<dyn std::error::Error>> {
    let reason = match status {
        200 => "OK",
        302 => "Found",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        405 => "Method Not Allowed",
        404 => "Not Found",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        _ => "Error",
    };
    let mut head = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Cache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\n\
         Referrer-Policy: no-referrer\r\n\
         Content-Security-Policy: default-src 'self'; style-src 'self' 'unsafe-inline'; script-src 'self'; img-src 'self' data:; connect-src 'self'; frame-ancestors 'none'\r\n\
         Connection: close\r\n",
        body.len()
    );
    for header in extra_headers {
        head.push_str(header);
        head.push_str("\r\n");
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()?;
    Ok(())
}


#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn fake_loam(dir: &Path, body: &str) -> PathBuf {
        let path = dir.join("loam");
        let temp = dir.join("loam.tmp");
        fs::write(&temp, format!("#!/bin/sh\n{body}\n")).unwrap();
        let mut permissions = fs::metadata(&temp).unwrap().permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&temp, permissions).unwrap();
        fs::rename(&temp, &path).unwrap();
        path
    }

    fn config(loam: PathBuf, root: Option<PathBuf>) -> RenderConfig {
        RenderConfig {
            loam,
            loam_root: root,
            render_spore: "hysteresis-render".into(),
            compiler_wasm: PathBuf::from("/nonexistent/soil/current/bin/soil-compiler-v0.0.1.wasm"),
        }
    }

    #[test]
    fn renders_through_loam_with_source_on_stdin_and_argv() {
        let dir = tempfile::tempdir().unwrap();
        let loam = fake_loam(
            dir.path(),
            r#"input=$(cat)
printf 'args:%s|%s|%s|%s|%s|%s|%s\nstdin:%s' "$1" "$2" "$3" "$4" "$5" "$6" "$7" "$input""#,
        );
        let cfg = config(loam, Some(PathBuf::from("/tmp/loam-root")));
        let html = render_via_loam(&cfg, "soil-source", "project", "overview", "{\"views\":{}}")
            .unwrap();
        assert!(html.contains(
            "args:run|--root|/tmp/loam-root|hysteresis-render|project|overview|{\"views\":{}}"
        ));
        assert!(html.contains("stdin:soil-source"));
    }

    #[test]
    fn missing_loam_is_typed() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = config(dir.path().join("missing-loam"), None);
        let error = render_via_loam(&cfg, "source", "desktop", "overview", "{}").unwrap_err();
        assert!(error.starts_with("loam_not_found:"), "{error}");
    }

    #[test]
    fn missing_render_spore_is_typed_and_points_at_compiler_wasm_artifact() {
        let dir = tempfile::tempdir().unwrap();
        let loam = fake_loam(dir.path(), "echo 'loam: unknown command' >&2; exit 1");
        let cfg = config(loam, Some(dir.path().join("root")));
        let error = render_via_loam(&cfg, "source", "desktop", "overview", "{}").unwrap_err();
        assert!(error.starts_with("render_spore_unavailable:"), "{error}");
        assert!(error.contains("hysteresis-render"), "{error}");
        assert!(error.contains("compiler Wasm artifact absent"), "{error}");
        assert!(error.contains("soil-compiler-v0.0.1.wasm"), "{error}");
        assert!(!error.contains("target/release"), "{error}");
    }

    #[test]
    fn failed_render_spore_is_typed() {
        let dir = tempfile::tempdir().unwrap();
        let loam = fake_loam(dir.path(), "echo 'boom' >&2; exit 7");
        let cfg = config(loam, None);
        let error = render_via_loam(&cfg, "source", "desktop", "overview", "{}").unwrap_err();
        assert!(error.starts_with("render_spore_failed:"), "{error}");
        assert!(error.contains("boom"), "{error}");
    }

    #[test]
    fn assembles_soil_inputs_without_compiler_paths() {
        let dir = tempfile::tempdir().unwrap();
        for (relative, content) in [
            ("core/prelude.soil", "(prelude)"),
            ("core/ui.soil", "(ui)"),
            ("std/bindings/wasi-cli.soil", "(cli)"),
            ("lib/hysteresis.soil", "(hysteresis)"),
        ] {
            let path = dir.path().join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        let source = soil_source_from(dir.path()).unwrap();
        assert!(source.contains("(prelude)"));
        assert!(source.contains("(ui)"));
        assert!(source.contains("(cli)"));
        assert!(source.contains("(hysteresis)"));
        assert!(source.contains("defun mu/view"));
    }
}
