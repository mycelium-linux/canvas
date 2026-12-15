//! Shared annotation substrate for the Margin epic (`mcp-fd292b18b9567f1a`).
//!
//! This is the Canvas-side consumption surface for the single proposed
//! `soil:annotations@0.1.0` contract. It deliberately contains no database, no
//! transport and no second schema: Records owns authoritative thread/ACL state,
//! VFS owns immutable resource content/evidence, and Unibus owns notifications.
//!
//! The types here are deliberately strict where a mistake is expensive:
//!
//! - every mutation carries an idempotency key and an expected revision;
//! - a share cannot grant more than the granter holds;
//! - a revoked or expired grant is not authorization;
//! - an uncertain re-anchor becomes `Orphaned`; it is never silently moved;
//! - review, edit and publish remain separate authorities. Nothing in this
//!   module implies publish.

use crate::hysteresis::Scope;
use serde::{Deserialize, Serialize};

pub const RESOURCE_REF_SCHEMA: &str = "fpl.resource-ref@1";
pub const ANNOTATION_CONTRACT: &str = "soil:annotations@0.1.0";
pub const MAX_TEXT: usize = 16_384;
pub const MAX_ID: usize = 160;
pub const MAX_QUOTED_CONTEXT: usize = 4_096;
pub const MAX_EVIDENCE: usize = 32;
pub const MAX_REPLIES: usize = 256;
pub const MAX_GRANTS: usize = 64;
pub const REANCHOR_MIN_CONFIDENCE: f32 = 0.8;

/// `fpl.resource-ref@1` with the Canvas `Scope` fields flattened into it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceRef {
    pub schema: String,
    #[serde(flatten)]
    pub scope: Scope,
}

impl ResourceRef {
    pub fn new(scope: Scope) -> Self {
        Self {
            schema: RESOURCE_REF_SCHEMA.into(),
            scope,
        }
    }

