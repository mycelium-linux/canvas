//! Hysteresis attention showcase: which surfaces earn screen space given
//! what Avery is actually attending to right now.
//!
//! The Mu sizing contracts and the layout solver decide *how big* a widget
//! is; this module decides *which* widgets are candidates at all, and in
//! what order, from live attention signals. It is deliberately pure and
//! renderer-neutral, like [`crate::hysteresis`] and [`crate::working_set`]:
//! producers (Marbles/Kaneo tasks, calendar, Omi/conversation discussion,
//! presence/call state, feed/firehose recency, the active desktop/project,
//! voice bring-up) turn what they observed into [`AttentionSignal`]s, and
//! [`select`] scores candidate surfaces against them for one screen
//! profile. The same selection runs on the TV (`tv-10foot`), the Studio
//! desk (`desk-multidisplay`) and Neo (`laptop`); only the profile caps
//! differ, never the data identity.
//!
//! Honesty rules, inherited from the presence-attention design:
//! - A missing source is an absent signal, never a fabricated one. A
//!   candidate with no backing data is omitted and reported, even if it
//!   is pinned or focused.
//! - A stale signal contributes nothing and is counted as stale, so a
//!   dead producer cannot keep a surface promoted forever.
//! - Every placed surface carries its score breakdown: which signals
//!   moved it, by how much. The red attention badge is derived from
//!   overdue/blocked contributions, not painted on by hand.
//! - Incumbents get the working-set admission margin, so the layout has
//!   hysteresis in the literal sense: a newcomer must be meaningfully
//!   more relevant, not merely newer, to displace what is on screen.
//!
//! Switching focus is one call. [`focus_and_showcase`] takes a
//! [`FocusCommand`] (the shape one MCP call or one Soil codemode/REPL
//! action carries: `hysteresis_focus {desktop, project, surface}` /
//! `(hysteresis/focus :desktop "fpl" :project "kurt")`), applies it to
//! the focus state, and returns the recomputed showcase for the screen
//! in the same call. No SSH, no tar, no second round-trip to ask what
//! changed: the caller gets placements, overflow and omissions back.

use crate::hysteresis::PresenceObservation;
use crate::screen_profile::{ScreenProfile, ScreenProfileId};
use crate::working_set::{self, AgentState};
use serde::{Deserialize, Serialize};

/// Next-up is important+urgent only: three shown, seven at most
/// (Avery, 2026-12-20/21). Enforced by [`cap_next_up`].
pub const NEXT_UP_SHOWN: usize = 3;
pub const NEXT_UP_MAX: usize = 7;

/// What kind of attention a signal reports. Weight, decay half-life and
/// staleness bound live here, once, so producers cannot each invent
/// their own urgency scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignalKind {
    /// Avery (or JARVIS on his word) pinned this surface/desktop/project.
    ExplicitPin,
    /// Voice bring-up: "show me Kurt". Strong, short-lived.
    VoiceSummon,
    /// The project Avery is currently in / discussing / editing.
    FocusProject,
    /// The desktop currently open on some screen.
    FocusDesktop,
    /// Recent discussion mentioning the project (Omi, conversation,
    /// live decision fire-stream).
    Discussion,
    /// A human task past its due time (Marbles/Kaneo next-up).
    TaskOverdue,
    /// A human task due soon enough to matter today.
    TaskDueSoon,
    /// The next calendar commitment is approaching / in progress.
    CalendarNext,
    /// Avery is in a call; call-adjacent surfaces (people, next-up,
    /// on-deck) matter, ambient ones recede.
    PresenceCall,
    /// An agent/director lane is blocked waiting on a human.
    BlockedAgent,
    /// Something in the project changed recently (commit, feed event,
    /// worked-on source widget updated).
    ProjectActivity,
    /// Generic feed/firehose recency for the desktop.
    FeedRecency,
}

impl SignalKind {
    /// Base points at full strength, exact scope match, age zero.
    /// Comparable to the solver's contract scores (roughly 40-100), so
    /// one strong signal can reorder a page but not erase the grammar.
    pub fn weight(self) -> i32 {
        match self {
            Self::ExplicitPin => 1_000,
            Self::VoiceSummon => 400,
            Self::FocusProject => 120,
            Self::FocusDesktop => 60,
            Self::Discussion => 90,
            Self::TaskOverdue => 110,
            Self::TaskDueSoon => 70,
            Self::CalendarNext => 80,
            Self::PresenceCall => 70,
            Self::BlockedAgent => 85,
            Self::ProjectActivity => 50,
            Self::FeedRecency => 40,
        }
    }

