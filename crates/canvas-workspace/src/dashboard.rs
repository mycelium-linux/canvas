//! Build a shared Canvas view from a Hysteresis dashboard projection.
//!
//! The dashboard model in `canvas_core::hysteresis` is the policy. This module
//! is the presentation adapter: it turns that model into the same revisioned
//! `SharedViewDocument` every other operational view uses. It does not add a
//! second data path, and it never writes a value the model did not observe.
//!
//! Attention is right-sized by scope:
//!
//! - Mission Control: exceptions and decisions.
//! - Desktop: executive outcomes and real KPIs.
//! - Project: milestones and dependencies.
//! - Resource: detailed logs, diffs and notes.
//!
//! Every scope uses the same responsive normalized grid and generous gaps.
//! Missing sources become `WidgetDataState::NoData` with the exact reason; they
//! never become a zero, a demo row, or a spinner that implies a request.

use crate::Result;
use crate::view::{LayoutPolicy, PlacedWidget, SharedViewDocument, ViewRect};
use canvas_core::hysteresis::{
    AttentionItem, AttentionScope, Dashboard, DashboardEvent, Dependency, DiffRef, EventLevel, Kpi,
    LogEntry, MetricState, Milestone, MilestoneState, NoteRef, Observed, Refusal, ResourceRef,
    RouteReason, RoutingOutcome,
};
use canvas_widgets::{
    EventEntry, NodeSummaryItem, Provenance, RichCardFormat, StatusLevel, WidgetChrome, WidgetData,
    WidgetDataState, WidgetKind, WidgetSpec,
};
use std::collections::BTreeMap;

pub const MISSION_CONTROL_ID: &str = "hysteresis-mission-control";
pub const DESKTOP_ID: &str = "hysteresis-desktop";
pub const PROJECT_ID: &str = "hysteresis-project";
pub const RESOURCE_ID: &str = "hysteresis-resource";