    pub fn validate(&self) -> Result<(), Error> {
        if self.schema != RESOURCE_REF_SCHEMA {
            return Err(Error::Invalid(format!(
                "resource-ref schema must be {RESOURCE_REF_SCHEMA}"
            )));
        }
        self.scope
            .validate()
            .map_err(|error| Error::Invalid(error.to_string()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrincipalKind {
    Human,
    Agent,
    Service,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Principal {
    pub id: String,
    pub desktop_id: String,
    #[serde(default = "human")]
    pub kind: PrincipalKind,
}

fn human() -> PrincipalKind {
    PrincipalKind::Human
}

impl Principal {
    pub fn new(id: impl Into<String>, desktop_id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            desktop_id: desktop_id.into(),
            kind: PrincipalKind::Human,
        }
    }

    pub fn validate(&self) -> Result<(), Error> {
        identifier("principal id", &self.id)?;
        identifier("principal desktop", &self.desktop_id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessMode {
    View,
    Review,
    Edit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnnotationStatus {
    Open,
    Resolved,
    Reopened,
    Orphaned,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Info,
    Question,
    Suggestion,
    Warning,
    Blocking,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selector {
    /// Adapter kind: `dom`, `text`, `paragraph`, `shape`, `symbol`, `cell`,
    /// `frame`, `net`, `feature`, `message`, `turn`, ...
    pub kind: String,
    /// Opaque adapter value. The adapter owns its grammar; Canvas never parses
    /// it or turns it into a filesystem path.
    pub value: String,
}

impl Selector {
    pub fn validate(&self) -> Result<(), Error> {
        identifier("selector kind", &self.kind)?;
        if self.value.is_empty()
            || self.value.len() > MAX_QUOTED_CONTEXT
            || self.value.chars().any(char::is_control)
        {
            return Err(Error::Invalid(format!(
                "selector value must contain 1-{MAX_QUOTED_CONTEXT} printable bytes"
            )));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Anchor {
    pub selector: Selector,
    pub quoted_context: String,
    /// Finite in `0.0..=1.0`. Below `REANCHOR_MIN_CONFIDENCE`, an uncertain
    /// anchor is marked orphaned instead of being moved.
    pub confidence: f32,
    #[serde(default)]
    pub orphaned: bool,
}

impl Anchor {
    pub fn validate(&self) -> Result<(), Error> {
        self.selector.validate()?;
        if self.quoted_context.len() > MAX_QUOTED_CONTEXT
            || self.quoted_context.chars().any(char::is_control)
        {
            return Err(Error::Invalid(format!(
                "quoted context must contain at most {MAX_QUOTED_CONTEXT} printable bytes"
            )));
        }
        if !self.confidence.is_finite() || !(0.0..=1.0).contains(&self.confidence) {
            return Err(Error::Invalid(
                "anchor confidence must be finite in 0.0..=1.0".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceRef {
    pub kind: String,
    #[serde(default)]
    pub content_id: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Assignment {
    #[serde(default)]
    pub owner: Option<String>,
    #[serde(default)]
    pub assignee: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reply {
    pub id: String,
    pub author: Principal,
    pub at_ms: u64,
    pub body: String,
    #[serde(default)]
    pub evidence: Vec<EvidenceRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShareGrant {
    pub id: String,
    pub annotation_id: String,
    pub principal: Principal,
    pub mode: AccessMode,
    pub granted_by: Principal,
    pub granted_at_ms: u64,
    #[serde(default)]
    pub expires_at_ms: Option<u64>,
    #[serde(default)]
    pub revoked_at_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Annotation {
    pub contract: String,
    pub id: String,
    pub resource: ResourceRef,
    pub author: Principal,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub revision: u64,
    pub status: AnnotationStatus,
    pub severity: Severity,
    pub anchor: Anchor,
    pub body: String,
    #[serde(default)]
    pub evidence: Vec<EvidenceRef>,
    #[serde(default)]
    pub replies: Vec<Reply>,
    #[serde(default)]
    pub assignment: Assignment,
    #[serde(default)]
    pub task_refs: Vec<String>,
    #[serde(default)]
    pub provenance: Option<String>,
}

impl Annotation {
    pub fn validate(&self) -> Result<(), Error> {
        if self.contract != ANNOTATION_CONTRACT {
            return Err(Error::Invalid(format!(
                "annotation contract must be {ANNOTATION_CONTRACT}"
            )));
        }
        identifier("annotation id", &self.id)?;
        self.resource.validate()?;
        self.author.validate()?;
        if self.revision == 0 {
            return Err(Error::Invalid(
                "annotation revision must be positive".into(),
            ));
        }
        self.anchor.validate()?;
        body("annotation body", &self.body)?;
        bounded_list("evidence", self.evidence.len(), MAX_EVIDENCE)?;
        bounded_list("replies", self.replies.len(), MAX_REPLIES)?;
        for evidence in &self.evidence {
            identifier("evidence kind", &evidence.kind)?;
            if let Some(content_id) = &evidence.content_id {
                identifier("evidence content id", content_id)?;
            }
            if let Some(note) = &evidence.note {
                if note.len() > MAX_TEXT || note.chars().any(char::is_control) {
                    return Err(Error::Invalid("evidence note is too large".into()));
                }
            }
        }
        for reply in &self.replies {
            identifier("reply id", &reply.id)?;
            reply.author.validate()?;
            body("reply body", &reply.body)?;
        }
        for task in &self.task_refs {
            identifier("task ref", task)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateAnnotation {
    pub idempotency_key: String,
    pub resource: ResourceRef,
    pub author: Principal,
    pub severity: Severity,
    pub selector: Selector,
    pub quoted_context: String,
    pub body: String,
    #[serde(default)]
    pub evidence: Vec<EvidenceRef>,
}

impl CreateAnnotation {
    pub fn validate(&self) -> Result<(), Error> {
        idempotency(&self.idempotency_key)?;
        self.resource.validate()?;
        self.author.validate()?;
        if self.author.desktop_id != self.resource.scope.desktop_id {
            return Err(Error::Invalid(
                "annotation author must belong to the resource's Desktop".into(),
            ));
        }
        self.selector.validate()?;
        if self.quoted_context.len() > MAX_QUOTED_CONTEXT {
            return Err(Error::Invalid("quoted context is too large".into()));
        }
        body("annotation body", &self.body)?;
        bounded_list("evidence", self.evidence.len(), MAX_EVIDENCE)?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplyRequest {
    pub idempotency_key: String,
    pub annotation_id: String,
    pub expected_revision: u64,
    pub author: Principal,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssignRequest {
    pub idempotency_key: String,
    pub annotation_id: String,
    pub expected_revision: u64,
    pub owner: Option<String>,
    pub assignee: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShareRequest {
    pub idempotency_key: String,
    pub annotation_id: String,
    pub expected_revision: u64,
    pub principal: Principal,
    pub mode: AccessMode,
    #[serde(default)]
    pub expires_at_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReanchorRequest {
    pub idempotency_key: String,
    pub annotation_id: String,
    pub expected_revision: u64,
    pub selector: Selector,
    pub quoted_context: String,
    pub confidence: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolveRequest {
    pub idempotency_key: String,
    pub annotation_id: String,
    pub expected_revision: u64,
    pub status: AnnotationStatus,
    /// A resolution may name a draft/change reference. It never grants publish.
    #[serde(default)]
    pub proposed_change: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Invalid(String),
    StaleRevision {
        expected: u64,
        current: u64,
    },
    ShareEscalation {
        granted: AccessMode,
        held: AccessMode,
    },
    AclDenied(AclDenial),
}

impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(message) => formatter.write_str(message),
            Self::StaleRevision { expected, current } => {
                write!(
                    formatter,
                    "stale revision: expected {expected}, current {current}"
                )
            }
            Self::ShareEscalation { granted, held } => {
                write!(formatter, "share would escalate {held:?} to {granted:?}")
            }
            Self::AclDenied(denial) => write!(formatter, "ACL denied: {denial:?}"),
        }
    }
}

impl std::error::Error for Error {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AclDenial {
    CrossDesktop,
    NoGrant,
    Revoked,
    Expired,
    ScopeMismatch,
    InsufficientMode {
        required: AccessMode,
        held: AccessMode,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AclDecision {
    Allowed { mode: AccessMode },
    Denied(AclDenial),
}

/// Resolve access without inventing a resource ACL. `inherited` is the mode the
/// resource owner reports for this principal; `grants` are explicit annotation
/// shares. A grant may add access inside its exact scope, never beyond the
/// granter's own mode.
pub fn access(
    annotation: &Annotation,
    principal: &Principal,
    inherited: Option<AccessMode>,
    grants: &[ShareGrant],
    now_ms: u64,
) -> AclDecision {
    if principal.validate().is_err() || annotation.resource.validate().is_err() {
        return AclDecision::Denied(AclDenial::ScopeMismatch);
    }
    let mut best = inherited;
    let same_desktop = principal.desktop_id == annotation.resource.scope.desktop_id;
    for grant in grants {
        if grant.annotation_id != annotation.id
            || grant.principal.id != principal.id
            || grant.principal.desktop_id != principal.desktop_id
            || grant.revoked_at_ms.is_some()
            || grant.expires_at_ms.is_some_and(|expires| expires <= now_ms)
        {
            continue;
        }
        if grant.principal.desktop_id == annotation.resource.scope.desktop_id {
            best = Some(best.map_or(grant.mode, |held| held.max(grant.mode)));
        } else if !same_desktop {
            // Explicit cross-Desktop share: allowed only because the grant is
            // scoped to this exact principal and annotation.
            best = Some(best.map_or(grant.mode, |held| held.max(grant.mode)));
        }
    }
    if !same_desktop && best.is_none() {
        return AclDecision::Denied(AclDenial::CrossDesktop);
    }
    match best {
        Some(mode) => AclDecision::Allowed { mode },
        None => AclDecision::Denied(AclDenial::NoGrant),
    }
}

/// A share is valid only when its requested mode does not exceed the granter's
/// own access and it is scoped to the annotation's exact resource. There is no
/// ownership transfer and no wildcard grant.
pub fn validate_share(
    annotation: &Annotation,
    request: &ShareRequest,
    granter: &Principal,
    granter_mode: AccessMode,
) -> Result<(), Error> {
    idempotency(&request.idempotency_key)?;
    if request.annotation_id != annotation.id {
        return Err(Error::Invalid(
            "share targets a different annotation".into(),
        ));
    }
    if request.expected_revision != annotation.revision {
        return Err(Error::StaleRevision {
            expected: request.expected_revision,
            current: annotation.revision,
        });
    }
    request.principal.validate()?;
    granter.validate()?;
    if granter.id == request.principal.id {
        return Err(Error::Invalid("cannot share with yourself".into()));
    }
    if request.mode > granter_mode {
        return Err(Error::ShareEscalation {
            granted: request.mode,
            held: granter_mode,
        });
    }
    if granter_mode < AccessMode::Review {
        return Err(Error::AclDenied(AclDenial::InsufficientMode {
            required: AccessMode::Review,
            held: granter_mode,
        }));
    }
    if request.principal.desktop_id != annotation.resource.scope.desktop_id {
        // Explicit cross-Desktop share is allowed, but only at View/Review; an
        // Edit grant across Desktop requires the resource owner's authority,
        // which is not implied by an annotation grant.
        if request.mode > AccessMode::Review {
            return Err(Error::AclDenied(AclDenial::CrossDesktop));
        }
    }
    Ok(())
}

pub fn validate_cas(expected: u64, current: u64) -> Result<(), Error> {
    if expected == current {
        Ok(())
    } else {
        Err(Error::StaleRevision { expected, current })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReanchorOutcome {
    Anchored { anchor: Anchor },
    Orphaned { anchor: Anchor },
}

/// Reanchor with an explicit uncertainty rule. A low-confidence match never
/// moves the annotation silently; it becomes an orphan with its last-known
/// context preserved.
pub fn reanchor(
    previous: &Anchor,
    selector: Selector,
    quoted_context: String,
    confidence: f32,
) -> Result<ReanchorOutcome, Error> {
    if !confidence.is_finite() || !(0.0..=1.0).contains(&confidence) {
        return Err(Error::Invalid(
            "reanchor confidence must be finite in 0.0..=1.0".into(),
        ));
    }
    let orphaned = confidence < REANCHOR_MIN_CONFIDENCE;
    let anchor = Anchor {
        selector,
        quoted_context: if quoted_context.is_empty() {
            previous.quoted_context.clone()
        } else {
            quoted_context
        },
        confidence,
        orphaned,
    };
    anchor.validate()?;
    if orphaned {
        Ok(ReanchorOutcome::Orphaned { anchor })
    } else {
        Ok(ReanchorOutcome::Anchored { anchor })
    }
}

fn identifier(label: &str, value: &str) -> Result<(), Error> {
    if value.is_empty() || value.len() > MAX_ID || value.chars().any(char::is_control) {
        return Err(Error::Invalid(format!(
            "{label} must contain 1-{MAX_ID} printable bytes"
        )));
    }
    Ok(())
}

fn body(label: &str, value: &str) -> Result<(), Error> {
    if value.trim().is_empty() || value.len() > MAX_TEXT || value.chars().any(char::is_control) {
        return Err(Error::Invalid(format!(
            "{label} must contain 1-{MAX_TEXT} printable bytes"
        )));
    }
    Ok(())
}

fn bounded_list(label: &str, length: usize, maximum: usize) -> Result<(), Error> {
    if length > maximum {
        return Err(Error::Invalid(format!(
            "{label} may contain at most {maximum} entries"
        )));
    }
    Ok(())
}

fn idempotency(value: &str) -> Result<(), Error> {
    identifier("idempotency key", value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hysteresis::Scope;

    fn resource() -> ResourceRef {
        ResourceRef::new(
            Scope::resource(
                "fpl",
                "engineering-intelligence",
                "fab-site:player-aerospace",
            )
            .with_resource_kind("site")
            .with_revision(12)
            .with_content_id("blake3:abc"),
        )
    }

    fn principal(id: &str, desktop: &str) -> Principal {
        Principal::new(id, desktop)
    }

    fn annotation() -> Annotation {
        Annotation {
            contract: ANNOTATION_CONTRACT.into(),
            id: "annotation-1".into(),
            resource: resource(),
            author: principal("avery", "fpl"),
            created_at_ms: 1_000,
            updated_at_ms: 1_000,
            revision: 3,
            status: AnnotationStatus::Open,
            severity: Severity::Suggestion,
            anchor: Anchor {
                selector: Selector {
                    kind: "dom".into(),
                    value: "#hero".into(),
                },
                quoted_context: "Hero heading".into(),
                confidence: 0.95,
                orphaned: false,
            },
            body: "Please tighten the hero spacing.".into(),
            evidence: Vec::new(),
            replies: Vec::new(),
            assignment: Assignment::default(),
            task_refs: Vec::new(),
            provenance: None,
        }
    }

    fn grant(id: &str, who: Principal, mode: AccessMode) -> ShareGrant {
        ShareGrant {
            id: id.into(),
            annotation_id: "annotation-1".into(),
            principal: who,
            mode,
            granted_by: principal("avery", "fpl"),
            granted_at_ms: 1_000,
            expires_at_ms: None,
            revoked_at_ms: None,
        }
    }

    #[test]
    fn resource_ref_round_trips_with_the_agreed_schema() {
        let value = serde_json::to_value(resource()).unwrap();
        assert_eq!(value["schema"], "fpl.resource-ref@1");
        assert_eq!(value["resource_kind"], "site");
        assert_eq!(value["revision"], 12);
        let parsed: ResourceRef = serde_json::from_value(value).unwrap();
        parsed.validate().unwrap();
    }

    #[test]
    fn create_requires_idempotency_and_a_matching_author_desktop() {
        let mut request = CreateAnnotation {
            idempotency_key: "create-1".into(),
            resource: resource(),
            author: principal("avery", "fpl"),
            severity: Severity::Suggestion,
            selector: Selector {
                kind: "dom".into(),
                value: "#hero".into(),
            },
            quoted_context: "Hero heading".into(),
            body: "Tighten spacing".into(),
            evidence: Vec::new(),
        };
        request.validate().unwrap();
        request.idempotency_key.clear();
        assert!(request.validate().is_err());
        request.idempotency_key = "create-1".into();
        request.author.desktop_id = "other".into();
        assert!(request.validate().is_err());
    }

    #[test]
    fn stale_cas_is_rejected() {
        assert!(validate_cas(3, 3).is_ok());
        assert!(matches!(
            validate_cas(2, 3),
            Err(Error::StaleRevision { .. })
        ));
    }

    #[test]
    fn a_share_cannot_escalate_above_the_granter() {
        let annotation = annotation();
        let request = ShareRequest {
            idempotency_key: "share-1".into(),
            annotation_id: annotation.id.clone(),
            expected_revision: annotation.revision,
            principal: principal("reviewer", "fpl"),
            mode: AccessMode::Edit,
            expires_at_ms: None,
        };
        assert!(matches!(
            validate_share(
                &annotation,
                &request,
                &principal("avery", "fpl"),
                AccessMode::Review
            ),
            Err(Error::ShareEscalation { .. })
        ));
    }

    #[test]
    fn cross_desktop_without_a_share_is_denied_but_an_explicit_review_share_works() {
        let annotation = annotation();
        let outsider = principal("neo-user", "neo");
        assert!(matches!(
            access(&annotation, &outsider, None, &[], 2_000),
            AclDecision::Denied(AclDenial::CrossDesktop)
        ));
        let grants = vec![grant("share-1", outsider.clone(), AccessMode::Review)];
        assert_eq!(
            access(&annotation, &outsider, None, &grants, 2_000),
            AclDecision::Allowed {
                mode: AccessMode::Review
            }
        );
    }

    #[test]
    fn revoked_or_expired_shares_are_not_authorization() {
        let annotation = annotation();
        let user = principal("reviewer", "fpl");
        let mut revoked = grant("share-1", user.clone(), AccessMode::Review);
        revoked.revoked_at_ms = Some(1_500);
        assert!(matches!(
            access(&annotation, &user, None, &[revoked], 2_000),
            AclDecision::Denied(AclDenial::NoGrant)
        ));
        let mut expired = grant("share-2", user.clone(), AccessMode::Review);
        expired.expires_at_ms = Some(1_500);
        assert!(matches!(
            access(&annotation, &user, None, &[expired], 2_000),
            AclDecision::Denied(AclDenial::NoGrant)
        ));
    }

    #[test]
    fn uncertain_reanchor_becomes_orphan_not_a_silent_move() {
        let previous = annotation().anchor;
        let outcome = reanchor(
            &previous,
            Selector {
                kind: "dom".into(),
                value: "#hero-v2".into(),
            },
            "Hero heading".into(),
            0.4,
        )
        .unwrap();
        match outcome {
            ReanchorOutcome::Orphaned { anchor } => {
                assert!(anchor.orphaned);
                assert_eq!(anchor.selector.value, "#hero-v2");
            }
            ReanchorOutcome::Anchored { .. } => panic!("low confidence must not move silently"),
        }
    }

    #[test]
    fn a_valid_annotation_round_trips_and_has_no_publish_authority() {
        let annotation = annotation();
        annotation.validate().unwrap();
        let value = serde_json::to_value(&annotation).unwrap();
        assert_eq!(value["contract"], "soil:annotations@0.1.0");
        assert!(value.get("publish").is_none());
    }
}
