//! Clean data-in contract for a Mu/Wry surface.
//!
//! The surface host (desktop Canvas or the FireTV shell) owns transport,
//! credentials, placement and ACLs. A Mu page owns presentation only and
//! receives typed, versioned revisions over the host IPC bridge. The widget
//! payloads deliberately reuse the existing `soil.mu.*` / Canvas widget
//! contracts instead of introducing another dashboard schema.

use canvas_widgets::WidgetSpec;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub const ENVELOPE_SCHEMA: &str = "canvas.mu_surface@1";
pub const INTENT_SCHEMA: &str = "canvas.mu_surface.intent@1";
pub const CONTRACT_VERSION: u32 = 1;
const MAX_WIDGETS: usize = 256;
const MAX_VALUE_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MuDelivery {
    Snapshot,
    Delta,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MuFreshnessState {
    Live,
    Stale,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MuFreshness {
    pub state: MuFreshnessState,
    #[serde(default)]
    pub observed_at: Option<String>,
    #[serde(default)]
    pub read_at: Option<String>,
    #[serde(default)]
    pub stale: bool,
    #[serde(default)]
    pub reason: Option<String>,
}

impl MuFreshness {
    pub fn live(read_at: impl Into<String>) -> Self {
        Self {
            state: MuFreshnessState::Live,
            observed_at: None,
            read_at: Some(read_at.into()),
            stale: false,
            reason: None,
        }
    }

    pub fn stale_from(last: &Self, reason: impl Into<String>) -> Self {
        Self {
            state: MuFreshnessState::Stale,
            observed_at: last.observed_at.clone(),
            read_at: last.read_at.clone(),
            stale: true,
            reason: Some(reason.into()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MuWidget {
    pub id: String,
    pub key: String,
    pub contract: String,
    pub spec: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MuSurfaceEnvelope {
    pub schema: String,
    pub contract_version: u32,
    pub delivery: MuDelivery,
    #[serde(default)]
    pub base_revision: Option<u64>,
    pub project_id: String,
    pub page_id: String,
    pub page_key: String,
    pub revision: u64,
    pub source: String,
    pub freshness: MuFreshness,
    #[serde(default)]
    pub widgets: Vec<MuWidget>,
    #[serde(default)]
    pub removed: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MuIntentAction {
    Navigate,
    Focus,
    Action,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MuSurfaceIntent {
    pub schema: String,
    pub contract_version: u32,
    pub project_id: String,
    pub page_id: String,
    pub page_key: String,
    pub action: MuIntentAction,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub params: BTreeMap<String, String>,
    #[serde(default)]
    pub request_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApplyOutcome {
    Applied,
    Duplicate,
    IgnoredOlder,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MuSurfaceState {
    project_id: String,
    page_id: String,
    page_key: String,
    revision: Option<u64>,
    source: String,
    freshness: MuFreshness,
    widgets: BTreeMap<String, MuWidget>,
    desynced: bool,
}

impl MuSurfaceState {
    pub fn new(project_id: &str, page_id: &str, page_key: &str) -> Result<Self, String> {
        let state = Self {
            project_id: project_id.to_owned(),
            page_id: page_id.to_owned(),
            page_key: page_key.to_owned(),
            revision: None,
            source: String::new(),
            freshness: MuFreshness {
                state: MuFreshnessState::Unavailable,
                observed_at: None,
                read_at: None,
                stale: true,
                reason: Some("no revision received".into()),
            },
            widgets: BTreeMap::new(),
            desynced: true,
        };
        state.validate_identity()?;
        Ok(state)
    }

    fn validate_identity(&self) -> Result<(), String> {
        bounded_token(&self.project_id, "project_id")?;
        bounded_token(&self.page_id, "page_id")?;
        bounded_token(&self.page_key, "page_key")?;
        Ok(())
    }

    pub fn revision(&self) -> Option<u64> {
        self.revision
    }

    pub fn freshness(&self) -> &MuFreshness {
        &self.freshness
    }

    pub fn widgets(&self) -> &BTreeMap<String, MuWidget> {
        &self.widgets
    }

    pub fn desynced(&self) -> bool {
        self.desynced
    }

    /// Full snapshot of the retained last-good state, for a freshly loaded
    /// page or a resync after a lost delta. `None` before any revision.
    pub fn snapshot_envelope(&self) -> Option<MuSurfaceEnvelope> {
        let revision = self.revision?;
        Some(MuSurfaceEnvelope {
            schema: ENVELOPE_SCHEMA.into(),
            contract_version: CONTRACT_VERSION,
            delivery: MuDelivery::Snapshot,
            base_revision: None,
            project_id: self.project_id.clone(),
            page_id: self.page_id.clone(),
            page_key: self.page_key.clone(),
            revision,
            source: self.source.clone(),
            freshness: self.freshness.clone(),
            widgets: self.widgets.values().cloned().collect(),
            removed: Vec::new(),
        })
    }

    pub fn apply(&mut self, envelope: MuSurfaceEnvelope) -> Result<ApplyOutcome, String> {
        validate_envelope(&envelope)?;
        if envelope.project_id != self.project_id
            || envelope.page_id != self.page_id
            || envelope.page_key != self.page_key
        {
            return Err("Mu surface envelope identity does not match this page".into());
        }
        if let Some(current) = self.revision {
            if envelope.revision == current {
                return Ok(ApplyOutcome::Duplicate);
            }
            if envelope.revision < current {
                return Ok(ApplyOutcome::IgnoredOlder);
            }
        }
        match envelope.delivery {
            MuDelivery::Snapshot => {
                let mut next = BTreeMap::new();
                for widget in envelope.widgets {
                    if next.insert(widget.id.clone(), widget).is_some() {
                        return Err("Duplicate widget identity in Mu snapshot".into());
                    }
                }
                if next.len() > MAX_WIDGETS {
                    return Err("Mu snapshot exceeds widget bound".into());
                }
                self.widgets = next;
            }
            MuDelivery::Delta => {
                if self.desynced || self.revision.is_none() {
                    return Err("Mu delta requires a resync snapshot first".into());
                }
                if envelope.base_revision != self.revision {
                    return Err("Mu delta base_revision does not match current revision".into());
                }
                for id in &envelope.removed {
                    self.widgets.remove(id);
                }
                for widget in envelope.widgets {
                    self.widgets.insert(widget.id.clone(), widget);
                }
                if self.widgets.len() > MAX_WIDGETS {
                    return Err("Mu delta exceeds widget bound".into());
                }
            }
        }
        self.revision = Some(envelope.revision);
        self.source = envelope.source;
        self.freshness = envelope.freshness;
        self.desynced = false;
        Ok(ApplyOutcome::Applied)
    }

    /// Mark the last-good frame stale without discarding it, and force the
    /// next update to be a full resync instead of a lost delta.
    pub fn transport_dropped(&mut self, reason: &str) {
        self.freshness = MuFreshness::stale_from(&self.freshness, reason);
        self.desynced = true;
    }

    /// Validate a page-originated intent against this surface's identity and
    /// the host's current ACL/action allowlist.
    pub fn authorize_intent(
        &self,
        intent: &MuSurfaceIntent,
        allowed_actions: &BTreeSet<String>,
    ) -> Result<(), String> {
        validate_intent(intent)?;
        if intent.project_id != self.project_id
            || intent.page_id != self.page_id
            || intent.page_key != self.page_key
        {
            return Err("Mu intent identity does not match this surface".into());
        }
        match intent.action {
            MuIntentAction::Navigate => {
                let target = intent
                    .target
                    .as_deref()
                    .ok_or("Navigate intent needs a target")?;
                bounded_token(target, "navigate target")?;
            }
            MuIntentAction::Focus => {
                let target = intent
                    .target
                    .as_deref()
                    .ok_or("Focus intent needs a target")?;
                if !self.widgets.contains_key(target) {
                    return Err("Focus intent names a widget not on this page".into());
                }
            }
            MuIntentAction::Action => {
                let target = intent
                    .target
                    .as_deref()
                    .ok_or("Action intent needs a target")?;
                if !allowed_actions.contains(target) {
                    return Err("Action is not allowed by this surface ACL".into());
                }
            }
        }
        Ok(())
    }
}

pub fn validate_envelope(envelope: &MuSurfaceEnvelope) -> Result<(), String> {
    if envelope.schema != ENVELOPE_SCHEMA || envelope.contract_version != CONTRACT_VERSION {
        return Err("Unsupported Mu surface envelope schema/version".into());
    }
    bounded_token(&envelope.project_id, "project_id")?;
    bounded_token(&envelope.page_id, "page_id")?;
    bounded_token(&envelope.page_key, "page_key")?;
    bounded_token(&envelope.source, "source")?;
    if envelope.revision == 0 {
        return Err("Mu surface revision must be positive".into());
    }
    if envelope.widgets.len() > MAX_WIDGETS || envelope.removed.len() > MAX_WIDGETS {
        return Err("Mu surface envelope exceeds widget bound".into());
    }
    validate_freshness(&envelope.freshness)?;
    for widget in &envelope.widgets {
        validate_widget(widget)?;
    }
    for id in &envelope.removed {
        bounded_token(id, "removed widget id")?;
    }
    Ok(())
}

pub fn validate_freshness(freshness: &MuFreshness) -> Result<(), String> {
    match freshness.state {
        MuFreshnessState::Live => {
            if freshness.stale {
                return Err("Live freshness cannot be marked stale".into());
            }
        }
        MuFreshnessState::Stale | MuFreshnessState::Unavailable => {
            if !freshness.stale {
                return Err("Stale/unavailable freshness must be labelled stale".into());
            }
        }
    }
    for value in [
        &freshness.observed_at,
        &freshness.read_at,
        &freshness.reason,
    ]
    .into_iter()
    .flatten()
    {
        bounded_text(value, 512, "freshness field")?;
    }
    Ok(())
}

pub fn validate_widget(widget: &MuWidget) -> Result<(), String> {
    bounded_token(&widget.id, "widget id")?;
    bounded_token(&widget.key, "widget key")?;
    bounded_token(&widget.contract, "widget contract")?;
    let object = widget
        .spec
        .as_object()
        .ok_or("Mu widget spec must be an object")?;
    let encoded = serde_json::to_vec(&widget.spec).map_err(|e| e.to_string())?;
    if encoded.len() > MAX_VALUE_BYTES {
        return Err("Mu widget spec exceeds size bound".into());
    }
    match widget.contract.as_str() {
        "soil.mu.plot.v1" => {
            if object.get("schema").and_then(Value::as_str) != Some("soil.mu.plot.v1") {
                return Err("soil.mu.plot.v1 widget spec schema mismatch".into());
            }
            let kind = object
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if !matches!(kind, "bars" | "line" | "scatter" | "function") {
                return Err("Unsupported soil.mu.plot.v1 kind".into());
            }
        }
        "soil.mu.status_list.v1" => {
            if object.get("schema").and_then(Value::as_str) != Some("soil.mu.status_list.v1") {
                return Err("soil.mu.status_list.v1 widget spec schema mismatch".into());
            }
            if !object.get("nodes").is_some_and(Value::is_array) {
                return Err("soil.mu.status_list.v1 widget spec needs nodes".into());
            }
        }
        "canvas.widget.v2" => {
            WidgetSpec::from_json(&encoded).map_err(|error| error.to_string())?;
        }
        _ => return Err("Unsupported Mu widget contract".into()),
    }
    Ok(())
}

/// Actions accepted in a surface ACL must be bounded identifiers; arbitrary
/// prose or URLs never enter the action allowlist.
pub fn validate_allowed_action(value: &str) -> Result<(), String> {
    bounded_token(value, "allowed action")
}

pub fn validate_intent(intent: &MuSurfaceIntent) -> Result<(), String> {
    if intent.schema != INTENT_SCHEMA || intent.contract_version != CONTRACT_VERSION {
        return Err("Unsupported Mu intent schema/version".into());
    }
    bounded_token(&intent.project_id, "project_id")?;
    bounded_token(&intent.page_id, "page_id")?;
    bounded_token(&intent.page_key, "page_key")?;
    if let Some(target) = &intent.target {
        bounded_token(target, "intent target")?;
    }
    if intent.params.len() > 16 {
        return Err("Mu intent has too many params".into());
    }
    for (key, value) in &intent.params {
        bounded_token(key, "intent param key")?;
        bounded_text(value, 1024, "intent param value")?;
    }
    if let Some(id) = &intent.request_id {
        bounded_token(id, "request_id")?;
    }
    Ok(())
}

fn bounded_token(value: &str, field: &str) -> Result<(), String> {
    if value.is_empty()
        || value.len() > 256
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/' | b':'))
    {
        return Err(format!("Invalid Mu {field}"));
    }
    Ok(())
}

fn bounded_text(value: &str, limit: usize, field: &str) -> Result<(), String> {
    if value.len() > limit || value.chars().any(char::is_control) {
        return Err(format!("Invalid Mu {field}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn widget(id: &str, value: u64) -> MuWidget {
        MuWidget {
            id: id.into(),
            key: format!("fpl/mycelium/project/overview/{id}"),
            contract: "soil.mu.status_list.v1".into(),
            spec: json!({
                "schema": "soil.mu.status_list.v1",
                "kind": "status_list",
                "title": "test",
                "nodes": [{"label": "count", "state": "good", "detail": value.to_string()}]
            }),
        }
    }

    fn snapshot(revision: u64) -> MuSurfaceEnvelope {
        MuSurfaceEnvelope {
            schema: ENVELOPE_SCHEMA.into(),
            contract_version: CONTRACT_VERSION,
            delivery: MuDelivery::Snapshot,
            base_revision: None,
            project_id: "mycelium".into(),
            page_id: "overview".into(),
            page_key: "fpl/mycelium/project/overview".into(),
            revision,
            source: "hysteresis.myc".into(),
            freshness: MuFreshness::live("2026-12-18T20:00:00Z"),
            widgets: vec![widget("project-summary", revision)],
            removed: Vec::new(),
        }
    }

    #[test]
    fn snapshot_delta_dedupe_resync_and_stale_last_good() {
        let mut state =
            MuSurfaceState::new("mycelium", "overview", "fpl/mycelium/project/overview").unwrap();
        assert!(state.apply(snapshot(2)).is_ok());
        assert_eq!(state.apply(snapshot(2)).unwrap(), ApplyOutcome::Duplicate);
        assert_eq!(
            state.apply(snapshot(1)).unwrap(),
            ApplyOutcome::IgnoredOlder
        );
        let delta = MuSurfaceEnvelope {
            delivery: MuDelivery::Delta,
            base_revision: Some(2),
            revision: 3,
            widgets: vec![widget("project-summary", 3)],
            ..snapshot(3)
        };
        assert_eq!(state.apply(delta).unwrap(), ApplyOutcome::Applied);
        state.transport_dropped("frontdoor disconnected");
        assert!(state.freshness().stale);
        assert_eq!(state.freshness().state, MuFreshnessState::Stale);
        assert_eq!(state.widgets().len(), 1);
        let lost_delta = MuSurfaceEnvelope {
            delivery: MuDelivery::Delta,
            base_revision: Some(3),
            revision: 4,
            ..snapshot(4)
        };
        assert!(state.apply(lost_delta).is_err());
        assert!(state.apply(snapshot(5)).is_ok());
        assert!(!state.desynced());
    }

    #[test]
    fn intents_are_bounded_and_checked_against_surface_acl() {
        let mut state =
            MuSurfaceState::new("mycelium", "overview", "fpl/mycelium/project/overview").unwrap();
        state.apply(snapshot(1)).unwrap();
        let mut allowed = BTreeSet::new();
        allowed.insert("open-project".to_string());
        let base = MuSurfaceIntent {
            schema: INTENT_SCHEMA.into(),
            contract_version: CONTRACT_VERSION,
            project_id: "mycelium".into(),
            page_id: "overview".into(),
            page_key: "fpl/mycelium/project/overview".into(),
            action: MuIntentAction::Action,
            target: Some("open-project".into()),
            params: BTreeMap::new(),
            request_id: Some("req-1".into()),
        };
        assert!(state.authorize_intent(&base, &allowed).is_ok());
        let denied = MuSurfaceIntent {
            target: Some("rm-rf".into()),
            ..base.clone()
        };
        assert!(state.authorize_intent(&denied, &allowed).is_err());
        let focus = MuSurfaceIntent {
            action: MuIntentAction::Focus,
            target: Some("project-summary".into()),
            ..base.clone()
        };
        assert!(state.authorize_intent(&focus, &allowed).is_ok());
        let missing = MuSurfaceIntent {
            action: MuIntentAction::Focus,
            target: Some("nope".into()),
            ..base.clone()
        };
        assert!(state.authorize_intent(&missing, &allowed).is_err());
        let wrong_page = MuSurfaceIntent {
            page_id: "resources".into(),
            ..base
        };
        assert!(state.authorize_intent(&wrong_page, &allowed).is_err());
    }

    #[test]
    fn live_and_stale_flags_cannot_lie() {
        let mut env = snapshot(1);
        env.freshness.stale = true;
        assert!(validate_envelope(&env).is_err());
        env.freshness.state = MuFreshnessState::Stale;
        assert!(validate_envelope(&env).is_ok());
        env.freshness.stale = false;
        assert!(validate_envelope(&env).is_err());
    }
}
