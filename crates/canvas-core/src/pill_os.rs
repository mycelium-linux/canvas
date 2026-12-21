//! Floating pill as the Mycelium OS manager surface (Avery, 2026-12-20).
//!
//! The pill is not a switcher with extras; it manages the whole OS.
//! Background switching is the first slice. Expanded, the pill carries
//! Desktops, live agents/directors work, recent VFS, Marbles, system /
//! health, and the voice/command line. Collapsed, it is Desktop name
//! plus a live status summary (agents running/blocked, freshness).
//!
//! Alive, not a slideshow: agent work streams into tiles and the pill
//! status continuously via subscriptions/polling with `observed_at`,
//! independent of Desktop switches. There is no kiosk rotation and no
//! update-only-on-switch. Stale data says so; waiting tiles name the
//! exact envelope identity they are waiting for.
//!
//! Concept note: the floating-pill form is a concept reference only
//! (PixelPerch, named by Avery). No code or design assets are copied;
//! this is our own contract for the Rust shell, and the existing dock
//! edges — which feel excellent — are preserved untouched. The pill
//! floats over the background; it does not replace dock geometry.
//!
//! Readability is a hard requirement, per profile: type scale and
//! spacing tokens differ for `tv-10foot` vs `desk-multidisplay`, text
//! on a background-derived palette must pass a contrast guard, and
//! the render proof must be readable at TV distance and at desk
//! density. FPL background is visible on TV as of 2026-12-20 evening
//! (identity fix landed TV-side); palette derivation below is what
//! makes tiles readable over it and every other Desktop background.

use crate::screen_profile::{ScreenProfile, ScreenProfileId};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------
// Rounded corners: reuse the original Canvas radius tokens, invent none.
//
// Source of truth: `vendor/coherence-tokens/src/generated.rs`
// (RADIUS_XS 2 / RADIUS_SM 4 / RADIUS_MD 6 / RADIUS_LG 8, both modes),
// surfaced as `ThemeMetrics::{radius_xs,radius_sm,radius_md,radius_lg}`
// with `radius == radius_md` as the default component radius
// (`crates/canvas-core/src/lib.rs`, `ThemeMetrics::tokens`).
// Existing usage: panels/cards draw `radius_sm`, square (`0.0`) in
// compact density (`crates/canvas-widgets/src/live/app_chrome.rs`,
// `panel_style_with_density`); rich/approval/command cards draw
// `radius_sm` (`crates/canvas-widgets/src/live.rs`). The pill keeps
// its capsule radius (half the collapsed height, `switcher::PillSpec`)
// and expands to the panel radius below. Gapless tiling is square,
// following the compact-panel precedent.
// ---------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RadiusTokens {
    pub xs: f32,
    pub sm: f32,
    pub md: f32,
    pub lg: f32,
    /// Tile corner radius (default component radius).
    pub tile: f32,
    /// Inner card corner radius.
    pub card: f32,
    /// Expanded pill panel corner radius.
    pub panel: f32,
}

impl RadiusTokens {
    pub fn coherence() -> Self {
        use coherence_tokens::light as t;
        Self {
            xs: t::RADIUS_XS,
            sm: t::RADIUS_SM,
            md: t::RADIUS_MD,
            lg: t::RADIUS_LG,
            tile: t::RADIUS_MD,
            card: t::RADIUS_SM,
            panel: t::RADIUS_LG,
        }
    }

    /// Gapless tiling: square corners so tiles meet edge to edge.
    pub fn gapless() -> Self {
        let base = Self::coherence();
        Self {
            tile: 0.0,
            card: base.xs,
            panel: base.lg,
            ..base
        }
    }
}

// ---------------------------------------------------------------------
// Density modes + optional gaps, orthogonal to screen profile.
// ---------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DensityMode {
    /// Profile defaults: desk 12px gap / 1.0 type, TV 24px / 1.6 type.
    Comfortable,
    /// Desk power density: half gaps/margins, smaller type, more tiles.
    Compact,
    /// 10-foot density on any host: TV type/gaps, few large tiles.
    TenFoot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GapMode {
    /// Gaps and page margin from the density resolution.
    Gapped,
    /// Gapless tiling: no tile gap, no page margin, square tiles.
    /// The background shows only where no tile covers it; the pill
    /// still floats (dock edges and pill geometry are unaffected).
    Gapless,
}