/// Build the view for the scope the model names. Notes and every other detail
/// live in `Dashboard::content`; this function has no side channel.
pub fn view(dashboard: &Dashboard) -> Result<SharedViewDocument> {
    let id = match dashboard.attention_scope {
        AttentionScope::MissionControl => MISSION_CONTROL_ID,
        AttentionScope::Desktop => DESKTOP_ID,
        AttentionScope::Project => PROJECT_ID,
        AttentionScope::Resource => RESOURCE_ID,
    };
    let scope_title = scope_title(dashboard);
    let mut widgets = BTreeMap::new();

    widgets.insert(
        "presence-route".to_string(),
        placed(
            route_spec(dashboard),
            ViewRect {
                x: 0.0,
                y: 0.0,
                width: 1.0,
                height: if dashboard.attention_scope == AttentionScope::Resource {
                    0.14
                } else {
                    0.13
                },
            },
        ),
    );

    match dashboard.attention_scope {
        AttentionScope::MissionControl => mission_control(dashboard, &scope_title, &mut widgets),
        AttentionScope::Desktop => desktop(dashboard, &scope_title, &mut widgets),
        AttentionScope::Project => project(dashboard, &scope_title, &mut widgets),
        AttentionScope::Resource => resource(dashboard, &scope_title, &mut widgets),
    }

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

fn mission_control(
    dashboard: &Dashboard,
    scope_title: &str,
    widgets: &mut BTreeMap<String, PlacedWidget>,
) {
    widgets.insert(
        "exceptions".into(),
        placed(
            status_list_spec(
                "exceptions",
                "Strategic exceptions",
                &dashboard.content.exceptions,
                "records:exceptions",
                "No strategic exception source observed; nothing is invented.",
                attention_items,
                5_000,
            ),
            ViewRect {
                x: 0.0,
                y: 0.16,
                width: 0.5,
                height: 0.38,
            },
        ),
    );
    widgets.insert(
        "decisions".into(),
        placed(
            event_log_spec(
                "decisions",
                "Decisions",
                &dashboard.activity,
                "records:decisions",
                "No decision source observed; no decision is invented.",
            ),
            ViewRect {
                x: 0.5,
                y: 0.16,
                width: 0.5,
                height: 0.38,
            },
        ),
    );
    widgets.insert(
        "scope-summary".into(),
        placed(
            summary_spec(dashboard, scope_title),
            ViewRect {
                x: 0.0,
                y: 0.56,
                width: 1.0,
                height: 0.42,
            },
        ),
    );
}

fn desktop(dashboard: &Dashboard, scope_title: &str, widgets: &mut BTreeMap<String, PlacedWidget>) {
    widgets.insert(
        "outcomes".into(),
        placed(
            status_list_spec(
                "outcomes",
                "Executive outcomes",
                &dashboard.content.outcomes,
                "records:outcomes",
                "No executive outcome source observed; no outcome is invented.",
                attention_items,
                10_000,
            ),
            ViewRect {
                x: 0.0,
                y: 0.16,
                width: 0.5,
                height: 0.38,
            },
        ),
    );
    widgets.insert(
        "kpis".into(),
        placed(
            status_list_spec(
                "kpis",
                "KPIs",
                &dashboard.content.kpis,
                "records:kpis",
                "No KPI source observed; no value is shown as zero.",
                kpi_items,
                10_000,
            ),
            ViewRect {
                x: 0.5,
                y: 0.16,
                width: 0.5,
                height: 0.38,
            },
        ),
    );
    widgets.insert(
        "scope-summary".into(),
        placed(
            summary_spec(dashboard, scope_title),
            ViewRect {
                x: 0.0,
                y: 0.56,
                width: 1.0,
                height: 0.42,
            },
        ),
    );
}

fn project(dashboard: &Dashboard, scope_title: &str, widgets: &mut BTreeMap<String, PlacedWidget>) {
    widgets.insert(
        "milestones".into(),
        placed(
            status_list_spec(
                "milestones",
                "Milestones",
                &dashboard.content.milestones,
                "records:milestones",
                "No milestone source observed; no milestone is invented.",
                milestone_items,
                10_000,
            ),
            ViewRect {
                x: 0.0,
                y: 0.16,
                width: 0.5,
                height: 0.36,
            },
        ),
    );
    widgets.insert(
        "dependencies".into(),
        placed(
            status_list_spec(
                "dependencies",
                "Dependencies",
                &dashboard.content.dependencies,
                "records:dependencies",
                "No dependency source observed; no dependency is invented.",
                dependency_items,
                10_000,
            ),
            ViewRect {
                x: 0.5,
                y: 0.16,
                width: 0.5,
                height: 0.36,
            },
        ),
    );
    widgets.insert(
        "resources".into(),
        placed(
            status_list_spec(
                "resources",
                &format!("Work items · {scope_title}"),
                &dashboard.resources,
                "theseus:director-sprint",
                "No canonical resource context observed; no work item is shown.",
                resource_item,
                30_000,
            ),
            ViewRect {
                x: 0.0,
                y: 0.54,
                width: 0.5,
                height: 0.44,
            },
        ),
    );
    widgets.insert(
        "scope-summary".into(),
        placed(
            summary_spec(dashboard, scope_title),
            ViewRect {
                x: 0.5,
                y: 0.54,
                width: 0.5,
                height: 0.44,
            },
        ),
    );
}

fn resource(
    dashboard: &Dashboard,
    scope_title: &str,
    widgets: &mut BTreeMap<String, PlacedWidget>,
) {
    widgets.insert(
        "logs".into(),
        placed(
            event_log_from_logs(dashboard),
            ViewRect {
                x: 0.0,
                y: 0.16,
                width: 0.5,
                height: 0.42,
            },
        ),
    );
    widgets.insert(
        "diffs".into(),
        placed(
            status_list_spec(
                "diffs",
                "Diffs and evidence",
                &dashboard.content.diffs,
                "vfs:evidence",
                "No diff/evidence source observed; no change is claimed.",
                diff_items,
                15_000,
            ),
            ViewRect {
                x: 0.5,
                y: 0.16,
                width: 0.5,
                height: 0.42,
            },
        ),
    );
    widgets.insert(
        "notes".into(),
        placed(
            status_list_spec(
                "notes",
                &format!("Notes · {scope_title}"),
                &dashboard.content.notes,
                "records:notes",
                "No canonical notes observed; this is not an empty notebook.",
                note_item,
                30_000,
            ),
            ViewRect {
                x: 0.0,
                y: 0.60,
                width: 1.0,
                height: 0.38,
            },
        ),
    );
}

fn placed(spec: WidgetSpec, rect: ViewRect) -> PlacedWidget {
    PlacedWidget { spec, rect }
}

fn spec(id: &str, kind: WidgetKind, data: WidgetData, refresh_ms: Option<u64>) -> WidgetSpec {
    WidgetSpec {
        schema_version: 2,
        id: id.into(),
        kind,
        theme: None,
        refresh_ms,
        chrome: WidgetChrome::Auto,
        data,
    }
}

fn route_spec(dashboard: &Dashboard) -> WidgetSpec {
    spec(
        "presence-route",
        WidgetKind::RichCard {
            title: "Presence route".into(),
            format: RichCardFormat::Markdown,
            body: route_body(dashboard),
            language: None,
            citations: Vec::new(),
        },
        WidgetData {
            state: WidgetDataState::Ready,
            source: Some("snapshot:canvas/presence-routing".into()),
            observed_at: Some(dashboard.generated_at_ms.to_string()),
            window: Some("current".into()),
            detail: None,
            provenance: Provenance::Live,
        },
        Some(2_000),
    )
}

fn status_list_spec<T>(
    id: &str,
    title: &str,
    observed: &Observed<Vec<T>>,
    source: &str,
    unavailable_detail: &str,
    map: fn(&T) -> NodeSummaryItem,
    refresh_ms: u64,
) -> WidgetSpec {
    let nodes = observed
        .value()
        .map(|items| items.iter().map(map).collect::<Vec<_>>())
        .unwrap_or_default();
    let data = observed_data(observed, source, unavailable_detail);
    spec(
        id,
        WidgetKind::StatusList {
            title: title.into(),
            nodes,
        },
        data,
        Some(refresh_ms),
    )
}

fn event_log_spec(
    id: &str,
    title: &str,
    observed: &Observed<Vec<DashboardEvent>>,
    source: &str,
    unavailable_detail: &str,
) -> WidgetSpec {
    let entries = observed
        .value()
        .map(|events| events.iter().map(event_entry).collect::<Vec<_>>())
        .unwrap_or_default();
    let data = observed_data(observed, source, unavailable_detail);
    spec(
        id,
        WidgetKind::EventLog {
            title: title.into(),
            entries,
            query: None,
            paused: false,
            follow: true,
        },
        data,
        Some(5_000),
    )
}

fn event_log_from_logs(dashboard: &Dashboard) -> WidgetSpec {
    let entries = dashboard
        .content
        .logs
        .value()
        .map(|logs| logs.iter().map(log_entry).collect::<Vec<_>>())
        .unwrap_or_default();
    let data = observed_data(
        &dashboard.content.logs,
        "theseus:turns",
        "No resource log source observed; no transcript is invented.",
    );
    spec(
        "logs",
        WidgetKind::EventLog {
            title: "Logs".into(),
            entries,
            query: None,
            paused: false,
            follow: true,
        },
        data,
        Some(5_000),
    )
}

fn summary_spec(dashboard: &Dashboard, scope_title: &str) -> WidgetSpec {
    let agents = dashboard.agents.value().map_or(0, Vec::len);
    let resources = dashboard.resources.value().map_or(0, Vec::len);
    let body = format!(
        "Scope: {scope_title}\nAgents observed: {agents}\nResources observed: {resources}\n\n{}\n{} narrower detail row(s) remain available in a deeper scope.",
        dashboard.disclosure.summary, dashboard.disclosure.collapsed
    );
    spec(
        "scope-summary",
        WidgetKind::RichCard {
            title: "Scope summary".into(),
            format: RichCardFormat::Markdown,
            body,
            language: None,
            citations: Vec::new(),
        },
        WidgetData {
            state: WidgetDataState::Ready,
            source: Some("snapshot:canvas/hysteresis-scope".into()),
            observed_at: Some(dashboard.generated_at_ms.to_string()),
            window: Some("current".into()),
            detail: None,
            provenance: Provenance::Live,
        },
        Some(30_000),
    )
}

fn clip(text: String) -> Option<String> {
    const MAX: usize = 128;
    if text.len() <= MAX {
        return Some(text);
    }
    let mut end = 0;
    for (index, character) in text.char_indices() {
        if index + character.len_utf8() > MAX - 3 {
            break;
        }
        end = index + character.len_utf8();
    }
    Some(format!("{}…", &text[..end]))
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
        detail: clip(format!(
            "{} · {}{revision}{content}",
            resource.resource_kind, resource.id
        )),
    }
}

