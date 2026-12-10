//! Build a shared Canvas view from a Hysteresis dashboard projection.
//!
//! The dashboard model in `canvas_core::hysteresis` is the policy. This module
//! is the presentation adapter: it turns that model into the same revisioned
//! `SharedViewDocument` every other operational view uses. It does not add a
//! second data path, and it never writes a value the model did not observe.
//!
//! An unavailable source becomes `WidgetDataState::NoData` with the reason in
//! `WidgetData::detail`; it never becomes a zero, a demo row, or a spinner that
//! implies a request is in flight.

use crate::Result;
use crate::view::{LayoutPolicy, PlacedWidget, SharedViewDocument, ViewRect};
use canvas_core::hysteresis::{
    AgentSnapshot, Availability, Dashboard, DashboardEvent, EventLevel, NoteRef, Observed, Refusal,
    ResourceRef, RouteReason, RoutingOutcome,
};
use canvas_widgets::{
    EventEntry, NodeSummaryItem, Provenance, RichCardFormat, StatusLevel, WidgetChrome, WidgetData,
    WidgetDataState, WidgetKind, WidgetSpec,
};
use std::collections::BTreeMap;

pub const DESKTOP_ID: &str = "hysteresis-desktop";
pub const PROJECT_ID: &str = "hysteresis-project";
pub const RESOURCE_ID: &str = "hysteresis-resource";

