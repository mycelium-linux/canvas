//! Hysteresis: Desktop/Project dashboards and the presence-routing policy that
//! decides which persistent agent a chat or voice channel reaches.
//!
//! This module is deliberately renderer-neutral. It owns the canonical scope
//! (Desktop, Project, resource), the bounded agent-registry projection, the
//! precedence between explicit summon/mention, pinning and presence, and the
//! honesty rules a dashboard needs. It does not read files, call a model, start
//! a session, or invent a value.
//!
//! The policy follows `vfs://fpl/presence-agent-hierarchy.md`:
//!
//! - Mission Control is a persistent CoS/JARVIS agent.
//! - Desktop is a persistent CEO/VP agent.
//! - Project is a persistent Director agent.
//! - Resource is an ephemeral, resumable worker/SME.
//! - Canvas/Hysteresis presence determines the default chat/voice recipient.
//! - Explicit summon/mention overrides focus; a pin prevents accidental
//!   rerouting even when presence changes.
//! - Chat and voice are two channels to the same agent identity.
//! - No blanket cross-Desktop access. A route that cannot be proved is refused,
//!   never filled in with a plausible-looking agent.

use serde::{Deserialize, Serialize};

pub const MAX_SCOPE_TEXT: usize = 256;
pub const MAX_AGENTS: usize = 64;
pub const MAX_RESOURCES: usize = 128;
pub const MAX_CAPABILITIES: usize = 32;
pub const MAX_EVENTS: usize = 256;
pub const PRESENCE_MAX_AGE_MS: u64 = 5_000;
pub const MIN_PRESENCE_CONFIDENCE: f32 = 0.7;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scope {
    pub desktop_id: String,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub resource_kind: Option<String>,
    #[serde(default)]
    pub resource_id: Option<String>,
    /// Mutable CAS revision, when the owner names one.
    #[serde(default)]
    pub revision: Option<u64>,
    /// Optional immutable VFS content identity for a saved revision.
    #[serde(default)]
    pub content_id: Option<String>,
}

impl Scope {
    pub fn desktop(desktop_id: impl Into<String>) -> Self {
        Self {
            desktop_id: desktop_id.into(),
            project_id: None,
            resource_kind: None,
            resource_id: None,
            revision: None,
            content_id: None,
        }
    }

    pub fn project(desktop_id: impl Into<String>, project_id: impl Into<String>) -> Self {
        Self {
            desktop_id: desktop_id.into(),
            project_id: Some(project_id.into()),
            resource_kind: None,
            resource_id: None,
            revision: None,
            content_id: None,
        }
    }

    pub fn resource(
        desktop_id: impl Into<String>,
        project_id: impl Into<String>,
        resource_id: impl Into<String>,
    ) -> Self {
        Self {
            desktop_id: desktop_id.into(),
            project_id: Some(project_id.into()),
            resource_kind: None,
            resource_id: Some(resource_id.into()),
            revision: None,
            content_id: None,
        }
    }

    pub fn with_resource_kind(mut self, kind: impl Into<String>) -> Self {
        self.resource_kind = Some(kind.into());
        self
    }

    pub fn with_revision(mut self, revision: u64) -> Self {
        self.revision = Some(revision);
        self
    }

    pub fn with_content_id(mut self, content_id: impl Into<String>) -> Self {
        self.content_id = Some(content_id.into());
        self
    }

    pub fn validate(&self) -> Result<(), Error> {
        bounded("desktop id", &self.desktop_id)?;
        for (label, value) in [
            ("project id", self.project_id.as_deref()),
            ("resource kind", self.resource_kind.as_deref()),
            ("resource id", self.resource_id.as_deref()),
            ("content id", self.content_id.as_deref()),
        ] {
            if let Some(value) = value {
                bounded(label, value)?;
            }
        }
        if (self.revision.is_some() || self.content_id.is_some()) && self.resource_id.is_none() {
            return Err(Error(
                "a resource revision or content id requires a resource id".into(),
            ));
        }
        Ok(())
    }

