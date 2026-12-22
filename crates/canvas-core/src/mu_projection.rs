//! DockCanvas Mu projection core: DockCanvas as one more Canvas screen.
//!
//! The TV and the browser (`canvas.myc`) already render Mu widgets from a
//! placements envelope. Studio's DockCanvas (the iced native host in
//! `crates/canvas`) replicated native KPIs/tasks/clock on every display
//! instead. This module is the pure core that closes that gap: it models
//! DockCanvas as a registered screen target in the one layout registry,
//! parses the same placements envelope the TV/browser consume, and
//! assigns placements to Studio's displays by a data-driven desk policy.
//! It renders nothing; the Mu surface host that draws a projected
//! placement is a separate, still-to-land piece (see
//! `docs/dockcanvas-mu-projection.md` for exactly where it plugs into
//! `crates/canvas/src/main.rs` and what it still needs).
//!
//! Rules carried over from the TV/browser surface (Avery, 2026-12-21):
//!
//! - **Same widget identity everywhere.** A placement's `widget_id` is the
//!   instance id the TV/browser use (`topbar-fpl`, `projects-card`,
//!   `people-fpl`, `unibus-feed-fpl`, `fpl-todos-card`). The instance is
//!   one universal widget (`topbar`, `people`, `unibus-feed`,
//!   `todos-card`) plus a filter parameter (`{"desktop": "fpl"}`) — never
//!   a bespoke per-desktop or per-display copy.
//! - **Omit no-data.** A placement whose spec is missing or empty (the
//!   empty `clock-card` case) is dropped and reported, never rendered as
//!   an empty tile or filled with filler.
//! - **Page hold.** A refresh never changes the held desktop/project.
//!   Placements addressed to another desktop are dropped and reported;
//!   only the explicit one-call switch ([`switch_and_project`]) moves
//!   the held page. Refresh must hold Avery's page.
//! - **Stale is flagged, never silently frozen.** Envelope and heartbeat
//!   age past the policy bound mark the projection (and every placement
//!   in it) stale, so the host must badge/dim rather than present a
//!   frozen frame as live.
//! - **Assignment is data, not copies.** Which display gets the focused
//!   desktop, Mission/next-up, and feed/people is decided by
//!   [`DeskPolicy`] rules over display orientation/primary, and which
//!   role a widget belongs to by the policy's widget→affinity table.
//!   Changing the desk shape is a policy edit, not a code fork.

use crate::screen_profile::{ScreenProfileId, desktop_identity};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The DockCanvas screen target id in the layout registry. TV and
/// browser screens register under their own ids in the same registry;
/// there is one registry, not one per host.
pub const DOCKCANVAS_SCREEN_ID: &str = "dockcanvas-studio";

/// Most displays one screen target may register (matches the host's
/// display inventory bound in `crates/canvas/src/display.rs`).
pub const MAX_DISPLAYS_PER_SCREEN: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Orientation {
    Landscape,
    Portrait,
    Square,
}

impl Orientation {
    pub fn of(width: u32, height: u32) -> Self {
        match width.cmp(&height) {
            std::cmp::Ordering::Greater => Self::Landscape,
            std::cmp::Ordering::Less => Self::Portrait,
            std::cmp::Ordering::Equal => Self::Square,
        }
    }
}

/// One physical display of a registered screen, as the host reports it
/// (Studio today: 1920x1200, 1920x1200 primary, 1200x1920 vertical).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DisplaySpec {
    pub id: String,
    pub width: u32,
    pub height: u32,
    /// The OS primary display. At most one per screen; the desk policy
    /// puts the focused desktop there, never on the combined-desk seam.
    #[serde(default)]
    pub primary: bool,
    pub orientation: Orientation,
}

impl DisplaySpec {
    pub fn new(id: impl Into<String>, width: u32, height: u32, primary: bool) -> Self {
        Self {
            id: id.into(),
            width,
            height,
            primary,
            orientation: Orientation::of(width, height),
        }
    }

    fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() {
            return Err("display id must be nonempty".into());
        }
        if self.width == 0 || self.height == 0 {
            return Err(format!("display {} has zero dimension", self.id));
        }
        // A declared orientation that disagrees with the geometry is a
        // host bug; fail loud instead of assigning by a wrong shape.
        let actual = Orientation::of(self.width, self.height);
        if self.orientation != actual {
            return Err(format!(
                "display {} declares {:?} but {}x{} is {:?}",
                self.id, self.orientation, self.width, self.height, actual
            ));
        }
        Ok(())
    }
}

/// A screen target registered in the one layout registry: who it is,
/// which profile shapes it, and what displays it has. Registration
/// carries no data identity — widget ids and filters are the same on
/// every screen; the profile only shapes assignment and density.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScreenRegistration {
    pub screen_id: String,
    pub profile_id: ScreenProfileId,
    pub displays: Vec<DisplaySpec>,
    pub registered_at_ms: u64,
    /// Last heartbeat from the screen host. Age past the policy bound
    /// marks the screen stale in the registry; it is never silently
    /// treated as live.
    pub heartbeat_at_ms: u64,
}

impl ScreenRegistration {
    /// Studio's DockCanvas: desk-multidisplay profile, displays as the
    /// host enumerated them. The profile is forced here so a typo'd
    /// config cannot register the desk as a 10-foot TV.
    pub fn dockcanvas_studio(displays: Vec<DisplaySpec>, now_ms: u64) -> Result<Self, String> {
        let registration = Self {
            screen_id: DOCKCANVAS_SCREEN_ID.into(),
            profile_id: ScreenProfileId::DeskMultidisplay,
            displays,
            registered_at_ms: now_ms,
            heartbeat_at_ms: now_ms,
        };
        registration.validate()?;
        Ok(registration)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.screen_id.trim().is_empty() {
            return Err("screen_id must be nonempty".into());
        }
        if self.displays.is_empty() || self.displays.len() > MAX_DISPLAYS_PER_SCREEN {
            return Err(format!(
                "screen {} must register 1-{MAX_DISPLAYS_PER_SCREEN} displays",
                self.screen_id
            ));
        }
        let mut ids = BTreeSet::new();
        let mut primaries = 0;
        for display in &self.displays {
            display.validate()?;
            if !ids.insert(display.id.as_str()) {
                return Err(format!(
                    "screen {} registers display {} twice",
                    self.screen_id, display.id
                ));
            }
            primaries += usize::from(display.primary);
        }
        if primaries > 1 {
            return Err(format!(
                "screen {} registers {primaries} primary displays",
                self.screen_id
            ));
        }
        Ok(())
    }

    pub fn heartbeat_age_ms(&self, now_ms: u64) -> u64 {
        now_ms.saturating_sub(self.heartbeat_at_ms)
    }

    pub fn is_stale(&self, now_ms: u64, policy: &DeskPolicy) -> bool {
        self.heartbeat_age_ms(now_ms) > policy.heartbeat_stale_after_ms
    }
}

/// The page a screen is holding: Mission/root (`desktop_id: None`), a
/// desktop, or a desktop+project, plus an optional focused widget.
/// Only [`switch_and_project`] mutates this; refresh never does.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeldPage {
    #[serde(default)]
    pub desktop_id: Option<String>,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub focus_widget_id: Option<String>,
}

