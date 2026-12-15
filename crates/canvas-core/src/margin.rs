//! Shared Canvas Margin / Agent / Share chrome contract.
//!
//! This is the renderer-neutral typed context/actions layer over the existing
//! `fpl.resource-ref@1`, `fpl.agent-selection@1` and `soil:annotations@0.1.0`
//! contracts. It owns no storage, no transport, no grant creation and no
//! publish authority: Records owns annotation/ACL state, VFS owns immutable
//! content, and the resource owner's explicit approval gates deploy/rollback.

use crate::annotations::{AccessMode, Error, Principal, ResourceRef};
use crate::hysteresis::{AgentSelection, Scope};
use serde::{Deserialize, Serialize};

pub const TAB_INTENT_SCHEMA: &str = "fpl.margin.tab-intent@1";
pub const CHROME_CONTEXT_SCHEMA: &str = "fpl.margin.chrome-context@1";
pub const SHARE_STATE_SCHEMA: &str = "fpl.margin.share-state@1";
pub const PUBLISH_POLICY: &str = "explicit-only";
pub const MAX_TEXT: usize = 512;
pub const MAX_REVISIONS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tab {
    Margin,
    Agent,
    Share,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    View,
    Review,
    Edit,
}

impl From<AccessMode> for Mode {
    fn from(value: AccessMode) -> Self {
        match value {
            AccessMode::View => Self::View,
            AccessMode::Review => Self::Review,
            AccessMode::Edit => Self::Edit,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SelectionRef {
    pub kind: String,
    pub id: String,
    #[serde(default)]
    pub revision: Option<u64>,
    #[serde(default)]
    pub content_id: Option<String>,
}

impl SelectionRef {
    pub fn validate(&self) -> Result<(), Error> {
        text("selection kind", &self.kind)?;
        text("selection id", &self.id)?;
        if let Some(content_id) = &self.content_id {
            text("selection content id", content_id)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Collaborator {
    pub principal: Principal,
    pub mode: Mode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShareState {
    pub schema: String,
    pub resource: ResourceRef,
    pub mode: Mode,
    pub authorized: bool,
    #[serde(default)]
    pub collaborators: Vec<Collaborator>,
    #[serde(default)]
    pub grants_created: bool,
    pub publish: String,
}

impl ShareState {
    pub fn validate(&self) -> Result<(), Error> {
        if self.schema != SHARE_STATE_SCHEMA {
            return Err(Error::Invalid(format!(
                "share state schema must be {SHARE_STATE_SCHEMA}"
            )));
        }
        self.resource.validate()?;
        if self.mode == Mode::Edit && !self.authorized {
            return Err(Error::Invalid(
                "edit mode requires an existing authorization".into(),
            ));
        }
        if self.grants_created {
            return Err(Error::Invalid(
                "the chrome context never creates grants".into(),
            ));
        }
        if self.publish != PUBLISH_POLICY {
            return Err(Error::Invalid(
                "share state cannot carry publish authority".into(),
            ));
        }
        if self.collaborators.len() > 32 {
            return Err(Error::Invalid(
                "share state carries at most 32 collaborators".into(),
            ));
        }
        for collaborator in &self.collaborators {
            collaborator.principal.validate()?;
            if collaborator.mode > self.mode {
                return Err(Error::ShareEscalation {
                    granted: match collaborator.mode {
                        Mode::View => AccessMode::View,
                        Mode::Review => AccessMode::Review,
                        Mode::Edit => AccessMode::Edit,
                    },
                    held: match self.mode {
                        Mode::View => AccessMode::View,
                        Mode::Review => AccessMode::Review,
                        Mode::Edit => AccessMode::Edit,
                    },
                });
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TabIntent {
    pub schema: String,
    pub tab: Tab,
    pub scope: ResourceRef,
    pub mode: Mode,
    #[serde(default)]
    pub selected: Option<SelectionRef>,
    #[serde(default)]
    pub agent: Option<AgentSelection>,
    #[serde(default)]
    pub share: Option<ShareState>,
    pub publish: String,
}

impl TabIntent {
    pub fn validate(&self) -> Result<(), Error> {
        if self.schema != TAB_INTENT_SCHEMA {
            return Err(Error::Invalid(format!(
                "tab intent schema must be {TAB_INTENT_SCHEMA}"
            )));
        }
        self.scope.validate()?;
        if self.publish != PUBLISH_POLICY {
            return Err(Error::Invalid(
                "tab intent cannot imply publish authority".into(),
            ));
        }
        if let Some(selected) = &self.selected {
            selected.validate()?;
        }
        if let Some(agent) = &self.agent {
            if agent.schema != "fpl.agent-selection@1" {
                return Err(Error::Invalid(
                    "agent selection schema must be fpl.agent-selection@1".into(),
                ));
            }
            agent.scope.validate().map_err(|e| Error::Invalid(e.to_string()))?;
            if agent.agent_id.is_empty() || agent.agent_id.len() > 256 {
                return Err(Error::Invalid("agent id is invalid".into()));
            }
        }
        if let Some(share) = &self.share {
            share.validate()?;
            if share.resource != self.scope {
                return Err(Error::Invalid(
                    "share state must target the tab intent resource".into(),
                ));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarginAction {
    SelectElement,
    CreateAnnotation,
    ReplyAnnotation,
    ResolveAnnotation,
    ReopenAnnotation,
    InvokeAgent,
    SaveCheckpoint,
    PreviewDiff,
    ListRevisions,
    DeployRevision,
    RollbackRevision,
}

/// Actions are derived from the verified mode. Review and edit never imply
/// publish; deploy/rollback require an owner edit grant and explicit approval.
pub fn allowed_actions(mode: Mode, can_edit: bool, owner: bool) -> Vec<MarginAction> {
    let mut actions = vec![
        MarginAction::SelectElement,
        MarginAction::PreviewDiff,
        MarginAction::ListRevisions,
    ];
    if can_edit {
        actions.extend([
            MarginAction::CreateAnnotation,
            MarginAction::ReplyAnnotation,
            MarginAction::ResolveAnnotation,
            MarginAction::ReopenAnnotation,
            MarginAction::InvokeAgent,
            MarginAction::SaveCheckpoint,
        ]);
    }
    if can_edit && owner && mode == Mode::Edit {
        actions.extend([
            MarginAction::DeployRevision,
            MarginAction::RollbackRevision,
        ]);
    }
    actions
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevisionSummary {
    pub revision: u64,
    pub content_id: String,
    pub artifact: String,
    pub event: String,
    pub created_at_ms: u64,
}

impl RevisionSummary {
    pub fn validate(&self) -> Result<(), Error> {
        if self.revision == 0 {
            return Err(Error::Invalid("revision must be positive".into()));
        }
        text("content id", &self.content_id)?;
        text("artifact", &self.artifact)?;
        text("revision event", &self.event)?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeployApproval {
    pub confirm: String,
    pub site: String,
    pub revision: u64,
    pub content_id: String,
    pub principal: Principal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeployRecord {
    pub action: String,
    pub revision: u64,
    pub content_id: String,
    pub principal: Principal,
    pub approval: DeployApproval,
    pub at_ms: u64,
}

impl DeployRecord {
    pub fn validate(&self) -> Result<(), Error> {
        if self.action != "deploy" && self.action != "rollback" {
            return Err(Error::Invalid(
                "deploy action must be deploy or rollback".into(),
            ));
        }
        if self.revision == 0 {
            return Err(Error::Invalid("revision must be positive".into()));
        }
        text("content id", &self.content_id)?;
        self.principal.validate()?;
        if self.approval.principal != self.principal {
            return Err(Error::Invalid(
                "deploy approval principal must match the authorizing principal".into(),
            ));
        }
        if self.approval.confirm != "deploy-preview" {
            return Err(Error::Invalid(
                "approval must confirm the exact preview pointer action".into(),
            ));
        }
        if self.approval.revision != self.revision
            || self.approval.content_id != self.content_id
        {
            return Err(Error::Invalid(
                "approval must name the exact immutable revision and content id".into(),
            ));
        }
        Ok(())
    }
}

/// Validate an explicit deploy/rollback approval against the exact site,
/// immutable revision and content id. This never approves production DNS or
/// grants any authority beyond the named local preview pointer.
pub fn validate_deploy_approval(
    site: &str,
    revision: &RevisionSummary,
    approval: &DeployApproval,
) -> Result<(), Error> {
    revision.validate()?;
    approval.principal.validate()?;
    if approval.confirm != "deploy-preview" {
        return Err(Error::Invalid(
            "approval must confirm deploy-preview".into(),
        ));
    }
    if approval.site != site {
        return Err(Error::Invalid(
            "approval site does not match the requested site".into(),
        ));
    }
    if approval.revision != revision.revision {
        return Err(Error::Invalid(
            "approval revision does not match the immutable revision".into(),
        ));
    }
    if approval.content_id != revision.content_id {
        return Err(Error::Invalid(
            "approval content_id does not match the immutable revision".into(),
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChromeContext {
    pub schema: String,
    pub resource: ResourceRef,
    pub tab_intent: TabIntent,
    pub share: ShareState,
    pub allowed_actions: Vec<MarginAction>,
    #[serde(default)]
    pub revisions: Vec<RevisionSummary>,
    #[serde(default)]
    pub deployments: Vec<DeployRecord>,
}

impl ChromeContext {
    pub fn build(
        resource: ResourceRef,
        mode: Mode,
        can_edit: bool,
        owner: bool,
        authorized: bool,
        tab: Tab,
    ) -> Result<Self, Error> {
        resource.validate()?;
        let share = ShareState {
            schema: SHARE_STATE_SCHEMA.into(),
            resource: resource.clone(),
            mode,
            authorized,
            collaborators: Vec::new(),
            grants_created: false,
            publish: PUBLISH_POLICY.into(),
        };
        share.validate()?;
        let tab_intent = TabIntent {
            schema: TAB_INTENT_SCHEMA.into(),
            tab,
            scope: resource.clone(),
            mode,
            selected: None,
            agent: None,
            share: Some(share.clone()),
            publish: PUBLISH_POLICY.into(),
        };
        tab_intent.validate()?;
        Ok(Self {
            schema: CHROME_CONTEXT_SCHEMA.into(),
            resource,
            tab_intent,
            share,
            allowed_actions: allowed_actions(mode, can_edit, owner),
            revisions: Vec::new(),
            deployments: Vec::new(),
        })
    }

    pub fn validate(&self) -> Result<(), Error> {
        if self.schema != CHROME_CONTEXT_SCHEMA {
            return Err(Error::Invalid(format!(
                "chrome context schema must be {CHROME_CONTEXT_SCHEMA}"
            )));
        }
        self.resource.validate()?;
        self.tab_intent.validate()?;
        self.share.validate()?;
        if self.tab_intent.scope != self.resource || self.share.resource != self.resource {
            return Err(Error::Invalid(
                "chrome context parts must share one resource scope".into(),
            ));
        }
        if self.revisions.len() > MAX_REVISIONS || self.deployments.len() > MAX_REVISIONS {
            return Err(Error::Invalid(
                "chrome history is bounded to 64 entries".into(),
            ));
        }
        for revision in &self.revisions {
            revision.validate()?;
        }
        for deployment in &self.deployments {
            deployment.validate()?;
        }
        Ok(())
    }
}

fn text(label: &str, value: &str) -> Result<(), Error> {
    if value.is_empty() || value.len() > MAX_TEXT || value.chars().any(char::is_control) {
        return Err(Error::Invalid(format!(
            "{label} must contain 1-{MAX_TEXT} printable bytes"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scope() -> Scope {
        Scope::resource("fpl", "calloway", "fab-site:player-aerospace")
            .with_resource_kind("site")
            .with_revision(2)
            .with_content_id("sha256:abc")
    }

    fn resource() -> ResourceRef {
        ResourceRef::new(scope())
    }

    fn principal(id: &str, desktop: &str) -> Principal {
        Principal::new(id, desktop)
    }

    fn revision() -> RevisionSummary {
        RevisionSummary {
            revision: 2,
            content_id: "sha256:abc".into(),
            artifact: "player-aerospace/2".into(),
            event: "agent-draft".into(),
            created_at_ms: 1_000,
        }
    }

    fn approval() -> DeployApproval {
        DeployApproval {
            confirm: "deploy-preview".into(),
            site: "player-aerospace".into(),
            revision: 2,
            content_id: "sha256:abc".into(),
            principal: principal("avery", "fpl"),
        }
    }

    #[test]
    fn context_has_margin_agent_share_and_no_publish_authority() {
        let context = ChromeContext::build(
            resource(),
            Mode::Review,
            false,
            false,
            false,
            Tab::Share,
        )
        .unwrap();
        context.validate().unwrap();
        let value = serde_json::to_value(&context).unwrap();
        assert_eq!(value["schema"], CHROME_CONTEXT_SCHEMA);
        assert_eq!(value["tab_intent"]["schema"], TAB_INTENT_SCHEMA);
        assert_eq!(value["tab_intent"]["tab"], "share");
        assert_eq!(value["tab_intent"]["publish"], "explicit-only");
        assert_eq!(value["share"]["grants_created"], false);
        assert!(value.get("publish").is_none());
        assert!(!context
            .allowed_actions
            .contains(&MarginAction::DeployRevision));
        assert!(!context
            .allowed_actions
            .contains(&MarginAction::CreateAnnotation));
    }

    #[test]
    fn owner_edit_can_deploy_but_reviewer_cannot() {
        let owner = ChromeContext::build(
            resource(),
            Mode::Edit,
            true,
            true,
            true,
            Tab::Margin,
        )
        .unwrap();
        owner.validate().unwrap();
        assert!(owner
            .allowed_actions
            .contains(&MarginAction::DeployRevision));
        assert!(owner
            .allowed_actions
            .contains(&MarginAction::RollbackRevision));
        let grant = ChromeContext::build(
            resource(),
            Mode::Edit,
            true,
            false,
            true,
            Tab::Agent,
        )
        .unwrap();
        assert!(grant
            .allowed_actions
            .contains(&MarginAction::InvokeAgent));
        assert!(!grant
            .allowed_actions
            .contains(&MarginAction::DeployRevision));
    }

    #[test]
    fn share_state_cannot_escalate_or_claim_new_grants() {
        let mut share = ShareState {
            schema: SHARE_STATE_SCHEMA.into(),
            resource: resource(),
            mode: Mode::Review,
            authorized: true,
            collaborators: vec![Collaborator {
                principal: principal("reviewer", "fpl"),
                mode: Mode::Edit,
            }],
            grants_created: false,
            publish: PUBLISH_POLICY.into(),
        };
        assert!(matches!(
            share.validate(),
            Err(Error::ShareEscalation { .. })
        ));
        share.collaborators.clear();
        share.grants_created = true;
        assert!(share.validate().is_err());
        share.grants_created = false;
        share.authorized = false;
        share.mode = Mode::Edit;
        assert!(share.validate().is_err());
    }

    #[test]
    fn deploy_approval_must_name_the_exact_artifact_and_principal() {
        let revision = revision();
        validate_deploy_approval("player-aerospace", &revision, &approval()).unwrap();
        let mut wrong_site = approval();
        wrong_site.site = "rush-aerospace".into();
        assert!(validate_deploy_approval("player-aerospace", &revision, &wrong_site).is_err());
        let mut wrong_revision = approval();
        wrong_revision.revision = 1;
        assert!(validate_deploy_approval("player-aerospace", &revision, &wrong_revision).is_err());
        let mut wrong_content = approval();
        wrong_content.content_id = "sha256:wrong".into();
        assert!(validate_deploy_approval("player-aerospace", &revision, &wrong_content).is_err());

        let record = DeployRecord {
            action: "deploy".into(),
            revision: 2,
            content_id: "sha256:abc".into(),
            principal: principal("avery", "fpl"),
            approval: approval(),
            at_ms: 2_000,
        };
        record.validate().unwrap();
        let mut mismatched = record.clone();
        mismatched.principal = principal("someone-else", "fpl");
        assert!(mismatched.validate().is_err());
    }

    #[test]
    fn context_history_round_trips_with_bounded_schema() {
        let mut context = ChromeContext::build(
            resource(),
            Mode::Edit,
            true,
            true,
            true,
            Tab::Share,
        )
        .unwrap();
        context.revisions.push(revision());
        context.deployments.push(DeployRecord {
            action: "rollback".into(),
            revision: 2,
            content_id: "sha256:abc".into(),
            principal: principal("avery", "fpl"),
            approval: approval(),
            at_ms: 2_000,
        });
        context.validate().unwrap();
        let encoded = serde_json::to_string(&context).unwrap();
        let decoded: ChromeContext = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, context);
    }
}
