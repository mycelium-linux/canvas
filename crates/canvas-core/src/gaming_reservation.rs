//! Gaming reservation UX projection over the canonical Mycelium Pulse/lease APIs.
//!
//! This module never owns a scheduler, lease, or mutation path. It reads the
//! bounded output of:
//!
//! - `mycelium reservation status --json` (`$MYCELIUM_HOME/reservation.json`)
//! - `mycelium pulse runs system.reservation-reconcile --limit 1 --json`
//!
//! and turns it into truthful Canvas presentation state plus an explicitly
//! confirmed reconcile action. Rendering never mutates reservation state.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub const SCHEMA: &str = "mycelium.reservation/1";
pub const CONTRACT: &str = "canvas.gaming.reservation.v1";
pub const PULSE_ID: &str = "system.reservation-reconcile";
/// A reservation within this window is shown as expiring soon.
pub const EXPIRING_SOON_MS: u64 = 5 * 60 * 1000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UxError {
    Malformed(&'static str),
    UnsupportedSchema(String),
    ConfirmationRequired,
}

impl std::fmt::Display for UxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Malformed(field) => write!(f, "malformed reservation payload: {field}"),
            Self::UnsupportedSchema(schema) => {
                write!(f, "unsupported reservation schema {schema:?}")
            }
            Self::ConfirmationRequired => {
                write!(f, "reconcile requires explicit operator confirmation")
            }
        }
    }
}

impl std::error::Error for UxError {}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grant {
    pub workload: String,
    pub owner: String,
    pub priority: String,
    pub node: String,
    pub epoch: u64,
    pub granted_at: u64,
    pub expires_at: u64,
    pub provider: Option<String>,
    pub migratable: bool,
    pub state: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeReservation {
    pub node: String,
    pub owner: String,
    pub priority: String,
    pub reason: String,
    pub granted_at: u64,
    pub expires_at: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReservationStatus {
    pub updated_at_ms: u64,
    pub grants: Vec<Grant>,
    pub node_reservations: Vec<NodeReservation>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PulseRun {
    pub pulse_id: String,
    pub fired_at_ms: u64,
    pub finished_at_ms: u64,
    pub outcome: String,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub timestamp: String,
    pub message: String,
    pub level: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GamingReservationUx {
    pub state: String,
    pub title: String,
    pub detail: String,
    pub entries: Vec<Entry>,
    pub source: String,
    pub updated_at_ms: u64,
    pub evaluated_at_ms: u64,
    #[serde(default)]
    pub schema: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReservationAction {
    /// Read-only status. Always safe.
    Refresh,
    /// Run the existing Pulse reconciliation step. Requires explicit operator
    /// confirmation and never runs from presentation code.
    Reconcile,
}

impl ReservationAction {
    /// Canonical argv for the host bridge. No shell is ever involved.
    pub fn argv(self) -> &'static [&'static str] {
        match self {
            Self::Refresh => &["mycelium", "reservation", "status", "--json"],
            Self::Reconcile => &["mycelium", "reservation", "reconcile", "--write", "--json"],
        }
    }
}

/// Validate an action intent before handing it to a host process. Read-only
/// refresh needs no confirmation; reconcile always does.
pub fn confirmed_action(
    action: ReservationAction,
    confirmed: bool,
) -> Result<&'static [&'static str], UxError> {
    match action {
        ReservationAction::Refresh => Ok(action.argv()),
        ReservationAction::Reconcile if confirmed => Ok(action.argv()),
        ReservationAction::Reconcile => Err(UxError::ConfirmationRequired),
    }
}

/// Canonical read-only command for the latest Pulse reconciliation run.
pub fn pulse_runs_argv() -> &'static [&'static str] {
    &[
        "mycelium", "pulse", "runs", PULSE_ID, "--limit", "1", "--json",
    ]
}

fn object<'a>(value: &'a Value, key: &str) -> Result<&'a serde_json::Map<String, Value>, UxError> {
    value
        .get(key)
        .and_then(Value::as_object)
        .ok_or(UxError::Malformed(match key {
            "ledger" => "ledger",
            _ => "object",
        }))
}