    /// Decay half-life. `None` = no decay while the signal is fresh
    /// (focus and pin are states, not events).
    pub fn half_life_ms(self) -> Option<u64> {
        const MIN: u64 = 60_000;
        match self {
            Self::ExplicitPin | Self::FocusProject | Self::FocusDesktop => None,
            Self::VoiceSummon => Some(10 * MIN),
            Self::Discussion => Some(45 * MIN),
            Self::TaskOverdue | Self::TaskDueSoon => Some(12 * 60 * MIN),
            Self::CalendarNext => Some(60 * MIN),
            Self::PresenceCall => Some(20 * MIN),
            Self::BlockedAgent => Some(2 * 60 * MIN),
            Self::ProjectActivity => Some(6 * 60 * MIN),
            Self::FeedRecency => Some(2 * 60 * MIN),
        }
    }

    /// Past this age the signal is stale: zero contribution, counted.
    pub fn max_age_ms(self) -> u64 {
        const HOUR: u64 = 3_600_000;
        match self {
            Self::ExplicitPin => 4 * HOUR,
            Self::VoiceSummon => HOUR / 2,
            Self::FocusProject | Self::FocusDesktop => 2 * HOUR,
            Self::Discussion => 4 * HOUR,
            Self::TaskOverdue | Self::TaskDueSoon => 7 * 24 * HOUR,
            Self::CalendarNext => 4 * HOUR,
            Self::PresenceCall => HOUR / 2,
            Self::BlockedAgent => 12 * HOUR,
            Self::ProjectActivity => 48 * HOUR,
            Self::FeedRecency => 24 * HOUR,
        }
    }

    /// Overdue/blocked contributions raise the red attention badge.
    pub fn raises_badge(self) -> bool {
        matches!(self, Self::TaskOverdue | Self::BlockedAgent)
    }
}

/// One observed attention fact. Scope fields narrow the match: a signal
/// naming a surface hits only it; naming a project hits that project's
/// surfaces at full scope factor; naming only a desktop hits the whole
/// desktop weaker; naming neither is global and weakest. Producers must
/// name the narrowest scope they actually observed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttentionSignal {
    pub id: String,
    pub kind: SignalKind,
    #[serde(default)]
    pub desktop_id: Option<String>,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub surface_id: Option<String>,
    pub observed_at_ms: u64,
    /// Producer identity, e.g. `marbles-human`, `kaneo`, `omi`,
    /// `calendar:wagar.cc`, `presence`, `voice`, `feed`. Shown in the
    /// breakdown so a promotion is always attributable.
    pub source: String,
    /// Producer-graded strength, 0..=1000 (1000 = full). E.g. calendar
    /// proximity or overdue age, graded by the adapter helpers below.
    #[serde(default = "full_strength")]
    pub strength_milli: u16,
}

fn full_strength() -> u16 {
    1000
}

impl AttentionSignal {
    pub fn new(
        id: impl Into<String>,
        kind: SignalKind,
        observed_at_ms: u64,
        source: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            kind,
            desktop_id: None,
            project_id: None,
            surface_id: None,
            observed_at_ms,
            source: source.into(),
            strength_milli: 1000,
        }
    }

    pub fn scoped(
        mut self,
        desktop_id: Option<&str>,
        project_id: Option<&str>,
        surface_id: Option<&str>,
    ) -> Self {
        self.desktop_id = desktop_id.map(str::to_owned);
        self.project_id = project_id.map(str::to_owned);
        self.surface_id = surface_id.map(str::to_owned);
        self
    }

    pub fn with_strength(mut self, strength_milli: u16) -> Self {
        self.strength_milli = strength_milli.min(1000);
        self
    }

    fn age_ms(&self, now_ms: u64) -> u64 {
        // Clock skew (producer ahead of us) reads as age zero, not as a
        // negative age that would amplify the signal.
        now_ms.saturating_sub(self.observed_at_ms)
    }

    pub fn is_stale(&self, now_ms: u64) -> bool {
        self.age_ms(now_ms) > self.kind.max_age_ms()
    }

    /// Points this signal gives `candidate` at `now_ms`; 0 when stale
    /// or out of scope.
    pub fn contribution(&self, candidate: &Candidate, now_ms: u64) -> i32 {
        if self.is_stale(now_ms) {
            return 0;
        }
        let Some(scope_factor) = self.scope_factor(candidate) else {
            return 0;
        };
        let decay = match self.kind.half_life_ms() {
            None => 1.0,
            Some(half_life) => 0.5f64.powf(self.age_ms(now_ms) as f64 / half_life as f64),
        };
        let points = f64::from(self.kind.weight())
            * (f64::from(self.strength_milli) / 1000.0)
            * scope_factor
            * decay;
        points.round() as i32
    }

    fn scope_factor(&self, candidate: &Candidate) -> Option<f64> {
        if let Some(surface_id) = &self.surface_id {
            return (surface_id == &candidate.surface_id).then_some(1.0);
        }
        if let Some(project_id) = &self.project_id {
            if candidate.project_id.as_deref() != Some(project_id.as_str()) {
                return None;
            }
            if let Some(desktop_id) = &self.desktop_id
                && candidate.desktop_id != *desktop_id
            {
                return None;
            }
            return Some(0.85);
        }
        if let Some(desktop_id) = &self.desktop_id {
            return (candidate.desktop_id == *desktop_id).then_some(0.45);
        }
        Some(0.2)
    }
}