fn attention_items(item: &AttentionItem) -> NodeSummaryItem {
    NodeSummaryItem {
        label: item.title.clone(),
        state: level(item.level),
        detail: clip(format!(
            "{} · {} · {}",
            item.id,
            item.source,
            item.detail.clone().unwrap_or_default()
        )),
    }
}

fn kpi_items(kpi: &Kpi) -> NodeSummaryItem {
    let value = match (kpi.state, kpi.value) {
        (MetricState::Observed, Some(value)) => {
            format!("{value}{}", kpi.unit.as_deref().unwrap_or(""))
        }
        (MetricState::Stale, Some(value)) => {
            format!("{value}{} (stale)", kpi.unit.as_deref().unwrap_or(""))
        }
        (_, _) => "No observed value".into(),
    };
    NodeSummaryItem {
        label: kpi.label.clone(),
        state: match kpi.state {
            MetricState::Observed => StatusLevel::Good,
            MetricState::Stale => StatusLevel::Warning,
            MetricState::Unavailable => StatusLevel::Neutral,
        },
        detail: clip(format!("{value} · {}", kpi.source)),
    }
}

fn milestone_items(milestone: &Milestone) -> NodeSummaryItem {
    let state = match milestone.state {
        MilestoneState::Done => StatusLevel::Good,
        MilestoneState::Active => StatusLevel::Neutral,
        MilestoneState::Blocked => StatusLevel::Warning,
        MilestoneState::Pending | MilestoneState::Unknown => StatusLevel::Neutral,
    };
    NodeSummaryItem {
        label: milestone.title.clone(),
        state,
        detail: clip(format!(
            "{} · {:?}{}",
            milestone.id,
            milestone.state,
            milestone
                .detail
                .as_deref()
                .map(|detail| format!(" · {detail}"))
                .unwrap_or_default()
        )),
    }
}

