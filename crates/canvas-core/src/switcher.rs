//! Desktop switcher redesign (2026-12-20, Avery): minimal top chrome,
//! command/voice first, switcher on demand. Shared by the desk host and
//! the TV host; the TV lane owns the TV build/install, this module is the
//! contract both sides render from.
//!
//! Priority order Avery set: (1) the desktop background must actually
//! arrive — identity first; (2) Mu widgets as rich intent/context
//! surfaces (recent VFS files as cards, Marbles charts, real
//! agents/directors); (3) minimal chrome + voice, kept cheap;
//! (4) transition polish last, brief spec only.
//!
//! The background failure this fixes: three identity sources disagreed.
//! The bar label resolved a Desktop (`fpl`), the tiles resolved a legacy
//! project (`dock`), and the background resolved from the document /
//! project, so it fell back to Undergrowth on every Desktop. There is
//! now one resolution: [`resolve_background`] takes the Desktop id and
//! nothing else. A project id (`dock`, `studio`, a Marbles project) is
//! never a Desktop and never selects a background.

use crate::screen_profile::{DESKTOPS, DesktopIdentity, ScreenProfile, ScreenProfileId};
use serde::{Deserialize, Serialize};

/// Canonical Desktop id for any alias a host, menu, or voice command may
/// produce. `puget` (TV menu/Java) and `puget-audio` (MCP allowlist /
/// desk roster) are the same Desktop; `dock` and `studio` are host /
/// legacy project names and resolve to `None`, never to a Desktop.
pub fn canonical_desktop_id(raw: &str) -> Option<&'static str> {
    let id = raw.trim().to_ascii_lowercase().replace('_', "-");
    let id = match id.as_str() {
        "puget" | "puget-audio" => "puget-audio",
        "ohm-os" | "ohmos" => "ohm",
        other => other,
    };
    DESKTOPS.iter().find(|d| d.id == id).map(|d| d.id)
}

pub fn desktop(raw: &str) -> Option<&'static DesktopIdentity> {
    let id = canonical_desktop_id(raw)?;
    DESKTOPS.iter().find(|d| d.id == id)
}

/// How a host obtains the background for a Desktop, in order. The VFS
/// path is the canonical asset; the on-device cache is keyed by Desktop
/// id *and* content version so a re-ingested background replaces a stale
/// cached miss (the 2026-12-20 FPL background was re-ingested at
/// 59,004 B and never appeared). Fallback is honest: theme/Undergrowth
/// plus the reason, never another Desktop's image.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackgroundPlan {
    pub desktop_id: &'static str,
    pub label: &'static str,
    /// Canonical VFS path from the roster, e.g.
    /// `canvas/backgrounds/fpl.png`. Explicit per Desktop, never
    /// derived as `<id>.png`: Puget's ingested file is
    /// `puget-mixing-desk.png`, and the TV host's convention-derived
    /// `puget.png` fetch is one reason the background never arrived.
    /// `None` = no canonical background ingested yet (Personal today):
    /// render the theme background and say so.
    pub vfs_path: Option<&'static str>,
    /// Overlay URL the TV host already fetches.
    pub vfs_url: Option<String>,
    /// Cache file name; hosts append the fetched content hash/version.
    pub cache_key: String,
    pub fallback: &'static str,
}

pub fn resolve_background(raw_desktop_id: &str) -> Option<BackgroundPlan> {
    let desktop = desktop(raw_desktop_id)?;
    Some(BackgroundPlan {
        desktop_id: desktop.id,
        label: desktop.label,
        vfs_path: desktop.background_vfs,
        vfs_url: desktop
            .background_vfs
            .map(|path| format!("https://hysteresis.myc/vfs/fpl/{path}")),
        cache_key: format!("desktop-backgrounds/{}.png", desktop.id),
        fallback: if desktop.background_vfs.is_some() {
            "theme/undergrowth until the VFS fetch lands; retry on every \
             Desktop activation, never latch a failed fetch as applied"
        } else {
            "theme background; no canonical VFS background ingested yet"
        },
    })
}