/// Type + spacing tokens resolved for one (profile, density, gaps)
/// combination. Readability floors are part of the contract: body
/// text never resolves below `min_body_px` for the profile, and hosts
/// must not shrink type to fit more tiles — page instead.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ResolvedLayout {
    pub profile: ScreenProfileId,
    pub density: DensityMode,
    pub gaps: GapMode,
    pub grid_columns: u32,
    pub max_tiles_per_page: u32,
    pub type_scale_milli: u32,
    /// Body text size in px at this resolution (16px base token).
    pub body_px: f32,
    pub small_px: f32,
    pub title_px: f32,
    /// Readability floor for body text on this profile.
    pub min_body_px: f32,
    pub tile_gap_px: u32,
    pub page_margin_px: u32,
    pub tile_padding_px: u32,
    pub radius: RadiusTokens,
}

pub fn resolve_layout(
    profile: ScreenProfile,
    density: DensityMode,
    gaps: GapMode,
) -> ResolvedLayout {
    use coherence_tokens::light as t;
    let (mut columns, mut max_tiles, mut type_milli, mut gap, mut margin) = match density {
        DensityMode::Comfortable => (
            profile.grid_columns,
            profile.max_tiles_per_page,
            profile.type_scale_milli,
            profile.tile_gap_px,
            profile.page_margin_px,
        ),
        DensityMode::Compact => (
            profile.grid_columns + 2,
            profile.max_tiles_per_page * 3 / 2,
            875,
            (profile.tile_gap_px / 2).max(4),
            (profile.page_margin_px / 2).max(8),
        ),
        DensityMode::TenFoot => (2, 5, 1600, 24, 32),
    };
    if gaps == GapMode::Gapless {
        gap = 0;
        margin = 0;
        // Gapless earns one more column of tiles on the desk; the TV
        // stays at two large columns for distance readability.
        if profile.id == ScreenProfileId::DeskMultidisplay && density != DensityMode::TenFoot {
            columns += 1;
            max_tiles += columns;
        }
    }
    let scale = type_milli as f32 / 1000.0;
    let min_body_px = match profile.id {
        // 16px base * 1.6 = 25.6px body at 10 feet; floor just under.
        ScreenProfileId::Tv10foot => 24.0,
        ScreenProfileId::DeskMultidisplay | ScreenProfileId::Laptop => 13.0,
    };
    // Contrast/readability guard on type: never resolve body text
    // below the profile floor; compact on TV is still TV-readable.
    let body_px = (t::FONT_SIZE_BASE * scale).max(min_body_px);
    let effective_scale = body_px / t::FONT_SIZE_BASE;
    type_milli = (effective_scale * 1000.0).round() as u32;
    ResolvedLayout {
        profile: profile.id,
        density,
        gaps,
        grid_columns: columns,
        max_tiles_per_page: max_tiles,
        type_scale_milli: type_milli,
        body_px,
        small_px: t::FONT_SIZE_SM * effective_scale,
        title_px: t::FONT_SIZE_XL * effective_scale,
        min_body_px,
        tile_gap_px: gap,
        page_margin_px: margin,
        tile_padding_px: match density {
            DensityMode::Compact => t::SPACE_2 as u32,
            DensityMode::Comfortable => t::SPACE_3 as u32,
            DensityMode::TenFoot => t::SPACE_4 as u32,
        },
        radius: if gaps == GapMode::Gapless {
            RadiusTokens::gapless()
        } else {
            RadiusTokens::coherence()
        },
    }
}

// ---------------------------------------------------------------------
// Theme palette derivation from the Desktop background.
//
// Principle (reimplemented, no external code bundled): palette
// extremes first, preserve the black/cyan anchors, perceptual
// (Oklab) adjustment. The darkest/lightest background extremes set
// surface and text before the dominant colour is allowed to tint
// anything, so a bright dominant cannot wash out text. Every text
// token then passes a WCAG contrast guard against its surface;
// accent passes a lower guard as a large/graphic element. A palette
// that cannot pass is adjusted in Oklab lightness, never shipped
// failing and never silently replaced with another Desktop's theme.
// ---------------------------------------------------------------------