fn dependency_items(dependency: &Dependency) -> NodeSummaryItem {
    let state = match dependency.state {
        canvas_core::hysteresis::DependencyState::Satisfied => StatusLevel::Good,
        canvas_core::hysteresis::DependencyState::Blocked => StatusLevel::Warning,
        canvas_core::hysteresis::DependencyState::Pending
        | canvas_core::hysteresis::DependencyState::Unknown => StatusLevel::Neutral,
    };
    NodeSummaryItem {
        label: dependency.title.clone(),
        state,
        detail: clip(format!(
            "{} · {} · {:?}{}",
            dependency.kind,
            dependency.id,
            dependency.state,
            dependency
                .detail
                .as_deref()
                .map(|detail| format!(" · {detail}"))
                .unwrap_or_default()
        )),
    }
}

fn diff_items(diff: &DiffRef) -> NodeSummaryItem {
    let revision = diff
        .revision
        .map(|revision| format!(" · rev {revision}"))
        .unwrap_or_default();
    let content = diff
        .content_id
        .as_deref()
        .map(|content_id| format!(" · {content_id}"))
        .unwrap_or_default();
    NodeSummaryItem {
        label: diff.title.clone(),
        state: StatusLevel::Neutral,
        detail: clip(format!(
            "{}{}{}{}",
            diff.id,
            revision,
            content,
            diff.summary
                .as_deref()
                .map(|summary| format!(" · {summary}"))
                .unwrap_or_default()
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
        detail: clip(format!("{}{revision}{author}", note.id)),
    }
}

fn event_entry(event: &DashboardEvent) -> EventEntry {
    EventEntry {
        timestamp: event.at_ms.to_string(),
        message: event.message.clone(),
        level: level(event.level),
    }
}

fn log_entry(log: &LogEntry) -> EventEntry {
    EventEntry {
        timestamp: log.at_ms.to_string(),
        message: log.message.clone(),
        level: level(log.level),
    }
}

fn level(level: EventLevel) -> StatusLevel {
    match level {
        EventLevel::Neutral => StatusLevel::Neutral,
        EventLevel::Good => StatusLevel::Good,
        EventLevel::Warning => StatusLevel::Warning,
        EventLevel::Critical => StatusLevel::Critical,
    }
}

fn observed_data<T>(observed: &Observed<T>, source: &str, unavailable_detail: &str) -> WidgetData {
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
            observed_at: None,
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
        Agent, AgentRegistry, AgentRole, AttentionItem, Availability, Channel, Dashboard,
        Dependency, DependencyState, DiffRef, Disclosure, EventLevel, Kpi, LogEntry,
        MIN_PRESENCE_CONFIDENCE, MetricState, Milestone, MilestoneState, Observed,
        PresenceObservation, Scope, ScopeContent, route,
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
            &canvas_core::hysteresis::RoutingRequest {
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

    fn observed_content() -> ScopeContent {
        ScopeContent {
            exceptions: Observed::observed(
                "records:exceptions",
                1_000,
                vec![AttentionItem {
                    id: "exception-1".into(),
                    title: "Publish denied".into(),
                    detail: Some("soil:unibus not granted".into()),
                    level: EventLevel::Critical,
                    source: "theseus".into(),
                    observed_at_ms: 1_000,
                }],
            ),
            outcomes: Observed::observed(
                "records:outcomes",
                1_000,
                vec![AttentionItem {
                    id: "outcome-1".into(),
                    title: "Accepted 12 tasks".into(),
                    detail: None,
                    level: EventLevel::Good,
                    source: "theseus".into(),
                    observed_at_ms: 1_000,
                }],
            ),
            kpis: Observed::observed(
                "records:kpis",
                1_000,
                vec![Kpi {
                    label: "Active workers".into(),
                    value: Some(3.0),
                    unit: Some(" workers".into()),
                    state: MetricState::Observed,
                    source: "theseus".into(),
                    observed_at_ms: 1_000,
                    detail: None,
                }],
            ),
            milestones: Observed::observed(
                "records:milestones",
                1_000,
                vec![Milestone {
                    id: "m1".into(),
                    title: "Ship dashboard".into(),
                    state: MilestoneState::Active,
                    at_ms: Some(1_000),
                    detail: None,
                }],
            ),
            dependencies: Observed::observed(
                "records:dependencies",
                1_000,
                vec![Dependency {
                    id: "d1".into(),
                    title: "Runtime seam".into(),
                    kind: "task".into(),
                    state: DependencyState::Blocked,
                    detail: Some("waiting on WIT".into()),
                }],
            ),
            logs: Observed::observed(
                "theseus:turns",
                1_000,
                vec![LogEntry {
                    id: "l1".into(),
                    at_ms: 1_000,
                    level: EventLevel::Neutral,
                    message: "read harness/src/session.soil".into(),
                }],
            ),
            diffs: Observed::observed(
                "vfs:evidence",
                1_000,
                vec![DiffRef {
                    id: "sha256:abc".into(),
                    title: "diff".into(),
                    revision: Some(2),
                    content_id: Some("blake3:abc".into()),
                    summary: Some("+84 -0".into()),
                }],
            ),
            notes: Observed::observed(
                "records:notes",
                1_000,
                vec![NoteRef {
                    id: "n1".into(),
                    title: "Review note".into(),
                    revision: Some("r1".into()),
                    author: Some("avery".into()),
                }],
            ),
        }
    }

    #[test]
    fn an_unobserved_dashboard_is_explicitly_empty_not_fake() {
        let registry = AgentRegistry::default();
        let document = view(&dashboard(&registry)).unwrap();
        assert_eq!(document.id, PROJECT_ID);
        for id in ["milestones", "dependencies", "resources", "scope-summary"] {
            let widget = document.widgets.get(id).unwrap();
            if id != "scope-summary" {
                assert_eq!(widget.spec.data.state, WidgetDataState::NoData, "{id}");
            }
        }
        let route = document.widgets.get("presence-route").unwrap();
        assert!(matches!(route.spec.kind, WidgetKind::RichCard { .. }));
    }

    #[test]
    fn each_scope_has_only_its_right_sized_sections() {
        let registry = AgentRegistry::new(vec![
            agent("director", AgentRole::Project, &["chat", "voice"]),
            agent("desktop", AgentRole::Desktop, &["chat"]),
        ]);
        let base = dashboard(&registry);
        let disclosure = Disclosure {
            summary: "Project logs and resource diffs are hidden here".into(),
            collapsed: 9,
        };

        let mission = view(&base.clone().with_attention(
            AttentionScope::MissionControl,
            observed_content(),
            disclosure.clone(),
        ))
        .unwrap();
        assert_eq!(mission.id, MISSION_CONTROL_ID);
        assert!(mission.widgets.contains_key("exceptions"));
        assert!(mission.widgets.contains_key("decisions"));
        assert!(!mission.widgets.contains_key("logs"));

        let desktop = view(&base.clone().with_attention(
            AttentionScope::Desktop,
            observed_content(),
            disclosure.clone(),
        ))
        .unwrap();
        assert_eq!(desktop.id, DESKTOP_ID);
        assert!(desktop.widgets.contains_key("outcomes"));
        assert!(desktop.widgets.contains_key("kpis"));
        assert!(!desktop.widgets.contains_key("logs"));

        let project = view(&base.clone().with_attention(
            AttentionScope::Project,
            observed_content(),
            disclosure.clone(),
        ))
        .unwrap();
        assert_eq!(project.id, PROJECT_ID);
        assert!(project.widgets.contains_key("milestones"));
        assert!(project.widgets.contains_key("dependencies"));
        assert!(!project.widgets.contains_key("logs"));

        let resource = view(&base.with_attention(
            AttentionScope::Resource,
            observed_content(),
            Disclosure::default(),
        ))
        .unwrap();
        assert_eq!(resource.id, RESOURCE_ID);
        assert!(resource.widgets.contains_key("logs"));
        assert!(resource.widgets.contains_key("diffs"));
        assert!(resource.widgets.contains_key("notes"));
        assert!(!resource.widgets.contains_key("exceptions"));
    }

    #[test]
    fn kpi_without_a_value_is_not_rendered_as_zero() {
        let registry = AgentRegistry::new(vec![agent("director", AgentRole::Project, &["chat"])]);
        let mut content = observed_content();
        content.kpis = Observed::observed(
            "records:kpis",
            1_000,
            vec![Kpi {
                label: "Spend".into(),
                value: None,
                unit: Some("USD".into()),
                state: MetricState::Unavailable,
                source: "billing".into(),
                observed_at_ms: 1_000,
                detail: Some("not connected".into()),
            }],
        );
        let document = view(&dashboard(&registry).with_attention(
            AttentionScope::Desktop,
            content,
            Disclosure::default(),
        ))
        .unwrap();
        match &document.widgets.get("kpis").unwrap().spec.kind {
            WidgetKind::StatusList { nodes, .. } => {
                assert_eq!(
                    nodes[0].detail.as_deref(),
                    Some("No observed value · billing")
                );
                assert!(!nodes[0].detail.as_deref().unwrap().contains("0 USD"));
            }
            other => panic!("expected status list, got {other:?}"),
        }
    }
}