/// Minimal top chrome: a floating pill, Dynamic Island style
/// (Avery, 2026-12-20, PixelPerch reference). Collapsed it is a small
/// glass pill — Desktop name plus subtle status/intent — floating
/// over the background, not a bar. It expands on demand (voice /
/// command / D-pad / desk hover+shortcut) into the switcher plus rich
/// intent widgets. No clutter bar, no persistent button row on either
/// profile — especially TV, where the 2026-12-20 bar carried Desktop,
/// Project, five Desktop buttons, and project buttons at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ChromeSpec {
    pub profile: ScreenProfileId,
    /// Desktop name is the only always-visible identity.
    pub shows_desktop_name: bool,
    /// Clock / data-freshness, muted. The only other persistent element.
    pub shows_status: bool,
    pub persistent_buttons: bool,
    pub switcher_on_demand: bool,
    /// Desk: the name itself is a quiet click target opening the
    /// switcher. TV: label only, no click targets at all.
    pub name_is_click_target: bool,
    pub invocation: &'static str,
    /// Switcher overlay row height / panel width fraction, profile-aware
    /// density: TV large, desk compact (Linear/Notion list).
    pub switcher_row_height_px: u32,
    pub switcher_panel_width_milli: u32,
    pub pill: PillSpec,
}

/// Floating glass pill geometry/material, profile-aware. The pill is
/// the only persistent chrome; everything else lives in its expanded
/// state. Glass = translucent surface + backdrop blur + hairline
/// border + soft shadow; hosts that cannot blur use the opacity
/// alone over the background (never an opaque bar).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct PillSpec {
    /// Top-centre of the focal display (primary on desk, the TV).
    pub anchor: &'static str,
    /// Collapsed size; width grows with the Desktop label beyond this.
    pub collapsed_min_width_px: u32,
    pub collapsed_height_px: u32,
    pub top_inset_px: u32,
    /// Expanded panel size as thousandths of the focal frame.
    pub expanded_width_milli: u32,
    pub expanded_height_milli: u32,
    pub corner_radius_px: u32,
    /// Glass material.
    pub glass_opacity_milli: u32,
    pub backdrop_blur_px: u32,
    /// What expansion shows, in order.
    pub expansion_content: &'static [&'static str],
}

pub const PILL_EXPANSION_CONTENT: &[&str] = &[
    "desktop switcher (Linear/Notion list, search, current indicated)",
    "recent-files rich cards",
    "marbles-charts",
    "agents (directors & workers)",
    "voice/command line (heard intent + status)",
];