/// Build the default Desktop/Project dashboard view. `notes` are canonical
/// resource references; pass an unavailable `Observed` when the owner has not
/// supplied them.
pub fn view(dashboard: &Dashboard, notes: Observed<Vec<NoteRef>>) -> Result<SharedViewDocument> {
    let id = match (dashboard.is_desktop(), dashboard.is_project()) {
        (true, _) => DESKTOP_ID,
        (false, true) => PROJECT_ID,
        (false, false) => RESOURCE_ID,
    };
    let scope_title = scope_title(dashboard);

    let mut widgets = BTreeMap::new();
    widgets.insert(
        "presence-route".to_string(),
        placed(
            WidgetSpec {
                schema_version: 2,
                id: "presence-route".into(),
                kind: WidgetKind::RichCard {
                    title: "Presence route".into(),
                    format: RichCardFormat::Markdown,
                    body: route_body(dashboard),
                    language: None,
                    citations: Vec::new(),
                },
                theme: None,
                refresh_ms: Some(2_000),
                chrome: WidgetChrome::Auto,
                data: WidgetData {
                    state: WidgetDataState::Ready,
                    source: Some("snapshot:canvas/presence-routing".into()),
                    observed_at: Some(dashboard.generated_at_ms.to_string()),
                    window: Some("current".into()),
                    detail: None,
                    provenance: Provenance::Live,
                },
            },
            ViewRect {
                x: 0.0,
                y: 0.0,
                width: 1.0,
                height: 0.17,
            },
        ),
    );

    let agent_items = dashboard
        .agents
        .value()
        .map(|agents| agents.iter().map(agent_item).collect::<Vec<_>>())
        .unwrap_or_default();
    let agent_data = observed_data(
        &dashboard.agents,
        "soil:agents",
        dashboard.generated_at_ms,
        "No canonical agent registry observation; no agent rows are shown.",
    );
    widgets.insert(
        "agents".to_string(),
        placed(
            WidgetSpec {
                schema_version: 2,
                id: "agents".into(),
                kind: WidgetKind::StatusList {
                    title: format!("Agents · {scope_title}"),
                    nodes: agent_items,
                },
                theme: None,
                refresh_ms: Some(2_000),
                chrome: WidgetChrome::Auto,
                data: agent_data,
            },
            ViewRect {
                x: 0.0,
                y: 0.19,
                width: 0.5,
                height: 0.47,
            },
        ),
    );

    let resource_items = dashboard
        .resources
        .value()
        .map(|resources| resources.iter().map(resource_item).collect::<Vec<_>>())
        .unwrap_or_default();
    let resource_data = observed_data(
        &dashboard.resources,
        "alfalfa:resources",
        dashboard.generated_at_ms,
        "No canonical resource context observed; no resource rows are shown.",
    );
    widgets.insert(
        "resources".to_string(),
        placed(
            WidgetSpec {
                schema_version: 2,
                id: "resources".into(),
                kind: WidgetKind::StatusList {
                    title: format!("Resources · {scope_title}"),
                    nodes: resource_items,
                },
                theme: None,
                refresh_ms: Some(30_000),
                chrome: WidgetChrome::Auto,
                data: resource_data,
            },
            ViewRect {
                x: 0.5,
                y: 0.19,
                width: 0.5,
                height: 0.47,
            },
        ),
    );

    let note_items = notes
        .value()
        .map(|notes| notes.iter().map(note_item).collect::<Vec<_>>())
        .unwrap_or_default();
    let note_data = observed_data(
        &notes,
        "records:notes",
        dashboard.generated_at_ms,
        "No canonical notes observed; this is not an empty notebook.",
    );
    widgets.insert(
        "notes".to_string(),
        placed(
            WidgetSpec {
                schema_version: 2,
                id: "notes".into(),
                kind: WidgetKind::StatusList {
                    title: format!("Notes · {scope_title}"),
                    nodes: note_items,
                },
                theme: None,
                refresh_ms: Some(30_000),
                chrome: WidgetChrome::Auto,
                data: note_data,
            },
            ViewRect {
                x: 0.0,
                y: 0.68,
                width: 0.5,
                height: 0.32,
            },
        ),
    );

    let activity_entries = dashboard
        .activity
        .value()
        .map(|events| events.iter().map(event_entry).collect::<Vec<_>>())
        .unwrap_or_default();
    let activity_data = observed_data(
        &dashboard.activity,
        "unibus:activity",
        dashboard.generated_at_ms,
        "No activity source observed; no decisions or progress are invented.",
    );
    widgets.insert(
        "activity".to_string(),
        placed(
            WidgetSpec {
                schema_version: 2,
                id: "activity".into(),
                kind: WidgetKind::EventLog {
                    title: "Decisions and progress".into(),
                    entries: activity_entries,
                    query: None,
                    paused: false,
                    follow: true,
                },
                theme: None,
                refresh_ms: Some(5_000),
                chrome: WidgetChrome::Auto,
                data: activity_data,
            },
            ViewRect {
                x: 0.5,
                y: 0.68,
                width: 0.5,
                height: 0.32,
            },
        ),
    );

    let document = SharedViewDocument {
        schema_version: 1,
        id: id.into(),
        revision: 1,
        sources: BTreeMap::new(),
        viewport: ViewRect::default(),
        attention: None,
        navigation: Default::default(),
        parameters: BTreeMap::new(),
        widgets,
        layout_policy: LayoutPolicy::Reflow,
    };
    document.validate()?;
    Ok(document)
}

fn placed(spec: WidgetSpec, rect: ViewRect) -> PlacedWidget {
    PlacedWidget { spec, rect }
}

fn scope_title(dashboard: &Dashboard) -> String {
    match (
        dashboard.scope.project_id.as_deref(),
        dashboard.scope.resource_id.as_deref(),
    ) {
        (Some(project), Some(resource)) => format!("{project} / {resource}"),
        (Some(project), None) => project.to_string(),
        (None, _) => dashboard.scope.desktop_id.clone(),
    }
}

fn route_body(dashboard: &Dashboard) -> String {
    let channel = "chat and voice share this identity";
    match &dashboard.route {
        RoutingOutcome::Routed {
            agent,
            channel: selected,
            reason,
        } => format!(
            "Recipient: {}\nChannel: {:?}\nReason: {}\n{}\n\nThis is the route Canvas selected; the Margin/Agent shell must not reroute it.",
            agent.id,
            selected,
            match reason {
                RouteReason::Summon => "explicit summon",
                RouteReason::Mention => "explicit mention",
                RouteReason::Pinned => "pinned command",
                RouteReason::PresenceDefault => "presence default",
            },
            channel
        ),
        RoutingOutcome::Refused(refusal) => format!(
            "No recipient\nReason: {}\n\nA refused route is shown as refused; Canvas does not fall back to another agent.",
            refusal_text(refusal)
        ),
    }
}