fn string_field(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .filter(|text| !text.is_empty())
}

fn u64_field(value: &Value, key: &str) -> u64 {
    value.get(key).and_then(Value::as_u64).unwrap_or(0)
}

fn bool_field(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// Parse the canonical `mycelium reservation status --json` document. A foreign
/// schema fails closed rather than guessing at reservation state.
pub fn parse_status(raw: &str) -> Result<ReservationStatus, UxError> {
    let value: Value = serde_json::from_str(raw).map_err(|_| UxError::Malformed("status json"))?;
    let schema = value
        .get("schema")
        .and_then(Value::as_str)
        .ok_or(UxError::Malformed("schema"))?;
    if schema != SCHEMA {
        return Err(UxError::UnsupportedSchema(schema.to_owned()));
    }
    let ledger = object(&value, "ledger")?;

    let mut grants = Vec::new();
    if let Some(map) = ledger.get("grants").and_then(Value::as_object) {
        for (key, grant) in map {
            let workload = string_field(grant, "workload").unwrap_or_else(|| key.clone());
            let node = string_field(grant, "node").ok_or(UxError::Malformed("grant.node"))?;
            grants.push(Grant {
                workload,
                owner: string_field(grant, "owner").unwrap_or_default(),
                priority: string_field(grant, "priority").unwrap_or_else(|| "unknown".into()),
                node,
                epoch: u64_field(grant, "epoch"),
                granted_at: u64_field(grant, "granted_at"),
                expires_at: u64_field(grant, "expires_at"),
                provider: string_field(grant, "provider"),
                migratable: bool_field(grant, "migratable"),
                state: string_field(grant, "state").unwrap_or_else(|| "unknown".into()),
            });
        }
    }
    grants.sort_by(|a, b| a.workload.cmp(&b.workload));

    let mut node_reservations = Vec::new();
    if let Some(map) = ledger.get("nodes").and_then(Value::as_object) {
        for (key, reservation) in map {
            let node =
                string_field(reservation, "node").ok_or(UxError::Malformed("reservation.node"))?;
            let _ = key;
            node_reservations.push(NodeReservation {
                node,
                owner: string_field(reservation, "owner").unwrap_or_default(),
                priority: string_field(reservation, "priority").unwrap_or_else(|| "unknown".into()),
                reason: string_field(reservation, "reason").unwrap_or_default(),
                granted_at: u64_field(reservation, "granted_at"),
                expires_at: u64_field(reservation, "expires_at"),
            });
        }
    }
    node_reservations.sort_by(|a, b| a.node.cmp(&b.node));

    Ok(ReservationStatus {
        updated_at_ms: u64_field(&value, "updated_at_ms"),
        grants,
        node_reservations,
    })
}

/// Parse `mycelium pulse runs system.reservation-reconcile --limit 1 --json`.
/// Returns the newest run when several are present.
pub fn parse_pulse_runs(raw: &str) -> Result<Option<PulseRun>, UxError> {
    let value: Value =
        serde_json::from_str(raw).map_err(|_| UxError::Malformed("pulse runs json"))?;
    let runs = value
        .as_array()
        .ok_or(UxError::Malformed("pulse runs array"))?;
    let newest = runs
        .iter()
        .filter(|run| run.is_object())
        .max_by_key(|run| u64_field(run, "fired_at_ms"));
    Ok(newest.map(|run| PulseRun {
        pulse_id: string_field(run, "pulse_id").unwrap_or_else(|| PULSE_ID.into()),
        fired_at_ms: u64_field(run, "fired_at_ms"),
        finished_at_ms: u64_field(run, "finished_at_ms"),
        outcome: string_field(run, "outcome").unwrap_or_else(|| "unknown".into()),
        detail: string_field(run, "detail").unwrap_or_default(),
    }))
}

fn duration_label(remaining_ms: Option<u64>) -> String {
    match remaining_ms {
        None => "no expiry".into(),
        Some(0) => "expired".into(),
        Some(ms) => {
            let seconds = ms / 1000;
            if seconds < 60 {
                format!("{seconds}s left")
            } else if seconds < 3600 {
                format!("{}m left", seconds / 60)
            } else {
                format!("{}h {}m left", seconds / 3600, (seconds % 3600) / 60)
            }
        }
    }
}

fn remaining(expires_at: u64, now_ms: u64) -> Option<u64> {
    // The canonical planner ledger stores `granted_at` / `expires_at` as Unix
    // seconds (`mycelium-service-lease::reservation`), while Pulse and this
    // presentation API use milliseconds. Normalize once here so an active grant
    // is never shown as already expired.
    if expires_at == 0 {
        None
    } else {
        Some(expires_at.saturating_mul(1000).saturating_sub(now_ms))
    }
}

fn reservation_level(expires_at: u64, now_ms: u64) -> &'static str {
    match remaining(expires_at, now_ms) {
        Some(0) => "critical",
        Some(ms) if ms <= EXPIRING_SOON_MS => "warning",
        _ => "good",
    }
}