/// Pill states. Voice pull sequence: Collapsed -> Transitioning
/// (expand, showing the heard intent) -> swap Desktop -> Collapsed
/// with the new name/status. Expansion is the feedback; the swap
/// itself stays a brief crossfade (see SwitchTransition).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum PillState {
    Collapsed,
    Expanded,
    Transitioning { to_expanded: bool, progress_milli: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum PillStep {
    Expand,
    Swap { desktop_id: &'static str },
    Collapse,
    ShowSwitcher,
}

/// The pill choreography for a typed intent. A switch expands first
/// (intent visible, cancellable by Back/Escape during expansion),
/// swaps, then collapses to the new Desktop name. Opening the
/// switcher just expands and stays.
pub fn pill_sequence(intent: DesktopIntent) -> Vec<PillStep> {
    match intent {
        DesktopIntent::Switch { desktop_id } => vec![
            PillStep::Expand,
            PillStep::Swap { desktop_id },
            PillStep::Collapse,
        ],
        DesktopIntent::SwapBack => vec![PillStep::Expand, PillStep::Collapse],
        DesktopIntent::OpenSwitcher => vec![PillStep::Expand, PillStep::ShowSwitcher],
    }
}

/// Interpolated pill frame (width_milli of focal frame, height_px,
/// glass opacity milli) for a state; hosts ease progress 0..=1000
/// over ~250 ms. Collapsed width is label-driven on the host, so the
/// frame carries the expanded width fraction only when expanding.
pub fn pill_frame(spec: PillSpec, state: PillState) -> (u32, u32, u32) {
    let t = match state {
        PillState::Collapsed => 0,
        PillState::Expanded => 1000,
        PillState::Transitioning { to_expanded, progress_milli } => {
            let p = progress_milli.min(1000);
            if to_expanded { p } else { 1000 - p }
        }
    };
    let lerp = |a: u32, b: u32| a + (b - a) * t / 1000;
    (
        lerp(0, spec.expanded_width_milli),
        lerp(spec.collapsed_height_px, spec.collapsed_height_px * 8),
        spec.glass_opacity_milli,
    )
}

pub fn chrome_spec(profile: ScreenProfile) -> ChromeSpec {
    match profile.id {
        ScreenProfileId::Tv10foot => ChromeSpec {
            profile: profile.id,
            shows_desktop_name: true,
            shows_status: true,
            persistent_buttons: false,
            switcher_on_demand: true,
            name_is_click_target: false,
            invocation: "voice, or D-pad Up / MENU expands the pill; Back collapses",
            switcher_row_height_px: 72,
            switcher_panel_width_milli: 420,
            pill: PillSpec {
                anchor: "top-centre",
                collapsed_min_width_px: 280,
                collapsed_height_px: 56,
                top_inset_px: 24,
                expanded_width_milli: 560,
                expanded_height_milli: 720,
                corner_radius_px: 28,
                glass_opacity_milli: 620,
                backdrop_blur_px: 24,
                expansion_content: PILL_EXPANSION_CONTENT,
            },
        },
        ScreenProfileId::DeskMultidisplay => ChromeSpec {
            profile: profile.id,
            shows_desktop_name: true,
            shows_status: true,
            persistent_buttons: false,
            switcher_on_demand: true,
            name_is_click_target: true,
            invocation: "hover, Ctrl+Space / Ctrl+Shift+P, or click the pill",
            switcher_row_height_px: 36,
            switcher_panel_width_milli: 320,
            pill: PillSpec {
                anchor: "top-centre of primary display",
                collapsed_min_width_px: 180,
                collapsed_height_px: 36,
                top_inset_px: 12,
                expanded_width_milli: 380,
                expanded_height_milli: 640,
                corner_radius_px: 18,
                glass_opacity_milli: 580,
                backdrop_blur_px: 20,
                expansion_content: PILL_EXPANSION_CONTENT,
            },
        },
        // Neo laptop: desk chrome, single-display anchor, narrower panel.
        ScreenProfileId::Laptop => ChromeSpec {
            profile: profile.id,
            shows_desktop_name: true,
            shows_status: true,
            persistent_buttons: false,
            switcher_on_demand: true,
            name_is_click_target: true,
            invocation: "hover, Ctrl+Space / Ctrl+Shift+P, or click the pill",
            switcher_row_height_px: 36,
            switcher_panel_width_milli: 360,
            pill: PillSpec {
                anchor: "top-centre",
                collapsed_min_width_px: 180,
                collapsed_height_px: 36,
                top_inset_px: 12,
                expanded_width_milli: 380,
                expanded_height_milli: 640,
                corner_radius_px: 18,
                glass_opacity_milli: 580,
                backdrop_blur_px: 20,
                expansion_content: PILL_EXPANSION_CONTENT,
            },
        },
    }
}

/// A typed switch intent: what voice, the command palette, and
/// `canvasctl desktop <utterance>` all produce. Hosts execute it
/// through the existing workspace-switch path; parsing never guesses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "intent", rename_all = "snake_case")]
pub enum DesktopIntent {
    /// Pull/swap/show a named Desktop, e.g. "Puget", "pull up FPL".
    Switch { desktop_id: &'static str },
    /// "swap", "swap back", "previous desktop".
    SwapBack,
    /// "show desktops", "switcher", "list desktops".
    OpenSwitcher,
}

const SWITCH_VERBS: &[&str] = &[
    "pull", "swap", "show", "switch", "go", "open", "bring", "load", "jump",
];

fn desktop_alias(word: &str) -> Option<&'static str> {
    match word {
        "fpl" => Some("fpl"),
        "mycelium" => Some("mycelium"),
        "personal" => Some("personal"),
        "puget" => Some("puget-audio"),
        "ohm" => Some("ohm"),
        _ => None,
    }
}

/// Voice/command grammar (deliberately small):
///
/// ```text
/// [hey] [canvas] [please] (pull|swap|show|switch|go|open|bring|load|jump)
///     [up|to|over to] [the] [desktop] <name> [desktop] [please]
/// <name>                      bare name switches ("Puget", "FPL")
/// swap [back] | previous [desktop] | back
/// show|list|open desktops | switcher | desktops
/// ```
///
/// Names: fpl, mycelium, personal, puget [audio], ohm. Anything else is
/// an error carrying the heard text — a mis-hear must never switch to a
/// guessed Desktop.
pub fn parse_desktop_intent(utterance: &str) -> Result<DesktopIntent, String> {
    let heard = utterance.trim();
    let words: Vec<String> = heard
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    let mut rest: &[String] = &words;
    // Wake / filler prefix.
    while matches!(rest.first().map(String::as_str), Some("hey" | "canvas" | "please")) {
        rest = &rest[1..];
    }
    if rest.is_empty() {
        return Err(format!("no desktop command heard in {heard:?}"));
    }
    let joined = rest.join(" ");
    if matches!(
        joined.as_str(),
        "desktops" | "switcher" | "show desktops" | "list desktops" | "open desktops"
            | "show switcher" | "open switcher"
    ) {
        return Ok(DesktopIntent::OpenSwitcher);
    }
    if matches!(
        joined.as_str(),
        "swap" | "swap back" | "previous" | "previous desktop" | "back" | "go back"
    ) {
        return Ok(DesktopIntent::SwapBack);
    }
    if SWITCH_VERBS.contains(&rest[0].as_str()) {
        rest = &rest[1..];
        while matches!(
            rest.first().map(String::as_str),
            Some("up" | "to" | "over" | "the" | "desktop")
        ) {
            rest = &rest[1..];
        }
    }
    // Trailing filler: "<name> desktop please".
    while matches!(rest.last().map(String::as_str), Some("desktop" | "please")) {
        rest = &rest[..rest.len() - 1];
    }
    let target = match rest {
        [name] => desktop_alias(name),
        [name, second] if name == "puget" && second == "audio" => Some("puget-audio"),
        _ => None,
    };
    target
        .map(|desktop_id| DesktopIntent::Switch { desktop_id })
        .ok_or_else(|| {
            format!(
                "unknown desktop in {heard:?}; expected one of FPL, Mycelium, \
                 Personal, Puget Audio, Ohm"
            )
        })
}

/// On-demand switcher overlay state: clean list, keyboard/D-pad
/// navigable, type-to-search on the desk, current Desktop indicated.
/// Pure state; hosts render it at profile density.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwitcherOverlay {
    pub open: bool,
    pub query: String,
    pub selected: usize,
    pub current_desktop_id: Option<&'static str>,
}

impl SwitcherOverlay {
    pub fn open(current: Option<&str>) -> Self {
        let current_desktop_id = current.and_then(canonical_desktop_id);
        let selected = current_desktop_id
            .and_then(|id| DESKTOPS.iter().position(|d| d.id == id))
            .unwrap_or(0);
        Self {
            open: true,
            query: String::new(),
            selected,
            current_desktop_id,
        }
    }

    pub fn matches(&self) -> Vec<&'static DesktopIdentity> {
        let query = self.query.trim().to_ascii_lowercase();
        DESKTOPS
            .iter()
            .filter(|d| {
                query.is_empty()
                    || d.id.contains(&query)
                    || d.label.to_ascii_lowercase().contains(&query)
            })
            .collect()
    }

    pub fn move_selection(&mut self, delta: i32) {
        let count = self.matches().len();
        if count == 0 {
            self.selected = 0;
            return;
        }
        let next = self.selected as i32 + delta;
        self.selected = next.rem_euclid(count as i32) as usize;
    }

    pub fn set_query(&mut self, query: String) {
        self.query = query;
        self.selected = 0;
    }

    pub fn is_current(&self, desktop: &DesktopIdentity) -> bool {
        self.current_desktop_id == Some(desktop.id)
    }

    /// Enter/OK: the intent to execute, closing the overlay.
    pub fn confirm(&mut self) -> Option<DesktopIntent> {
        let desktop = self.matches().get(self.selected).copied()?;
        self.open = false;
        Some(DesktopIntent::Switch {
            desktop_id: desktop.id,
        })
    }

    pub fn cancel(&mut self) {
        self.open = false;
    }
}

