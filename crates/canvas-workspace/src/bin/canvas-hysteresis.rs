//! Render a Hysteresis dashboard context into a Canvas shared view document.
//!
//! The input is canonical data an owner adapter already observed. This binary
//! does not fetch, infer, or fabricate values: an omitted array becomes an
//! explicit `Unavailable`, not an empty observed list.

use canvas_core::hysteresis::{
    Agent, AgentRegistry, AttentionScope, Channel, Dashboard, DashboardEvent, Disclosure,
    ExplicitTarget, Observed, PresenceObservation, ResourceRef, Scope, ScopeContent,
};
use canvas_workspace::dashboard;
use serde::Deserialize;
use std::io::{Read, Write};

#[derive(Debug, Deserialize)]
struct Input {
    scope: Scope,
    #[serde(default)]
    now_ms: Option<u64>,
    channel: Channel,
    #[serde(default)]
    explicit: Option<ExplicitTarget>,
    #[serde(default)]
    presence: Option<PresenceObservation>,
    /// `null`/absent means "not observed". `[]` means an owner observed zero
    /// resources, which is a different and equally truthful answer.
    #[serde(default)]
    resources: Option<Vec<ResourceRef>>,
    #[serde(default)]
    resources_source: Option<String>,
    #[serde(default)]
    resources_observed_at_ms: Option<u64>,
    #[serde(default)]
    attention_scope: Option<AttentionScope>,
    #[serde(default)]
    content: ScopeContent,
    #[serde(default)]
    disclosure: Disclosure,
    #[serde(default)]
    activity: Option<Vec<DashboardEvent>>,
    #[serde(default)]
    activity_source: Option<String>,
    #[serde(default)]
    activity_observed_at_ms: Option<u64>,
    #[serde(default)]
    agents: Vec<Agent>,
}

fn observed<T>(
    value: Option<T>,
    source: Option<String>,
    observed_at_ms: Option<u64>,
    now_ms: u64,
    unavailable: &str,
) -> Observed<T> {
    match (value, source) {
        (Some(value), Some(source)) => {
            Observed::observed(source, observed_at_ms.unwrap_or(now_ms), value)
        }
        (Some(_), None) => Observed::unavailable(format!(
            "{unavailable} (owner supplied a value without a source)"
        )),
        (None, _) => Observed::unavailable(unavailable),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut raw = String::new();
    std::io::stdin().read_to_string(&mut raw)?;
    let input: Input = serde_json::from_str(&raw)?;
    let now_ms = input.now_ms.unwrap_or_else(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_millis() as u64)
            .unwrap_or(0)
    });
    let attention_scope = input.attention_scope.unwrap_or_else(|| {
        if input.scope.resource_id.is_some() {
            AttentionScope::Resource
        } else if input.scope.project_id.is_some() {
            AttentionScope::Project
        } else {
            AttentionScope::Desktop
        }
    });
    let registry = AgentRegistry::new(input.agents);
    let outcome = canvas_core::hysteresis::route(
        &registry,
        &canvas_core::hysteresis::RoutingRequest {
            scope: input.scope.clone(),
            channel: input.channel,
            explicit: input.explicit,
            presence: input.presence,
            now_ms,
        },
    );

    let dashboard = Dashboard::new(
        input.scope,
        now_ms,
        observed(
            input.resources,
            input.resources_source,
            input.resources_observed_at_ms,
            now_ms,
            "No canonical resource context observed",
        ),
        &registry,
        outcome,
        observed(
            input.activity,
            input.activity_source,
            input.activity_observed_at_ms,
            now_ms,
            "No activity source observed",
        ),
    )?;
    let dashboard = dashboard.with_attention(attention_scope, input.content, input.disclosure);
    let document = dashboard::view(&dashboard)?;
    let output = serde_json::to_string_pretty(&document)?;
    std::io::stdout().lock().write_all(output.as_bytes())?;
    Ok(())
}
