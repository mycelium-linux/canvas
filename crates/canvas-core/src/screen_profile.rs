//! Screen-type profiles: one Canvas, two physical shapes.
//!
//! The Fire TV and the Studio desk run the same Mu widgets, the same data
//! envelopes, and the same Desktop switcher. What differs is the screen:
//! a 10-foot TV driven by a D-pad remote, or a desk with two (or more)
//! displays driven by pointer and keyboard. A profile carries only that
//! presentation difference — layout grid, density/type scale, input kind,
//! and the focal-display rule. It never carries data identity: a Mu tile
//! is keyed by `(project_id, page_id, widget_id)` on both profiles, and
//! an envelope matches a tile only when all three agree exactly. That is
//! the rule the `dock/overview` and `dock/agents` waiting tiles violated:
//! the tiles were keyed `dock/*` while the publisher
//! (`scripts/firetv-compositor-stack.py`, gallery `selected_project`)
//! publishes `mycelium/<page>/<widget>`, so no payload could ever land.
//!
//! Profile selection, in order:
//! 1. explicit override (`CANVAS_SCREEN_PROFILE=tv-10foot|desk-multidisplay`
//!    on the desk host; the TV host passes its own override),
//! 2. a TV host hint (Android TV / Fire TV build),
//! 3. display count: two or more displays is a desk, one display on a
//!    non-TV host is still a desk (a laptop is not a 10-foot screen).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ScreenProfileId {
    /// Fire TV / Android TV: one display, D-pad, large type, few tiles.
    Tv10foot,
    /// Studio desk: multiple displays, pointer/keyboard, dense grid.
    DeskMultidisplay,
    /// Neo laptop: one display, pointer/keyboard, narrow grid. Explicit
    /// override only for now: `resolve` still maps an unconfigured
    /// single non-TV display to the desk profile, so no existing host
    /// changes shape until it opts in with
    /// `CANVAS_SCREEN_PROFILE=laptop`.
    Laptop,
}