/// Brief transition spec (deprioritized polish): one 300–500 ms
/// ease-out on switch — background crossfade, tiles settle from a
/// slight scale/offset — then still. No ambient motion. Reduced
/// motion (or a still appearance) is an instant cut. Input is never
/// locked to the animation; a new switch retargets immediately.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SwitchTransition {
    pub duration_ms: u32,
    pub reduced_motion: bool,
}

impl SwitchTransition {
    pub fn for_profile(profile: ScreenProfile, reduced_motion: bool) -> Self {
        Self {
            duration_ms: match profile.id {
                ScreenProfileId::Tv10foot => 450,
                ScreenProfileId::DeskMultidisplay | ScreenProfileId::Laptop => 380,
            },
            reduced_motion,
        }
    }

    /// Eased progress 0..=1 at `elapsed_ms`; 1.0 when done or reduced.
    pub fn progress(&self, elapsed_ms: u32) -> f32 {
        if self.reduced_motion || self.duration_ms == 0 {
            return 1.0;
        }
        let t = (elapsed_ms as f32 / self.duration_ms as f32).clamp(0.0, 1.0);
        1.0 - (1.0 - t).powi(3) // ease-out cubic
    }

    /// (background crossfade alpha of incoming, tile scale, tile y-offset px)
    pub fn frame(&self, elapsed_ms: u32) -> (f32, f32, f32) {
        let p = self.progress(elapsed_ms);
        (p, 1.0 - 0.03 * (1.0 - p), 10.0 * (1.0 - p))
    }
}