/// Jarvis HUD anchors, preserved across every derived palette.
pub const ANCHOR_BLACK: [u8; 3] = [0, 0, 0];
pub const ANCHOR_CYAN: [u8; 3] = [0, 229, 255];

pub const MIN_TEXT_CONTRAST: f32 = 4.5;
pub const MIN_MUTED_CONTRAST: f32 = 3.5;
pub const MIN_ACCENT_CONTRAST: f32 = 3.0;

/// Colour statistics a host extracts from the background image
/// (downsampled histogram). Derivation is pure over these, so hosts
/// and tests agree without sharing image code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackgroundColorStats {
    pub darkest: [u8; 3],
    pub lightest: [u8; 3],
    pub dominant: [u8; 3],
    /// Most saturated representative colour (accent candidate).
    pub most_saturated: [u8; 3],
}

/// Per-Desktop theme tokens derived from its background. Same token
/// names as `ThemePalette` roles so renderers consume either source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopThemeTokens {
    pub dark: bool,
    pub background: [u8; 3],
    pub surface: [u8; 3],
    pub surface_raised: [u8; 3],
    pub text: [u8; 3],
    pub text_muted: [u8; 3],
    pub accent: [u8; 3],
    pub border: [u8; 3],
}

fn linearize(channel: u8) -> f32 {
    let c = channel as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub fn relative_luminance(rgb: [u8; 3]) -> f32 {
    0.2126 * linearize(rgb[0]) + 0.7152 * linearize(rgb[1]) + 0.0722 * linearize(rgb[2])
}

pub fn contrast_ratio(a: [u8; 3], b: [u8; 3]) -> f32 {
    let (hi, lo) = {
        let (la, lb) = (relative_luminance(a), relative_luminance(b));
        if la >= lb { (la, lb) } else { (lb, la) }
    };
    (hi + 0.05) / (lo + 0.05)
}

fn mix(a: [u8; 3], b: [u8; 3], amount: f32) -> [u8; 3] {
    std::array::from_fn(|i| {
        (a[i] as f32 * (1.0 - amount) + b[i] as f32 * amount).round() as u8
    })
}

/// sRGB -> Oklab (Björn Ottosson matrices), for perceptual lightness
/// steps in the contrast guard. Principle only; ~30 lines, ours.
fn to_oklab(rgb: [u8; 3]) -> [f32; 3] {
    let (r, g, b) = (
        linearize(rgb[0]),
        linearize(rgb[1]),
        linearize(rgb[2]),
    );
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    [
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    ]
}

fn from_oklab(lab: [f32; 3]) -> [u8; 3] {
    let l = (lab[0] + 0.3963377774 * lab[1] + 0.2158037573 * lab[2]).powi(3);
    let m = (lab[0] - 0.1055613458 * lab[1] - 0.0638541728 * lab[2]).powi(3);
    let s = (lab[0] - 0.0894841775 * lab[1] - 1.2914855480 * lab[2]).powi(3);
    let linear = [
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
    ];
    std::array::from_fn(|i| {
        let c = linear[i].clamp(0.0, 1.0);
        let srgb = if c <= 0.0031308 {
            12.92 * c
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        };
        (srgb.clamp(0.0, 1.0) * 255.0).round() as u8
    })
}

/// Step `fg` in Oklab lightness away from `bg` until it passes
/// `min_ratio`. Hue/chroma are preserved; only lightness moves.
fn ensure_contrast(fg: [u8; 3], bg: [u8; 3], min_ratio: f32) -> [u8; 3] {
    if contrast_ratio(fg, bg) >= min_ratio {
        return fg;
    }
    let lighten = relative_luminance(bg) < 0.18;
    let mut lab = to_oklab(fg);
    for _ in 0..60 {
        lab[0] = if lighten {
            (lab[0] + 0.02).min(1.0)
        } else {
            (lab[0] - 0.02).max(0.0)
        };
        let candidate = from_oklab(lab);
        if contrast_ratio(candidate, bg) >= min_ratio {
            return candidate;
        }
        if lab[0] <= 0.0 || lab[0] >= 1.0 {
            break;
        }
    }
    // Extremes always pass against any mid surface; pick the anchor
    // side that does. This is the guard's floor, not a fallback theme.
    if contrast_ratio([255, 255, 255], bg) >= contrast_ratio(ANCHOR_BLACK, bg) {
        [255, 255, 255]
    } else {
        ANCHOR_BLACK
    }
}

pub fn derive_palette(stats: BackgroundColorStats) -> DesktopThemeTokens {
    // Extremes first: mode and surface/text come from the darkest and
    // lightest background colours, anchored toward black. The
    // dominant colour only tints the surface afterwards.
    let dark = relative_luminance(stats.dominant) < 0.35;
    let (background, surface, surface_raised, text_base, border_base) = if dark {
        let background = mix(stats.darkest, ANCHOR_BLACK, 0.55);
        let surface = mix(mix(stats.darkest, ANCHOR_BLACK, 0.35), stats.dominant, 0.18);
        let raised = mix(surface, stats.lightest, 0.10);
        let text = mix(stats.lightest, [255, 255, 255], 0.55);
        let border = mix(surface, stats.lightest, 0.28);
        (background, surface, raised, text, border)
    } else {
        let background = mix(stats.lightest, [255, 255, 255], 0.45);
        let surface = mix(mix(stats.lightest, [255, 255, 255], 0.25), stats.dominant, 0.12);
        let raised = mix(surface, [255, 255, 255], 0.35);
        let text = mix(stats.darkest, ANCHOR_BLACK, 0.55);
        let border = mix(surface, stats.darkest, 0.30);
        (background, surface, raised, text, border)
    };
    // Accent: the background's most saturated colour, unless the
    // background is near-monochrome — then the cyan anchor carries
    // identity (black/cyan HUD) instead of a grey "accent".
    let chroma = {
        let c = stats.most_saturated;
        c.iter().max().unwrap() - c.iter().min().unwrap()
    };
    let accent_base = if chroma >= 24 {
        stats.most_saturated
    } else {
        ANCHOR_CYAN
    };
    let text = ensure_contrast(text_base, surface, MIN_TEXT_CONTRAST);
    let muted_base = mix(text, surface, 0.38);
    DesktopThemeTokens {
        dark,
        background,
        surface,
        surface_raised,
        text,
        text_muted: ensure_contrast(muted_base, surface, MIN_MUTED_CONTRAST),
        accent: ensure_contrast(accent_base, surface, MIN_ACCENT_CONTRAST),
        border: border_base,
    }
}

impl DesktopThemeTokens {
    /// The guard, checkable by hosts/tests/render proofs.
    pub fn passes_contrast_guard(&self) -> bool {
        contrast_ratio(self.text, self.surface) >= MIN_TEXT_CONTRAST
            && contrast_ratio(self.text, self.surface_raised) >= MIN_TEXT_CONTRAST
            && contrast_ratio(self.text_muted, self.surface) >= MIN_MUTED_CONTRAST
            && contrast_ratio(self.accent, self.surface) >= MIN_ACCENT_CONTRAST
    }
}

// ---------------------------------------------------------------------
// Pill OS sections: what expansion manages, in order.
// ---------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PillSectionId {
    Desktops,
    AgentsLive,
    RecentFiles,
    Marbles,
    SystemHealth,
    Command,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PillSectionDef {
    pub id: PillSectionId,
    pub title: &'static str,
    /// Exact Mu envelope identity, when the section is a Mu surface.
    /// `None` = host/OS surface (switcher, command line).
    pub mu_identity: Option<&'static str>,
    pub source: &'static str,
    /// Live sections update continuously while collapsed or expanded;
    /// expansion never triggers the first fetch.
    pub live: bool,
    pub select_intent: &'static str,
}

pub const PILL_OS_SECTIONS: &[PillSectionDef] = &[
    PillSectionDef {
        id: PillSectionId::Desktops,
        title: "Desktops",
        mu_identity: None,
        source: "screen_profile::DESKTOPS roster + resolve_background identity",
        live: false,
        select_intent: "switch Desktop (background, palette, tiles follow one identity)",
    },
    PillSectionDef {
        id: PillSectionId::AgentsLive,
        title: "Agents & directors",
        mu_identity: Some("mycelium/tables/agents"),
        source: "theseus:agents / directors projection",
        live: true,
        select_intent: "open agent transcript/status in context",
    },
    PillSectionDef {
        id: PillSectionId::RecentFiles,
        title: "Recent files",
        mu_identity: Some("mycelium/resources/recent-files"),
        source: "VFS index per Desktop, newest first",
        live: true,
        select_intent: "open file in reader (VFS path preserved)",
    },
    PillSectionDef {
        id: PillSectionId::Marbles,
        title: "Marbles",
        mu_identity: Some("mycelium/overview/marbles-charts"),
        source: "soil:records/scan <desktop>/avery/marbles",
        live: true,
        select_intent: "open Marbles board / issue in context",
    },
    PillSectionDef {
        id: PillSectionId::SystemHealth,
        title: "System",
        mu_identity: Some("mycelium/overview/system-health"),
        source: "fleet/host health projection (hosts, MCP, inference)",
        live: true,
        select_intent: "open host/service detail in context",
    },
    PillSectionDef {
        id: PillSectionId::Command,
        title: "Command",
        mu_identity: None,
        source: "voice/command grammar (switcher::parse_desktop_intent + extensions)",
        live: false,
        select_intent: "execute heard intent; mis-hears error, never guess",
    },
];

/// Collapsed pill status: Desktop name plus live work summary. This
/// updates as agent work changes, without expansion or switching.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PillStatus {
    pub desktop_id: String,
    pub desktop_label: String,
    pub agents_running: u32,
    pub agents_blocked: u32,
    pub clock: String,
    /// Age of the freshest live datum behind this status.
    pub observed_age_ms: Option<u64>,
}