fn grant_level(state: &str) -> &'static str {
    match state {
        "active" => "good",
        "draining" => "warning",
        "released" => "neutral",
        _ => "neutral",
    }
}

fn pulse_level(outcome: &str) -> &'static str {
    match outcome {
        "ok" => "good",
        "failed" => "critical",
        _ => "warning",
    }
}

/// Turn canonical status and the latest Pulse run into bounded Canvas UX state.
/// This is pure presentation: it cannot reconcile, drain, or release anything.
pub fn evaluate(
    status: &ReservationStatus,
    pulse: Option<&PulseRun>,
    now_ms: u64,
) -> GamingReservationUx {
    let mut entries = Vec::new();
    let mut expired = false;
    let mut warning = false;
    let mut critical = false;
    let mut active_work = false;
    let mut released = 0usize;

    for reservation in &status.node_reservations {
        let rem = remaining(reservation.expires_at, now_ms);
        if rem == Some(0) {
            expired = true;
        } else if rem.is_some_and(|ms| ms <= EXPIRING_SOON_MS) {
            warning = true;
        }
        if !matches!(rem, Some(0)) {
            active_work = true;
        }
        let level = reservation_level(reservation.expires_at, now_ms);
        let reason = if reservation.reason.is_empty() {
            "no reason recorded".into()
        } else {
            reservation.reason.clone()
        };
        entries.push(Entry {
            timestamp: duration_label(rem),
            message: format!(
                "{} reserved by {} ({}) — {}",
                reservation.node, reservation.owner, reservation.priority, reason
            ),
            level: level.into(),
        });
    }

    for grant in &status.grants {
        if grant.state == "released" {
            released += 1;
            continue;
        }
        let rem = remaining(grant.expires_at, now_ms);
        if matches!(grant.state.as_str(), "active" | "draining") {
            if rem == Some(0) {
                expired = true;
            } else {
                active_work = true;
                if rem.is_some_and(|ms| ms <= EXPIRING_SOON_MS) {
                    warning = true;
                }
            }
        }
        if grant.state == "draining" {
            warning = true;
        }
        let level = if matches!(grant.state.as_str(), "active" | "draining") && rem == Some(0) {
            "critical"
        } else {
            grant_level(&grant.state)
        };
        entries.push(Entry {
            timestamp: duration_label(rem),
            message: format!(
                "grant {} on {} · owner {} · epoch {} · {}",
                grant.workload, grant.node, grant.owner, grant.epoch, grant.state
            ),
            level: level.into(),
        });
    }
    if released > 0 {
        entries.push(Entry {
            timestamp: "—".into(),
            message: format!("{released} released reservation(s) in history"),
            level: "neutral".into(),
        });
    }

    if let Some(run) = pulse {
        if run.outcome == "failed" {
            critical = true;
        } else if run.outcome != "ok" {
            warning = true;
        }
        let detail = if run.detail.is_empty() {
            String::new()
        } else {
            format!(" — {}", run.detail)
        };
        entries.push(Entry {
            timestamp: format!("{} ms", run.fired_at_ms),
            message: format!("Pulse {PULSE_ID}: {}{detail}", run.outcome),
            level: pulse_level(&run.outcome).into(),
        });
    }

    if entries.is_empty() {
        entries.push(Entry {
            timestamp: "—".into(),
            message: "No node reservation or workload grant recorded".into(),
            level: "neutral".into(),
        });
    }

    let state = if expired || critical {
        "critical"
    } else if warning {
        "warning"
    } else if active_work {
        "ready"
    } else {
        "no_data"
    };
    let title = match status.node_reservations.first() {
        Some(reservation) => format!("Gaming reservation — {}", reservation.node),
        None => "Gaming reservation".into(),
    };
    let detail = if expired {
        "Reservation expired; Pulse reconcile is required".into()
    } else if critical {
        "Pulse reconcile failed; inspect the canonical reservation ledger".into()
    } else if let Some(reservation) = status.node_reservations.first() {
        format!(
            "{} reserved for {} ({})",
            reservation.node, reservation.owner, reservation.priority
        )
    } else if active_work {
        "Workload grants are active; no node reservation".into()
    } else {
        "No active gaming reservation".into()
    };

    GamingReservationUx {
        state: state.into(),
        title,
        detail,
        entries,
        source: "mycelium:reservation".into(),
        updated_at_ms: status.updated_at_ms,
        evaluated_at_ms: now_ms,
        schema: SCHEMA.into(),
    }
}