/// Rich Mu surface definitions. Widgets are embodied intent/context
/// surfaces, not plain lists: each card carries identity, provenance,
/// freshness, and the intent it offers. Envelope identity is
/// `(project_id, page_id, widget_id)` exactly, per MuPageIdentity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct RichWidgetDef {
    pub widget_id: &'static str,
    pub title: &'static str,
    /// Page the widget lives on in the published gallery.
    pub page_id: &'static str,
    /// What one card/series must carry. No plain name-only rows.
    pub card_fields: &'static [&'static str],
    /// Intent a select/OK/click offers.
    pub select_intent: &'static str,
    /// Real source; snapshot provenance + observed_at are mandatory.
    pub source: &'static str,
    pub empty_state: &'static str,
}

/// Recent files from VFS as rich tiles/cards: thumbnail or type mark,
/// name, where it lives, when it changed, who/what touched it, and a
/// direct open intent. Replaces the `vfs-files`/`vfs-images`
/// status_list summaries (counts + category labels) on the resources
/// page; counts move to the widget header.
pub const RECENT_FILES_WIDGET: RichWidgetDef = RichWidgetDef {
    widget_id: "recent-files",
    title: "Recent files",
    page_id: "resources",
    card_fields: &[
        "thumbnail_or_type_mark",
        "name",
        "vfs_path",
        "modified_at (relative + absolute)",
        "size",
        "kind (image/doc/code/audio/receipt)",
        "provenance (desktop/project, last writer or spore)",
    ],
    select_intent: "open the file in the reader surface (VFS path preserved)",
    source: "VFS index per Desktop (pris index today), newest first, \
             bounded page with +N more",
    empty_state: "honest waiting tile naming the exact identity and source",
};

/// Marbles charts integrated as first-class context, not a gallery
/// page: activity (created/closed), status bars, and per-project
/// counts share one widget with a range selector, fed by the same
/// Records scan that already publishes marbles-activity/project-bars.
pub const MARBLES_CHARTS_WIDGET: RichWidgetDef = RichWidgetDef {
    widget_id: "marbles-charts",
    title: "Marbles",
    page_id: "overview",
    card_fields: &[
        "created/closed daily series (14d default)",
        "status bars (open/review/blocked/in_progress/deferred/closed)",
        "open count + net trend",
        "top blocked/stale issues as selectable rows",
        "source + observed_at",
    ],
    select_intent: "open the Marbles board / issue in context",
    source: "soil:records/scan <desktop>/avery/marbles, marbles.issue@1 + \
             marbles_event@1 daily counts",
    empty_state: "honest waiting tile naming the exact identity and source",
};

/// Agents/directors with real data: who is running, on what, since
/// when, last progress — the directors/workers tile that landed
/// 2026-12-20, kept as the canonical agents surface.
pub const AGENTS_WIDGET: RichWidgetDef = RichWidgetDef {
    widget_id: "agents",
    title: "Directors & workers",
    page_id: "tables",
    card_fields: &[
        "director/worker name",
        "task + project",
        "state (running/escalated/blocked/done)",
        "host",
        "last progress (relative)",
        "queue depth for directors",
    ],
    select_intent: "open the agent transcript/status in context",
    source: "theseus:agents / directors projection, live where available, \
             snapshot provenance otherwise",
    empty_state: "honest waiting tile naming the exact identity and source",
};