impl HeldPage {
    pub fn mission() -> Self {
        Self::default()
    }

    pub fn desktop(desktop_id: &str) -> Self {
        Self {
            desktop_id: Some(desktop_id.into()),
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenEntry {
    pub registration: ScreenRegistration,
    pub held: HeldPage,
}

/// The one layout registry: every Canvas screen target (TV, browser,
/// DockCanvas) with its registration and held page. Switching,
/// refreshing, and stale detection all go through here so no host can
/// fork the page state.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutRegistry {
    screens: BTreeMap<String, ScreenEntry>,
}

impl LayoutRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register (or re-register after a host restart) a screen.
    /// Re-registration preserves the held page: a DockCanvas restart
    /// before/after reboot must come back on Avery's page, not reset
    /// to Mission. Returns the previous registration, if any.
    pub fn register(
        &mut self,
        registration: ScreenRegistration,
    ) -> Result<Option<ScreenRegistration>, String> {
        registration.validate()?;
        let screen_id = registration.screen_id.clone();
        match self.screens.get_mut(&screen_id) {
            Some(entry) => Ok(Some(std::mem::replace(
                &mut entry.registration,
                registration,
            ))),
            None => {
                self.screens.insert(
                    screen_id,
                    ScreenEntry {
                        registration,
                        held: HeldPage::mission(),
                    },
                );
                Ok(None)
            }
        }
    }

    pub fn get(&self, screen_id: &str) -> Option<&ScreenEntry> {
        self.screens.get(screen_id)
    }

    pub fn screen_ids(&self) -> Vec<&str> {
        self.screens.keys().map(String::as_str).collect()
    }

    pub fn heartbeat(&mut self, screen_id: &str, now_ms: u64) -> Result<(), String> {
        let entry = self
            .screens
            .get_mut(screen_id)
            .ok_or_else(|| format!("unknown screen {screen_id:?}"))?;
        entry.registration.heartbeat_at_ms = now_ms;
        Ok(())
    }

    /// Registry view with stale flags computed, for the control surface
    /// that lists screens. A dead host shows up stale, not absent and
    /// not live.
    pub fn statuses(&self, now_ms: u64, policy: &DeskPolicy) -> Vec<ScreenStatus> {
        self.screens
            .values()
            .map(|entry| ScreenStatus {
                screen_id: entry.registration.screen_id.clone(),
                profile_id: entry.registration.profile_id,
                display_count: entry.registration.displays.len(),
                held: entry.held.clone(),
                heartbeat_age_ms: entry.registration.heartbeat_age_ms(now_ms),
                stale: entry.registration.is_stale(now_ms, policy),
            })
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenStatus {
    pub screen_id: String,
    pub profile_id: ScreenProfileId,
    pub display_count: usize,
    pub held: HeldPage,
    pub heartbeat_age_ms: u64,
    pub stale: bool,
}

// ---------------------------------------------------------------------------
// Placements envelope (the TV/browser wire shape)
// ---------------------------------------------------------------------------

/// Normalized bounds in milliunits of the assigned display (0..=1000),
/// integers so projections compare exactly and never drift on floats.
/// Bounds are relative to the display the placement is assigned to; the
/// host scales them to that display's frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoundsMilli {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl BoundsMilli {
    fn validate(&self, widget_id: &str) -> Result<(), String> {
        if self.width == 0 || self.height == 0 {
            return Err(format!("placement {widget_id} has zero-size bounds"));
        }
        if self.x + self.width > 1000 || self.y + self.height > 1000 {
            return Err(format!(
                "placement {widget_id} bounds escape the unit square: {self:?}"
            ));
        }
        Ok(())
    }
}

/// Which desk role a placement belongs to. Derived from the universal
/// widget via the policy table unless the envelope states it; the
/// envelope stating it wins (the solver knows things the table does
/// not), but it is still one of these roles, never a display id — the
/// policy owns display assignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Affinity {
    Topbar,
    FocusedDesktop,
    MissionNextUp,
    Feed,
    People,
    Generic,
}

/// Whether a placement carries a renderable spec. `Missing`/`Empty`
/// placements are omitted (omit-no-data), never rendered blank.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpecPresence {
    Present,
    Missing,
    Empty,
}

impl SpecPresence {
    /// Presence from the wire `spec` value: absent/null is missing; an
    /// empty object, `{"empty": true}`, or an object whose only payload
    /// is an empty `items` list is empty (the empty `clock-card`); any
    /// other value is present. The spec body itself is the Mu host's
    /// business — this core only decides whether there is one.
    pub fn of(spec: Option<&serde_json::Value>) -> Self {
        match spec {
            None | Some(serde_json::Value::Null) => Self::Missing,
            Some(serde_json::Value::Object(map)) => {
                if map.is_empty()
                    || map.get("empty") == Some(&serde_json::Value::Bool(true))
                    || (map.len() == 1
                        && matches!(map.get("items"), Some(serde_json::Value::Array(items)) if items.is_empty()))
                {
                    Self::Empty
                } else {
                    Self::Present
                }
            }
            Some(serde_json::Value::Array(items)) if items.is_empty() => Self::Empty,
            Some(serde_json::Value::String(text)) if text.trim().is_empty() => Self::Empty,
            Some(_) => Self::Present,
        }
    }
}

/// One placement as the envelope carries it: the TV/browser instance id,
/// the universal widget plus its filter parameter, bounds, layer, and
/// spec presence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlacementInput {
    /// Instance id, identical to the TV/browser id (`fpl-todos-card`).
    pub widget_id: String,
    /// Universal widget (`todos-card`). Defaults to `widget_id` when the
    /// instance is unfiltered.
    #[serde(default)]
    pub widget: Option<String>,
    /// Filter parameter selecting this instance of the universal widget
    /// (`{"desktop": "fpl"}`), the same parameter on every screen.
    #[serde(default)]
    pub filter: BTreeMap<String, String>,
    #[serde(default)]
    pub desktop_id: Option<String>,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub affinity: Option<Affinity>,
    pub bounds: BoundsMilli,
    #[serde(default)]
    pub layer: i32,
    /// The Mu spec body, carried opaquely for the surface host. Only
    /// its presence is judged here.
    #[serde(default)]
    pub spec: Option<serde_json::Value>,
}

impl PlacementInput {
    pub fn universal_widget(&self) -> &str {
        self.widget.as_deref().unwrap_or(&self.widget_id)
    }

    pub fn spec_presence(&self) -> SpecPresence {
        SpecPresence::of(self.spec.as_ref())
    }

    fn validate(&self) -> Result<(), String> {
        if self.widget_id.trim().is_empty() {
            return Err("placement widget_id must be nonempty".into());
        }
        self.bounds.validate(&self.widget_id)
    }
}