impl PillStatus {
    pub fn summary(&self) -> String {
        let mut parts = vec![self.desktop_label.clone()];
        if self.agents_running > 0 {
            parts.push(format!("{} running", self.agents_running));
        }
        if self.agents_blocked > 0 {
            parts.push(format!("{} blocked", self.agents_blocked));
        }
        parts.push(self.clock.clone());
        parts.join(" · ")
    }

    /// Honest staleness: a collapsed pill showing old agent counts
    /// must say so rather than look alive.
    pub fn is_stale(&self, stale_after_ms: u64) -> bool {
        self.observed_age_ms
            .map(|age| age > stale_after_ms)
            .unwrap_or(true)
    }
}

// ---------------------------------------------------------------------
// Alive model: continuous subscriptions, observed_at, stale honesty.
// No kiosk rotation, no slideshow, no update-only-on-switch.
// ---------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubscriptionCadence {
    /// Publisher pushes (Unibus/records eventing where available).
    Push,
    /// Host polls; interval is a ceiling on staleness, not a rotation.
    Poll { interval_ms: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveSubscription {
    /// Exact envelope identity `project/page/widget`.
    pub identity: String,
    pub source: String,
    pub cadence: SubscriptionCadence,
    /// Past this age the surface renders stale (dimmed + age), never
    /// silently fresh. Waiting (no payload yet) is a separate state.
    pub stale_after_ms: u64,
    /// Subscriptions survive Desktop switches and pill collapse;
    /// switching changes which Desktop's tiles show, never whether
    /// data flows.
    pub survives_switch: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LiveUpdateKind {
    Snapshot,
    Delta,
    Heartbeat,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveUpdateEvent {
    pub identity: String,
    pub kind: LiveUpdateKind,
    pub observed_at_ms: u64,
    pub provenance: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Freshness {
    /// No payload yet: honest waiting tile naming the identity.
    Waiting,
    Live { age_ms: u64 },
    Stale { age_ms: u64 },
}

pub fn classify_freshness(
    now_ms: u64,
    observed_at_ms: Option<u64>,
    stale_after_ms: u64,
) -> Freshness {
    match observed_at_ms {
        None => Freshness::Waiting,
        Some(observed) => {
            let age_ms = now_ms.saturating_sub(observed);
            if age_ms > stale_after_ms {
                Freshness::Stale { age_ms }
            } else {
                Freshness::Live { age_ms }
            }
        }
    }
}

/// Default live subscriptions for the pill OS surface. Cadences are
/// ceilings: push where the publisher supports it, poll otherwise.
/// Nothing here rotates pages or waits for a switch to refresh.
pub fn default_live_subscriptions(desktop_id: &str) -> Vec<LiveSubscription> {
    let sub = |identity: &str, source: String, interval_ms: u64, stale_after_ms: u64| {
        LiveSubscription {
            identity: identity.to_owned(),
            source,
            cadence: SubscriptionCadence::Poll { interval_ms },
            stale_after_ms,
            survives_switch: true,
        }
    };
    vec![
        sub(
            "mycelium/tables/agents",
            "theseus:agents / directors projection".into(),
            5_000,
            30_000,
        ),
        sub(
            "mycelium/resources/recent-files",
            format!("VFS index for {desktop_id}, newest first"),
            15_000,
            120_000,
        ),
        sub(
            "mycelium/overview/marbles-charts",
            format!("soil:records/scan {desktop_id}/avery/marbles"),
            30_000,
            180_000,
        ),
        sub(
            "mycelium/overview/system-health",
            "fleet/host health projection".into(),
            10_000,
            60_000,
        ),
    ]
}

// ---------------------------------------------------------------------
// Mu Soil widget library conventions (shared by every rich widget).
// ---------------------------------------------------------------------

/// Conventions every Mu widget in the shared Soil library follows, so
/// recent-files cards, Marbles charts, and agents read as one system
/// at both TV and desk density. Widgets are Soil/Mu surfaces fed by
/// exact-identity envelopes; hosts render, never invent, data.
pub const MU_WIDGET_CONVENTIONS: &[&str] = &[
    "identity: exact (project_id, page_id, widget_id) envelope; no fuzzy match, no profile aliasing",
    "provenance + observed_at on every payload; freshness rendered, stale dimmed with age, waiting names the identity",
    "rich cards over plain lists: thumbnail/type mark, title, context fields, one select intent per card",
    "counts and aggregates live in the widget header, not as summary rows replacing content",
    "bounded pages with +N more; never unbounded lists, never rotation to reveal content",
    "density variants from ResolvedLayout tokens (type/spacing/radius), never widget-local literals",
    "palette from DesktopThemeTokens; text passes the contrast guard on its surface",
    "live by subscription/poll with stale_after_ms; updates land without switch, expansion, or page rotation",
    "empty state is honest waiting text naming source + identity; no fixtures, no invented metrics",
    "select intent opens the thing in context (file reader, board/issue, transcript) with identity preserved",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen_profile::ScreenProfile;

    #[test]
    fn radius_tokens_are_the_original_coherence_scale() {
        let r = RadiusTokens::coherence();
        assert_eq!((r.xs, r.sm, r.md, r.lg), (2.0, 4.0, 6.0, 8.0));
        assert_eq!(r.tile, r.md);
        assert_eq!(r.card, r.sm);
        // Gapless tiling is square, per the compact-panel precedent.
        assert_eq!(RadiusTokens::gapless().tile, 0.0);
    }

    #[test]
    fn density_and_gaps_resolve_per_profile_with_readability_floor() {
        let desk = ScreenProfile::desk_multidisplay();
        let tv = ScreenProfile::tv_10foot();
        let comfortable = resolve_layout(desk, DensityMode::Comfortable, GapMode::Gapped);
        assert_eq!((comfortable.tile_gap_px, comfortable.page_margin_px), (12, 16));
        assert_eq!(comfortable.body_px, 16.0);
        let compact = resolve_layout(desk, DensityMode::Compact, GapMode::Gapped);
        assert!(compact.tile_gap_px < comfortable.tile_gap_px);
        assert!(compact.max_tiles_per_page > comfortable.max_tiles_per_page);
        assert!(compact.body_px >= compact.min_body_px);
        let gapless = resolve_layout(desk, DensityMode::Comfortable, GapMode::Gapless);
        assert_eq!((gapless.tile_gap_px, gapless.page_margin_px), (0, 0));
        assert_eq!(gapless.radius.tile, 0.0);
        assert!(gapless.grid_columns > comfortable.grid_columns);
        // TV stays distance-readable even if compact is requested.
        let tv_compact = resolve_layout(tv, DensityMode::Compact, GapMode::Gapped);
        assert!(tv_compact.body_px >= 24.0);
        let ten_foot = resolve_layout(desk, DensityMode::TenFoot, GapMode::Gapped);
        assert_eq!(ten_foot.grid_columns, 2);
        assert!(ten_foot.body_px >= 24.0);
    }

    #[test]
    fn derived_palettes_pass_contrast_guard_extremes_first() {
        // Dark teal undergrowth-like background.
        let dark_bg = BackgroundColorStats {
            darkest: [4, 18, 16],
            lightest: [190, 230, 210],
            dominant: [16, 52, 44],
            most_saturated: [0, 200, 160],
        };
        let tokens = derive_palette(dark_bg);
        assert!(tokens.dark);
        assert!(tokens.passes_contrast_guard(), "{tokens:?}");
        // Near-monochrome background: cyan anchor carries the accent.
        let mono = BackgroundColorStats {
            darkest: [8, 8, 10],
            lightest: [220, 220, 225],
            dominant: [30, 30, 34],
            most_saturated: [40, 40, 44],
        };
        let tokens = derive_palette(mono);
        assert!(tokens.passes_contrast_guard(), "{tokens:?}");
        assert!(contrast_ratio(tokens.accent, tokens.surface) >= MIN_ACCENT_CONTRAST);
        // Bright background: light mode, still guarded.
        let bright = BackgroundColorStats {
            darkest: [60, 50, 40],
            lightest: [250, 246, 235],
            dominant: [232, 220, 198],
            most_saturated: [200, 90, 30],
        };
        let tokens = derive_palette(bright);
        assert!(!tokens.dark);
        assert!(tokens.passes_contrast_guard(), "{tokens:?}");
        // Hostile mid-tone dominant cannot wash out text: extremes win.
        let hostile = BackgroundColorStats {
            darkest: [20, 20, 20],
            lightest: [235, 235, 235],
            dominant: [128, 128, 128],
            most_saturated: [150, 150, 150],
        };
        assert!(derive_palette(hostile).passes_contrast_guard());
    }

    #[test]
    fn pill_sections_manage_the_os_and_live_ones_stream() {
        let ids: Vec<PillSectionId> = PILL_OS_SECTIONS.iter().map(|s| s.id).collect();
        assert_eq!(
            ids,
            [
                PillSectionId::Desktops,
                PillSectionId::AgentsLive,
                PillSectionId::RecentFiles,
                PillSectionId::Marbles,
                PillSectionId::SystemHealth,
                PillSectionId::Command,
            ]
        );
        for section in PILL_OS_SECTIONS {
            assert!(!section.source.is_empty() && !section.select_intent.is_empty());
            if section.live {
                // Live sections are exact-identity Mu surfaces.
                assert!(section.mu_identity.is_some(), "{section:?}");
            }
        }
        assert_eq!(
            PILL_OS_SECTIONS[1].mu_identity,
            Some("mycelium/tables/agents")
        );
    }

    #[test]
    fn alive_model_updates_without_switch_or_rotation() {
        let subs = default_live_subscriptions("fpl");
        assert_eq!(subs.len(), 4);
        assert!(subs.iter().all(|s| s.survives_switch));
        assert!(subs.iter().any(|s| s.identity == "mycelium/tables/agents"));
        // Freshness: waiting, live, stale — never silently fresh.
        assert_eq!(classify_freshness(10_000, None, 5_000), Freshness::Waiting);
        assert_eq!(
            classify_freshness(10_000, Some(9_000), 5_000),
            Freshness::Live { age_ms: 1_000 }
        );
        assert_eq!(
            classify_freshness(10_000, Some(1_000), 5_000),
            Freshness::Stale { age_ms: 9_000 }
        );
        // Collapsed status summarises live work and admits staleness.
        let status = PillStatus {
            desktop_id: "fpl".into(),
            desktop_label: "FPL".into(),
            agents_running: 3,
            agents_blocked: 1,
            clock: "20:41".into(),
            observed_age_ms: Some(2_000),
        };
        assert_eq!(status.summary(), "FPL · 3 running · 1 blocked · 20:41");
        assert!(!status.is_stale(30_000));
        assert!(status.is_stale(1_000));
    }
}