pub const RICH_WIDGETS: &[RichWidgetDef] = &[
    RECENT_FILES_WIDGET,
    MARBLES_CHARTS_WIDGET,
    AGENTS_WIDGET,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn puget_aliases_are_one_desktop_and_hosts_are_not_desktops() {
        assert_eq!(canonical_desktop_id("puget"), Some("puget-audio"));
        assert_eq!(canonical_desktop_id("Puget-Audio"), Some("puget-audio"));
        assert_eq!(canonical_desktop_id("fpl"), Some("fpl"));
        // The 2026-12-20 split: legacy project/host names are not Desktops.
        assert_eq!(canonical_desktop_id("dock"), None);
        assert_eq!(canonical_desktop_id("studio"), None);
        assert_eq!(canonical_desktop_id("workspace-alpha"), None);
    }

    #[test]
    fn background_resolves_from_desktop_only() {
        let fpl = resolve_background("fpl").unwrap();
        assert_eq!(fpl.vfs_path, Some("canvas/backgrounds/fpl.png"));
        assert_eq!(
            fpl.vfs_url.as_deref(),
            Some("https://hysteresis.myc/vfs/fpl/canvas/backgrounds/fpl.png")
        );
        // TV menu id and MCP id land on the same background.
        assert_eq!(
            resolve_background("puget").unwrap().vfs_path,
            resolve_background("puget-audio").unwrap().vfs_path
        );
        // Explicit roster path, not the `<id>.png` convention the TV
        // host used: VFS holds puget-mixing-desk.png, so fetching
        // puget.png could never arrive.
        assert_eq!(
            resolve_background("puget").unwrap().vfs_path,
            Some("canvas/backgrounds/puget-mixing-desk.png")
        );
        // Personal: honest theme fallback, no invented asset.
        assert_eq!(resolve_background("personal").unwrap().vfs_path, None);
        // A project id never selects a background.
        assert!(resolve_background("dock").is_none());
    }

    #[test]
    fn chrome_is_minimal_and_switcher_is_on_demand() {
        for profile in [ScreenProfile::tv_10foot(), ScreenProfile::desk_multidisplay()] {
            let chrome = chrome_spec(profile);
            assert!(chrome.shows_desktop_name && chrome.shows_status);
            assert!(!chrome.persistent_buttons);
            assert!(chrome.switcher_on_demand);
            assert!(!profile.switcher_always_visible);
        }
        // TV: no click targets at all. Desk: the name opens the switcher.
        assert!(!chrome_spec(ScreenProfile::tv_10foot()).name_is_click_target);
        assert!(chrome_spec(ScreenProfile::desk_multidisplay()).name_is_click_target);
        assert!(
            chrome_spec(ScreenProfile::tv_10foot()).switcher_row_height_px
                > chrome_spec(ScreenProfile::desk_multidisplay()).switcher_row_height_px
        );
    }

    #[test]
    fn pill_is_glass_floating_and_expands_on_voice() {
        for profile in [ScreenProfile::tv_10foot(), ScreenProfile::desk_multidisplay()] {
            let pill = chrome_spec(profile).pill;
            assert!(pill.anchor.starts_with("top-centre"));
            // Glass, not an opaque bar; blur where the host supports it.
            assert!(pill.glass_opacity_milli < 1000 && pill.backdrop_blur_px > 0);
            assert_eq!(pill.corner_radius_px * 2, pill.collapsed_height_px);
            assert!(pill.expansion_content.iter().any(|c| c.contains("switcher")));
            assert!(pill.expansion_content.iter().any(|c| c.contains("recent-files")));
            assert!(pill.expansion_content.iter().any(|c| c.contains("marbles")));
            assert!(pill.expansion_content.iter().any(|c| c.contains("agents")));
            let (w0, h0, _) = pill_frame(pill, PillState::Collapsed);
            let (w1, h1, _) = pill_frame(pill, PillState::Expanded);
            assert_eq!(w0, 0);
            assert_eq!(w1, pill.expanded_width_milli);
            assert!(h1 > h0);
        }
        // TV pill is the larger, 10-foot version of the same object.
        assert!(
            chrome_spec(ScreenProfile::tv_10foot()).pill.collapsed_height_px
                > chrome_spec(ScreenProfile::desk_multidisplay()).pill.collapsed_height_px
        );
        // Voice pull: expand (intent visible), swap, collapse.
        assert_eq!(
            pill_sequence(parse_desktop_intent("Puget").unwrap()),
            vec![
                PillStep::Expand,
                PillStep::Swap { desktop_id: "puget-audio" },
                PillStep::Collapse
            ]
        );
        assert_eq!(
            pill_sequence(parse_desktop_intent("swap to FPL").unwrap())[1],
            PillStep::Swap { desktop_id: "fpl" }
        );
        assert_eq!(
            pill_sequence(parse_desktop_intent("show desktops").unwrap()),
            vec![PillStep::Expand, PillStep::ShowSwitcher]
        );
    }

    #[test]
    fn voice_grammar_pulls_and_swaps_desktops() {
        let switch = |id| DesktopIntent::Switch { desktop_id: id };
        assert_eq!(parse_desktop_intent("Puget"), Ok(switch("puget-audio")));
        assert_eq!(parse_desktop_intent("FPL"), Ok(switch("fpl")));
        assert_eq!(
            parse_desktop_intent("pull up Puget Audio"),
            Ok(switch("puget-audio"))
        );
        assert_eq!(
            parse_desktop_intent("swap to FPL desktop"),
            Ok(switch("fpl"))
        );
        assert_eq!(
            parse_desktop_intent("hey canvas, show the Ohm desktop please"),
            Ok(switch("ohm"))
        );
        assert_eq!(
            parse_desktop_intent("go to mycelium"),
            Ok(switch("mycelium"))
        );
        assert_eq!(parse_desktop_intent("swap"), Ok(DesktopIntent::SwapBack));
        assert_eq!(
            parse_desktop_intent("swap back"),
            Ok(DesktopIntent::SwapBack)
        );
        assert_eq!(
            parse_desktop_intent("show desktops"),
            Ok(DesktopIntent::OpenSwitcher)
        );
        // Mis-hears and host names never guess a Desktop.
        assert!(parse_desktop_intent("dock").is_err());
        assert!(parse_desktop_intent("pull up the studio").is_err());
        assert!(parse_desktop_intent("").is_err());
        assert!(parse_desktop_intent("play some music").is_err());
    }

    #[test]
    fn overlay_searches_navigates_and_marks_current() {
        let mut overlay = SwitcherOverlay::open(Some("puget"));
        assert_eq!(overlay.current_desktop_id, Some("puget-audio"));
        assert!(overlay.is_current(desktop("puget-audio").unwrap()));
        assert_eq!(overlay.matches().len(), 5);
        overlay.move_selection(1);
        overlay.move_selection(-2);
        overlay.set_query("pu".into());
        assert_eq!(overlay.matches().len(), 1);
        assert_eq!(
            overlay.confirm(),
            Some(DesktopIntent::Switch {
                desktop_id: "puget-audio"
            })
        );
        assert!(!overlay.open);
    }

    #[test]
    fn transition_is_brief_eased_and_reduced_motion_cuts() {
        for profile in [ScreenProfile::tv_10foot(), ScreenProfile::desk_multidisplay()] {
            let t = SwitchTransition::for_profile(profile, false);
            assert!((300..=500).contains(&t.duration_ms));
            assert_eq!(t.progress(0), 0.0);
            assert_eq!(t.progress(t.duration_ms), 1.0);
            assert!(t.progress(t.duration_ms / 4) > 0.25);
            let (alpha, scale, offset) = t.frame(t.duration_ms);
            assert_eq!((alpha, scale, offset), (1.0, 1.0, 0.0));
            let reduced = SwitchTransition::for_profile(profile, true);
            assert_eq!(reduced.progress(0), 1.0);
        }
    }

    #[test]
    fn rich_widgets_carry_context_and_intent() {
        for widget in RICH_WIDGETS {
            assert!(!widget.card_fields.is_empty());
            assert!(!widget.select_intent.is_empty());
            assert!(widget.empty_state.contains("waiting"));
        }
        assert_eq!(RECENT_FILES_WIDGET.widget_id, "recent-files");
        assert_eq!(MARBLES_CHARTS_WIDGET.page_id, "overview");
        assert_eq!(AGENTS_WIDGET.page_id, "tables");
    }
}
