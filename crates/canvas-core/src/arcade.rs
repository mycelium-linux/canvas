//! Metadata-only Arcade catalog shared by Canvas TV and future hosts.
//!
//! This module never reads, copies, hashes, or serves ROM content. It owns the
//! controller-facing library entries and the session launch request that points
//! at a host-side Sunshine/Moonlight resource. ROM and save paths stay on the
//! host; the TV receives display metadata and a launch receipt only.
use crate::session_resource::{
    ControllerProfile, DecodeProfile, LaunchRequest, ResourceScope, Transport,
};
use serde::{Deserialize, Serialize};

pub const SCHEMA: &str = "canvas.arcade.catalog.v1";
pub const MAX_GAMES: usize = 512;
pub const MAX_TEXT: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub schema: String,
    pub source: String,
    pub metadata_only: bool,
    pub platforms: Vec<Platform>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Platform {
    pub platform: String,
    pub games: Vec<Game>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Game {
    pub title: String,
    pub file: String,
    pub extension: String,
}

fn bounded(label: &str, value: &str) -> Result<(), String> {
    if value.is_empty()
        || value.len() > MAX_TEXT
        || value.chars().any(|c| c.is_control() || c == '\u{7f}')
        || value.contains('/')
        || value.contains('\\')
        || value == "."
        || value == ".."
    {
        return Err(format!(
            "{label} is empty, too long, or contains a path separator"
        ));
    }
    Ok(())
}

impl Catalog {
    pub fn parse(input: &str) -> Result<Self, String> {
        if input.len() > 1024 * 1024 {
            return Err("Arcade catalog exceeds 1 MiB".into());
        }
        let catalog: Self = serde_json::from_str(input).map_err(|e| e.to_string())?;
        catalog.validate()?;
        Ok(catalog)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema != SCHEMA {
            return Err("Unrecognised Arcade catalog schema".into());
        }
        if !self.metadata_only {
            return Err("Arcade catalog must be metadata-only; ROM payloads are host-side".into());
        }
        if self.source.is_empty()
            || self.source.len() > MAX_TEXT
            || self.source.chars().any(|c| c.is_control() || c == '\u{7f}')
        {
            return Err("catalog source is empty or too long".into());
        }
        let total: usize = self.platforms.iter().map(|p| p.games.len()).sum();
        if total == 0 || total > MAX_GAMES {
            return Err(format!("Arcade catalog must contain 1..={MAX_GAMES} games"));
        }
        let mut ids = std::collections::BTreeSet::new();
        for platform in &self.platforms {
            bounded("platform", &platform.platform)?;
            for game in &platform.games {
                bounded("game title", &game.title)?;
                bounded("game file", &game.file)?;
                if !game.extension.starts_with('.')
                    || game.extension.len() > 8
                    || !game.extension[1..]
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric())
                {
                    return Err("game extension is not a bounded dot extension".into());
                }
                if !ids.insert(item_id(&platform.platform, &game.file)) {
                    return Err("duplicate Arcade game identity".into());
                }
            }
        }
        Ok(())
    }

    pub fn games(&self) -> impl Iterator<Item = (&str, &Game)> {
        self.platforms.iter().flat_map(|platform| {
            platform
                .games
                .iter()
                .map(move |game| (platform.platform.as_str(), game))
        })
    }

    pub fn len(&self) -> usize {
        self.platforms.iter().map(|p| p.games.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Controller-navigable task deck. Item identity carries only platform and
    /// filename metadata; no host path or ROM bytes reach the TV document.
    pub fn task_deck_frame(&self) -> serde_json::Value {
        let items: Vec<_> = self
            .games()
            .map(|(platform, game)| {
                serde_json::json!({
                    "id": item_id(platform, &game.file),
                    "project": platform,
                    "title": game.title,
                    "meta": format!("{} · host-side content", game.extension),
                    "state": "active"
                })
            })
            .collect();
        serde_json::json!({
            "view": "task_deck",
            "panel": {"items": items, "fresh": true}
        })
    }
}

pub fn item_id(platform: &str, file: &str) -> String {
    format!("arcade|{platform}|{file}")
}

pub fn parse_item_id(id: &str) -> Result<(&str, &str), String> {
    let mut parts = id.splitn(3, '|');
    if parts.next() != Some("arcade") {
        return Err("Arcade item id must start with arcade|".into());
    }
    let platform = parts.next().ok_or("Arcade item id has no platform")?;
    let file = parts.next().ok_or("Arcade item id has no file")?;
    bounded("platform", platform)?;
    bounded("file", file)?;
    Ok((platform, file))
}

/// Build the shared session request for a user-installed Moonlight client. The
/// host remains responsible for Sunshine, RetroArch, ROMs, saves and pairing.
pub fn launch_request(
    game_id: &str,
    host: &str,
    port: u16,
    app: &str,
    decode: DecodeProfile,
) -> Result<LaunchRequest, String> {
    let (platform, file) = parse_item_id(game_id)?;
    if port == 0 {
        return Err("Sunshine port must be non-zero".into());
    }
    bounded("Sunshine application", app)?;
    Ok(LaunchRequest {
        schema_version: 1,
        request_id: "arcade-launch".into(),
        scope: ResourceScope {
            desktop_id: "fpl".into(),
            project_id: "arcade".into(),
            resource_kind: "game".into(),
            resource_id: format!("{platform}/{file}"),
            revision: Some(1),
            content_id: None,
        },
        transport: Transport::Moonlight {
            host: host.into(),
            app: app.into(),
            width: 1920,
            height: 1080,
            fps: 60,
            bitrate_kbps: 20_000,
        },
        decode,
        adapter_id: "android-moonlight-user-installed".into(),
        controllers: vec![ControllerProfile::TvRemote, ControllerProfile::Gamepad],
        lease_ms: Some(120_000),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CATALOG: &str = r#"{
      "schema":"canvas.arcade.catalog.v1",
      "source":"github.com/ajmwagar/arcade@test",
      "metadata_only":true,
      "platforms":[{"platform":"NES","games":[
        {"title":"Super Mario Bros","file":"Super Mario Bros (E).nes","extension":".nes"}
      ]}]
    }"#;

    #[test]
    fn metadata_only_catalog_is_bounded_and_controller_navigable() {
        let catalog = Catalog::parse(CATALOG).unwrap();
        assert_eq!(catalog.len(), 1);
        let frame = catalog.task_deck_frame();
        assert_eq!(frame["view"], "task_deck");
        let id = frame["panel"]["items"][0]["id"].as_str().unwrap();
        assert_eq!(
            parse_item_id(id).unwrap(),
            ("NES", "Super Mario Bros (E).nes")
        );
    }

    #[test]
    fn rom_payloads_and_paths_are_refused() {
        let mut value: serde_json::Value = serde_json::from_str(CATALOG).unwrap();
        value["metadata_only"] = serde_json::json!(false);
        assert!(Catalog::parse(&value.to_string()).is_err());
        value["metadata_only"] = serde_json::json!(true);
        value["platforms"][0]["games"][0]["file"] = serde_json::json!("../secret.nes");
        assert!(Catalog::parse(&value.to_string()).is_err());
    }

    #[test]
    fn launch_request_uses_user_installed_moonlight_and_private_host() {
        let id = item_id("SNES", "Super Mario World.smc");
        let request = launch_request(
            &id,
            "192.168.2.67",
            48989,
            "Desktop",
            DecodeProfile::default(),
        )
        .unwrap();
        assert_eq!(request.adapter_id, "android-moonlight-user-installed");
        assert!(matches!(request.transport, Transport::Moonlight { .. }));
        let public =
            launch_request(&id, "8.8.8.8", 48989, "Desktop", DecodeProfile::default()).unwrap();
        assert!(
            crate::session_resource::SessionRegistry::default()
                .launch(&public, 0)
                .is_err()
        );
        assert!(
            launch_request(
                "arcade|NES|../x.nes",
                "192.168.2.67",
                48989,
                "Desktop",
                DecodeProfile::default()
            )
            .is_err()
        );
    }
}

// ---------------------------------------------------------------------------
// Backend-independent game catalog and typed launch resolution
// ---------------------------------------------------------------------------
//
// `Catalog` above is the legacy metadata-only filename library. A `GameCatalog`
// describes a *game*, not a transport: it never names Moonlight, Sunshine, a
// port, or a client package. The host publishes a `HostBinding` (parsed from
// the `fungos.sunshine.session.v1` contract plus the host Spore's launch
// capabilities), and `resolve_launch` maps one game onto the backend the host
// can actually serve right now.

/// Schema for the backend-independent catalog shipped to Canvas TV/Studio.
pub const GAMES_SCHEMA: &str = "canvas.arcade.games.v2";
pub const MAX_GAME_ENTRIES: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContentKind {
    /// Cemu ELF (homebrew executable).
    CemuElf,
    /// Cemu RPX/WUD/WUX title.
    CemuTitle,
    /// RetroArch libretro core plus content.
    Libretro,
    /// A disc/container image the host owns.
    DiscImage,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostContent {
    pub kind: ContentKind,
    /// Host-side reference only. Never rendered into a TV document.
    pub reference: String,
    /// Persistent save/config root owned by the host.
    pub save_root: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameEntry {
    /// Stable game identity, independent of any backend.
    pub id: String,
    pub title: String,
    pub platform: String,
    /// SPDX licence identifier for the content.
    pub license: String,
    #[serde(default)]
    pub controller: Option<ControllerProfile>,
    pub content: HostContent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameCatalog {
    pub schema: String,
    pub source: String,
    pub metadata_only: bool,
    pub games: Vec<GameEntry>,
}

fn bounded_slug(value: &str) -> Result<(), String> {
    if value.is_empty()
        || value.len() > MAX_TEXT
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
    {
        return Err("game id must be a bounded slug".into());
    }
    Ok(())
}

impl GameCatalog {
    pub fn parse(input: &str) -> Result<Self, String> {
        if input.len() > 1024 * 1024 {
            return Err("game catalog exceeds 1 MiB".into());
        }
        let catalog: Self = serde_json::from_str(input).map_err(|e| e.to_string())?;
        catalog.validate()?;
        Ok(catalog)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema != GAMES_SCHEMA {
            return Err("Unrecognised backend-independent game catalog schema".into());
        }
        if !self.metadata_only {
            return Err("game catalog must not carry content payloads".into());
        }
        bounded("catalog source", &self.source)?;
        if self.games.is_empty() || self.games.len() > MAX_GAME_ENTRIES {
            return Err(format!("game catalog must contain 1..={MAX_GAME_ENTRIES} games"));
        }
        let mut ids = std::collections::BTreeSet::new();
        for game in &self.games {
            bounded_slug(&game.id)?;
            bounded("game title", &game.title)?;
            bounded("platform", &game.platform)?;
            bounded("license", &game.license)?;
            if game.content.reference.is_empty() || game.content.reference.len() > 4096 {
                return Err("host content reference is empty or too long".into());
            }
            if game.content.save_root.is_empty() || game.content.save_root.len() > 4096 {
                return Err("host save root is empty or too long".into());
            }
            if !ids.insert(game.id.as_str()) {
                return Err("duplicate game id".into());
            }
        }
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<&GameEntry> {
        self.games.iter().find(|game| game.id == id)
    }

    pub fn len(&self) -> usize {
        self.games.len()
    }

    pub fn is_empty(&self) -> bool {
        self.games.is_empty()
    }

    /// Game-centric, backend-independent deck. No endpoint, path, or backend
    /// name is exposed; the TV only receives identity, title, platform, licence
    /// and a bounded controller hint.
    pub fn task_deck_frame(&self) -> serde_json::Value {
        let items: Vec<_> = self
            .games
            .iter()
            .map(|game| {
                serde_json::json!({
                    "id": game.id,
                    "project": game.platform,
                    "title": game.title,
                    "meta": format!("{} \u{00b7} {}", game.license, controller_hint(game.controller)),
                    "state": "active"
                })
            })
            .collect();
        serde_json::json!({
            "view": "task_deck",
            "panel": {"items": items, "fresh": true}
        })
    }
}

fn controller_hint(controller: Option<ControllerProfile>) -> &'static str {
    match controller.unwrap_or(ControllerProfile::Gamepad) {
        ControllerProfile::Gamepad => "gamepad",
        ControllerProfile::TvRemote => "remote",
        ControllerProfile::Keyboard => "keyboard",
        ControllerProfile::KeyboardMouse => "keyboard+mouse",
        ControllerProfile::Touch => "touch",
    }
}

// --- Host binding (Sunshine session contract + Spore launch capability) -----

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostEndpoint {
    pub class: String,
    pub host: String,
    pub port: u16,
    #[serde(default)]
    pub transport: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostApp {
    pub name: String,
    #[serde(default)]
    pub game_ids: Vec<String>,
    /// Exact host argv that launches the title directly. Host-side only.
    #[serde(default)]
    pub command: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostBinding {
    pub node: String,
    pub instance: String,
    pub state: String,
    pub endpoints: Vec<HostEndpoint>,
    #[serde(default)]
    pub display: Option<String>,
    #[serde(default)]
    pub apps: Vec<HostApp>,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub fps: u32,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
}

#[derive(Debug, Deserialize)]
struct SessionDoc {
    #[serde(default)]
    schema: String,
    #[serde(default)]
    state: String,
    #[serde(default)]
    host: SessionHost,
    #[serde(default)]
    endpoints: Vec<HostEndpoint>,
    #[serde(default)]
    video: SessionVideo,
    #[serde(default)]
    capture: SessionCapture,
    #[serde(default)]
    apps: Vec<HostApp>,
    #[serde(default)]
    capabilities: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
struct SessionHost {
    #[serde(default)]
    name: String,
    #[serde(default)]
    instance: String,
}

#[derive(Debug, Default, Deserialize)]
struct SessionVideo {
    #[serde(default)]
    resolution: String,
    #[serde(default)]
    fps: u32,
}

#[derive(Debug, Default, Deserialize)]
struct SessionCapture {
    #[serde(default)]
    display: Option<String>,
}

impl HostBinding {
    /// Parse the live `fungos.sunshine.session.v1` contract, extending it with
    /// optional `apps`, `capabilities`, and 16:9 geometry from `video.resolution`.
    pub fn from_session_json(input: &str) -> Result<Self, String> {
        let doc: SessionDoc = serde_json::from_str(input).map_err(|e| e.to_string())?;
        if !doc.schema.is_empty() && doc.schema != "fungos.sunshine.session.v1" {
            return Err("unrecognised Sunshine session contract schema".into());
        }
        let (width, height) = parse_resolution(&doc.video.resolution).unwrap_or((1920, 1080));
        let binding = Self {
            node: doc.host.name,
            instance: doc.host.instance,
            state: doc.state,
            endpoints: doc.endpoints,
            display: doc.capture.display.filter(|display| !display.is_empty()),
            apps: doc.apps,
            capabilities: doc.capabilities,
            fps: if doc.video.fps == 0 { 60 } else { doc.video.fps },
            width,
            height,
        };
        binding.validate()?;
        Ok(binding)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.node.is_empty() || self.state.is_empty() {
            return Err("host binding requires node and state".into());
        }
        bounded("host instance", &self.instance)?;
        for endpoint in &self.endpoints {
            bounded("endpoint class", &endpoint.class)?;
            if endpoint.port == 0 {
                return Err("host endpoint port must be non-zero".into());
            }
        }
        Ok(())
    }

    fn has_capability(&self, name: &str) -> bool {
        self.capabilities.iter().any(|item| item == name)
    }

    fn app_for(&self, game_id: &str) -> Option<&HostApp> {
        self.apps
            .iter()
            .find(|app| app.game_ids.iter().any(|id| id == game_id))
    }

    /// LAN first, then overlay. `bound`/unknown classes are ignored.
    fn preferred_endpoint(&self) -> Option<&HostEndpoint> {
        ["lan", "overlay"]
            .iter()
            .find_map(|want| self.endpoints.iter().find(|e| e.class == *want))
    }
}

fn parse_resolution(value: &str) -> Option<(u32, u32)> {
    let (w, h) = value.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

// --- Resolved launch --------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaunchBackend {
    /// Stream from the host over Sunshine's GameStream transport.
    Moonlight,
    /// Launch on the host's own attached display.
    LocalDisplay,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolvedEndpoint {
    pub class: String,
    pub host: String,
    pub port: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GpuLease {
    /// e.g. `nvenc-session`; a lease names the accelerator, not the codec.
    pub kind: String,
    pub exclusive: bool,
    pub ttl_ms: u64,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavePolicy {
    pub root: String,
    pub persistent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolvedLaunch {
    pub game_id: String,
    pub title: String,
    pub license: String,
    pub backend: LaunchBackend,
    pub endpoint: Option<ResolvedEndpoint>,
    pub app: Option<String>,
    pub host_command: Vec<String>,
    pub controller: ControllerProfile,
    pub saves: SavePolicy,
    pub gpu_lease: GpuLease,
    /// The session transport to admit. Local display uses `Native`.
    pub transport: Transport,
}

impl ResolvedLaunch {
    /// Build the shared session request for the Moonlight backend. Local display
    /// launches have no network session to admit; they return `None`.
    pub fn session_request(&self) -> Option<LaunchRequest> {
        let endpoint = self.endpoint.as_ref()?;
        let app = self.app.as_ref()?;
        let (width, height, fps) = (
            self.gpu_lease.width,
            self.gpu_lease.height,
            self.gpu_lease.fps,
        );
        Some(LaunchRequest {
            schema_version: 1,
            request_id: format!("arcade-resolve-{}", self.game_id),
            scope: ResourceScope {
                desktop_id: "fpl".into(),
                project_id: "arcade".into(),
                resource_kind: "game".into(),
                resource_id: self.game_id.clone(),
                revision: None,
                content_id: None,
            },
            transport: Transport::Moonlight {
                host: endpoint.host.clone(),
                app: app.clone(),
                width,
                height,
                fps,
                bitrate_kbps: 20_000,
            },
            decode: DecodeProfile::default(),
            adapter_id: "android-moonlight-user-installed".into(),
            controllers: vec![self.controller],
            lease_ms: Some(self.gpu_lease.ttl_ms),
        })
    }
}

/// Resolve one backend-independent game against a live host binding.
///
/// The host must be `running`. A game is only offered if the host Spore
/// advertises an exact app/argv for it, so the emulator UI is never the entry
/// point: the command is the direct title launch. `prefer_local` selects the
/// local display only when the host is this node and advertises `display.local`.
pub fn resolve_launch(
    catalog: &GameCatalog,
    game_id: &str,
    host: &HostBinding,
    local_node: &str,
    prefer_local: bool,
) -> Result<ResolvedLaunch, String> {
    let game = catalog
        .get(game_id)
        .ok_or_else(|| format!("unknown game id: {game_id}"))?;
    if host.state != "running" {
        return Err("host_not_running".into());
    }
    let app = host
        .app_for(game_id)
        .ok_or_else(|| "no_host_app_for_game".to_string())?;
    if app.command.is_empty() {
        return Err("host_app_has_no_direct_launch_command".into());
    }
    if !host.has_capability("gpu.lease") {
        return Err("host_advertises_no_gpu_lease".into());
    }
    let gpu_lease = GpuLease {
        kind: "nvenc-session".into(),
        exclusive: true,
        ttl_ms: 120_000,
        width: host.width.max(160),
        height: host.height.max(90),
        fps: host.fps.max(1),
    };
    let saves = SavePolicy {
        root: game.content.save_root.clone(),
        persistent: true,
    };
    let controller = game.controller.unwrap_or(ControllerProfile::Gamepad);

    if prefer_local && host.node == local_node && host.has_capability("display.local") {
        let display = host
            .display
            .clone()
            .ok_or("local_display_host_has_no_display")?;
        return Ok(ResolvedLaunch {
            game_id: game.id.clone(),
            title: game.title.clone(),
            license: game.license.clone(),
            backend: LaunchBackend::LocalDisplay,
            endpoint: None,
            app: Some(app.name.clone()),
            host_command: app.command.clone(),
            controller,
            saves,
            gpu_lease,
            transport: Transport::Native {
                surface: format!("display:{display}"),
            },
        });
    }

    let endpoint = host
        .preferred_endpoint()
        .ok_or("host_has_no_lan_or_overlay_endpoint")?;
    Ok(ResolvedLaunch {
        game_id: game.id.clone(),
        title: game.title.clone(),
        license: game.license.clone(),
        backend: LaunchBackend::Moonlight,
        endpoint: Some(ResolvedEndpoint {
            class: endpoint.class.clone(),
            host: endpoint.host.clone(),
            port: endpoint.port,
        }),
        app: Some(app.name.clone()),
        host_command: app.command.clone(),
        controller,
        saves,
        gpu_lease,
        transport: Transport::Moonlight {
            host: endpoint.host.clone(),
            app: app.name.clone(),
            width: host.width.max(160),
            height: host.height.max(90),
            fps: host.fps.max(1),
            bitrate_kbps: 20_000,
        },
    })
}

#[cfg(test)]
mod resolve_tests {
    use super::*;

    const GAMES: &str = r#"{
      "schema":"canvas.arcade.games.v2",
      "source":"host-spore:space-game@1",
      "metadata_only":true,
      "games":[
        {"id":"space-game","title":"Space Game","platform":"Wii U",
         "license":"MIT","controller":"gamepad",
         "content":{"kind":"cemu_elf","reference":"/games/space.elf","save_root":"/saves/cemu"}},
        {"id":"freedoom","title":"Freedoom","platform":"Retro",
         "license":"BSD-3-Clause",
         "content":{"kind":"libretro","reference":"/wads/freedoom1.wad","save_root":"/saves/retro"}}
      ]
    }"#;

    const SESSION: &str = r#"{
      "schema":"fungos.sunshine.session.v1",
      "state":"running",
      "host":{"name":"agora-one","instance":"founder"},
      "endpoints":[
        {"class":"overlay","host":"100.80.85.86","port":47989},
        {"class":"lan","host":"192.168.2.67","port":47989}
      ],
      "capture":{"backend":"x11","display":":94"},
      "video":{"resolution":"1920x1080","fps":60,"actual_codec":"hevc_nvenc"},
      "capabilities":["moonlight","gpu.lease","display.local"],
      "apps":[
        {"name":"Cemu Space Game (open-source homebrew)",
         "game_ids":["space-game"],
         "command":["/home/u/.local/bin/canvas-cemu","-g","/games/space.elf"]}
      ]
    }"#;

    #[test]
    fn game_catalog_is_backend_independent() {
        let catalog = GameCatalog::parse(GAMES).unwrap();
        assert_eq!(catalog.len(), 2);
        let frame = catalog.task_deck_frame().to_string();
        assert!(!frame.contains("moonlight"));
        assert!(!frame.contains("47989"));
        assert!(!frame.contains("/games/space.elf"));
        assert!(frame.contains("MIT"));
    }

    #[test]
    fn resolves_lan_moonlight_with_gpu_lease_and_persistent_saves() {
        let catalog = GameCatalog::parse(GAMES).unwrap();
        let host = HostBinding::from_session_json(SESSION).unwrap();
        let resolved = resolve_launch(&catalog, "space-game", &host, "somewhere-else", false)
            .unwrap();
        assert_eq!(resolved.backend, LaunchBackend::Moonlight);
        assert_eq!(resolved.endpoint.as_ref().unwrap().class, "lan");
        assert_eq!(resolved.gpu_lease.kind, "nvenc-session");
        assert!(resolved.saves.persistent);
        assert!(resolved.host_command.iter().any(|arg| arg == "-g"));
        let request = resolved.session_request().unwrap();
        assert!(matches!(request.transport, Transport::Moonlight { .. }));
    }

    #[test]
    fn resolves_local_display_on_the_same_node() {
        let catalog = GameCatalog::parse(GAMES).unwrap();
        let host = HostBinding::from_session_json(SESSION).unwrap();
        let resolved =
            resolve_launch(&catalog, "space-game", &host, "agora-one", true).unwrap();
        assert_eq!(resolved.backend, LaunchBackend::LocalDisplay);
        assert!(matches!(resolved.transport, Transport::Native { .. }));
        assert!(resolved.session_request().is_none());
    }

    #[test]
    fn stopped_host_and_missing_app_fail_closed() {
        let catalog = GameCatalog::parse(GAMES).unwrap();
        let mut stopped: serde_json::Value = serde_json::from_str(SESSION).unwrap();
        stopped["state"] = serde_json::json!("stopped");
        let host = HostBinding::from_session_json(&stopped.to_string()).unwrap();
        assert_eq!(
            resolve_launch(&catalog, "space-game", &host, "agora-one", false).unwrap_err(),
            "host_not_running"
        );
        let host = HostBinding::from_session_json(SESSION).unwrap();
        assert_eq!(
            resolve_launch(&catalog, "freedoom", &host, "agora-one", false).unwrap_err(),
            "no_host_app_for_game"
        );
    }
}