/// A surface Hysteresis may showcase: one Mu widget instance, keyed the
/// same on every profile. `base_score` is the solver contract score
/// (context grammar); attention moves surfaces around it, it does not
/// replace it. `has_data` is the omit-no-data rule: false means the
/// backing source observed nothing, and the surface is omitted with
/// `no_data_reason`, never rendered empty or filled with filler.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Candidate {
    pub surface_id: String,
    pub desktop_id: String,
    #[serde(default)]
    pub project_id: Option<String>,
    pub base_score: i32,
    /// One winner per group per page (feed/todo/switcher/people), as in
    /// the layout solver's duplicate groups.
    #[serde(default)]
    pub duplicate_group: Option<String>,
    pub has_data: bool,
    #[serde(default)]
    pub no_data_reason: Option<String>,
}

impl Candidate {
    pub fn new(
        surface_id: impl Into<String>,
        desktop_id: impl Into<String>,
        base_score: i32,
    ) -> Self {
        Self {
            surface_id: surface_id.into(),
            desktop_id: desktop_id.into(),
            project_id: None,
            base_score,
            duplicate_group: None,
            has_data: true,
            no_data_reason: None,
        }
    }

    pub fn project(mut self, project_id: impl Into<String>) -> Self {
        self.project_id = Some(project_id.into());
        self
    }

    pub fn group(mut self, group: impl Into<String>) -> Self {
        self.duplicate_group = Some(group.into());
        self
    }