/// A placements envelope for one page, as published for TV/browser and
/// now consumed by DockCanvas unchanged.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlacementEnvelope {
    /// Screen the envelope was addressed to, when the publisher names
    /// one. An envelope addressed to another screen is a routing bug
    /// and fails loud; an envelope for another *desktop* is a refresh
    /// racing the page hold and is dropped placement-by-placement.
    #[serde(default)]
    pub screen_id: Option<String>,
    #[serde(default)]
    pub desktop_id: Option<String>,
    #[serde(default)]
    pub project_id: Option<String>,
    pub generated_at_ms: u64,
    /// Publisher heartbeat, when it heartbeats separately from
    /// generating envelopes. Either clock going stale flags the
    /// projection.
    #[serde(default)]
    pub heartbeat_at_ms: Option<u64>,
    pub placements: Vec<PlacementInput>,
}

impl PlacementEnvelope {
    pub fn validate(&self) -> Result<(), String> {
        let mut ids = BTreeSet::new();
        for placement in &self.placements {
            placement.validate()?;
            if !ids.insert(placement.widget_id.as_str()) {
                return Err(format!(
                    "envelope carries placement {} twice",
                    placement.widget_id
                ));
            }
        }
        Ok(())
    }
}

pub fn parse_envelope_json(text: &str) -> Result<PlacementEnvelope, String> {
    let envelope: PlacementEnvelope =
        serde_json::from_str(text).map_err(|error| format!("placements envelope: {error}"))?;
    envelope.validate()?;
    Ok(envelope)
}

pub fn parse_registration_json(text: &str) -> Result<ScreenRegistration, String> {
    let registration: ScreenRegistration =
        serde_json::from_str(text).map_err(|error| format!("screen registration: {error}"))?;
    registration.validate()?;
    Ok(registration)
}

// ---------------------------------------------------------------------------
// Desk assignment policy (data, not hardcoded copies)
// ---------------------------------------------------------------------------

/// The role one display plays on the desk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisplayRole {
    /// Main display: the held desktop/project page.
    FocusedDesktop,
    /// Second landscape: Mission / next-up (important+urgent).
    MissionNextUp,
    /// Vertical display: feed + people, the portrait-sensible stack.
    FeedPeople,
    /// Any further display. Receives generic placements and fallbacks;
    /// never a replicated copy of another display.
    Secondary,
}

impl DisplayRole {
    fn accepts(self, affinity: Affinity) -> bool {
        match self {
            Self::FocusedDesktop => matches!(
                affinity,
                Affinity::Topbar | Affinity::FocusedDesktop | Affinity::Generic
            ),
            Self::MissionNextUp => affinity == Affinity::MissionNextUp,
            Self::FeedPeople => matches!(affinity, Affinity::Feed | Affinity::People),
            Self::Secondary => affinity == Affinity::Generic,
        }
    }
}

/// One assignment rule: the first unassigned display matching
/// `primary`/`orientation` (when set) takes `role`. Each role is
/// assigned at most once; leftover displays are `Secondary`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoleRule {
    pub role: DisplayRole,
    #[serde(default)]
    pub primary: Option<bool>,
    #[serde(default)]
    pub orientation: Option<Orientation>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WidgetAffinity {
    /// Universal widget name (`unibus-feed`), not an instance id, so
    /// every filtered instance follows the same rule.
    pub widget: String,
    pub affinity: Affinity,
}

/// The desk-multidisplay assignment policy as data: role rules over
/// display shape, the universal-widget→affinity table, and the
/// staleness bounds. A different desk is a different policy value, not
/// a different code path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeskPolicy {
    pub role_rules: Vec<RoleRule>,
    pub widget_affinities: Vec<WidgetAffinity>,
    /// Envelope older than this is stale.
    pub stale_after_ms: u64,
    /// Screen/publisher heartbeat older than this is stale.
    pub heartbeat_stale_after_ms: u64,
}

impl DeskPolicy {
    /// Studio's desk: focused desktop on the primary landscape,
    /// feed/people on the vertical, Mission/next-up on the remaining
    /// landscape. Widget affinities name universal widgets only; the
    /// `fpl` instances on the TV (`people-fpl`, `unibus-feed-fpl`,
    /// `fpl-todos-card`, `topbar-fpl`) reach their roles through the
    /// universal widget + filter, so a `puget-audio` instance needs no
    /// new row.
    pub fn studio_desk() -> Self {
        use Affinity as A;
        use DisplayRole as R;
        use Orientation as O;
        let rule = |role, primary, orientation| RoleRule {
            role,
            primary,
            orientation,
        };
        let affinity = |widget: &str, affinity| WidgetAffinity {
            widget: widget.into(),
            affinity,
        };
        Self {
            role_rules: vec![
                rule(R::FocusedDesktop, Some(true), Some(O::Landscape)),
                rule(R::FocusedDesktop, None, Some(O::Landscape)),
                rule(R::FeedPeople, None, Some(O::Portrait)),
                rule(R::MissionNextUp, Some(false), Some(O::Landscape)),
                rule(R::MissionNextUp, None, Some(O::Landscape)),
            ],
            widget_affinities: vec![
                affinity("topbar", A::Topbar),
                affinity("projects-card", A::FocusedDesktop),
                affinity("todos-card", A::FocusedDesktop),
                affinity("next-up", A::MissionNextUp),
                affinity("mission", A::MissionNextUp),
                affinity("unibus-feed", A::Feed),
                affinity("feed", A::Feed),
                affinity("people", A::People),
            ],
            stale_after_ms: 30_000,
            heartbeat_stale_after_ms: 15_000,
        }
    }