impl ScreenProfileId {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tv10foot => "tv-10foot",
            Self::DeskMultidisplay => "desk-multidisplay",
            Self::Laptop => "laptop",
        }
    }

    pub fn parse(value: &str) -> Result<Self, String> {
        match value.trim() {
            "tv-10foot" => Ok(Self::Tv10foot),
            "desk-multidisplay" => Ok(Self::DeskMultidisplay),
            "laptop" => Ok(Self::Laptop),
            other => Err(format!(
                "unknown screen profile {other:?}; expected tv-10foot, desk-multidisplay or laptop"
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputKind {
    /// D-pad focus movement, OK to activate, Back to retreat. No drag.
    DpadRemote,
    /// Mouse/trackpad click and drag, keyboard shortcuts, hover.
    PointerKeyboard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FocalRule {
    /// The only display is the focal frame.
    SingleDisplay,
    /// The OS primary display is the focal frame. Never the combined-desk
    /// centre: with two equal displays that point is the seam between
    /// them, which is where the background bullseye used to sit.
    PrimaryDisplay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenProfile {
    pub id: ScreenProfileId,
    pub input: InputKind,
    pub focal: FocalRule,
    /// Tile grid columns a page layout should target on this screen.
    pub grid_columns: u32,
    /// Most tiles on one page before paging/rotation.
    pub max_tiles_per_page: u32,
    /// Type scale in thousandths (1000 = desk body size).
    pub type_scale_milli: u32,
    pub tile_gap_px: u32,
    pub page_margin_px: u32,
    /// The Desktop switcher (FPL/Mycelium/Personal/Puget/Ohm) is
    /// on demand on both profiles (2026-12-20 redesign): minimal top
    /// chrome is Desktop name + subtle status only, no persistent
    /// button row — especially TV. See `switcher::chrome_spec`.
    pub switcher_always_visible: bool,
    pub drag_enabled: bool,
}

impl ScreenProfile {
    pub fn tv_10foot() -> Self {
        Self {
            id: ScreenProfileId::Tv10foot,
            input: InputKind::DpadRemote,
            focal: FocalRule::SingleDisplay,
            grid_columns: 2,
            max_tiles_per_page: 5,
            type_scale_milli: 1600,
            tile_gap_px: 24,
            page_margin_px: 32,
            switcher_always_visible: false,
            drag_enabled: false,
        }
    }

    pub fn desk_multidisplay() -> Self {
        Self {
            id: ScreenProfileId::DeskMultidisplay,
            input: InputKind::PointerKeyboard,
            focal: FocalRule::PrimaryDisplay,
            grid_columns: 6,
            max_tiles_per_page: 24,
            type_scale_milli: 1000,
            tile_gap_px: 12,
            page_margin_px: 16,
            switcher_always_visible: false,
            drag_enabled: true,
        }
    }

    pub fn laptop() -> Self {
        Self {
            id: ScreenProfileId::Laptop,
            input: InputKind::PointerKeyboard,
            focal: FocalRule::SingleDisplay,
            grid_columns: 3,
            max_tiles_per_page: 9,
            type_scale_milli: 1100,
            tile_gap_px: 12,
            page_margin_px: 16,
            switcher_always_visible: false,
            drag_enabled: true,
        }
    }

    pub fn for_id(id: ScreenProfileId) -> Self {
        match id {
            ScreenProfileId::Tv10foot => Self::tv_10foot(),
            ScreenProfileId::DeskMultidisplay => Self::desk_multidisplay(),
            ScreenProfileId::Laptop => Self::laptop(),
        }
    }

    /// Resolve the profile for a host. `override_id` is the explicit
    /// config/env value when present; an unparseable override is an
    /// error, never a silent fallback, so a typo cannot quietly turn a
    /// TV into a desk. `tv_host` is the build/host hint (Fire TV).
    pub fn resolve(
        override_id: Option<&str>,
        display_count: usize,
        tv_host: bool,
    ) -> Result<Self, String> {
        if let Some(value) = override_id.map(str::trim).filter(|v| !v.is_empty()) {
            return Ok(Self::for_id(ScreenProfileId::parse(value)?));
        }
        if tv_host {
            return Ok(Self::tv_10foot());
        }
        // Two or more displays is unambiguously a desk; a single
        // non-TV display is a desk too (laptop), just a narrower one.
        let _ = display_count;
        Ok(Self::desk_multidisplay())
    }
}

/// One Desktop in the shared switcher. The roster is identical on both
/// profiles; authorization (the MCP desktop allowlist) decides which of
/// these a principal may actually open. Puget and Ohm were approved for
/// the allowlist on 2026-12-20; until the server config lands they are
/// identity/background only and must render an honest waiting state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopIdentity {
    pub id: &'static str,
    pub label: &'static str,
    /// VFS background asset, when one has been ingested. `None` means no
    /// canonical background yet — render the theme background, never a
    /// derived placeholder presented as canonical.
    pub background_vfs: Option<&'static str>,
}

pub const DESKTOPS: &[DesktopIdentity] = &[
    DesktopIdentity {
        id: "fpl",
        label: "FPL",
        background_vfs: Some("canvas/backgrounds/fpl.png"),
    },
    DesktopIdentity {
        id: "mycelium",
        label: "Mycelium",
        background_vfs: Some("canvas/backgrounds/mycelium.png"),
    },
    DesktopIdentity {
        id: "personal",
        label: "Personal",
        background_vfs: None,
    },
    DesktopIdentity {
        id: "puget-audio",
        label: "Puget Audio",
        background_vfs: Some("canvas/backgrounds/puget-mixing-desk.png"),
    },
    DesktopIdentity {
        id: "ohm",
        label: "Ohm",
        background_vfs: Some("canvas/backgrounds/ohm.png"),
    },
];

pub fn desktop_identity(id: &str) -> Option<&'static DesktopIdentity> {
    // `puget` (TV menu/Java) is the same Desktop as `puget-audio`
    // (MCP allowlist); one roster entry, alias resolved here so no
    // host can fork the identity (or its background path) again.
    let id = if id == "puget" { "puget-audio" } else { id };
    DESKTOPS.iter().find(|desktop| desktop.id == id)
}

/// The identity a Mu tile and its data envelope must share, on every
/// profile. There is no profile-specific aliasing: if the tile says
/// `dock/agents` and the envelope says `mycelium/tables/agents`, the
/// tile waits forever and says so. Fix the key, not the matcher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MuPageIdentity {
    pub project_id: String,
    pub page_id: String,
    pub widget_id: String,
}

impl MuPageIdentity {
    pub fn new(project_id: &str, page_id: &str, widget_id: &str) -> Self {
        Self {
            project_id: project_id.to_owned(),
            page_id: page_id.to_owned(),
            widget_id: widget_id.to_owned(),
        }
    }

    /// Hysteresis page key, e.g. `fpl/mycelium/project/tables`.
    pub fn page_key(&self) -> String {
        format!("fpl/{}/project/{}", self.project_id, self.page_id)
    }

    pub fn matches_envelope(&self, project_id: &str, page_id: &str) -> bool {
        self.project_id == project_id && self.page_id == page_id
    }

    /// The agents widget as published today: gallery page `tables`,
    /// project `mycelium` (compositor stack hardcodes that project).
    /// Both profiles render this exact identity.
    pub fn canonical_agents() -> Self {
        Self::new("mycelium", "tables", "agents")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn override_wins_and_typos_fail_loudly() {
        assert_eq!(
            ScreenProfile::resolve(Some("tv-10foot"), 3, false)
                .unwrap()
                .id,
            ScreenProfileId::Tv10foot
        );
        assert_eq!(
            ScreenProfile::resolve(Some("desk-multidisplay"), 1, true)
                .unwrap()
                .id,
            ScreenProfileId::DeskMultidisplay
        );
        assert!(ScreenProfile::resolve(Some("tv"), 1, true).is_err());
        assert!(ScreenProfile::resolve(Some("desk"), 2, false).is_err());
    }

    #[test]
    fn host_hint_and_display_count_pick_the_desk() {
        assert_eq!(
            ScreenProfile::resolve(None, 1, true).unwrap().id,
            ScreenProfileId::Tv10foot
        );
        // Studio: two-plus displays, pointer input, primary focal frame.
        let desk = ScreenProfile::resolve(None, 3, false).unwrap();
        assert_eq!(desk.id, ScreenProfileId::DeskMultidisplay);
        assert_eq!(desk.focal, FocalRule::PrimaryDisplay);
        assert_eq!(desk.input, InputKind::PointerKeyboard);
        assert!(desk.drag_enabled);
        // A single non-TV display is still a desk, not a 10-foot screen.
        assert_eq!(
            ScreenProfile::resolve(None, 1, false).unwrap().id,
            ScreenProfileId::DeskMultidisplay
        );
    }

    #[test]
    fn profiles_share_on_demand_switcher_and_differ_in_density() {
        let tv = ScreenProfile::tv_10foot();
        let desk = ScreenProfile::desk_multidisplay();
        assert!(!tv.switcher_always_visible && !desk.switcher_always_visible);
        assert!(tv.type_scale_milli > desk.type_scale_milli);
        assert!(tv.max_tiles_per_page < desk.max_tiles_per_page);
        assert!(!tv.drag_enabled);
    }

    #[test]
    fn desktop_roster_is_the_approved_five() {
        let ids: Vec<&str> = DESKTOPS.iter().map(|d| d.id).collect();
        assert_eq!(
            ids,
            ["fpl", "mycelium", "personal", "puget-audio", "ohm"]
        );
        assert_eq!(
            desktop_identity("puget-audio").unwrap().background_vfs,
            Some("canvas/backgrounds/puget-mixing-desk.png")
        );
        // TV alias resolves to the same roster entry and background.
        assert_eq!(desktop_identity("puget").unwrap().id, "puget-audio");
        assert!(desktop_identity("dock").is_none());
        assert!(desktop_identity("studio").is_none());
    }

    #[test]
    fn agents_identity_is_one_key_on_both_profiles() {
        let agents = MuPageIdentity::canonical_agents();
        assert_eq!(agents.page_key(), "fpl/mycelium/project/tables");
        assert!(agents.matches_envelope("mycelium", "tables"));
        // The 2026-12-20 waiting tiles: legacy project/page keys can
        // never match the published envelope.
        assert!(!agents.matches_envelope("dock", "agents"));
        assert!(!agents.matches_envelope("dock", "overview"));
        assert!(!agents.matches_envelope("workspace-alpha", "tables"));
    }
}