    pub fn no_data(mut self, reason: impl Into<String>) -> Self {
        self.has_data = false;
        self.no_data_reason = Some(reason.into());
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contribution {
    pub signal_id: String,
    pub kind: SignalKind,
    pub source: String,
    pub points: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scored {
    pub surface_id: String,
    pub desktop_id: String,
    #[serde(default)]
    pub project_id: Option<String>,
    pub base_score: i32,
    pub contributions: Vec<Contribution>,
    /// Admission-margin bonus for already being on screen.
    pub incumbent_bonus: i32,
    pub total: i32,
    /// Red badge: an overdue/blocked signal is promoting this surface.
    pub attention_badge: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum OverflowReason {
    /// Another surface won this duplicate group.
    DuplicateGroup { group: String, winner: String },
    /// Ranked below the profile's tile cap; Studio/drilldown material.
    BeyondProfileCap { cap: u32 },
    /// No backing data observed. Omitted, never faked.
    NoData { detail: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Overflow {
    pub surface_id: String,
    pub total: i32,
    pub reason: OverflowReason,
}

/// The selection for one screen: what to showcase, in order, and an
/// honest account of everything not shown and every signal ignored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Showcase {
    pub profile_id: ScreenProfileId,
    pub generated_at_ms: u64,
    pub placed: Vec<Scored>,
    pub overflow: Vec<Overflow>,
    /// Signals past their staleness bound (contributed nothing).
    pub stale_signals: usize,
    /// Fresh signals that promoted at least one placed surface.
    pub signals_used: usize,
}

/// Score and select candidates for one screen profile.
///
/// Deterministic: total desc, then base score desc, then surface id.
/// Duplicate groups keep one winner; the profile cap
/// (`max_tiles_per_page`: TV 5, Neo laptop 9, Studio desk 24) bounds
/// the page, and the rest is explicit overflow, not silent loss.
/// `incumbents` are the surface ids currently on this screen; each
/// keeps [`working_set::ADMISSION_MARGIN`] bonus points so equal-ish
/// newcomers do not strobe the layout.
pub fn select(
    candidates: &[Candidate],
    signals: &[AttentionSignal],
    profile: ScreenProfile,
    now_ms: u64,
    incumbents: &[String],
) -> Showcase {
    let stale_signals = signals.iter().filter(|s| s.is_stale(now_ms)).count();
    let mut scored: Vec<Scored> = Vec::new();
    let mut overflow: Vec<Overflow> = Vec::new();

    for candidate in candidates {
        if !candidate.has_data {
            overflow.push(Overflow {
                surface_id: candidate.surface_id.clone(),
                total: candidate.base_score,
                reason: OverflowReason::NoData {
                    detail: candidate
                        .no_data_reason
                        .clone()
                        .unwrap_or_else(|| "no backing data observed".into()),
                },
            });
            continue;
        }
        let mut contributions: Vec<Contribution> = signals
            .iter()
            .filter_map(|signal| {
                let points = signal.contribution(candidate, now_ms);
                (points != 0).then(|| Contribution {
                    signal_id: signal.id.clone(),
                    kind: signal.kind,
                    source: signal.source.clone(),
                    points,
                })
            })
            .collect();
        contributions.sort_by(|a, b| b.points.cmp(&a.points).then(a.signal_id.cmp(&b.signal_id)));
        let incumbent_bonus = if incumbents.iter().any(|id| id == &candidate.surface_id) {
            working_set::ADMISSION_MARGIN as i32
        } else {
            0
        };
        let attention_badge = contributions
            .iter()
            .any(|c| c.kind.raises_badge() && c.points > 0);
        let total = candidate.base_score
            + incumbent_bonus
            + contributions.iter().map(|c| c.points).sum::<i32>();
        scored.push(Scored {
            surface_id: candidate.surface_id.clone(),
            desktop_id: candidate.desktop_id.clone(),
            project_id: candidate.project_id.clone(),
            base_score: candidate.base_score,
            contributions,
            incumbent_bonus,
            total,
            attention_badge,
        });
    }

    scored.sort_by(|a, b| {
        b.total
            .cmp(&a.total)
            .then(b.base_score.cmp(&a.base_score))
            .then(a.surface_id.cmp(&b.surface_id))
    });

    // One winner per duplicate group, in ranked order.
    let group_of: std::collections::BTreeMap<&str, Option<&str>> = candidates
        .iter()
        .map(|c| (c.surface_id.as_str(), c.duplicate_group.as_deref()))
        .collect();
    let mut winners: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    let mut ranked: Vec<Scored> = Vec::new();
    for entry in scored {
        if let Some(Some(group)) = group_of.get(entry.surface_id.as_str()) {
            if let Some(winner) = winners.get(*group) {
                overflow.push(Overflow {
                    surface_id: entry.surface_id.clone(),
                    total: entry.total,
                    reason: OverflowReason::DuplicateGroup {
                        group: (*group).to_owned(),
                        winner: winner.clone(),
                    },
                });
                continue;
            }
            winners.insert((*group).to_owned(), entry.surface_id.clone());
        }
        ranked.push(entry);
    }

    let cap = profile.max_tiles_per_page as usize;
    let placed: Vec<Scored> = ranked.drain(..cap.min(ranked.len())).collect();
    for entry in ranked {
        overflow.push(Overflow {
            surface_id: entry.surface_id,
            total: entry.total,
            reason: OverflowReason::BeyondProfileCap {
                cap: profile.max_tiles_per_page,
            },
        });
    }

    let mut used: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
    for entry in &placed {
        for contribution in &entry.contributions {
            used.insert(contribution.signal_id.as_str());
        }
    }

    Showcase {
        profile_id: profile.id,
        generated_at_ms: now_ms,
        signals_used: used.len(),
        placed,
        overflow,
        stale_signals,
    }
}

/// Cap a ranked next-up list to what a screen shows: 3 on the page,
/// 7 retained for drilldown, the rest dropped by rank. Returns
/// `(shown, retained_overflow_count)`.
pub fn cap_next_up<T>(ranked: Vec<T>) -> (Vec<T>, usize) {
    let retained = ranked.len().min(NEXT_UP_MAX);
    let dropped = ranked.len() - retained;
    let mut ranked = ranked;
    ranked.truncate(retained.min(NEXT_UP_SHOWN));
    (ranked, dropped)
}

// ---------------------------------------------------------------------------
// One-call focus switching
// ---------------------------------------------------------------------------

/// The focus state Hysteresis holds between calls: where Avery's
/// attention is anchored. Navigation path is Mission/root -> desktop ->
/// project -> subproject -> asset; this carries the first three levels
/// plus an optional pinned surface.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FocusState {
    #[serde(default)]
    pub desktop_id: Option<String>,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub pinned_surface_id: Option<String>,
    pub updated_at_ms: u64,
}

/// One focus change, as carried by a single MCP call
/// (`hysteresis_focus`) or one Soil codemode/REPL action
/// (`(hysteresis/focus ...)`). Every field optional; naming a desktop
/// without a project clears the project (drilling up), `clear` resets
/// to Mission/root. This is the whole switching surface: there is no
/// second call to apply, publish or confirm.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FocusCommand {
    #[serde(default)]
    pub desktop_id: Option<String>,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub pin_surface_id: Option<String>,
    #[serde(default)]
    pub clear: bool,
}

impl FocusState {
    pub fn apply(&mut self, command: &FocusCommand, now_ms: u64) {
        if command.clear {
            *self = FocusState {
                updated_at_ms: now_ms,
                ..FocusState::default()
            };
            return;
        }
        if command.desktop_id.is_some() {
            self.desktop_id = command.desktop_id.clone();
            // A new desktop without a named project drills up to the
            // desktop level; a stale project must not leak across.
            self.project_id = command.project_id.clone();
        } else if command.project_id.is_some() {
            self.project_id = command.project_id.clone();
        }
        if command.pin_surface_id.is_some() {
            self.pinned_surface_id = command.pin_surface_id.clone();
        }
        self.updated_at_ms = now_ms;
    }

    /// The focus as attention signals, so focus competes in the same
    /// scoring as every other producer instead of bypassing it.
    pub fn signals(&self) -> Vec<AttentionSignal> {
        let mut signals = Vec::new();
        if let Some(desktop_id) = &self.desktop_id {
            signals.push(
                AttentionSignal::new(
                    "focus:desktop",
                    SignalKind::FocusDesktop,
                    self.updated_at_ms,
                    "hysteresis-focus",
                )
                .scoped(Some(desktop_id), None, None),
            );
            if let Some(project_id) = &self.project_id {
                signals.push(
                    AttentionSignal::new(
                        "focus:project",
                        SignalKind::FocusProject,
                        self.updated_at_ms,
                        "hysteresis-focus",
                    )
                    .scoped(Some(desktop_id), Some(project_id), None),
                );
            }
        }
        if let Some(surface_id) = &self.pinned_surface_id {
            signals.push(
                AttentionSignal::new(
                    "focus:pin",
                    SignalKind::ExplicitPin,
                    self.updated_at_ms,
                    "hysteresis-focus",
                )
                .scoped(None, None, Some(surface_id)),
            );
        }
        signals
    }
}

/// Apply one focus command and return the recomputed showcase for one
/// screen, in the same call. This is the function behind the single
/// MCP call / Soil REPL action: focus change in, placements out.
pub fn focus_and_showcase(
    focus: &mut FocusState,
    command: &FocusCommand,
    candidates: &[Candidate],
    producer_signals: &[AttentionSignal],
    profile: ScreenProfile,
    now_ms: u64,
    incumbents: &[String],
) -> Showcase {
    focus.apply(command, now_ms);
    let mut signals = focus.signals();
    signals.extend(producer_signals.iter().cloned());
    select(candidates, &signals, profile, now_ms, incumbents)
}

// ---------------------------------------------------------------------------
// Producer adapters: real sources that exist today, graded honestly.
// Each returns None when the source observed nothing relevant, so a
// missing feed degrades to absence, never to a default signal.
// ---------------------------------------------------------------------------

/// Marbles/Kaneo human task due time -> overdue / due-soon signal.
/// Overdue strength grows with age (capped); due within 24h grades by
/// proximity; further out is not attention yet.
pub fn signal_from_task_due(
    task_id: &str,
    desktop_id: &str,
    project_id: Option<&str>,
    due_at_ms: Option<u64>,
    now_ms: u64,
    source: &str,
) -> Option<AttentionSignal> {
    let due_at_ms = due_at_ms?;
    const DAY: u64 = 86_400_000;
    if due_at_ms <= now_ms {
        let overdue_days = (now_ms - due_at_ms) / DAY;
        let strength = 600 + (overdue_days.min(4) as u16) * 100;
        Some(
            AttentionSignal::new(
                format!("task:{task_id}"),
                SignalKind::TaskOverdue,
                now_ms,
                source,
            )
            .scoped(Some(desktop_id), project_id, None)
            .with_strength(strength),
        )
    } else if due_at_ms - now_ms <= DAY {
        let proximity = 1000 - ((due_at_ms - now_ms) * 500 / DAY) as u16;
        Some(
            AttentionSignal::new(
                format!("task:{task_id}"),
                SignalKind::TaskDueSoon,
                now_ms,
                source,
            )
            .scoped(Some(desktop_id), project_id, None)
            .with_strength(proximity),
        )
    } else {
        None
    }
}

/// Next calendar commitment -> signal graded by proximity: in progress
/// or within the hour is full strength, fading to the 4h horizon.
pub fn signal_from_calendar_next(
    event_id: &str,
    start_at_ms: u64,
    end_at_ms: u64,
    now_ms: u64,
    source: &str,
) -> Option<AttentionSignal> {
    const HOUR: u64 = 3_600_000;
    if now_ms > end_at_ms || start_at_ms > now_ms + 4 * HOUR {
        return None;
    }
    let strength = if start_at_ms <= now_ms + HOUR {
        1000
    } else {
        1000 - ((start_at_ms - now_ms - HOUR) * 600 / (3 * HOUR)) as u16
    };
    Some(
        AttentionSignal::new(
            format!("calendar:{event_id}"),
            SignalKind::CalendarNext,
            now_ms,
            source,
        )
        .with_strength(strength),
    )
}

/// Presence/call state -> signal, only while a call is actually fresh.
/// Stale or low-confidence presence produces nothing (the routing
/// policy in [`crate::hysteresis`] refuses it; the showcase ignores
/// it), and a non-call state is absence, not a weak signal.
pub fn signal_from_presence(
    presence: &PresenceObservation,
    in_call: bool,
    now_ms: u64,
) -> Option<AttentionSignal> {
    if !in_call
        || now_ms.saturating_sub(presence.observed_at_ms) > crate::hysteresis::PRESENCE_MAX_AGE_MS
        || presence.confidence() < crate::hysteresis::MIN_PRESENCE_CONFIDENCE
    {
        return None;
    }
    Some(AttentionSignal::new(
        "presence:call",
        SignalKind::PresenceCall,
        presence.observed_at_ms,
        presence.source.clone(),
    ))
}

/// Agent working-set report -> blocked lane / project activity signal.
pub fn signal_from_agent_attention(
    attention: &working_set::Attention,
    desktop_id: &str,
) -> Option<AttentionSignal> {
    let kind = match attention.state {
        AgentState::Blocked => SignalKind::BlockedAgent,
        AgentState::Working => SignalKind::ProjectActivity,
        AgentState::Idle => return None,
    };
    Some(
        AttentionSignal::new(
            format!("agent:{}", attention.agent),
            kind,
            attention.observed_at_ms,
            "working-set",
        )
        .scoped(Some(desktop_id), Some(&attention.project), None),
    )
}

/// Recent discussion (Omi transcript, conversation, decision
/// fire-stream) naming a project. The caller supplies the observed
/// time; decay and staleness do the rest.
pub fn signal_from_discussion(
    discussion_id: &str,
    desktop_id: &str,
    project_id: &str,
    observed_at_ms: u64,
    source: &str,
) -> AttentionSignal {
    AttentionSignal::new(
        format!("discussion:{discussion_id}"),
        SignalKind::Discussion,
        observed_at_ms,
        source,
    )
    .scoped(Some(desktop_id), Some(project_id), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000_000;
    const HOUR: u64 = 3_600_000;

    fn candidates() -> Vec<Candidate> {
        vec![
            Candidate::new("todos", "fpl", 94).group("todo"),
            Candidate::new("fpl-todos", "fpl", 90).group("todo"),
            Candidate::new("projects", "fpl", 100),
            Candidate::new("feed", "fpl", 86).group("feed"),
            Candidate::new("calendar", "personal", 82),
            Candidate::new("people", "fpl", 88).group("people"),
            Candidate::new("kurt-leads", "fpl", 60).project("kurt"),
            Candidate::new("capacity", "mycelium", 84),
        ]
    }

    #[test]
    fn discussion_and_overdue_promote_the_focused_project() {
        let signals = vec![
            signal_from_discussion("omi-1", "fpl", "kurt", NOW, "omi"),
            signal_from_task_due(
                "mike-reply",
                "fpl",
                Some("kurt"),
                Some(NOW - 2 * 86_400_000),
                NOW,
                "marbles-human",
            )
            .unwrap(),
        ];
        let show = select(
            &candidates(),
            &signals,
            ScreenProfile::tv_10foot(),
            NOW,
            &[],
        );
        // Kurt leads (base 60) outrank the static grammar on live
        // attention, and carry the red badge from the overdue task.
        assert_eq!(show.placed[0].surface_id, "kurt-leads");
        assert!(show.placed[0].attention_badge);
        assert_eq!(show.signals_used, 2);
        // TV cap is 5; the duplicate todo and the rest overflow openly.
        assert_eq!(show.placed.len(), 5);
        assert!(show.overflow.iter().any(|o| matches!(
            &o.reason,
            OverflowReason::DuplicateGroup { winner, .. } if winner == "todos"
        )));
        assert!(
            show.overflow
                .iter()
                .any(|o| matches!(o.reason, OverflowReason::BeyondProfileCap { cap: 5 }))
        );
    }

    #[test]
    fn same_signals_wider_caps_on_studio_and_neo() {
        let signals = vec![signal_from_discussion("omi-1", "fpl", "kurt", NOW, "omi")];
        let tv = select(
            &candidates(),
            &signals,
            ScreenProfile::tv_10foot(),
            NOW,
            &[],
        );
        let neo = select(&candidates(), &signals, ScreenProfile::laptop(), NOW, &[]);
        let desk = select(
            &candidates(),
            &signals,
            ScreenProfile::desk_multidisplay(),
            NOW,
            &[],
        );
        assert_eq!(tv.placed.len(), 5);
        assert_eq!(neo.placed.len(), 7); // 8 candidates - 1 duplicate
        assert_eq!(desk.placed.len(), 7);
        // Ranking head is identical across screens; only caps differ.
        assert_eq!(tv.placed[0].surface_id, desk.placed[0].surface_id);
        assert_eq!(neo.profile_id, ScreenProfileId::Laptop);
    }

    #[test]
    fn missing_and_stale_sources_degrade_to_absence() {
        // No signals at all: pure base grammar, nothing invented.
        let show = select(&candidates(), &[], ScreenProfile::tv_10foot(), NOW, &[]);
        assert_eq!(show.placed[0].surface_id, "projects");
        assert_eq!(show.signals_used, 0);
        assert!(show.placed.iter().all(|p| !p.attention_badge));

        // A day-old discussion is stale: counted, contributes zero.
        let stale = vec![signal_from_discussion(
            "omi-old",
            "fpl",
            "kurt",
            NOW - 24 * HOUR,
            "omi",
        )];
        let show = select(&candidates(), &stale, ScreenProfile::tv_10foot(), NOW, &[]);
        assert_eq!(show.stale_signals, 1);
        assert_eq!(show.placed[0].surface_id, "projects");

        // No-data candidate is omitted even when pinned.
        let mut cands = candidates();
        cands.push(
            Candidate::new("empty-files", "fpl", 99)
                .project("kurt")
                .no_data("no project document in authorized VFS index"),
        );
        let pin = vec![
            AttentionSignal::new("pin", SignalKind::ExplicitPin, NOW, "voice").scoped(
                None,
                None,
                Some("empty-files"),
            ),
        ];
        let show = select(&cands, &pin, ScreenProfile::desk_multidisplay(), NOW, &[]);
        assert!(show.placed.iter().all(|p| p.surface_id != "empty-files"));
        assert!(show.overflow.iter().any(|o| matches!(
            &o.reason,
            OverflowReason::NoData { detail } if detail.contains("VFS")
        )));
    }

    #[test]
    fn incumbency_is_hysteresis_not_a_lock() {
        // Two near-equal surfaces, one slot on a capped page: the
        // incumbent keeps it against a marginally stronger newcomer,
        // and loses it to a decisively stronger one.
        let cands = vec![
            Candidate::new("a", "fpl", 90),
            Candidate::new("b", "fpl", 95),
        ];
        let mut profile = ScreenProfile::tv_10foot();
        profile.max_tiles_per_page = 1;
        let show = select(&cands, &[], profile, NOW, &["a".into()]);
        assert_eq!(show.placed[0].surface_id, "a");
        let summon = vec![
            AttentionSignal::new("v", SignalKind::VoiceSummon, NOW, "voice").scoped(
                None,
                None,
                Some("b"),
            ),
        ];
        let show = select(&cands, &summon, profile, NOW, &["a".into()]);
        assert_eq!(show.placed[0].surface_id, "b");
    }

    #[test]
    fn one_call_focus_switch_recomputes_the_showcase() {
        let mut focus = FocusState::default();
        let command = FocusCommand {
            desktop_id: Some("fpl".into()),
            project_id: Some("kurt".into()),
            ..FocusCommand::default()
        };
        let show = focus_and_showcase(
            &mut focus,
            &command,
            &candidates(),
            &[],
            ScreenProfile::tv_10foot(),
            NOW,
            &[],
        );
        assert_eq!(focus.project_id.as_deref(), Some("kurt"));
        assert_eq!(show.placed[0].surface_id, "kurt-leads");
        assert!(
            show.placed[0]
                .contributions
                .iter()
                .any(|c| c.kind == SignalKind::FocusProject)
        );

        // Switching desktop in one call clears the stale project.
        let command = FocusCommand {
            desktop_id: Some("mycelium".into()),
            ..FocusCommand::default()
        };
        let show = focus_and_showcase(
            &mut focus,
            &command,
            &candidates(),
            &[],
            ScreenProfile::tv_10foot(),
            NOW,
            &[],
        );
        assert_eq!(focus.project_id, None);
        assert_eq!(show.placed[0].surface_id, "capacity");

        // Clear returns to Mission/root grammar.
        let command = FocusCommand {
            clear: true,
            ..FocusCommand::default()
        };
        let show = focus_and_showcase(
            &mut focus,
            &command,
            &candidates(),
            &[],
            ScreenProfile::tv_10foot(),
            NOW,
            &[],
        );
        assert_eq!(show.placed[0].surface_id, "projects");
    }

    #[test]
    fn adapters_grade_and_refuse_honestly() {
        // Task due in a week: not attention yet.
        assert!(
            signal_from_task_due("t", "fpl", None, Some(NOW + 7 * 86_400_000), NOW, "kaneo")
                .is_none()
        );
        // No due date observed: no signal, not a default.
        assert!(signal_from_task_due("t", "fpl", None, None, NOW, "kaneo").is_none());
        // Calendar beyond horizon / already over: nothing.
        assert!(
            signal_from_calendar_next("e", NOW + 9 * HOUR, NOW + 10 * HOUR, NOW, "cal").is_none()
        );
        assert!(signal_from_calendar_next("e", NOW - 2 * HOUR, NOW - HOUR, NOW, "cal").is_none());
        let soon = signal_from_calendar_next("e", NOW + HOUR / 2, NOW + HOUR, NOW, "cal").unwrap();
        assert_eq!(soon.strength_milli, 1000);
        // Stale presence: nothing.
        let presence = PresenceObservation {
            person_id: "avery".into(),
            zone: "studio".into(),
            confidence_milli: 900,
            observed_at_ms: NOW - 60_000,
            source: "presence".into(),
        };
        assert!(signal_from_presence(&presence, true, NOW).is_none());
        let fresh = PresenceObservation {
            observed_at_ms: NOW,
            ..presence
        };
        assert!(signal_from_presence(&fresh, true, NOW).is_some());
        assert!(signal_from_presence(&fresh, false, NOW).is_none());
    }

    #[test]
    fn next_up_caps_three_shown_seven_max() {
        let (shown, dropped) = cap_next_up((0..10).collect::<Vec<_>>());
        assert_eq!(shown, vec![0, 1, 2]);
        assert_eq!(dropped, 3);
    }

    #[test]
    fn wire_shape_round_trips() {
        let command: FocusCommand =
            serde_json::from_str(r#"{"desktop_id":"fpl","project_id":"kurt"}"#).unwrap();
        assert_eq!(command.project_id.as_deref(), Some("kurt"));
        let show = select(&candidates(), &[], ScreenProfile::laptop(), NOW, &[]);
        let value = serde_json::to_value(&show).unwrap();
        assert_eq!(value["profile_id"], "laptop");
        assert!(value["placed"][0]["contributions"].is_array());
    }
}