    pub fn affinity_of(&self, placement: &PlacementInput) -> Affinity {
        if let Some(affinity) = placement.affinity {
            return affinity;
        }
        self.widget_affinities
            .iter()
            .find(|row| row.widget == placement.universal_widget())
            .map_or(Affinity::Generic, |row| row.affinity)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayAssignment {
    pub display_id: String,
    pub role: DisplayRole,
    pub orientation: Orientation,
    pub primary: bool,
    pub width: u32,
    pub height: u32,
}

/// Assign roles to a screen's displays from the policy rules.
/// Deterministic in registration order. Exactly one display ends up
/// `FocusedDesktop` whenever the screen has any display: if no rule
/// matched (e.g. a lone portrait primary), the first display is
/// promoted rather than leaving the held page nowhere to go.
pub fn assign_displays(
    registration: &ScreenRegistration,
    policy: &DeskPolicy,
) -> Vec<DisplayAssignment> {
    let mut roles: Vec<Option<DisplayRole>> = vec![None; registration.displays.len()];
    let mut assigned_roles = BTreeSet::new();
    for rule in &policy.role_rules {
        if !assigned_roles.insert(format!("{:?}", rule.role)) {
            continue;
        }
        let pick = registration.displays.iter().enumerate().find(|(index, d)| {
            roles[*index].is_none()
                && rule.primary.is_none_or(|primary| primary == d.primary)
                && rule
                    .orientation
                    .is_none_or(|orientation| orientation == d.orientation)
        });
        if let Some((index, _)) = pick {
            roles[index] = Some(rule.role);
        } else {
            // Role unfilled by this rule; a later, looser rule for the
            // same role may still fill it.
            assigned_roles.remove(&format!("{:?}", rule.role));
        }
    }
    if !roles.contains(&Some(DisplayRole::FocusedDesktop)) && !roles.is_empty() {
        // Promote the primary display if there is one, else the first.
        let index = registration
            .displays
            .iter()
            .position(|d| d.primary)
            .unwrap_or(0);
        roles[index] = Some(DisplayRole::FocusedDesktop);
    }
    registration
        .displays
        .iter()
        .zip(roles)
        .map(|(display, role)| DisplayAssignment {
            display_id: display.id.clone(),
            role: role.unwrap_or(DisplayRole::Secondary),
            orientation: display.orientation,
            primary: display.primary,
            width: display.width,
            height: display.height,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Projection: envelope + held page + policy -> per-display placements
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum OmitReason {
    /// Spec missing or empty: omit-no-data.
    NoData { detail: String },
    /// Placement addressed to a desktop/project the screen is not
    /// holding: the page hold wins over refresh.
    PageHold {
        held_desktop_id: Option<String>,
        placement_desktop_id: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OmittedPlacement {
    pub widget_id: String,
    #[serde(flatten)]
    pub reason: OmitReason,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectedPlacement {
    pub widget_id: String,
    /// Universal widget + filter: the host instantiates this, filtered,
    /// exactly as the TV/browser do.
    pub widget: String,
    pub filter: BTreeMap<String, String>,
    pub display_id: String,
    pub bounds: BoundsMilli,
    pub layer: i32,
    pub affinity: Affinity,
    /// True when no display held this placement's role and it fell back
    /// to the focused display. Reported, never silent.
    pub fallback: bool,
    pub focused: bool,
    /// Mirrors the projection's stale flag so a host rendering one
    /// placement cannot miss it.
    pub stale: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayProjection {
    pub display_id: String,
    pub role: DisplayRole,
    pub orientation: Orientation,
    pub primary: bool,
    pub width: u32,
    pub height: u32,
    /// Layer order, then widget id: the host draws in this order.
    pub placements: Vec<ProjectedPlacement>,
}

/// The recomputed placements for one screen: what each display shows,
/// what was omitted and why, and whether any of it is stale.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Projection {
    pub screen_id: String,
    pub profile_id: ScreenProfileId,
    pub held: HeldPage,
    pub generated_at_ms: u64,
    pub envelope_age_ms: u64,
    pub heartbeat_age_ms: Option<u64>,
    pub stale: bool,
    pub stale_reasons: Vec<String>,
    pub displays: Vec<DisplayProjection>,
    pub omitted: Vec<OmittedPlacement>,
}

fn placement_desktop(envelope: &PlacementEnvelope, placement: &PlacementInput) -> Option<String> {
    placement
        .desktop_id
        .clone()
        .or_else(|| placement.filter.get("desktop").cloned())
        .or_else(|| envelope.desktop_id.clone())
}

/// Project an envelope onto a screen under its held page. This is the
/// refresh path: it takes `held` by reference and cannot move it.
/// Mission/next-up placements are cross-desktop by design and survive
/// the hold; everything else addressed to another desktop (or, when a
/// project is held, another project) is omitted and reported.
pub fn project(
    registration: &ScreenRegistration,
    held: &HeldPage,
    envelope: &PlacementEnvelope,
    policy: &DeskPolicy,
    now_ms: u64,
) -> Result<Projection, String> {
    registration.validate()?;
    envelope.validate()?;
    if let Some(screen_id) = &envelope.screen_id
        && screen_id != &registration.screen_id
    {
        return Err(format!(
            "envelope addressed to screen {screen_id:?}, not {:?}",
            registration.screen_id
        ));
    }

    let envelope_age_ms = now_ms.saturating_sub(envelope.generated_at_ms);
    let heartbeat_age_ms = envelope.heartbeat_at_ms.map(|at| now_ms.saturating_sub(at));
    let mut stale_reasons = Vec::new();
    if envelope_age_ms > policy.stale_after_ms {
        stale_reasons.push(format!(
            "envelope age {envelope_age_ms}ms exceeds {}ms",
            policy.stale_after_ms
        ));
    }
    if let Some(age) = heartbeat_age_ms
        && age > policy.heartbeat_stale_after_ms
    {
        stale_reasons.push(format!(
            "publisher heartbeat age {age}ms exceeds {}ms",
            policy.heartbeat_stale_after_ms
        ));
    }
    if registration.is_stale(now_ms, policy) {
        stale_reasons.push(format!(
            "screen heartbeat age {}ms exceeds {}ms",
            registration.heartbeat_age_ms(now_ms),
            policy.heartbeat_stale_after_ms
        ));
    }
    let stale = !stale_reasons.is_empty();

    let assignments = assign_displays(registration, policy);
    let focused_display = assignments
        .iter()
        .find(|a| a.role == DisplayRole::FocusedDesktop)
        .map(|a| a.display_id.clone());
    let mut displays: Vec<DisplayProjection> = assignments
        .iter()
        .map(|a| DisplayProjection {
            display_id: a.display_id.clone(),
            role: a.role,
            orientation: a.orientation,
            primary: a.primary,
            width: a.width,
            height: a.height,
            placements: Vec::new(),
        })
        .collect();
    let mut omitted = Vec::new();

    for placement in &envelope.placements {
        match placement.spec_presence() {
            SpecPresence::Present => {}
            presence => {
                omitted.push(OmittedPlacement {
                    widget_id: placement.widget_id.clone(),
                    reason: OmitReason::NoData {
                        detail: match presence {
                            SpecPresence::Missing => "spec missing".into(),
                            SpecPresence::Empty => "spec empty".into(),
                            SpecPresence::Present => unreachable!(),
                        },
                    },
                });
                continue;
            }
        }
        let affinity = policy.affinity_of(placement);
        if affinity != Affinity::MissionNextUp {
            let desktop = placement_desktop(envelope, placement);
            let desktop_mismatch = match (&held.desktop_id, &desktop) {
                (Some(held), Some(addressed)) => held != addressed,
                // Holding Mission: desktop-addressed placements wait
                // for an explicit switch onto that desktop.
                (None, Some(_)) => true,
                _ => false,
            };
            let project_mismatch = match (&held.project_id, &placement.project_id) {
                (Some(held), Some(addressed)) => held != addressed,
                _ => false,
            };
            if desktop_mismatch || project_mismatch {
                omitted.push(OmittedPlacement {
                    widget_id: placement.widget_id.clone(),
                    reason: OmitReason::PageHold {
                        held_desktop_id: held.desktop_id.clone(),
                        placement_desktop_id: desktop,
                    },
                });
                continue;
            }
        }

        let target = displays
            .iter()
            .position(|d| d.role.accepts(affinity))
            .or_else(|| {
                focused_display
                    .as_ref()
                    .and_then(|id| displays.iter().position(|d| &d.display_id == id))
            });
        let Some(index) = target else {
            // Unreachable while displays is nonempty (assign_displays
            // guarantees a focused display); fail loud if that breaks.
            return Err(format!(
                "no display can take placement {}",
                placement.widget_id
            ));
        };
        let fallback = !displays[index].role.accepts(affinity);
        let display_id = displays[index].display_id.clone();
        displays[index].placements.push(ProjectedPlacement {
            widget_id: placement.widget_id.clone(),
            widget: placement.universal_widget().to_owned(),
            filter: placement.filter.clone(),
            display_id,
            bounds: placement.bounds,
            layer: placement.layer,
            affinity,
            fallback,
            focused: held.focus_widget_id.as_deref() == Some(placement.widget_id.as_str()),
            stale,
        });
    }
    for display in &mut displays {
        display
            .placements
            .sort_by(|a, b| a.layer.cmp(&b.layer).then(a.widget_id.cmp(&b.widget_id)));
    }

    Ok(Projection {
        screen_id: registration.screen_id.clone(),
        profile_id: registration.profile_id,
        held: held.clone(),
        generated_at_ms: envelope.generated_at_ms,
        envelope_age_ms,
        heartbeat_age_ms,
        stale,
        stale_reasons,
        displays,
        omitted,
    })
}

/// Refresh one registered screen from a new envelope. The held page is
/// read, never written: refresh holds Avery's page by construction.
pub fn refresh(
    registry: &LayoutRegistry,
    screen_id: &str,
    envelope: &PlacementEnvelope,
    policy: &DeskPolicy,
    now_ms: u64,
) -> Result<Projection, String> {
    let entry = registry
        .get(screen_id)
        .ok_or_else(|| format!("unknown screen {screen_id:?}"))?;
    project(&entry.registration, &entry.held, envelope, policy, now_ms)
}

// ---------------------------------------------------------------------------
// One-call switch
// ---------------------------------------------------------------------------

/// One switch of a screen's held page, as carried by a single MCP call
/// (`canvas_switch_screen {screen_id, desktop_id, project_id}`) or one
/// Soil codemode/REPL action (`(canvas/switch-screen :screen
/// "dockcanvas-studio" :desktop "fpl" :project "kurt")`). This is the
/// only surface that moves the held page; there is no second call to
/// apply, publish, or confirm, and the recomputed placements come back
/// in the same call.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SwitchCommand {
    pub screen_id: String,
    #[serde(default)]
    pub desktop_id: Option<String>,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub focus_widget_id: Option<String>,
    #[serde(default)]
    pub clear_focus: bool,
    /// Return to Mission/root.
    #[serde(default)]
    pub clear: bool,
}

pub fn parse_switch_json(text: &str) -> Result<SwitchCommand, String> {
    let command: SwitchCommand =
        serde_json::from_str(text).map_err(|error| format!("switch command: {error}"))?;
    if command.screen_id.trim().is_empty() {
        return Err("switch command screen_id must be nonempty".into());
    }
    Ok(command)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwitchReceipt {
    pub screen_id: String,
    pub held_before: HeldPage,
    pub held_after: HeldPage,
    /// Whether the requested focus widget is actually placed in the
    /// recomputed projection. `false` is reported, not hidden: the
    /// switch still happened, the widget is absent/no-data/held out.
    pub focus_applied: bool,
    pub projection: Projection,
}

/// Apply one switch command and return the recomputed placements for
/// the screen in the same call. The caller supplies the envelope for
/// the page being switched to (the MCP/REPL handler fetches it inside
/// the same call); supplying the old page's envelope is not an error —
/// its placements are page-held out and reported in `omitted`, which
/// is how a racing refresh presents.
///
/// Desktop ids are canonicalized through the shared roster (`puget` →
/// `puget-audio`); an unknown desktop fails loud and changes nothing.
pub fn switch_and_project(
    registry: &mut LayoutRegistry,
    command: &SwitchCommand,
    envelope: &PlacementEnvelope,
    policy: &DeskPolicy,
    now_ms: u64,
) -> Result<SwitchReceipt, String> {
    // Validate everything before mutating, so a bad command leaves the
    // held page exactly where it was.
    let canonical_desktop = match &command.desktop_id {
        Some(desktop_id) => Some(
            desktop_identity(desktop_id)
                .ok_or_else(|| format!("unknown desktop {desktop_id:?}"))?
                .id
                .to_owned(),
        ),
        None => None,
    };
    if let Some(project_id) = &command.project_id
        && project_id.trim().is_empty()
    {
        return Err("switch command project_id must be nonempty".into());
    }
    let entry = registry
        .screens
        .get_mut(&command.screen_id)
        .ok_or_else(|| format!("unknown screen {:?}", command.screen_id))?;
    if command.project_id.is_some()
        && canonical_desktop.is_none()
        && entry.held.desktop_id.is_none()
        && !command.clear
    {
        return Err("switching to a project requires a desktop".into());
    }

    let held_before = entry.held.clone();
    if command.clear {
        entry.held = HeldPage::mission();
    } else {
        if let Some(desktop_id) = canonical_desktop {
            entry.held.desktop_id = Some(desktop_id);
            // A new desktop without a named project drills up to the
            // desktop level; a stale project must not leak across.
            entry.held.project_id = command.project_id.clone();
        } else if command.project_id.is_some() {
            entry.held.project_id = command.project_id.clone();
        }
        if command.clear_focus {
            entry.held.focus_widget_id = None;
        } else if command.focus_widget_id.is_some() {
            entry.held.focus_widget_id = command.focus_widget_id.clone();
        }
    }
    let held_after = entry.held.clone();
    let projection = project(&entry.registration, &entry.held, envelope, policy, now_ms)?;
    let focus_applied = held_after.focus_widget_id.as_ref().is_some_and(|focus| {
        projection
            .displays
            .iter()
            .flat_map(|d| &d.placements)
            .any(|p| &p.widget_id == focus && p.focused)
    });
    Ok(SwitchReceipt {
        screen_id: command.screen_id.clone(),
        held_before,
        held_after,
        focus_applied,
        projection,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000_000;

    fn studio_displays() -> Vec<DisplaySpec> {
        // Studio's three, as enumerated: landscape, landscape primary
        // (main), vertical. Registration order is deliberately not
        // role order; assignment must come from the policy.
        vec![
            DisplaySpec::new("display-left", 1920, 1200, false),
            DisplaySpec::new("display-main", 1920, 1200, true),
            DisplaySpec::new("display-vertical", 1200, 1920, false),
        ]
    }

    fn registry_on_fpl() -> LayoutRegistry {
        let mut registry = LayoutRegistry::new();
        registry
            .register(ScreenRegistration::dockcanvas_studio(studio_displays(), NOW).unwrap())
            .unwrap();
        registry.screens.get_mut(DOCKCANVAS_SCREEN_ID).unwrap().held = HeldPage::desktop("fpl");
        registry
    }

    fn placement(
        widget_id: &str,
        widget: &str,
        layer: i32,
        spec: Option<serde_json::Value>,
    ) -> PlacementInput {
        PlacementInput {
            widget_id: widget_id.into(),
            widget: Some(widget.into()),
            filter: BTreeMap::from([("desktop".into(), "fpl".into())]),
            desktop_id: Some("fpl".into()),
            project_id: None,
            affinity: None,
            bounds: BoundsMilli {
                x: 0,
                y: 0,
                width: 500,
                height: 500,
            },
            layer,
            spec,
        }
    }

    fn live_spec() -> Option<serde_json::Value> {
        Some(serde_json::json!({"kind": "card", "items": [{"title": "x"}]}))
    }

    /// The FPL page as the TV/browser publish it, plus an empty
    /// clock-card and a cross-desktop next-up.
    fn fpl_envelope(generated_at_ms: u64) -> PlacementEnvelope {
        let mut next_up = placement("next-up", "next-up", 0, live_spec());
        next_up.desktop_id = None;
        next_up.filter.clear();
        PlacementEnvelope {
            screen_id: None,
            desktop_id: Some("fpl".into()),
            project_id: None,
            generated_at_ms,
            heartbeat_at_ms: Some(generated_at_ms),
            placements: vec![
                placement("topbar-fpl", "topbar", 10, live_spec()),
                placement("projects-card", "projects-card", 1, live_spec()),
                placement("fpl-todos-card", "todos-card", 2, live_spec()),
                placement("people-fpl", "people", 1, live_spec()),
                placement("unibus-feed-fpl", "unibus-feed", 0, live_spec()),
                placement(
                    "clock-card",
                    "clock-card",
                    0,
                    Some(serde_json::json!({"items": []})),
                ),
                next_up,
            ],
        }
    }

    fn placed_on<'a>(projection: &'a Projection, display_id: &str) -> Vec<&'a str> {
        projection
            .displays
            .iter()
            .find(|d| d.display_id == display_id)
            .unwrap()
            .placements
            .iter()
            .map(|p| p.widget_id.as_str())
            .collect()
    }

    #[test]
    fn dockcanvas_registers_as_desk_screen_in_the_one_registry() {
        let mut registry = LayoutRegistry::new();
        let tv = ScreenRegistration {
            screen_id: "firetv".into(),
            profile_id: ScreenProfileId::Tv10foot,
            displays: vec![DisplaySpec::new("tv", 1920, 1080, true)],
            registered_at_ms: NOW,
            heartbeat_at_ms: NOW,
        };
        registry.register(tv).unwrap();
        registry
            .register(ScreenRegistration::dockcanvas_studio(studio_displays(), NOW).unwrap())
            .unwrap();
        assert_eq!(registry.screen_ids(), ["dockcanvas-studio", "firetv"]);
        let entry = registry.get(DOCKCANVAS_SCREEN_ID).unwrap();
        assert_eq!(
            entry.registration.profile_id,
            ScreenProfileId::DeskMultidisplay
        );
        assert_eq!(entry.registration.profile_id.as_str(), "desk-multidisplay");
        assert_eq!(entry.registration.displays.len(), 3);
        assert_eq!(
            entry.registration.displays[2].orientation,
            Orientation::Portrait
        );
    }

    #[test]
    fn registration_validation_fails_loudly() {
        // Orientation that disagrees with geometry.
        let mut bad = studio_displays();
        bad[2].orientation = Orientation::Landscape;
        assert!(ScreenRegistration::dockcanvas_studio(bad, NOW).is_err());
        // Two primaries, duplicate ids, no displays.
        let mut two_primary = studio_displays();
        two_primary[0].primary = true;
        assert!(ScreenRegistration::dockcanvas_studio(two_primary, NOW).is_err());
        let dup = vec![
            DisplaySpec::new("a", 1920, 1200, true),
            DisplaySpec::new("a", 1920, 1200, false),
        ];
        assert!(ScreenRegistration::dockcanvas_studio(dup, NOW).is_err());
        assert!(ScreenRegistration::dockcanvas_studio(vec![], NOW).is_err());
    }

    #[test]
    fn reregistration_preserves_the_held_page() {
        let mut registry = registry_on_fpl();
        // Host restart re-registers with a fresh heartbeat; the page
        // Avery was on survives the reboot.
        let previous = registry
            .register(
                ScreenRegistration::dockcanvas_studio(studio_displays(), NOW + 60_000).unwrap(),
            )
            .unwrap();
        assert!(previous.is_some());
        let entry = registry.get(DOCKCANVAS_SCREEN_ID).unwrap();
        assert_eq!(entry.held.desktop_id.as_deref(), Some("fpl"));
        assert_eq!(entry.registration.heartbeat_at_ms, NOW + 60_000);
    }

    #[test]
    fn studio_assignment_is_policy_driven() {
        let registration = ScreenRegistration::dockcanvas_studio(studio_displays(), NOW).unwrap();
        let assignments = assign_displays(&registration, &DeskPolicy::studio_desk());
        let role = |id: &str| {
            assignments
                .iter()
                .find(|a| a.display_id == id)
                .unwrap()
                .role
        };
        assert_eq!(role("display-main"), DisplayRole::FocusedDesktop);
        assert_eq!(role("display-left"), DisplayRole::MissionNextUp);
        assert_eq!(role("display-vertical"), DisplayRole::FeedPeople);

        // Same displays, policy edited to put Mission on the vertical:
        // assignment follows the data, no code change.
        let mut policy = DeskPolicy::studio_desk();
        policy.role_rules = vec![
            RoleRule {
                role: DisplayRole::FocusedDesktop,
                primary: Some(true),
                orientation: Some(Orientation::Landscape),
            },
            RoleRule {
                role: DisplayRole::MissionNextUp,
                primary: None,
                orientation: Some(Orientation::Portrait),
            },
        ];
        let assignments = assign_displays(&registration, &policy);
        let role = |id: &str| {
            assignments
                .iter()
                .find(|a| a.display_id == id)
                .unwrap()
                .role
        };
        assert_eq!(role("display-vertical"), DisplayRole::MissionNextUp);
        assert_eq!(role("display-left"), DisplayRole::Secondary);
    }

    #[test]
    fn assignment_degrades_honestly_on_other_shapes() {
        // No primary flag anywhere: first landscape is focused, the
        // vertical still takes feed/people.
        let displays = vec![
            DisplaySpec::new("a", 1920, 1200, false),
            DisplaySpec::new("b", 1200, 1920, false),
        ];
        let registration = ScreenRegistration::dockcanvas_studio(displays, NOW).unwrap();
        let assignments = assign_displays(&registration, &DeskPolicy::studio_desk());
        assert_eq!(assignments[0].role, DisplayRole::FocusedDesktop);
        assert_eq!(assignments[1].role, DisplayRole::FeedPeople);
        // A lone portrait primary still gets the held page.
        let displays = vec![DisplaySpec::new("only", 1200, 1920, true)];
        let registration = ScreenRegistration::dockcanvas_studio(displays, NOW).unwrap();
        let assignments = assign_displays(&registration, &DeskPolicy::studio_desk());
        assert_eq!(assignments[0].role, DisplayRole::FocusedDesktop);
    }

    #[test]
    fn fpl_page_projects_per_display_with_tv_widget_ids() {
        let registry = registry_on_fpl();
        let projection = refresh(
            &registry,
            DOCKCANVAS_SCREEN_ID,
            &fpl_envelope(NOW),
            &DeskPolicy::studio_desk(),
            NOW,
        )
        .unwrap();
        assert!(!projection.stale);
        // Main: focused desktop, layer order (projects, todos, topbar).
        assert_eq!(
            placed_on(&projection, "display-main"),
            ["projects-card", "fpl-todos-card", "topbar-fpl"]
        );
        // Second landscape: Mission/next-up only.
        assert_eq!(placed_on(&projection, "display-left"), ["next-up"]);
        // Vertical: feed + people, layer order.
        assert_eq!(
            placed_on(&projection, "display-vertical"),
            ["unibus-feed-fpl", "people-fpl"]
        );
        // Universal widget + filter survive projection; no per-display
        // copies were invented.
        let todos = projection
            .displays
            .iter()
            .flat_map(|d| &d.placements)
            .find(|p| p.widget_id == "fpl-todos-card")
            .unwrap();
        assert_eq!(todos.widget, "todos-card");
        assert_eq!(todos.filter.get("desktop").map(String::as_str), Some("fpl"));
        assert!(!todos.fallback && !todos.stale);
    }

    #[test]
    fn omit_no_data_drops_empty_and_missing_specs() {
        let registry = registry_on_fpl();
        let mut envelope = fpl_envelope(NOW);
        envelope
            .placements
            .push(placement("ghost-card", "ghost-card", 0, None));
        let projection = refresh(
            &registry,
            DOCKCANVAS_SCREEN_ID,
            &envelope,
            &DeskPolicy::studio_desk(),
            NOW,
        )
        .unwrap();
        let all: Vec<&str> = projection
            .displays
            .iter()
            .flat_map(|d| &d.placements)
            .map(|p| p.widget_id.as_str())
            .collect();
        assert!(!all.contains(&"clock-card"));
        assert!(!all.contains(&"ghost-card"));
        let omitted: Vec<&str> = projection
            .omitted
            .iter()
            .map(|o| o.widget_id.as_str())
            .collect();
        assert_eq!(omitted, ["clock-card", "ghost-card"]);
        assert!(projection.omitted.iter().all(|o| matches!(
            &o.reason,
            OmitReason::NoData { detail } if detail.starts_with("spec ")
        )));
    }

    #[test]
    fn spec_presence_reads_the_wire_shapes() {
        assert_eq!(SpecPresence::of(None), SpecPresence::Missing);
        assert_eq!(
            SpecPresence::of(Some(&serde_json::Value::Null)),
            SpecPresence::Missing
        );
        for empty in [
            serde_json::json!({}),
            serde_json::json!({"empty": true}),
            serde_json::json!({"items": []}),
            serde_json::json!([]),
            serde_json::json!("  "),
        ] {
            assert_eq!(
                SpecPresence::of(Some(&empty)),
                SpecPresence::Empty,
                "{empty}"
            );
        }
        assert_eq!(
            SpecPresence::of(Some(&serde_json::json!({"items": [1]}))),
            SpecPresence::Present
        );
    }

    #[test]
    fn refresh_holds_the_page_against_another_desktop() {
        let registry = registry_on_fpl();
        // A refresh racing in with the Personal page must not move the
        // desk off FPL; its placements are held out and reported, the
        // cross-desktop next-up still lands.
        let mut envelope = fpl_envelope(NOW);
        envelope.desktop_id = Some("personal".into());
        for placement in &mut envelope.placements {
            if placement.widget_id != "next-up" {
                placement.desktop_id = Some("personal".into());
                placement.filter.insert("desktop".into(), "personal".into());
            }
        }
        let projection = refresh(
            &registry,
            DOCKCANVAS_SCREEN_ID,
            &envelope,
            &DeskPolicy::studio_desk(),
            NOW,
        )
        .unwrap();
        assert_eq!(projection.held.desktop_id.as_deref(), Some("fpl"));
        assert_eq!(placed_on(&projection, "display-main"), Vec::<&str>::new());
        assert_eq!(placed_on(&projection, "display-left"), ["next-up"]);
        assert!(projection.omitted.iter().any(|o| matches!(
            &o.reason,
            OmitReason::PageHold { held_desktop_id: Some(held), .. } if held == "fpl"
        )));
        // The registry's held page is untouched by refresh.
        assert_eq!(
            registry
                .get(DOCKCANVAS_SCREEN_ID)
                .unwrap()
                .held
                .desktop_id
                .as_deref(),
            Some("fpl")
        );
    }

    #[test]
    fn stale_envelope_and_heartbeat_are_flagged_not_frozen() {
        let registry = registry_on_fpl();
        let policy = DeskPolicy::studio_desk();
        // Envelope generated a minute ago, publisher heartbeat too.
        let projection = refresh(
            &registry,
            DOCKCANVAS_SCREEN_ID,
            &fpl_envelope(NOW - 60_000),
            &policy,
            NOW,
        )
        .unwrap();
        assert!(projection.stale);
        assert_eq!(projection.envelope_age_ms, 60_000);
        assert!(projection.stale_reasons.len() >= 2);
        // Placements still returned, every one flagged stale.
        let placed: Vec<&ProjectedPlacement> = projection
            .displays
            .iter()
            .flat_map(|d| &d.placements)
            .collect();
        assert!(!placed.is_empty());
        assert!(placed.iter().all(|p| p.stale));

        // Fresh envelope, dead screen heartbeat: still stale, named.
        let mut registry = registry_on_fpl();
        registry
            .screens
            .get_mut(DOCKCANVAS_SCREEN_ID)
            .unwrap()
            .registration
            .heartbeat_at_ms = NOW - 60_000;
        let projection = refresh(
            &registry,
            DOCKCANVAS_SCREEN_ID,
            &fpl_envelope(NOW),
            &policy,
            NOW,
        )
        .unwrap();
        assert!(projection.stale);
        assert!(
            projection
                .stale_reasons
                .iter()
                .any(|r| r.contains("screen heartbeat"))
        );
        // And the registry status list says so too.
        let statuses = registry.statuses(NOW, &policy);
        assert!(statuses[0].stale);
        registry.heartbeat(DOCKCANVAS_SCREEN_ID, NOW).unwrap();
        assert!(!registry.statuses(NOW, &policy)[0].stale);
    }

    #[test]
    fn one_call_switch_moves_page_and_returns_placements() {
        let mut registry = registry_on_fpl();
        let policy = DeskPolicy::studio_desk();
        // Switch to a project on the held desktop, focusing todos.
        let command = parse_switch_json(
            r#"{"screen_id":"dockcanvas-studio","project_id":"kurt","focus_widget_id":"fpl-todos-card"}"#,
        )
        .unwrap();
        let receipt =
            switch_and_project(&mut registry, &command, &fpl_envelope(NOW), &policy, NOW).unwrap();
        assert_eq!(receipt.held_before.desktop_id.as_deref(), Some("fpl"));
        assert_eq!(receipt.held_after.project_id.as_deref(), Some("kurt"));
        assert!(receipt.focus_applied);
        assert_eq!(
            placed_on(&receipt.projection, "display-main"),
            ["projects-card", "fpl-todos-card", "topbar-fpl"]
        );

        // Switching desktop without a project drills up; the FPL
        // envelope's placements are now page-held out, next-up stays.
        let command =
            parse_switch_json(r#"{"screen_id":"dockcanvas-studio","desktop_id":"puget"}"#).unwrap();
        let receipt =
            switch_and_project(&mut registry, &command, &fpl_envelope(NOW), &policy, NOW).unwrap();
        // Alias canonicalized through the shared roster.
        assert_eq!(
            receipt.held_after.desktop_id.as_deref(),
            Some("puget-audio")
        );
        assert_eq!(receipt.held_after.project_id, None);
        assert_eq!(placed_on(&receipt.projection, "display-left"), ["next-up"]);
        assert!(
            receipt
                .projection
                .omitted
                .iter()
                .any(|o| matches!(o.reason, OmitReason::PageHold { .. }))
        );

        // Clear returns to Mission; desktop placements wait for a switch.
        let command =
            parse_switch_json(r#"{"screen_id":"dockcanvas-studio","clear":true}"#).unwrap();
        let receipt =
            switch_and_project(&mut registry, &command, &fpl_envelope(NOW), &policy, NOW).unwrap();
        assert_eq!(receipt.held_after, HeldPage::mission());
        assert_eq!(placed_on(&receipt.projection, "display-left"), ["next-up"]);
    }

    #[test]
    fn bad_switch_changes_nothing() {
        let mut registry = registry_on_fpl();
        let policy = DeskPolicy::studio_desk();
        for json in [
            r#"{"screen_id":"dockcanvas-studio","desktop_id":"dock"}"#,
            r#"{"screen_id":"nope","desktop_id":"fpl"}"#,
            r#"{"screen_id":"dockcanvas-studio","project_id":"  "}"#,
        ] {
            let command = parse_switch_json(json).unwrap();
            assert!(
                switch_and_project(&mut registry, &command, &fpl_envelope(NOW), &policy, NOW)
                    .is_err(),
                "{json}"
            );
        }
        assert_eq!(
            registry.get(DOCKCANVAS_SCREEN_ID).unwrap().held,
            HeldPage::desktop("fpl")
        );
        // Project switch with no desktop held is refused, not guessed.
        let mut registry = LayoutRegistry::new();
        registry
            .register(ScreenRegistration::dockcanvas_studio(studio_displays(), NOW).unwrap())
            .unwrap();
        let command =
            parse_switch_json(r#"{"screen_id":"dockcanvas-studio","project_id":"kurt"}"#).unwrap();
        assert!(
            switch_and_project(&mut registry, &command, &fpl_envelope(NOW), &policy, NOW).is_err()
        );
    }

    #[test]
    fn focus_on_absent_widget_is_reported_not_hidden() {
        let mut registry = registry_on_fpl();
        let command = parse_switch_json(
            r#"{"screen_id":"dockcanvas-studio","focus_widget_id":"clock-card"}"#,
        )
        .unwrap();
        let receipt = switch_and_project(
            &mut registry,
            &command,
            &fpl_envelope(NOW),
            &DeskPolicy::studio_desk(),
            NOW,
        )
        .unwrap();
        // clock-card was omit-no-data, so focus could not apply.
        assert!(!receipt.focus_applied);
        assert_eq!(
            receipt.held_after.focus_widget_id.as_deref(),
            Some("clock-card")
        );
    }

    #[test]
    fn fallback_to_focused_display_is_reported() {
        // One landscape display only: feed/people have no vertical to
        // land on, so they fall back to the focused display, flagged.
        let mut registry = LayoutRegistry::new();
        registry
            .register(
                ScreenRegistration::dockcanvas_studio(
                    vec![DisplaySpec::new("only", 1920, 1200, true)],
                    NOW,
                )
                .unwrap(),
            )
            .unwrap();
        registry.screens.get_mut(DOCKCANVAS_SCREEN_ID).unwrap().held = HeldPage::desktop("fpl");
        let projection = refresh(
            &registry,
            DOCKCANVAS_SCREEN_ID,
            &fpl_envelope(NOW),
            &DeskPolicy::studio_desk(),
            NOW,
        )
        .unwrap();
        let people = projection.displays[0]
            .placements
            .iter()
            .find(|p| p.widget_id == "people-fpl")
            .unwrap();
        assert!(people.fallback);
        let projects = projection.displays[0]
            .placements
            .iter()
            .find(|p| p.widget_id == "projects-card")
            .unwrap();
        assert!(!projects.fallback);
    }

    #[test]
    fn envelope_wire_shape_parses_and_validates() {
        let envelope = parse_envelope_json(
            r#"{
                "desktop_id": "fpl",
                "generated_at_ms": 1800000000000,
                "heartbeat_at_ms": 1800000000000,
                "placements": [
                    {"widget_id":"topbar-fpl","widget":"topbar",
                     "filter":{"desktop":"fpl"},
                     "bounds":{"x":0,"y":0,"width":1000,"height":80},
                     "layer":10,"spec":{"kind":"topbar"}},
                    {"widget_id":"clock-card",
                     "bounds":{"x":0,"y":900,"width":200,"height":100},
                     "spec":{"items":[]}}
                ]
            }"#,
        )
        .unwrap();
        assert_eq!(envelope.placements[0].universal_widget(), "topbar");
        assert_eq!(envelope.placements[1].spec_presence(), SpecPresence::Empty);
        // Duplicate ids, escaping bounds, unknown fields: fail loud.
        for bad in [
            r#"{"generated_at_ms":1,"placements":[
                {"widget_id":"a","bounds":{"x":0,"y":0,"width":10,"height":10}},
                {"widget_id":"a","bounds":{"x":0,"y":0,"width":10,"height":10}}]}"#,
            r#"{"generated_at_ms":1,"placements":[
                {"widget_id":"a","bounds":{"x":900,"y":0,"width":200,"height":10}}]}"#,
            r#"{"generated_at_ms":1,"placements":[],"surprise":true}"#,
        ] {
            assert!(parse_envelope_json(bad).is_err(), "{bad}");
        }
        // Envelope addressed to another screen is a routing bug.
        let registry = registry_on_fpl();
        let mut envelope = fpl_envelope(NOW);
        envelope.screen_id = Some("firetv".into());
        assert!(
            refresh(
                &registry,
                DOCKCANVAS_SCREEN_ID,
                &envelope,
                &DeskPolicy::studio_desk(),
                NOW
            )
            .is_err()
        );
    }

    #[test]
    fn projection_wire_shape_round_trips() {
        let registry = registry_on_fpl();
        let projection = refresh(
            &registry,
            DOCKCANVAS_SCREEN_ID,
            &fpl_envelope(NOW),
            &DeskPolicy::studio_desk(),
            NOW,
        )
        .unwrap();
        let value = serde_json::to_value(&projection).unwrap();
        assert_eq!(value["screen_id"], "dockcanvas-studio");
        assert_eq!(value["profile_id"], "desk-multidisplay");
        assert_eq!(value["held"]["desktop_id"], "fpl");
        let main = value["displays"]
            .as_array()
            .unwrap()
            .iter()
            .find(|d| d["display_id"] == "display-main")
            .unwrap();
        assert_eq!(main["role"], "focused_desktop");
        assert_eq!(main["placements"][0]["widget_id"], "projects-card");
        let omitted = &value["omitted"][0];
        assert_eq!(omitted["widget_id"], "clock-card");
        assert_eq!(omitted["reason"], "no_data");
    }
}
