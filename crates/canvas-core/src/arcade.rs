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