    /// Whether an agent at `agent` may be reached from this scope, before
    /// capability and availability are considered.
    fn admits(&self, agent: &Agent) -> bool {
        if agent.scope.desktop_id != self.desktop_id {
            return false;
        }
        match agent.role {
            AgentRole::MissionControl => true,
            AgentRole::Desktop => true,
            AgentRole::Project => {
                self.project_id.is_some() && agent.scope.project_id == self.project_id
            }
            AgentRole::Resource => {
                self.resource_id.is_some() && agent.scope.resource_id == self.resource_id
            }
        }
    }

    /// The roster a dashboard may *show* is wider than the set it may route to:
    /// a Desktop dashboard shows the agents of every project on that desktop,
    /// while a route from a Project still only reaches that Project's agents.
    fn visible(&self, agent: &Agent) -> bool {
        if agent.scope.desktop_id != self.desktop_id {
            return false;
        }
        if let Some(project_id) = &self.project_id
            && let Some(agent_project) = &agent.scope.project_id
            && agent_project != project_id
        {
            return false;
        }
        if let Some(resource_id) = &self.resource_id
            && let Some(agent_resource) = &agent.scope.resource_id
            && agent_resource != resource_id
        {
            return false;
        }
        true
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentRole {
    /// Persistent CoS/JARVIS.
    MissionControl,
    /// Persistent CEO/VP.
    Desktop,
    /// Persistent Director.
    Project,
    /// Ephemeral, resumable worker/SME.
    Resource,
}

impl AgentRole {
    fn rank(self) -> u8 {
        match self {
            AgentRole::Resource => 0,
            AgentRole::Project => 1,
            AgentRole::Desktop => 2,
            AgentRole::MissionControl => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    Chat,
    Voice,
}

impl Channel {
    pub fn capability(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Voice => "voice",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Availability {
    Available,
    /// The registry knows the agent but cannot prove it is reachable. The
    /// reason is shown; it is not replaced by a fallback agent.
    Unavailable {
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Agent {
    /// Canonical `soil:agents` identity.
    pub id: String,
    pub scope: Scope,
    pub role: AgentRole,
    #[serde(default)]
    pub session: Option<String>,
    #[serde(default)]
    pub capabilities: Vec<String>,
    /// When the registry last observed this agent.
    pub observed_at_ms: u64,
    #[serde(default = "available")]
    pub availability: Availability,
}

fn available() -> Availability {
    Availability::Available
}

impl Agent {
    pub fn available(&self) -> bool {
        matches!(self.availability, Availability::Available)
    }

    pub fn has_capability(&self, channel: Channel) -> bool {
        self.capabilities
            .iter()
            .any(|capability| capability == channel.capability())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentRegistry {
    pub agents: Vec<Agent>,
}

impl AgentRegistry {
    pub fn new(agents: Vec<Agent>) -> Self {
        Self { agents }
    }

    pub fn validate(&self) -> Result<(), Error> {
        if self.agents.len() > MAX_AGENTS {
            return Err(Error(format!(
                "agent registry may carry at most {MAX_AGENTS} agents"
            )));
        }
        let mut ids = std::collections::BTreeSet::new();
        for agent in &self.agents {
            bounded("agent id", &agent.id)?;
            agent.scope.validate()?;
            if agent.capabilities.len() > MAX_CAPABILITIES {
                return Err(Error(format!(
                    "agent {} carries more than {MAX_CAPABILITIES} capabilities",
                    agent.id
                )));
            }
            if !ids.insert(agent.id.as_str()) {
                return Err(Error(format!("duplicate agent id {}", agent.id)));
            }
        }
        Ok(())
    }

    fn find(&self, id: &str) -> Option<&Agent> {
        self.agents.iter().find(|agent| agent.id == id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PresenceObservation {
    pub person_id: String,
    pub zone: String,
    /// Finite in `0.0..=1.0`.
    pub confidence_milli: u16,
    pub observed_at_ms: u64,
    pub source: String,
}

impl PresenceObservation {
    pub fn confidence(&self) -> f32 {
        f32::from(self.confidence_milli) / 1000.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "agent", rename_all = "snake_case")]
pub enum ExplicitTarget {
    /// A direct summon ("talk to the Director").
    Summon(String),
    /// A mention in a message.
    Mention(String),
    /// A deliberately pinned active command. It outranks presence, but not an
    /// explicit summon/mention in this turn.
    Pinned(String),
}

pub const NO_EXPLICIT_TARGET: Option<ExplicitTarget> = None;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoutingRequest {
    pub scope: Scope,
    pub channel: Channel,
    #[serde(default)]
    pub explicit: Option<ExplicitTarget>,
    #[serde(default)]
    pub presence: Option<PresenceObservation>,
    pub now_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RouteReason {
    Summon,
    Mention,
    Pinned,
    PresenceDefault,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Refusal {
    NoPresence,
    PresenceStale { age_ms: u64 },
    PresenceLowConfidence { confidence_milli: u16 },
    UnknownAgent { agent_id: String },
    AgentOutOfScope { agent_id: String },
    AgentUnavailable { agent_id: String, reason: String },
    MissingChannel { agent_id: String, channel: Channel },
    NoEligibleAgent,
    Invalid { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RoutingOutcome {
    Routed {
        agent: Agent,
        channel: Channel,
        reason: RouteReason,
    },
    Refused(Refusal),
}

impl RoutingOutcome {
    pub fn recipient(&self) -> Option<&Agent> {
        match self {
            Self::Routed { agent, .. } => Some(agent),
            Self::Refused(_) => None,
        }
    }

    pub fn reason(&self) -> Option<RouteReason> {
        match self {
            Self::Routed { reason, .. } => Some(*reason),
            Self::Refused(_) => None,
        }
    }

    /// The shared `fpl.agent-selection@1` payload the Margin/Agent shell
    /// consumes. Canvas owns the decision; the shell does not reroute.
    pub fn selection(
        &self,
        scope: &Scope,
        explicit: Option<&ExplicitTarget>,
    ) -> Option<AgentSelection> {
        let Self::Routed {
            agent,
            channel,
            reason,
        } = self
        else {
            return None;
        };
        let trigger = match reason {
            RouteReason::Summon => AgentTrigger::Summon,
            RouteReason::Mention => AgentTrigger::Mention,
            RouteReason::Pinned => AgentTrigger::Pin,
            RouteReason::PresenceDefault => AgentTrigger::Presence,
        };
        let (summon_id, pin) = match explicit {
            Some(ExplicitTarget::Summon(id)) => (Some(id.clone()), None),
            Some(ExplicitTarget::Pinned(id)) => (
                None,
                Some(PinRef {
                    pin_id: id.clone(),
                    pinned: true,
                    expires_at_ms: None,
                }),
            ),
            _ => (None, None),
        };
        Some(AgentSelection {
            schema: AGENT_SELECTION_SCHEMA.into(),
            scope: scope.clone(),
            agent_id: agent.id.clone(),
            trigger,
            channel: *channel,
            summon_id,
            mention: None,
            pin,
        })
    }
}

pub const AGENT_SELECTION_SCHEMA: &str = "fpl.agent-selection@1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentTrigger {
    Presence,
    Summon,
    Mention,
    Pin,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PinRef {
    pub pin_id: String,
    pub pinned: bool,
    #[serde(default)]
    pub expires_at_ms: Option<u64>,
}

/// The exact shared selection payload consumed by the Margin/Agent/Share shell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentSelection {
    pub schema: String,
    pub scope: Scope,
    pub agent_id: String,
    pub trigger: AgentTrigger,
    pub channel: Channel,
    #[serde(default)]
    pub summon_id: Option<String>,
    #[serde(default)]
    pub mention: Option<MentionRef>,
    #[serde(default)]
    pub pin: Option<PinRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MentionRef {
    #[serde(default)]
    pub turn_id: Option<String>,
    pub text: String,
    pub span: TextSpan,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextSpan {
    pub start: u32,
    pub end: u32,
}

/// Route one chat/voice turn. The precedence is explicit, then pin, then
/// presence. A refusal is terminal: an unavailable pinned/explicit agent does
/// not silently become the presence default.
pub fn route(registry: &AgentRegistry, request: &RoutingRequest) -> RoutingOutcome {
    if let Err(error) = request.scope.validate() {
        return RoutingOutcome::Refused(Refusal::Invalid {
            reason: error.to_string(),
        });
    }
    if let Err(error) = registry.validate() {
        return RoutingOutcome::Refused(Refusal::Invalid {
            reason: error.to_string(),
        });
    }

    match &request.explicit {
        Some(ExplicitTarget::Summon(id)) => {
            return explicit_route(registry, request, id, RouteReason::Summon);
        }
        Some(ExplicitTarget::Mention(id)) => {
            return explicit_route(registry, request, id, RouteReason::Mention);
        }
        Some(ExplicitTarget::Pinned(id)) => {
            return explicit_route(registry, request, id, RouteReason::Pinned);
        }
        None => {}
    }

    let Some(presence) = &request.presence else {
        return RoutingOutcome::Refused(Refusal::NoPresence);
    };
    let age_ms = request.now_ms.saturating_sub(presence.observed_at_ms);
    if age_ms > PRESENCE_MAX_AGE_MS {
        return RoutingOutcome::Refused(Refusal::PresenceStale { age_ms });
    }
    if presence.confidence() < MIN_PRESENCE_CONFIDENCE {
        return RoutingOutcome::Refused(Refusal::PresenceLowConfidence {
            confidence_milli: presence.confidence_milli,
        });
    }

    let mut candidates: Vec<&Agent> = registry
        .agents
        .iter()
        .filter(|agent| request.scope.admits(agent))
        .filter(|agent| agent.available())
        .filter(|agent| agent.has_capability(request.channel))
        .collect();
    // Narrowest scope first; then the role's own rank; then stable identity.
    // The request scope is already ordered by depth, so a resource agent wins
    // over a project agent, which wins over desktop, which wins over CoS.
    candidates.sort_by_key(|agent| {
        (
            agent.role.rank(),
            std::cmp::Reverse(agent.observed_at_ms),
            agent.id.clone(),
        )
    });
    let Some(agent) = candidates.first() else {
        return RoutingOutcome::Refused(Refusal::NoEligibleAgent);
    };
    RoutingOutcome::Routed {
        agent: (*agent).clone(),
        channel: request.channel,
        reason: RouteReason::PresenceDefault,
    }
}

fn explicit_route(
    registry: &AgentRegistry,
    request: &RoutingRequest,
    agent_id: &str,
    reason: RouteReason,
) -> RoutingOutcome {
    let Some(agent) = registry.find(agent_id) else {
        return RoutingOutcome::Refused(Refusal::UnknownAgent {
            agent_id: agent_id.into(),
        });
    };
    if !request.scope.admits(agent) {
        return RoutingOutcome::Refused(Refusal::AgentOutOfScope {
            agent_id: agent_id.into(),
        });
    }
    if !agent.available() {
        return RoutingOutcome::Refused(Refusal::AgentUnavailable {
            agent_id: agent_id.into(),
            reason: match &agent.availability {
                Availability::Unavailable { reason } => reason.clone(),
                Availability::Available => String::new(),
            },
        });
    }
    if !agent.has_capability(request.channel) {
        return RoutingOutcome::Refused(Refusal::MissingChannel {
            agent_id: agent_id.into(),
            channel: request.channel,
        });
    }
    RoutingOutcome::Routed {
        agent: agent.clone(),
        channel: request.channel,
        reason,
    }
}

// ---------------------------------------------------------------------------
// Dashboard projection
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Observed<T> {
    Observed {
        source: String,
        observed_at_ms: u64,
        value: T,
    },
    Unavailable {
        reason: String,
    },
}

impl<T> Default for Observed<T> {
    fn default() -> Self {
        Self::unavailable("Not observed")
    }
}

impl<T> Observed<T> {
    pub fn observed(source: impl Into<String>, observed_at_ms: u64, value: T) -> Self {
        Self::Observed {
            source: source.into(),
            observed_at_ms,
            value,
        }
    }

    pub fn unavailable(reason: impl Into<String>) -> Self {
        Self::Unavailable {
            reason: reason.into(),
        }
    }

    pub fn value(&self) -> Option<&T> {
        match self {
            Self::Observed { value, .. } => Some(value),
            Self::Unavailable { .. } => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceRef {
    /// Canonical Alfalfa/Records identity, never a display name.
    pub id: String,
    pub title: String,
    /// `note`, `dashboard`, `document`, `repository`, `site`, ...
    pub resource_kind: String,
    #[serde(default)]
    pub revision: Option<u64>,
    #[serde(default)]
    pub content_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoteRef {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub revision: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DashboardEvent {
    pub at_ms: u64,
    pub message: String,
    pub level: EventLevel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventLevel {
    Neutral,
    Good,
    Warning,
    Critical,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentSnapshot {
    pub id: String,
    pub role: AgentRole,
    pub state: Availability,
    pub observed_at_ms: u64,
    pub stale: bool,
    #[serde(default)]
    pub session: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttentionScope {
    /// Strategic exceptions and decisions. No raw operational detail.
    MissionControl,
    /// Executive outcomes and real KPIs. No resource logs.
    Desktop,
    /// Operational milestones and dependencies. No raw transcripts.
    Project,
    /// Detailed logs, diffs and notes for one resource.
    Resource,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttentionItem {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub detail: Option<String>,
    pub level: EventLevel,
    pub source: String,
    pub observed_at_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetricState {
    Observed,
    Stale,
    Unavailable,
}

/// One real KPI. `value` is only present when the owner observed it; there is no
/// zero-filled or demo value. `unit` is part of the claim, not decoration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kpi {
    pub label: String,
    pub value: Option<f64>,
    #[serde(default)]
    pub unit: Option<String>,
    pub state: MetricState,
    pub source: String,
    pub observed_at_ms: u64,
    #[serde(default)]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MilestoneState {
    Done,
    Active,
    Blocked,
    Pending,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Milestone {
    pub id: String,
    pub title: String,
    pub state: MilestoneState,
    #[serde(default)]
    pub at_ms: Option<u64>,
    #[serde(default)]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DependencyState {
    Satisfied,
    Blocked,
    Pending,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dependency {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub state: DependencyState,
    #[serde(default)]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogEntry {
    pub id: String,
    pub at_ms: u64,
    pub level: EventLevel,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiffRef {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub revision: Option<u64>,
    #[serde(default)]
    pub content_id: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Disclosure {
    /// A short statement of what is intentionally withheld at this scope.
    pub summary: String,
    /// Number of detail rows available in a narrower scope.
    #[serde(default)]
    pub collapsed: usize,
}

impl Default for Disclosure {
    fn default() -> Self {
        Self {
            summary: "No narrower detail was observed".into(),
            collapsed: 0,
        }
    }
}

/// Scope-specific content. Every field is `Observed` so a missing source is a
/// visible `Unavailable`, never an empty-looking successful response.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScopeContent {
    #[serde(default)]
    pub exceptions: Observed<Vec<AttentionItem>>,
    #[serde(default)]
    pub outcomes: Observed<Vec<AttentionItem>>,
    #[serde(default)]
    pub kpis: Observed<Vec<Kpi>>,
    #[serde(default)]
    pub milestones: Observed<Vec<Milestone>>,
    #[serde(default)]
    pub dependencies: Observed<Vec<Dependency>>,
    #[serde(default)]
    pub logs: Observed<Vec<LogEntry>>,
    #[serde(default)]
    pub diffs: Observed<Vec<DiffRef>>,
    #[serde(default)]
    pub notes: Observed<Vec<NoteRef>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dashboard {
    pub scope: Scope,
    pub attention_scope: AttentionScope,
    pub generated_at_ms: u64,
    pub resources: Observed<Vec<ResourceRef>>,
    pub agents: Observed<Vec<AgentSnapshot>>,
    pub route: RoutingOutcome,
    pub activity: Observed<Vec<DashboardEvent>>,
    #[serde(default)]
    pub content: ScopeContent,
    #[serde(default)]
    pub disclosure: Disclosure,
}

impl Dashboard {
    /// Build a dashboard from what the owner actually observed. Missing
    /// resources/agents/activity stay explicitly unavailable; the constructor
    /// never substitutes a demo row, a zero, or a "loading" spinner as data.
    pub fn new(
        scope: Scope,
        now_ms: u64,
        resources: Observed<Vec<ResourceRef>>,
        registry: &AgentRegistry,
        route: RoutingOutcome,
        activity: Observed<Vec<DashboardEvent>>,
    ) -> Result<Self, Error> {
        scope.validate()?;
        registry.validate()?;
        if let Some(resources) = resources.value()
            && resources.len() > MAX_RESOURCES
        {
            return Err(Error(format!(
                "dashboard may carry at most {MAX_RESOURCES} resources"
            )));
        }
        if let Some(events) = activity.value()
            && events.len() > MAX_EVENTS
        {
            return Err(Error(format!(
                "dashboard may carry at most {MAX_EVENTS} events"
            )));
        }

        let agents = if registry.agents.is_empty() {
            Observed::unavailable("No canonical agent registry observation")
        } else {
            let mut snapshots = registry
                .agents
                .iter()
                .filter(|agent| scope.visible(agent))
                .map(|agent| AgentSnapshot {
                    id: agent.id.clone(),
                    role: agent.role,
                    state: agent.availability.clone(),
                    observed_at_ms: agent.observed_at_ms,
                    stale: now_ms.saturating_sub(agent.observed_at_ms) > PRESENCE_MAX_AGE_MS,
                    session: agent.session.clone(),
                })
                .collect::<Vec<_>>();
            snapshots.sort_by_key(|snapshot| {
                (
                    snapshot.role.rank(),
                    std::cmp::Reverse(snapshot.observed_at_ms),
                    snapshot.id.clone(),
                )
            });
            Observed::observed("soil:agents", now_ms, snapshots)
        };

        let attention_scope = if scope.resource_id.is_some() {
            AttentionScope::Resource
        } else if scope.project_id.is_some() {
            AttentionScope::Project
        } else {
            AttentionScope::Desktop
        };

        Ok(Self {
            scope,
            attention_scope,
            generated_at_ms: now_ms,
            resources,
            agents,
            route,
            activity,
            content: ScopeContent::default(),
            disclosure: Disclosure::default(),
        })
    }

    /// Attach the scope-specific projection. The caller chooses the scope
    /// explicitly so an adapter can present Mission Control even when the
    /// canonical resource scope is narrower.
    pub fn with_attention(
        mut self,
        attention_scope: AttentionScope,
        content: ScopeContent,
        disclosure: Disclosure,
    ) -> Self {
        self.attention_scope = attention_scope;
        self.content = content;
        self.disclosure = disclosure;
        self
    }

    pub fn is_desktop(&self) -> bool {
        self.scope.project_id.is_none()
    }

    pub fn is_project(&self) -> bool {
        self.scope.project_id.is_some() && self.scope.resource_id.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

fn bounded(label: &str, value: &str) -> Result<(), Error> {
    if value.is_empty()
        || value.len() > MAX_SCOPE_TEXT
        || value.chars().any(|character| character.is_control())
    {
        return Err(Error(format!(
            "{label} must contain 1-{MAX_SCOPE_TEXT} printable bytes"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(id: &str, role: AgentRole, scope: Scope, caps: &[&str]) -> Agent {
        Agent {
            id: id.into(),
            scope,
            role,
            session: None,
            capabilities: caps.iter().map(|cap| (*cap).into()).collect(),
            observed_at_ms: 1_000,
            availability: Availability::Available,
        }
    }

    fn presence(at: u64) -> PresenceObservation {
        PresenceObservation {
            person_id: "ajmwagar".into(),
            zone: "studio".into(),
            confidence_milli: 900,
            observed_at_ms: at,
            source: "jarvis.presence.v1".into(),
        }
    }

    fn registry() -> AgentRegistry {
        AgentRegistry::new(vec![
            agent(
                "cos",
                AgentRole::MissionControl,
                Scope::desktop("studio"),
                &["chat", "voice"],
            ),
            agent(
                "desktop",
                AgentRole::Desktop,
                Scope::desktop("studio"),
                &["chat", "voice"],
            ),
            agent(
                "director",
                AgentRole::Project,
                Scope::project("studio", "canvas"),
                &["chat", "voice"],
            ),
            agent(
                "worker",
                AgentRole::Resource,
                Scope::resource("studio", "canvas", "dashboard"),
                &["chat"],
            ),
        ])
    }

    fn request(scope: Scope, channel: Channel) -> RoutingRequest {
        RoutingRequest {
            scope,
            channel,
            explicit: None,
            presence: Some(presence(1_000)),
            now_ms: 1_000,
        }
    }

    #[test]
    fn presence_routes_to_the_narrowest_scoped_agent() {
        let outcome = route(
            &registry(),
            &request(
                Scope::resource("studio", "canvas", "dashboard"),
                Channel::Chat,
            ),
        );
        assert_eq!(outcome.recipient().unwrap().id, "worker");
        assert_eq!(outcome.reason(), Some(RouteReason::PresenceDefault));
    }

    #[test]
    fn explicit_summon_or_mention_overrides_presence_and_pin() {
        let mut req = request(Scope::project("studio", "canvas"), Channel::Chat);
        req.explicit = Some(ExplicitTarget::Pinned("desktop".into()));
        let pinned = route(&registry(), &req);
        assert_eq!(pinned.recipient().unwrap().id, "desktop");
        assert_eq!(pinned.reason(), Some(RouteReason::Pinned));

        req.explicit = Some(ExplicitTarget::Mention("director".into()));
        let mentioned = route(&registry(), &req);
        assert_eq!(mentioned.recipient().unwrap().id, "director");
        assert_eq!(mentioned.reason(), Some(RouteReason::Mention));

        req.explicit = Some(ExplicitTarget::Summon("cos".into()));
        let summoned = route(&registry(), &req);
        assert_eq!(summoned.recipient().unwrap().id, "cos");
        assert_eq!(summoned.reason(), Some(RouteReason::Summon));
    }

    #[test]
    fn a_pin_fails_closed_instead_of_falling_back_to_presence() {
        let mut registry = registry();
        registry.agents[1].availability = Availability::Unavailable {
            reason: "session ended".into(),
        };
        let mut req = request(Scope::project("studio", "canvas"), Channel::Chat);
        req.explicit = Some(ExplicitTarget::Pinned("desktop".into()));
        let outcome = route(&registry, &req);
        assert!(matches!(
            outcome,
            RoutingOutcome::Refused(Refusal::AgentUnavailable { .. })
        ));
    }

    #[test]
    fn stale_or_low_confidence_presence_is_refused() {
        let mut req = request(Scope::project("studio", "canvas"), Channel::Chat);
        req.now_ms = 1_000 + PRESENCE_MAX_AGE_MS + 1;
        assert!(matches!(
            route(&registry(), &req),
            RoutingOutcome::Refused(Refusal::PresenceStale { .. })
        ));

        req.now_ms = 1_000;
        req.presence = Some(PresenceObservation {
            confidence_milli: 100,
            ..presence(1_000)
        });
        assert!(matches!(
            route(&registry(), &req),
            RoutingOutcome::Refused(Refusal::PresenceLowConfidence { .. })
        ));
    }

    #[test]
    fn cross_desktop_agents_are_refused() {
        let mut registry = registry();
        registry.agents[1].scope.desktop_id = "neo".into();
        let mut req = request(Scope::project("studio", "canvas"), Channel::Chat);
        req.explicit = Some(ExplicitTarget::Mention("desktop".into()));
        assert!(matches!(
            route(&registry, &req),
            RoutingOutcome::Refused(Refusal::AgentOutOfScope { .. })
        ));
    }

    #[test]
    fn voice_requires_a_voice_capable_agent_even_when_chat_is_available() {
        let outcome = route(
            &registry(),
            &request(
                Scope::resource("studio", "canvas", "dashboard"),
                Channel::Voice,
            ),
        );
        assert_eq!(outcome.recipient().unwrap().id, "director");
    }

    #[test]
    fn dashboard_never_invents_agents_or_activity() {
        let scope = Scope::project("studio", "canvas");
        let empty = AgentRegistry::default();
        let dashboard = Dashboard::new(
            scope.clone(),
            1_000,
            Observed::unavailable("Alfalfa context not observed"),
            &empty,
            RoutingOutcome::Refused(Refusal::NoPresence),
            Observed::unavailable("No activity source observed"),
        )
        .unwrap();
        assert!(matches!(dashboard.resources, Observed::Unavailable { .. }));
        assert!(matches!(dashboard.agents, Observed::Unavailable { .. }));
        assert!(matches!(dashboard.activity, Observed::Unavailable { .. }));
        assert!(dashboard.route.recipient().is_none());
        assert!(dashboard.is_project());
    }

    #[test]
    fn desktop_dashboards_show_other_projects_but_project_routes_do_not() {
        let registry = registry();
        let desktop = Dashboard::new(
            Scope::desktop("studio"),
            1_000,
            Observed::unavailable("no resources"),
            &registry,
            RoutingOutcome::Refused(Refusal::NoPresence),
            Observed::unavailable("no activity"),
        )
        .unwrap();
        let visible = desktop.agents.value().unwrap();
        assert!(visible.iter().any(|agent| agent.id == "worker"));
        assert!(visible.iter().any(|agent| agent.id == "director"));

        let project = Dashboard::new(
            Scope::project("studio", "other-project"),
            1_000,
            Observed::unavailable("no resources"),
            &registry,
            RoutingOutcome::Refused(Refusal::NoPresence),
            Observed::unavailable("no activity"),
        )
        .unwrap();
        let visible = project.agents.value().unwrap();
        assert!(visible.iter().all(|agent| agent.id != "director"));
    }

    #[test]
    fn shared_agent_selection_is_the_agreed_wire_shape() {
        let outcome = route(
            &registry(),
            &request(Scope::project("studio", "canvas"), Channel::Chat),
        );
        let selection = outcome
            .selection(
                &Scope::project("studio", "canvas"),
                Some(&ExplicitTarget::Mention("director".into())),
            )
            .unwrap();
        assert_eq!(selection.schema, AGENT_SELECTION_SCHEMA);
        assert_eq!(selection.agent_id, "director");
        assert_eq!(selection.trigger, AgentTrigger::Presence);
        assert_eq!(selection.channel, Channel::Chat);
        let value = serde_json::to_value(&selection).unwrap();
        assert_eq!(value["schema"], "fpl.agent-selection@1");
        assert_eq!(value["trigger"], "presence");
    }

    #[test]
    fn dashboard_agents_are_scoped_to_the_desktop() {
        let mut registry = registry();
        registry.agents.push(agent(
            "other-desktop",
            AgentRole::Desktop,
            Scope::desktop("neo"),
            &["chat"],
        ));
        let dashboard = Dashboard::new(
            Scope::project("studio", "canvas"),
            1_000,
            Observed::unavailable("no resources"),
            &registry,
            route(
                &registry,
                &request(Scope::project("studio", "canvas"), Channel::Chat),
            ),
            Observed::unavailable("no activity"),
        )
        .unwrap();
        let agents = dashboard.agents.value().unwrap();
        assert!(agents.iter().all(|agent| agent.id != "other-desktop"));
        assert!(agents.iter().any(|agent| agent.id == "director"));
    }
}