fn refusal_text(refusal: &Refusal) -> String {
    match refusal {
        Refusal::NoPresence => "no identified presence".into(),
        Refusal::PresenceStale { age_ms } => format!("presence is stale ({age_ms} ms old)"),
        Refusal::PresenceLowConfidence { confidence_milli } => {
            format!("presence confidence is {confidence_milli}/1000")
        }
        Refusal::UnknownAgent { agent_id } => format!("unknown agent {agent_id}"),
        Refusal::AgentOutOfScope { agent_id } => {
            format!("agent {agent_id} is outside this Desktop/Project scope")
        }
        Refusal::AgentUnavailable { agent_id, reason } => {
            format!("agent {agent_id} is unavailable: {reason}")
        }
        Refusal::MissingChannel { agent_id, channel } => {
            format!("agent {agent_id} does not expose {channel:?}")
        }
        Refusal::NoEligibleAgent => "no eligible agent for this scope and channel".into(),
        Refusal::Invalid { reason } => format!("invalid route: {reason}"),
    }
}

fn agent_item(agent: &AgentSnapshot) -> NodeSummaryItem {
    let (state, detail) = match &agent.state {
        Availability::Available if agent.stale => (
            StatusLevel::Warning,
            format!("{:?} · stale observation", agent.role),
        ),
        Availability::Available => (StatusLevel::Good, format!("{:?} · available", agent.role)),
        Availability::Unavailable { reason } => (
            StatusLevel::Neutral,
            format!("{:?} · unavailable: {reason}", agent.role),
        ),
    };
    let session = agent
        .session
        .as_deref()
        .map(|session| format!(" · session {session}"))
        .unwrap_or_default();
    NodeSummaryItem {
        label: agent.id.clone(),
        state,
        detail: Some(format!("{detail}{session}")),
    }
}

fn resource_item(resource: &ResourceRef) -> NodeSummaryItem {
    let revision = resource
        .revision
        .map(|revision| format!(" · rev {revision}"))
        .unwrap_or_default();
    let content = resource
        .content_id
        .as_deref()
        .map(|content_id| format!(" · {content_id}"))
        .unwrap_or_default();
    NodeSummaryItem {
        label: resource.title.clone(),
        state: StatusLevel::Neutral,
        detail: Some(format!(
            "{} · {}{revision}{content}",
            resource.resource_kind, resource.id
        )),
    }
}

fn note_item(note: &NoteRef) -> NodeSummaryItem {
    let revision = note
        .revision
        .as_deref()
        .map(|revision| format!(" · {revision}"))
        .unwrap_or_default();
    let author = note
        .author
        .as_deref()
        .map(|author| format!(" · {author}"))
        .unwrap_or_default();
    NodeSummaryItem {
        label: note.title.clone(),
        state: StatusLevel::Neutral,
        detail: Some(format!("{}{revision}{author}", note.id)),
    }
}

fn event_entry(event: &DashboardEvent) -> EventEntry {
    EventEntry {
        timestamp: event.at_ms.to_string(),
        message: event.message.clone(),
        level: match event.level {
            EventLevel::Neutral => StatusLevel::Neutral,
            EventLevel::Good => StatusLevel::Good,
            EventLevel::Warning => StatusLevel::Warning,
            EventLevel::Critical => StatusLevel::Critical,
        },
    }
}