/// Present the UX projection to a Canvas Lua binder. The shape is deliberately
/// small and contains no authority, tokens, or raw host paths.
pub fn binder_payload(ux: &GamingReservationUx) -> Value {
    serde_json::json!({
        "schema": SCHEMA,
        "state": ux.state,
        "title": ux.title,
        "detail": ux.detail,
        "source": ux.source,
        "updated_at_ms": ux.updated_at_ms,
        "evaluated_at_ms": ux.evaluated_at_ms,
        "entries": ux.entries,
    })
}

/// Build a deterministic empty/no-data projection when the canonical daemon is
/// unavailable. It never fabricates an active reservation.
pub fn unavailable(detail: &str, now_ms: u64) -> GamingReservationUx {
    GamingReservationUx {
        state: "error".into(),
        title: "Gaming reservation".into(),
        detail: detail.into(),
        entries: vec![Entry {
            timestamp: "—".into(),
            message: format!("Reservation status unavailable: {detail}"),
            level: "warning".into(),
        }],
        source: "mycelium:reservation".into(),
        updated_at_ms: 0,
        evaluated_at_ms: now_ms,
        schema: SCHEMA.into(),
    }
}

/// Convenience for status maps keyed by canonical node/workload ids.
pub fn reservations_by_node(status: &ReservationStatus) -> BTreeMap<String, NodeReservation> {
    status
        .node_reservations
        .iter()
        .cloned()
        .map(|reservation| (reservation.node.clone(), reservation))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_status() -> String {
        json!({
            "schema": SCHEMA,
            "updated_at_ms": 1_000_000,
            "policy": {
                "local_first": true,
                "max_observation_age_secs": 120,
                "migration_deadline_secs": 600,
                "elastic": []
            },
            "ledger": {
                "grants": {
                    "theseus-render": {
                        "workload": "theseus-render",
                        "owner": "avery@fpl.dev",
                        "priority": "standard",
                        "node": "pris",
                        "endpoint": "https://pris.myc",
                        "epoch": 1,
                        "granted_at": 900,
                        "expires_at": 1_400,
                        "provider": null,
                        "migratable": true,
                        "state": "active"
                    }
                },
                "next_epoch": { "pris": 2 },
                "nodes": {
                    "agora-one": {
                        "node": "agora-one",
                        "owner": "avery@fpl.dev",
                        "priority": "critical",
                        "reason": "gaming relief",
                        "granted_at": 950,
                        "expires_at": 1_300
                    }
                },
                "providers": {}
            }
        })
        .to_string()
    }

    #[test]
    fn parses_canonical_status_and_renders_truthful_entries() {
        let status = parse_status(&sample_status()).unwrap();
        assert_eq!(status.node_reservations.len(), 1);
        assert_eq!(status.grants.len(), 1);
        let ux = evaluate(&status, None, 1_000_000);
        assert_eq!(ux.state, "ready");
        assert_eq!(ux.title, "Gaming reservation — agora-one");
        assert_eq!(ux.detail, "agora-one reserved for avery@fpl.dev (critical)");
        assert!(
            ux.entries
                .iter()
                .any(|entry| entry.message.contains("theseus-render on pris"))
        );
        assert!(
            ux.entries
                .iter()
                .any(|entry| entry.message.contains("gaming relief"))
        );
    }

    #[test]
    fn foreign_schema_fails_closed() {
        let raw = json!({"schema": "mycelium.reservation/999", "ledger": {}}).to_string();
        assert_eq!(
            parse_status(&raw),
            Err(UxError::UnsupportedSchema(
                "mycelium.reservation/999".into()
            ))
        );
    }

    #[test]
    fn missing_ledger_is_malformed_not_silently_empty() {
        let raw = json!({"schema": SCHEMA, "updated_at_ms": 1}).to_string();
        assert_eq!(parse_status(&raw), Err(UxError::Malformed("ledger")));
    }

    #[test]
    fn empty_state_is_honest_no_data() {
        let status = parse_status(
            &json!({
                "schema": SCHEMA,
                "updated_at_ms": 0,
                "ledger": {"grants": {}, "nodes": {}}
            })
            .to_string(),
        )
        .unwrap();
        let ux = evaluate(&status, None, 500);
        assert_eq!(ux.state, "no_data");
        assert_eq!(ux.title, "Gaming reservation");
        assert_eq!(
            ux.entries[0].message,
            "No node reservation or workload grant recorded"
        );
    }

    #[test]
    fn expiring_and_expired_reservations_are_flagged_without_mutating() {
        let status = parse_status(&sample_status()).unwrap();
        let soon = evaluate(&status, None, 1_300_000 - 1_000);
        assert!(
            soon.entries
                .iter()
                .any(|entry| entry.level == "warning" && entry.timestamp == "1s left")
        );
        let expired = evaluate(&status, None, 1_300_001);
        assert_eq!(
            expired.detail,
            "Reservation expired; Pulse reconcile is required"
        );
        assert!(
            expired
                .entries
                .iter()
                .any(|entry| entry.level == "critical" && entry.timestamp == "expired")
        );
    }

    #[test]
    fn pulse_run_selects_newest_and_marks_failure() {
        let raw = json!([
            {"pulse_id": PULSE_ID, "fired_at_ms": 10, "outcome": "ok", "detail": ""},
            {"pulse_id": PULSE_ID, "fired_at_ms": 20, "outcome": "failed", "detail": "lock busy"}
        ])
        .to_string();
        let run = parse_pulse_runs(&raw).unwrap().unwrap();
        assert_eq!(run.fired_at_ms, 20);
        assert_eq!(run.outcome, "failed");
        let status = ReservationStatus::default();
        let ux = evaluate(&status, Some(&run), 100);
        assert!(
            ux.entries
                .iter()
                .any(|entry| entry.level == "critical" && entry.message.contains("lock busy"))
        );
    }

    #[test]
    fn reconcile_requires_explicit_confirmation() {
        assert_eq!(
            confirmed_action(ReservationAction::Refresh, false).unwrap(),
            &["mycelium", "reservation", "status", "--json"]
        );
        assert_eq!(
            confirmed_action(ReservationAction::Reconcile, false),
            Err(UxError::ConfirmationRequired)
        );
        assert_eq!(
            confirmed_action(ReservationAction::Reconcile, true).unwrap(),
            &["mycelium", "reservation", "reconcile", "--write", "--json"]
        );
    }

    #[test]
    fn released_history_is_not_an_active_reservation() {
        let raw = json!({
            "schema": SCHEMA,
            "updated_at_ms": 1_730_000_000_000u64,
            "ledger": {
                "grants": {
                    "bg/old": {
                        "workload": "bg/old",
                        "owner": "avery@fpl.dev",
                        "priority": "batch",
                        "node": "agora-one",
                        "epoch": 1,
                        "granted_at": 1_729_299_253u64,
                        "expires_at": 1_731_365_300u64,
                        "state": "released"
                    }
                },
                "nodes": {}
            }
        })
        .to_string();
        let status = parse_status(&raw).unwrap();
        let ux = evaluate(&status, None, 1_731_000_000_000);
        assert_eq!(ux.state, "no_data");
        assert_eq!(ux.detail, "No active gaming reservation");
        assert_eq!(
            ux.entries
                .iter()
                .filter(|entry| entry.message.contains("released reservation(s) in history"))
                .count(),
            1
        );
        assert!(
            !ux.entries
                .iter()
                .any(|entry| entry.message.contains("grant bg/old on"))
        );
    }

    #[test]
    fn canonical_second_timestamps_expire_against_millisecond_clock() {
        let raw = json!({
            "schema": SCHEMA,
            "updated_at_ms": 1_731_000_000_000u64,
            "ledger": {
                "grants": {},
                "nodes": {
                    "agora-one": {
                        "node": "agora-one",
                        "owner": "avery@fpl.dev",
                        "priority": "critical",
                        "reason": "gaming relief",
                        "granted_at": 1_730_000_000u64,
                        "expires_at": 1_730_003_600u64
                    }
                }
            }
        })
        .to_string();
        let status = parse_status(&raw).unwrap();
        let ux = evaluate(&status, None, 1_730_003_000_000);
        assert_eq!(ux.state, "ready");
        assert_eq!(ux.title, "Gaming reservation — agora-one");
        assert!(
            ux.entries
                .iter()
                .any(|entry| entry.timestamp == "10m left" && entry.level == "good")
        );
    }

    #[test]
    fn warning_and_critical_overall_states_are_reported() {
        let status = parse_status(&sample_status()).unwrap();
        let warning = evaluate(&status, None, 1_299_000);
        assert_eq!(warning.state, "warning");
        let failed = PulseRun {
            pulse_id: PULSE_ID.into(),
            fired_at_ms: 1_299_000,
            finished_at_ms: 1_299_100,
            outcome: "failed".into(),
            detail: "lock busy".into(),
        };
        let critical = evaluate(&status, Some(&failed), 1_000_000);
        assert_eq!(critical.state, "critical");
        assert!(critical.detail.contains("Pulse reconcile failed"));
    }

    #[test]
    fn binder_payload_contains_only_bounded_presentation_fields() {
        let status = parse_status(&sample_status()).unwrap();
        let ux = evaluate(&status, None, 1_000_000);
        let payload = binder_payload(&ux);
        assert_eq!(payload["schema"], SCHEMA);
        assert!(payload["entries"].is_array());
        assert!(payload.get("ledger").is_none());
        assert!(payload.get("policy").is_none());
    }
}