fn observed_data<T>(
    observed: &Observed<T>,
    source: &str,
    observed_at_ms: u64,
    unavailable_detail: &str,
) -> WidgetData {
    match observed {
        Observed::Observed {
            source: observed_source,
            observed_at_ms: at,
            ..
        } => WidgetData {
            state: WidgetDataState::Ready,
            // `snapshot:` is an owner-supplied value already in the widget;
            // `materialize` must not turn it into a live stream binding.
            source: Some(format!("snapshot:{observed_source}")),
            observed_at: Some(at.to_string()),
            window: Some("current".into()),
            detail: None,
            provenance: Provenance::Live,
        },
        Observed::Unavailable { reason } => WidgetData {
            state: WidgetDataState::NoData,
            source: Some(format!("snapshot:{source}")),
            observed_at: Some(observed_at_ms.to_string()),
            window: Some("current".into()),
            detail: Some(format!("{unavailable_detail} ({reason})")),
            provenance: Provenance::Live,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas_core::hysteresis::{
        Agent, AgentRegistry, AgentRole, Channel, Dashboard, MIN_PRESENCE_CONFIDENCE, Observed,
        PresenceObservation, RoutingRequest, Scope, route,
    };

    fn scope() -> Scope {
        Scope::project("studio", "canvas")
    }

    fn agent(id: &str, role: AgentRole, caps: &[&str]) -> Agent {
        Agent {
            id: id.into(),
            scope: if role == AgentRole::Project {
                Scope::project("studio", "canvas")
            } else {
                Scope::desktop("studio")
            },
            role,
            session: None,
            capabilities: caps.iter().map(|cap| (*cap).into()).collect(),
            observed_at_ms: 1_000,
            availability: Availability::Available,
        }
    }

    fn dashboard(registry: &AgentRegistry) -> Dashboard {
        let presence = PresenceObservation {
            person_id: "ajmwagar".into(),
            zone: "studio".into(),
            confidence_milli: (MIN_PRESENCE_CONFIDENCE * 1000.0) as u16,
            observed_at_ms: 1_000,
            source: "jarvis.presence.v1".into(),
        };
        let outcome = route(
            registry,
            &RoutingRequest {
                scope: scope(),
                channel: Channel::Chat,
                explicit: None,
                presence: Some(presence),
                now_ms: 1_000,
            },
        );
        Dashboard::new(
            scope(),
            1_000,
            Observed::unavailable("Alfalfa context not observed"),
            registry,
            outcome,
            Observed::unavailable("No activity source observed"),
        )
        .unwrap()
    }

    #[test]
    fn an_unobserved_dashboard_is_explicitly_empty_not_fake() {
        let registry = AgentRegistry::default();
        let document = view(&dashboard(&registry), Observed::unavailable("no notes")).unwrap();
        assert_eq!(document.id, PROJECT_ID);
        let resources = document.widgets.get("resources").unwrap();
        assert_eq!(resources.spec.data.state, WidgetDataState::NoData);
        let agents = document.widgets.get("agents").unwrap();
        assert_eq!(agents.spec.data.state, WidgetDataState::NoData);
        let activity = document.widgets.get("activity").unwrap();
        assert_eq!(activity.spec.data.state, WidgetDataState::NoData);
        let route = document.widgets.get("presence-route").unwrap();
        assert!(matches!(route.spec.kind, WidgetKind::RichCard { .. }));
    }

    #[test]
    fn an_observed_roster_and_route_are_rendered_as_live_rows() {
        let registry = AgentRegistry::new(vec![
            agent("director", AgentRole::Project, &["chat", "voice"]),
            agent("desktop", AgentRole::Desktop, &["chat"]),
        ]);
        let document = view(&dashboard(&registry), Observed::unavailable("no notes")).unwrap();
        let agents = document.widgets.get("agents").unwrap();
        assert_eq!(agents.spec.data.state, WidgetDataState::Ready);
        assert_eq!(agents.spec.data.provenance, Provenance::Live);
        match &agents.spec.kind {
            WidgetKind::StatusList { nodes, .. } => {
                assert_eq!(nodes[0].label, "director");
                assert_eq!(nodes.len(), 2);
            }
            other => panic!("expected status list, got {other:?}"),
        }
    }
}
