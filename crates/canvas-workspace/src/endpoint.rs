//! Transport-independent presentation endpoint. Transport authenticates callers;
//! this state machine owns admission, revisions and the target's own catalog.
use crate::{WorkspaceDocument, WorkspacePatch, session::Workspaces};
use canvas_core::session_resource::{
    AttachRequest, DetachRequest, LaunchRequest, SessionProjection, SessionRegistry,
};
use canvas_core::{Actor, Catalog};
use serde::{Deserialize, Serialize};

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis() as u64)
}

pub const MAX_FRAME: usize = 4 * 1024 * 1024;
/// Optional declared status-list surface occupying the workspace's header slot.
/// Uses the same authenticated transient frame ingress and freshness as tiles.
pub const HEADER_SURFACE_ID: &str = "workspace-header";

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub schema_version: u32,
    pub request_id: String,
    #[serde(default)]
    pub expected_revision: Option<u64>,
    pub command: Command,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    /// Display-only task focus/expansion; never provider execution authority.
    SurfaceNavigate {
        surface_id: String,
        action: fpl_gfx::panels::TaskNavigation,
    },
    /// Transient graphics only; not control authority or a persisted edit.
    ObserverFrame {
        frame: Option<crate::observer::Frame>,
    },
    /// Transient display data, not a document edit or a persisted checkpoint.
    SurfaceSnapshot {
        workspace_id: String,
        surface_id: String,
        frame: serde_json::Value,
        data: canvas_widgets::WidgetData,
    },
    Inspect,
    ReadDocument,
    /// Read the current presentation including transient frames and selection.
    /// This is not a checkpoint: receivers must expire delivery independently.
    ReadPresentation,
    /// Read a declared workspace without changing the display's selection.
    WorkspacePresentation {
        name: String,
    },
    Install {
        catalog: Catalog,
        documents: Vec<WorkspaceDocument>,
        selected: String,
    },
    WorkspaceSwitch {
        name: String,
    },
    WorkspaceRead {
        name: String,
    },
    /// Retain a single portable scene, preserving every other project and selection.
    WorkspaceImport {
        document: Box<WorkspaceDocument>,
        #[serde(default)]
        activate: bool,
    },
    WorkspacePages {
        pages: Vec<crate::Page>,
    },
    WorkspacePage {
        index: usize,
    },
    /// Explicit kiosk rotation pause/resume, applied to presentation timing by
    /// the host (canvasctl/D-pad both reach the same state).
    SetKioskRotation {
        paused: bool,
    },
    ApplyPatch {
        patch: WorkspacePatch,
    },
    /// Publish one validated `canvas.mu_surface@1` data-in revision to the
    /// TV's Mu surface host. The host owns delivery, freshness and the ACL;
    /// pages never fetch records or choose their own origin.
    MuSurfacePublish {
        envelope: Box<crate::mu_surface::MuSurfaceEnvelope>,
        #[serde(default)]
        allowed_actions: Vec<String>,
    },
    /// Admit a session resource and return a controller-friendly launch plan.
    /// This does not execute ADB or start a platform decoder.
    SessionLaunch {
        request: LaunchRequest,
    },
    /// Attach a display or leased controller to an admitted session.
    SessionAttach {
        request: AttachRequest,
    },
    /// Release one binding or every controller/display binding.
    SessionDetach {
        request: DetachRequest,
    },
    /// Read admitted sessions and licence-gated adapter availability.
    SessionInspect,
    /// Admit a metadata-only Arcade selection and return its Moonlight launch plan.
    ArcadeLaunch {
        game_id: String,
        host: String,
        port: u16,
        app: String,
    },
    /// Resolve a backend-independent game against a host session snapshot and
    /// return the typed launch plan. For the Moonlight backend the session is
    /// admitted and its receipt is included; for a local display no network
    /// session is created. The host command is returned for the host adapter.
    ArcadeResolveLaunch {
        game_id: String,
        games: canvas_core::arcade::GameCatalog,
        session: canvas_core::arcade::HostBinding,
        #[serde(default)]
        prefer_local: bool,
        #[serde(default)]
        local_node: String,
    },
}

#[derive(Clone, Debug, Serialize)]
pub struct KioskRotationState {
    pub paused: bool,
    pub revision: u64,
}

#[derive(Clone)]
pub struct Endpoint {
    task_selection: std::collections::BTreeMap<(String, String), (Option<String>, bool)>,
    observer: crate::observer::Observation,
    owner: String,
    revision: u64,
    session: Option<Workspaces>,
    sessions: SessionRegistry,
    frames: std::collections::BTreeMap<
        (String, String),
        (
            serde_json::Value,
            canvas_widgets::WidgetData,
            std::time::Instant,
        ),
    >,
    mu_surface_states: std::collections::BTreeMap<(String, String), crate::mu_surface::MuSurfaceState>,
    mu_surface_last: std::collections::BTreeMap<(String, String), crate::mu_surface::MuSurfaceEnvelope>,
    mu_surface_allowed: std::collections::BTreeMap<(String, String), std::collections::BTreeSet<String>>,
    mu_surface_intent: std::collections::BTreeMap<(String, String), serde_json::Value>,
    mu_surface_last_key: Option<(String, String)>,
    kiosk_rotation: Option<KioskRotationState>,
}

impl Endpoint {
    pub fn new(owner: &str) -> Self {
        Self {
            task_selection: Default::default(),
            observer: Default::default(),
            owner: owner.into(),
            revision: 1,
            session: None,
            sessions: SessionRegistry::default(),
            frames: Default::default(),
            mu_surface_states: Default::default(),
            mu_surface_last: Default::default(),
            mu_surface_allowed: Default::default(),
            mu_surface_intent: Default::default(),
            mu_surface_last_key: None,
            kiosk_rotation: None,
        }
    }

    pub fn snapshot(&self) -> serde_json::Value {
        let mut snapshot = serde_json::json!({
            "owner":self.owner, "revision":self.revision,
            "capabilities":["workspace_read", "workspace_import", "session_launch",
                "session_attach", "session_detach", "session_inspect", "arcade_resolve"],
            "catalog":self.session.as_ref().map(Workspaces::selector_projection),
            "palette":self.session.as_ref().and_then(|session| session.palette().ok().flatten()),
            "document":self.session.as_ref().and_then(Workspaces::document),
            "sessions":self.sessions.projection(now_ms())
        });
        if let Some(visual) = self
            .session
            .as_ref()
            .and_then(|session| session.visual_theme().ok().flatten())
        {
            snapshot["surface_raised"] = serde_json::json!(visual.surface_raised);
            snapshot["surface_accent"] = serde_json::json!(visual.surface_accent);
            snapshot["panel_opacity"] = serde_json::json!(visual.panel_opacity);
            snapshot["radius_lg"] = serde_json::json!(visual.metrics.radius_lg);
            snapshot["radius_sm"] = serde_json::json!(visual.metrics.radius_sm);
        }
        snapshot["observer"] =
            serde_json::to_value(self.observer.current(std::time::Instant::now()))
                .unwrap_or(serde_json::Value::Null);
        snapshot["header"] = self
            .surface_snapshot(HEADER_SURFACE_ID)
            .unwrap_or(serde_json::Value::Null);
        let page_surface = |key: &(String, String)| -> Option<serde_json::Value> {
            let envelope = self.mu_surface_last.get(key)?;
            let state = self.mu_surface_states.get(key)?;
            Some(serde_json::json!({
                "project_id": key.0,
                "page_id": key.1,
                "page_key": envelope.page_key,
                "envelope": envelope,
                "snapshot": state.snapshot_envelope(),
                "revision": state.revision(),
                "freshness": state.freshness(),
                "allowed_actions": self.mu_surface_allowed.get(key),
                "intent": self.mu_surface_intent.get(key),
            }))
        };
        snapshot["mu_surface"] = self
            .mu_surface_last_key
            .as_ref()
            .and_then(page_surface)
            .unwrap_or(serde_json::Value::Null);
        // Mu page keys are scoped to the selected canonical project: two
        // projects may both have an `overview` page, so exposing every state
        // under the bare page id would let the last pushed project overwrite
        // the active project's tiles.
        let active_project = self.session.as_ref().map(Workspaces::selected);
        let mut pages = serde_json::Map::new();
        for key in self.mu_surface_states.keys() {
            if active_project != Some(key.0.as_str()) {
                continue;
            }
            if let Some(value) = page_surface(key) {
                pages.insert(key.1.clone(), value);
            }
        }
        snapshot["mu_surface_pages"] = serde_json::Value::Object(pages);
        snapshot["kiosk_rotation"] = serde_json::to_value(&self.kiosk_rotation)
            .unwrap_or(serde_json::Value::Null);
        if let Some(surfaces) = snapshot["document"]["surfaces"].as_array_mut() {
            for surface in surfaces {
                if surface["content"]["spec"]["kind"] != "status_list" {
                    continue;
                }
                if let Some(value) = surface["id"]
                    .as_str()
                    .and_then(|id| self.surface_snapshot(id))
                {
                    surface["content"]["spec"]["title"] = value["frame"]["title"].clone();
                    surface["content"]["spec"]["nodes"] = value["frame"]["nodes"].clone();
                    surface["content"]["spec"]["data"] = value["data"].clone();
                }
            }
        }
        snapshot
    }

    pub fn checkpoint(&self) -> serde_json::Value {
        serde_json::json!({"schema_version":1,"owner":self.owner,"revision":self.revision,
            "projection":self.session.as_ref().map(Workspaces::retained_projection),
            "session_resources":self.sessions.projection(now_ms())})
    }

    /// Validate a page-originated typed intent against the published surface
    /// state and the host ACL. Rejections are recorded for inspect but never
    /// executed by the host.
    pub fn mu_surface_intent(&mut self, raw: &str) -> Result<serde_json::Value, String> {
        let intent: crate::mu_surface::MuSurfaceIntent =
            serde_json::from_str(raw).map_err(|error| format!("Invalid Mu intent JSON: {error}"))?;
        let key = (intent.project_id.clone(), intent.page_id.clone());
        let receipt = match (
            self.mu_surface_states.get(&key),
            self.mu_surface_allowed.get(&key),
        ) {
            (Some(state), Some(allowed)) => match state.authorize_intent(&intent, allowed) {
                Ok(()) => serde_json::json!({
                    "accepted": true,
                    "action": intent.action,
                    "target": intent.target,
                    "request_id": intent.request_id,
                    "revision": state.revision(),
                }),
                Err(error) => serde_json::json!({
                    "accepted": false,
                    "error": error,
                    "action": intent.action,
                    "target": intent.target,
                    "request_id": intent.request_id,
                }),
            },
            _ => serde_json::json!({
                "accepted": false,
                "error": "No Mu surface revision published for this page",
                "action": intent.action,
                "target": intent.target,
                "request_id": intent.request_id,
            }),
        };
        self.mu_surface_intent.insert(key, receipt.clone());
        Ok(receipt)
    }

    pub fn observer_frame(&self) -> Option<&crate::observer::Frame> {
        self.observer.current(std::time::Instant::now())
    }

    /// Latest transient frame for a declared signal or status surface. The
    /// receiver's monotonic clock owns staleness; frames never survive restart.
    pub fn surface_snapshot(&self, surface_id: &str) -> Option<serde_json::Value> {
        let document = self.session.as_ref()?.document()?;
        self.workspace_surface_snapshot(document, surface_id)
    }

    fn workspace_surface_snapshot(
        &self,
        document: &WorkspaceDocument,
        surface_id: &str,
    ) -> Option<serde_json::Value> {
        let key = (document.id.clone(), surface_id.to_owned());
        let surface = document.surfaces.iter().find(|s| s.id == surface_id)?;
        let crate::SurfaceContent::Widget { spec } = &surface.content else {
            return None;
        };
        let declared = match &spec.kind {
            canvas_widgets::WidgetKind::SignalView { frame, .. } => frame.clone(),
            canvas_widgets::WidgetKind::StatusList { title, nodes } => {
                serde_json::json!({"title":title,"nodes":nodes})
            }
            _ => return None,
        };
        let (mut frame, mut data) = self.frames.get(&key).map_or_else(
            || (declared, spec.data.clone()),
            |(frame, data, received)| {
                let mut data = data.clone();
                // Allow three declared refresh periods plus transport jitter.
                // Fast legacy instruments retain their original three-second floor.
                if received.elapsed() > surface_frame_expiry(spec.refresh_ms) {
                    data.state = canvas_widgets::WidgetDataState::Stale;
                }
                (frame.clone(), data)
            },
        );
        // A declared completed sample is retained evidence, not a live sensor
        // awaiting a transient heartbeat. Only live sources lose readiness on
        // restart/missing delivery. Do not invent a receipt time for artifacts.
        if !self.frames.contains_key(&key)
            && spec.data.provenance == canvas_widgets::Provenance::Live
        {
            data.state = canvas_widgets::WidgetDataState::NoData;
        }
        if frame["view"] == "task_deck" {
            if let Some((selected, expanded)) = self.task_selection.get(&key) {
                let present = selected.as_ref().is_some_and(|id| {
                    frame["panel"]["items"]
                        .as_array()
                        .is_some_and(|items| items.iter().any(|i| i["id"].as_str() == Some(id)))
                });
                if present {
                    frame["panel"]["selected"] = serde_json::json!(selected);
                    frame["panel"]["expanded"] = serde_json::json!(expanded);
                }
            }
        }
        if frame["view"] == "geo_map" {
            if let Some((selected, _)) = self.task_selection.get(&key) {
                let present = selected.as_ref().is_some_and(|id| {
                    frame["map"]["markers"]
                        .as_array()
                        .is_some_and(|items| items.iter().any(|i| i["id"].as_str() == Some(id)))
                });
                frame["map"]["selected"] = if present {
                    serde_json::json!(selected)
                } else {
                    serde_json::Value::Null
                };
            }
        }
        if matches!(
            data.state,
            canvas_widgets::WidgetDataState::Stale | canvas_widgets::WidgetDataState::NoData
        ) && matches!(frame["view"].as_str(), Some("attention" | "task_deck"))
        {
            frame["panel"]["fresh"] = serde_json::json!(false);
        }
        Some(serde_json::json!({"frame":frame, "data":data}))
    }

    pub fn restore(owner: &str, raw: &str) -> Result<Self, String> {
        if raw.len() > MAX_FRAME {
            return Err("Checkpoint exceeds limit".into());
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Projection {
            catalog: Catalog,
            documents: Vec<WorkspaceDocument>,
            selected: String,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Checkpoint {
            schema_version: u32,
            owner: String,
            revision: u64,
            projection: Option<Projection>,
            /// 0.1.71 FireTV checkpoints carried the retired ambient room
            /// selection. Accept and ignore it so an in-place upgrade keeps
            /// the existing catalog and workspaces instead of refusing boot.
            #[serde(default, rename = "ambient_room")]
            _ambient_room: Option<String>,
            #[serde(default)]
            session_resources: Option<SessionProjection>,
        }
        let checkpoint: Checkpoint = serde_json::from_str(raw).map_err(|_| "Invalid checkpoint")?;
        if checkpoint.schema_version != 1 || checkpoint.owner != owner || checkpoint.revision == 0 {
            return Err("Invalid checkpoint provenance/version".into());
        }
        let mut endpoint = Self::new(owner);
        if let Some(projection) = checkpoint.projection {
            if checkpoint.revision < 2 {
                return Err("Invalid checkpoint revision".into());
            }
            endpoint.execute(Request {
                schema_version: 1,
                request_id: "restore".into(),
                expected_revision: Some(1),
                command: Command::Install {
                    catalog: projection.catalog,
                    documents: projection.documents,
                    selected: projection.selected,
                },
            })?;
        }
        if let Some(sessions) = checkpoint.session_resources {
            endpoint
                .sessions
                .restore_projection(sessions, now_ms())
                .map_err(|error| error.to_string())?;
        }
        endpoint.revision = checkpoint.revision;
        Ok(endpoint)
    }

    pub fn execute(&mut self, request: Request) -> Result<serde_json::Value, String> {
        if request.schema_version != 1
            || request.request_id.is_empty()
            || request.request_id.len() > 64
        {
            return Err("Invalid presentation request".into());
        }
        let writes = !matches!(
            request.command,
            Command::Inspect
                | Command::ReadDocument
                | Command::ReadPresentation
                | Command::WorkspacePresentation { .. }
                | Command::WorkspaceRead { .. }
                | Command::SurfaceSnapshot { .. }
                | Command::ObserverFrame { .. }
                | Command::SurfaceNavigate { .. }
                | Command::SessionInspect
        );
        if writes && request.expected_revision != Some(self.revision) {
            return Err("Stale or missing endpoint revision; inspect this target first".into());
        }
        let next_revision = self
            .revision
            .checked_add(1)
            .ok_or("Endpoint revision exhausted")?;
        match request.command {
            Command::SurfaceNavigate { surface_id, action } => {
                let snapshot = self
                    .surface_snapshot(&surface_id)
                    .ok_or("Surface is not active")?;
                let parsed = serde_json::from_value(snapshot["frame"].clone())
                    .map_err(|_| "Invalid navigable frame")?;
                if let fpl_gfx::signals::SignalFrame::GeoMap { mut map } = parsed {
                    let handled = map.navigate(action).map_err(|_| "Invalid map navigation")?;
                    let workspace_id = self
                        .session
                        .as_ref()
                        .and_then(Workspaces::document)
                        .ok_or("No active workspace")?
                        .id
                        .clone();
                    self.task_selection
                        .insert((workspace_id, surface_id), (map.selected.clone(), false));
                    return Ok(serde_json::json!({"handled":handled,"selected":map.selected}));
                }
                let fpl_gfx::signals::SignalFrame::TaskDeck { mut panel } = parsed else {
                    return Err("Surface does not support navigation".into());
                };
                let handled = panel
                    .navigate(action)
                    .map_err(|_| "Invalid task navigation")?;
                let workspace_id = self
                    .session
                    .as_ref()
                    .and_then(Workspaces::document)
                    .ok_or("No active workspace")?
                    .id
                    .clone();
                self.task_selection.insert(
                    (workspace_id, surface_id),
                    (panel.selected.clone(), panel.expanded),
                );
                return Ok(
                    serde_json::json!({"handled":handled,"selected":panel.selected,"expanded":panel.expanded}),
                );
            }
            Command::ObserverFrame { frame } => {
                self.observer.observe(frame, std::time::Instant::now())?;
                return Ok(serde_json::json!({"accepted":true}));
            }
            Command::SurfaceSnapshot {
                workspace_id,
                surface_id,
                frame,
                data,
            } => {
                let document = self
                    .session
                    .as_ref()
                    .and_then(|session| session.document_by_id(&workspace_id))
                    .ok_or("Snapshot workspace is not declared")?;
                let surface = document
                    .surfaces
                    .iter()
                    .find(|s| s.id == surface_id)
                    .ok_or("Snapshot surface is not declared")?;
                let crate::SurfaceContent::Widget { spec } = &surface.content else {
                    return Err("Snapshot surface is not a widget".into());
                };
                let mut next = (*spec).clone();
                next.kind = match &spec.kind {
                    canvas_widgets::WidgetKind::SignalView { title, .. } => {
                        canvas_widgets::WidgetKind::SignalView {
                            title: title.clone(),
                            frame: frame.clone(),
                        }
                    }
                    canvas_widgets::WidgetKind::StatusList { .. } => {
                        #[derive(Deserialize)]
                        #[serde(deny_unknown_fields)]
                        struct StatusFrame {
                            title: String,
                            nodes: Vec<canvas_widgets::NodeSummaryItem>,
                        }
                        let status: StatusFrame = serde_json::from_value(frame.clone())
                            .map_err(|_| "Invalid status snapshot")?;
                        canvas_widgets::WidgetKind::StatusList {
                            title: status.title,
                            nodes: status.nodes,
                        }
                    }
                    _ => return Err("Snapshot surface is not a supported live view".into()),
                };
                next.data = data.clone();
                next.validate().map_err(|e| e.to_string())?;
                let key = (workspace_id, surface_id);
                if let Some((Some(selected), _)) = self.task_selection.get(&key) {
                    let items = if frame["view"] == "geo_map" {
                        &frame["map"]["markers"]
                    } else {
                        &frame["panel"]["items"]
                    };
                    if !items.as_array().is_some_and(|items| {
                        items.iter().any(|i| i["id"].as_str() == Some(selected))
                    }) {
                        self.task_selection.remove(&key);
                    }
                }
                self.frames
                    .insert(key, (frame, data, std::time::Instant::now()));
                return Ok(serde_json::json!({"accepted":true}));
            }
            Command::MuSurfacePublish {
                envelope,
                allowed_actions,
            } => {
                let envelope = *envelope;
                crate::mu_surface::validate_envelope(&envelope)?;
                for action in &allowed_actions {
                    crate::mu_surface::validate_allowed_action(action)?;
                }
                if allowed_actions.len() > 64 {
                    return Err("Mu surface ACL has too many actions".into());
                }
                let key = (envelope.project_id.clone(), envelope.page_id.clone());
                if let Some(state) = self.mu_surface_states.get_mut(&key) {
                    let _outcome = state.apply(envelope.clone())?;
                } else {
                    if envelope.delivery != crate::mu_surface::MuDelivery::Snapshot {
                        return Err("Mu delta requires a resync snapshot first".into());
                    }
                    let mut state = crate::mu_surface::MuSurfaceState::new(
                        &envelope.project_id,
                        &envelope.page_id,
                        &envelope.page_key,
                    )?;
                    let _outcome = state.apply(envelope.clone())?;
                    self.mu_surface_states.insert(key.clone(), state);
                }
                self.mu_surface_last.insert(key.clone(), envelope);
                self.mu_surface_allowed
                    .insert(key.clone(), allowed_actions.into_iter().collect());
                self.mu_surface_intent.remove(&key);
                self.mu_surface_last_key = Some(key);
                return Ok(serde_json::json!({"accepted": true}));
            }
            Command::SessionLaunch { request } => {
                let receipt = self
                    .sessions
                    .launch(&request, now_ms())
                    .map_err(|error| error.to_string())?;
                self.revision = next_revision;
                return serde_json::to_value(receipt).map_err(|error| error.to_string());
            }
            Command::SessionAttach { request } => {
                let receipt = self
                    .sessions
                    .attach(&request, now_ms())
                    .map_err(|error| error.to_string())?;
                self.revision = next_revision;
                return serde_json::to_value(receipt).map_err(|error| error.to_string());
            }
            Command::SessionDetach { request } => {
                let receipt = self
                    .sessions
                    .detach(&request, now_ms())
                    .map_err(|error| error.to_string())?;
                self.revision = next_revision;
                return serde_json::to_value(receipt).map_err(|error| error.to_string());
            }
            Command::SessionInspect => {
                return serde_json::to_value(self.sessions.projection(now_ms()))
                    .map_err(|error| error.to_string());
            }
            Command::ArcadeLaunch {
                game_id,
                host,
                port,
                app,
            } => {
                let request = canvas_core::arcade::launch_request(
                    &game_id,
                    &host,
                    port,
                    &app,
                    canvas_core::session_resource::DecodeProfile::default(),
                )?;
                let receipt = self
                    .sessions
                    .launch(&request, now_ms())
                    .map_err(|error| error.to_string())?;
                let mut value = serde_json::to_value(receipt).map_err(|error| error.to_string())?;
                value["launch_plan"]["intent_extras"]["canvas_launch_package"] =
                    serde_json::json!("com.limelight");
                value["launch_plan"]["intent_extras"]["canvas_launch_activity"] =
                    serde_json::json!("com.limelight.PcView");
                self.revision = next_revision;
                return Ok(value);
            }
            Command::ArcadeResolveLaunch {
                game_id,
                games,
                session,
                prefer_local,
                local_node,
            } => {
                let resolved = canvas_core::arcade::resolve_launch(
                    &games,
                    &game_id,
                    &session,
                    &local_node,
                    prefer_local,
                )?;
                let mut value = serde_json::json!({
                    "resolution": resolved,
                    "session": serde_json::Value::Null,
                });
                if let Some(request) = resolved.session_request() {
                    let receipt = self
                        .sessions
                        .launch(&request, now_ms())
                        .map_err(|error| error.to_string())?;
                    value["session"] =
                        serde_json::to_value(receipt).map_err(|error| error.to_string())?;
                    self.revision = next_revision;
                }
                return Ok(value);
            }
            Command::Inspect => {}
            Command::ReadDocument => {
                return serde_json::to_value(self.session.as_ref().and_then(Workspaces::document))
                    .map_err(|error| error.to_string());
            }
            command @ (Command::ReadPresentation | Command::WorkspacePresentation { .. }) => {
                let session = self.session.as_ref().ok_or("Endpoint has no catalog")?;
                let document = match command {
                    Command::WorkspacePresentation { name } => session.document_for(&name),
                    _ => session.document(),
                }
                .ok_or("Presentation workspace is not declared")?;
                let mut surfaces = std::collections::BTreeMap::new();
                for surface in &document.surfaces {
                    if let Some(snapshot) = self.workspace_surface_snapshot(document, &surface.id) {
                        surfaces.insert(surface.id.clone(), snapshot);
                    }
                }
                return Ok(serde_json::json!({
                    "schema_version": 1,
                    "owner": self.owner,
                    "revision": self.revision,
                    "document": document,
                    "surfaces": surfaces,
                }));
            }
            Command::WorkspaceRead { name } => {
                let session = self.session.as_ref().ok_or("Endpoint has no catalog")?;
                return serde_json::to_value(session.document_for(&name))
                    .map_err(|error| error.to_string());
            }
            Command::WorkspaceImport { document, activate } => {
                let session = self.session.as_mut().ok_or("Endpoint has no catalog")?;
                let changed = session.document_for(&document.project_id) != Some(document.as_ref());
                session.import_document(&document, activate)?;
                if changed {
                    self.frames
                        .retain(|(workspace, _), _| workspace != &document.id);
                    self.task_selection
                        .retain(|(workspace, _), _| workspace != &document.id);
                }
            }
            Command::Install {
                catalog,
                documents,
                selected,
            } => {
                if documents.len() > 64 {
                    return Err("Too many documents".into());
                }
                let mut next = Workspaces::from_catalog(
                    &serde_json::to_string(&catalog).map_err(|error| error.to_string())?,
                    &selected,
                )?;
                let mut ids = std::collections::BTreeSet::new();
                for document in documents {
                    if !ids.insert(document.project_id.clone()) {
                        return Err("Duplicate project document".into());
                    }
                    next.install_document(
                        &serde_json::to_string(&document).map_err(|error| error.to_string())?,
                    )?;
                }
                if next.document().is_none() {
                    return Err("Selected project has no document".into());
                }
                self.session = Some(next);
                self.frames.clear();
                self.task_selection.clear();
            }
            Command::WorkspaceSwitch { name } => {
                let session = self.session.as_mut().ok_or("Endpoint has no catalog")?;
                if session.document_for(&name).is_none() {
                    return Err("Project has no retained document".into());
                }
                session.select(Actor::Human, &name)?;
            }
            Command::WorkspacePages { pages } => {
                self.session
                    .as_mut()
                    .ok_or("Endpoint has no catalog")?
                    .set_pages(pages)?;
            }
            Command::WorkspacePage { index } => {
                self.session
                    .as_mut()
                    .ok_or("Endpoint has no catalog")?
                    .select_page(index)?;
            }
            Command::SetKioskRotation { paused } => {
                self.kiosk_rotation = Some(KioskRotationState {
                    paused,
                    revision: next_revision,
                });
            }
            Command::ApplyPatch { patch } => {
                let previous = self
                    .session
                    .as_ref()
                    .and_then(|session| session.document_by_id(&patch.workspace_id))
                    .cloned();
                self.session
                    .as_mut()
                    .ok_or("Endpoint has no catalog")?
                    .apply_document_patch(&patch)?;
                let current = self
                    .session
                    .as_ref()
                    .and_then(|session| session.document_by_id(&patch.workspace_id));
                let compatible = |id: &str| {
                    let old = previous
                        .as_ref()
                        .and_then(|d| d.surfaces.iter().find(|s| s.id == id));
                    let new = current
                        .as_ref()
                        .and_then(|d| d.surfaces.iter().find(|s| s.id == id));
                    let (
                        Some(crate::Surface {
                            content: crate::SurfaceContent::Widget { spec: old },
                            ..
                        }),
                        Some(crate::Surface {
                            content: crate::SurfaceContent::Widget { spec: new },
                            ..
                        }),
                    ) = (old, new)
                    else {
                        return false;
                    };
                    if old.data.source != new.data.source {
                        return false;
                    }
                    match (&old.kind, &new.kind) {
                        (
                            canvas_widgets::WidgetKind::SignalView { frame: a, .. },
                            canvas_widgets::WidgetKind::SignalView { frame: b, .. },
                        ) => a["view"] == b["view"],
                        (
                            canvas_widgets::WidgetKind::StatusList { .. },
                            canvas_widgets::WidgetKind::StatusList { .. },
                        ) => true,
                        _ => false,
                    }
                };
                self.frames.retain(|(workspace, id), _| {
                    workspace != &patch.workspace_id || compatible(id)
                });
                self.task_selection.retain(|(workspace, id), _| {
                    workspace != &patch.workspace_id || compatible(id)
                });
            }
        }
        if writes {
            self.revision = next_revision;
        }
        Ok(self.snapshot())
    }

    pub fn dispatch(&mut self, raw: &str) -> String {
        let result = if raw.len() > MAX_FRAME {
            Err("Presentation request exceeds limit".into())
        } else {
            serde_json::from_str::<Request>(raw)
                .map_err(|_| "Invalid presentation command".into())
                .and_then(|request| self.execute(request))
        };
        match result {
            Ok(data) => {
                serde_json::json!({"ok":true,"revision":self.revision,"data":data}).to_string()
            }
            Err(error) => {
                serde_json::json!({"ok":false,"revision":self.revision,"error":error}).to_string()
            }
        }
    }
}

fn surface_frame_expiry(refresh_ms: Option<u64>) -> std::time::Duration {
    std::time::Duration::from_millis(refresh_ms.map_or(3000, |ms| {
        ms.saturating_mul(3)
            .saturating_add(1000)
            .clamp(3000, 300000)
    }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn completed_sample_signal_is_retained_without_a_live_heartbeat() {
        let mut endpoint = super::Endpoint::new("firetv-omni");
        let mut request: super::Request = serde_json::from_str(include_str!(
            "../../../config/deploy/firetv/workspaces.json"
        ))
        .unwrap();
        let super::Command::Install { documents, .. } = &mut request.command else {
            panic!()
        };
        documents[0].surfaces[1].content=crate::SurfaceContent::Widget {spec:canvas_widgets::WidgetSpec::from_json(br#"{"schema_version":2,"id":"reference","kind":"signal_view","title":"Completed owner reference","frame":{"view":"scope","range":{"minimum":0,"maximum":5.5},"samples":[0,1,5]},"data":{"state":"ready","provenance":"sample","source":"Completed owner simulation"}}"#).unwrap()};
        endpoint.execute(request).unwrap();
        let sample = endpoint.surface_snapshot("clock").unwrap();
        assert_eq!(sample["data"]["state"], "ready");
        assert!(sample["data"]["observed_at"].is_null());
        let restored =
            super::Endpoint::restore("firetv-omni", &endpoint.checkpoint().to_string()).unwrap();
        assert_eq!(restored.surface_snapshot("clock").unwrap(), sample);
        let session = endpoint.session.as_mut().unwrap();
        let mut document = session.document().unwrap().clone();
        let crate::SurfaceContent::Widget { spec } = &mut document.surfaces[1].content else {
            panic!()
        };
        spec.data.provenance = canvas_widgets::Provenance::Live;
        document.revision += 1;
        session.import_document(&document, false).unwrap();
        assert_eq!(
            endpoint.surface_snapshot("clock").unwrap()["data"]["state"],
            "no_data"
        );
    }
    #[test]
    fn background_presentation_is_scoped_and_does_not_select_workspace() {
        let mut endpoint = Endpoint::new("firetv-omni");
        let mut install: Request = serde_json::from_str(include_str!(
            "../../../config/deploy/firetv/workspaces.json"
        ))
        .unwrap();
        let Command::Install { documents, .. } = &mut install.command else {
            panic!()
        };
        documents[0].surfaces[1].content = crate::SurfaceContent::Widget {
            spec: canvas_widgets::WidgetSpec::from_json(br#"{"schema_version":2,"id":"clock","kind":"status_list","title":"Waiting","nodes":[]}"#).unwrap()
        };
        let mut other = documents[0].clone();
        other.id = "tv-clock".into();
        other.project_id = "clock".into();
        documents.retain(|document| document.project_id != "clock");
        documents.push(other);
        endpoint.execute(install).unwrap();
        let saved = endpoint.checkpoint();
        let frame = serde_json::json!({"title":"Background owner","nodes":[]});
        endpoint
            .execute(Request {
                schema_version: 1,
                request_id: "background-frame".into(),
                expected_revision: None,
                command: Command::SurfaceSnapshot {
                    workspace_id: "tv-clock".into(),
                    surface_id: "clock".into(),
                    frame: frame.clone(),
                    data: Default::default(),
                },
            })
            .unwrap();
        let read = |name: &str| Request {
            schema_version: 1,
            request_id: "named-read".into(),
            expected_revision: None,
            command: Command::WorkspacePresentation { name: name.into() },
        };
        let background = endpoint.execute(read("clock")).unwrap();
        assert_eq!(background["surfaces"]["clock"]["frame"], frame);
        assert_eq!(endpoint.checkpoint(), saved);
        assert_ne!(
            endpoint.execute(read("television")).unwrap()["surfaces"]["clock"]["frame"],
            frame
        );
        assert!(endpoint.execute(read("not-declared")).is_err());
        let document = endpoint
            .session
            .as_ref()
            .unwrap()
            .document_for("clock")
            .unwrap()
            .clone();
        endpoint
            .execute(Request {
                schema_version: 1,
                request_id: "background-layout".into(),
                expected_revision: Some(endpoint.revision),
                command: Command::ApplyPatch {
                    patch: WorkspacePatch {
                        schema_version: 1,
                        workspace_id: document.id,
                        base_revision: document.revision,
                        revision: document.revision + 1,
                        operations: vec![crate::PatchOperation::SetFocus {
                            surface_id: Some("clock".into()),
                        }],
                    },
                },
            })
            .unwrap();
        assert_eq!(
            endpoint.snapshot()["catalog"]["selected_project"],
            "television"
        );
        assert_eq!(
            endpoint.execute(read("clock")).unwrap()["surfaces"]["clock"]["frame"],
            frame
        );
        endpoint
            .execute(Request {
                schema_version: 1,
                request_id: "switch".into(),
                expected_revision: Some(endpoint.revision),
                command: Command::WorkspaceSwitch {
                    name: "clock".into(),
                },
            })
            .unwrap();
        assert_eq!(endpoint.surface_snapshot("clock").unwrap()["frame"], frame);
        let restored =
            Endpoint::restore("firetv-omni", &endpoint.checkpoint().to_string()).unwrap();
        assert_eq!(
            restored.surface_snapshot("clock").unwrap()["data"]["state"],
            "no_data"
        );
    }

    #[test]
    fn task_navigation_survives_refresh_but_not_removed_identity_or_restart() {
        let mut endpoint = Endpoint::new("firetv-omni");
        let mut request: Request = serde_json::from_str(include_str!(
            "../../../config/deploy/firetv/workspaces.json"
        ))
        .unwrap();
        let Command::Install { documents, .. } = &mut request.command else {
            panic!()
        };
        documents[0].surfaces[1].content=crate::SurfaceContent::Widget { spec: canvas_widgets::WidgetSpec::from_json(br#"{"schema_version":2,"id":"tasks","kind":"signal_view","title":"Tasks","refresh_ms":2000,"frame":{"view":"task_deck","panel":{"items":[],"fresh":false}}}"#).unwrap() };
        endpoint.execute(request).unwrap();
        let before = endpoint.checkpoint();
        let a = serde_json::json!({"id":"a","project":"Canvas","title":"Task A","meta":"neo","state":"active"});
        let b = serde_json::json!({"id":"b","project":"Bus","title":"Task B","meta":"neo","state":"input"});
        let snapshot = |items: Vec<serde_json::Value>| Request {
            schema_version: 1,
            request_id: "tasks".into(),
            expected_revision: None,
            command: Command::SurfaceSnapshot {
                workspace_id: "tv-television".into(),
                surface_id: "clock".into(),
                frame: serde_json::json!({"view":"task_deck","panel":{"items":items,"fresh":true}}),
                data: Default::default(),
            },
        };
        endpoint
            .execute(snapshot(vec![a.clone(), b.clone()]))
            .unwrap();
        let navigate = |action| Request {
            schema_version: 1,
            request_id: "navigation".into(),
            expected_revision: None,
            command: Command::SurfaceNavigate {
                surface_id: "clock".into(),
                action,
            },
        };
        endpoint
            .execute(navigate(fpl_gfx::panels::TaskNavigation::Open))
            .unwrap();
        endpoint.execute(snapshot(vec![b, a.clone()])).unwrap();
        assert_eq!(
            endpoint.surface_snapshot("clock").unwrap()["frame"]["panel"]["selected"],
            "a"
        );
        assert_eq!(endpoint.checkpoint(), before);
        let presentation = endpoint
            .execute(Request {
                schema_version: 1,
                request_id: "mirror-read".into(),
                expected_revision: None,
                command: Command::ReadPresentation,
            })
            .unwrap();
        assert_eq!(presentation["owner"], "firetv-omni");
        assert_eq!(
            presentation["surfaces"]["clock"]["frame"]["panel"]["selected"],
            "a"
        );
        assert_eq!(
            presentation["surfaces"]["clock"]["frame"]["panel"]["expanded"],
            true
        );
        assert_eq!(endpoint.checkpoint(), before);
        let doc = endpoint.session.as_ref().unwrap().document().unwrap();
        let patch = WorkspacePatch {
            schema_version: 1,
            workspace_id: doc.id.clone(),
            base_revision: doc.revision,
            revision: doc.revision + 1,
            operations: vec![crate::PatchOperation::SetFocus {
                surface_id: Some("clock".into()),
            }],
        };
        endpoint
            .execute(Request {
                schema_version: 1,
                request_id: "layout-only".into(),
                expected_revision: Some(endpoint.revision),
                command: Command::ApplyPatch { patch },
            })
            .unwrap();
        assert_eq!(
            endpoint.surface_snapshot("clock").unwrap()["frame"]["panel"]["selected"],
            "a"
        );
        assert!(
            endpoint
                .frames
                .contains_key(&("tv-television".into(), "clock".into()))
        );
        endpoint
            .frames
            .get_mut(&("tv-television".into(), "clock".into()))
            .unwrap()
            .2 = std::time::Instant::now() - std::time::Duration::from_secs(4);
        assert_ne!(
            endpoint.surface_snapshot("clock").unwrap()["data"]["state"],
            "stale"
        );
        endpoint
            .frames
            .get_mut(&("tv-television".into(), "clock".into()))
            .unwrap()
            .2 = std::time::Instant::now() - std::time::Duration::from_secs(8);
        assert_eq!(
            endpoint.surface_snapshot("clock").unwrap()["frame"]["panel"]["fresh"],
            false
        );
        let presentation = endpoint
            .execute(Request {
                schema_version: 1,
                request_id: "mirror-expired".into(),
                expected_revision: None,
                command: Command::ReadPresentation,
            })
            .unwrap();
        assert_eq!(presentation["surfaces"]["clock"]["data"]["state"], "stale");
        assert_eq!(
            presentation["surfaces"]["clock"]["frame"]["panel"]["fresh"],
            false
        );
        endpoint.execute(snapshot(vec![])).unwrap();
        endpoint.execute(snapshot(vec![a])).unwrap();
        assert!(
            endpoint.surface_snapshot("clock").unwrap()["frame"]["panel"]["selected"].is_null()
        );
        assert!(
            Endpoint::restore("firetv-omni", &before.to_string())
                .unwrap()
                .task_selection
                .is_empty()
        );
        let doc = endpoint.session.as_ref().unwrap().document().unwrap();
        let mut surface = doc.surfaces[1].clone();
        if let crate::SurfaceContent::Widget { spec } = &mut surface.content {
            spec.data.source = Some("unibus:other-owner".into());
        }
        let patch = WorkspacePatch {
            schema_version: 1,
            workspace_id: doc.id.clone(),
            base_revision: doc.revision,
            revision: doc.revision + 1,
            operations: vec![crate::PatchOperation::UpsertSurface { surface }],
        };
        endpoint
            .execute(Request {
                schema_version: 1,
                request_id: "new-source".into(),
                expected_revision: Some(endpoint.revision),
                command: Command::ApplyPatch { patch },
            })
            .unwrap();
        assert!(
            !endpoint
                .frames
                .contains_key(&("tv-television".into(), "clock".into()))
        );
    }
    #[test]
    fn map_navigation_survives_updates_without_persisting_or_resurrecting_selection() {
        let mut endpoint = Endpoint::new("firetv-omni");
        let mut request: Request = serde_json::from_str(include_str!(
            "../../../config/deploy/firetv/workspaces.json"
        ))
        .unwrap();
        let Command::Install { documents, .. } = &mut request.command else {
            panic!()
        };
        let frame = serde_json::json!({"view":"geo_map","map":{"extent":{"south_deg":46.0,"north_deg":49.0,"west_deg":-124.0,"east_deg":-121.0},"markers":[{"id":"adsb:one","label":"ONE","latitude_deg":47.0,"longitude_deg":-123.0,"role":"primary"}],"paths":[],"selected":null}});
        documents[0].surfaces[1].content = crate::SurfaceContent::Widget { spec:canvas_widgets::WidgetSpec::from_json(&serde_json::to_vec(&serde_json::json!({"schema_version":2,"id":"clock","kind":"signal_view","title":"Map","frame":frame})).unwrap()).unwrap() };
        endpoint.execute(request).unwrap();
        let before = endpoint.checkpoint();
        let refresh = |frame| Request {
            schema_version: 1,
            request_id: "map-refresh".into(),
            expected_revision: None,
            command: Command::SurfaceSnapshot {
                workspace_id: "tv-television".into(),
                surface_id: "clock".into(),
                frame,
                data: Default::default(),
            },
        };
        endpoint.execute(refresh(frame.clone())).unwrap();
        endpoint
            .execute(Request {
                schema_version: 1,
                request_id: "map-focus".into(),
                expected_revision: None,
                command: Command::SurfaceNavigate {
                    surface_id: "clock".into(),
                    action: fpl_gfx::panels::TaskNavigation::Focus,
                },
            })
            .unwrap();
        endpoint.execute(refresh(frame.clone())).unwrap();
        assert_eq!(
            endpoint.surface_snapshot("clock").unwrap()["frame"]["map"]["selected"],
            "adsb:one"
        );
        assert_eq!(endpoint.checkpoint(), before);
        let mut empty = frame.clone();
        empty["map"]["markers"] = serde_json::json!([]);
        endpoint.execute(refresh(empty)).unwrap();
        endpoint.execute(refresh(frame)).unwrap();
        assert!(endpoint.surface_snapshot("clock").unwrap()["frame"]["map"]["selected"].is_null());
    }
    #[test]
    fn frame_expiry_tracks_refresh_and_bounds_jitter_budget() {
        assert_eq!(super::surface_frame_expiry(None).as_millis(), 3000);
        assert_eq!(super::surface_frame_expiry(Some(33)).as_millis(), 3000);
        assert_eq!(super::surface_frame_expiry(Some(2000)).as_millis(), 7000);
        assert_eq!(super::surface_frame_expiry(Some(30000)).as_millis(), 91000);
        assert_eq!(
            super::surface_frame_expiry(Some(u64::MAX)).as_millis(),
            300000
        );
    }
    use super::*;
    #[test]
    fn observer_is_transient_and_does_not_require_a_workspace() {
        let mut endpoint = Endpoint::new("firetv-omni");
        let before = endpoint.checkpoint();
        let frame = crate::observer::Frame {
            source: "state-producer".into(),
            session: "session".into(),
            revision: 1,
            activity: fpl_gfx::reactor::Activity::Thinking,
            ttl_ms: 1000,
            caption: None,
            playback_level: None,
        };
        endpoint
            .execute(Request {
                schema_version: 1,
                request_id: "observer".into(),
                expected_revision: None,
                command: Command::ObserverFrame {
                    frame: Some(frame.clone()),
                },
            })
            .unwrap();
        assert_eq!(endpoint.observer_frame(), Some(&frame));
        assert_eq!(endpoint.checkpoint(), before);
        endpoint
            .execute(Request {
                schema_version: 1,
                request_id: "clear".into(),
                expected_revision: None,
                command: Command::ObserverFrame { frame: None },
            })
            .unwrap();
        assert!(endpoint.observer_frame().is_none());
        assert_eq!(endpoint.checkpoint(), before);
    }
    #[test]
    fn named_views_are_revision_bound_and_invalid_selection_is_atomic() {
        let mut endpoint = Endpoint::new("firetv-omni");
        let request: Request = serde_json::from_str(include_str!(
            "../../../config/deploy/firetv/workspaces.json"
        ))
        .unwrap();
        endpoint.execute(request).unwrap();
        let layout = endpoint
            .session
            .as_ref()
            .unwrap()
            .document()
            .unwrap()
            .layout
            .clone();
        endpoint
            .execute(Request {
                schema_version: 1,
                request_id: "views".into(),
                expected_revision: Some(endpoint.revision),
                command: Command::WorkspacePages {
                    pages: vec![crate::Page {
                        name: "Routing".into(),
                        layout,
                    }],
                },
            })
            .unwrap();
        let revision = endpoint.revision;
        assert!(
            endpoint
                .execute(Request {
                    schema_version: 1,
                    request_id: "stale".into(),
                    expected_revision: Some(revision - 1),
                    command: Command::WorkspacePage { index: 1 }
                })
                .is_err()
        );
        endpoint
            .execute(Request {
                schema_version: 1,
                request_id: "select".into(),
                expected_revision: Some(revision),
                command: Command::WorkspacePage { index: 1 },
            })
            .unwrap();
        assert_eq!(
            endpoint
                .session
                .as_ref()
                .unwrap()
                .document()
                .unwrap()
                .active_page_name(),
            "Routing"
        );
        let before = endpoint.snapshot();
        assert!(
            endpoint
                .execute(Request {
                    schema_version: 1,
                    request_id: "invalid".into(),
                    expected_revision: Some(endpoint.revision),
                    command: Command::WorkspacePage { index: 99 }
                })
                .is_err()
        );
        assert_eq!(endpoint.snapshot(), before);
    }
    #[test]
    fn header_slot_is_declared_transient_and_has_owner_freshness() {
        let mut endpoint = Endpoint::new("firetv-omni");
        let mut request: Request = serde_json::from_str(include_str!(
            "../../../config/deploy/firetv/workspaces.json"
        ))
        .unwrap();
        let Command::Install { documents, .. } = &mut request.command else {
            panic!()
        };
        let mut header = documents[0].surfaces[1].clone();
        header.id = HEADER_SURFACE_ID.into();
        header.content = crate::SurfaceContent::Widget { spec: canvas_widgets::WidgetSpec::from_json(br#"{"schema_version":2,"id":"workspace-header","kind":"status_list","title":"Waiting","nodes":[]}"#).unwrap() };
        documents[0].surfaces.push(header);
        endpoint.execute(request).unwrap();
        assert_eq!(endpoint.snapshot()["header"]["data"]["state"], "no_data");
        let saved = endpoint.checkpoint();
        endpoint
            .execute(Request {
                schema_version: 1,
                request_id: "header".into(),
                expected_revision: None,
                command: Command::SurfaceSnapshot {
                    workspace_id: "tv-television".into(),
                    surface_id: HEADER_SURFACE_ID.into(),
                    frame: serde_json::json!({"title":"Album · Song","nodes":[]}),
                    data: canvas_widgets::WidgetData {
                        state: canvas_widgets::WidgetDataState::Ready,
                        ..Default::default()
                    },
                },
            })
            .unwrap();
        assert_eq!(
            endpoint.snapshot()["header"]["frame"]["title"],
            "Album · Song"
        );
        assert_eq!(endpoint.checkpoint(), saved);
        endpoint
            .frames
            .get_mut(&("tv-television".into(), HEADER_SURFACE_ID.into()))
            .unwrap()
            .2 = std::time::Instant::now() - std::time::Duration::from_secs(4);
        assert_eq!(endpoint.snapshot()["header"]["data"]["state"], "stale");
        let restored = Endpoint::restore("firetv-omni", &saved.to_string()).unwrap();
        assert_eq!(restored.snapshot()["header"]["data"]["state"], "no_data");
    }
    #[test]
    fn status_snapshots_are_live_not_saved_and_expire() {
        let mut endpoint = Endpoint::new("firetv-omni");
        let mut request: Request = serde_json::from_str(include_str!(
            "../../../config/deploy/firetv/workspaces.json"
        ))
        .unwrap();
        let Command::Install { documents, .. } = &mut request.command else {
            panic!()
        };
        documents[0].surfaces[1].content = crate::SurfaceContent::Widget {
            spec: canvas_widgets::WidgetSpec::from_json(br#"{"schema_version":2,"id":"status","kind":"status_list","title":"Studio","nodes":[]}"#).unwrap()
        };
        endpoint.execute(request).unwrap();
        let saved = endpoint.checkpoint();
        let frame = serde_json::json!({"title":"Output","nodes":[{"label":"Main","state":"good","detail":"Connected"}]});
        endpoint
            .execute(Request {
                schema_version: 1,
                request_id: "status".into(),
                // Transient frames stay valid across navigation revisions;
                // selected workspace and declared surface still gate ingress.
                expected_revision: Some(1),
                command: Command::SurfaceSnapshot {
                    workspace_id: "tv-television".into(),
                    surface_id: "clock".into(),
                    frame: frame.clone(),
                    data: Default::default(),
                },
            })
            .unwrap();
        assert_eq!(endpoint.checkpoint(), saved);
        assert_eq!(
            endpoint.snapshot()["document"]["surfaces"][1]["content"]["spec"]["nodes"],
            frame["nodes"]
        );
        endpoint
            .frames
            .get_mut(&("tv-television".into(), "clock".into()))
            .unwrap()
            .2 = std::time::Instant::now() - std::time::Duration::from_secs(4);
        assert_eq!(
            endpoint.snapshot()["document"]["surfaces"][1]["content"]["spec"]["data"]["state"],
            "stale"
        );
        let restored = Endpoint::restore("firetv-omni", &saved.to_string()).unwrap();
        assert_eq!(
            restored.surface_snapshot("clock").unwrap()["data"]["state"],
            "no_data"
        );
        assert!(
            restored.surface_snapshot("clock").unwrap()["frame"]["nodes"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }
    #[test]
    fn transient_frames_do_not_rewrite_documents_or_survive_restart() {
        let mut endpoint = Endpoint::new("firetv-omni");
        let mut request: Request = serde_json::from_str(include_str!(
            "../../../config/deploy/firetv/workspaces.json"
        ))
        .unwrap();
        let Command::Install { documents, .. } = &mut request.command else {
            panic!()
        };
        let surface = &mut documents[0].surfaces[1];
        surface.content = crate::SurfaceContent::Widget { spec: canvas_widgets::WidgetSpec::from_json(
            br#"{"schema_version":2,"id":"signal","kind":"signal_view","title":"Scope","frame":{"view":"scope","range":{"minimum":-1,"maximum":1},"samples":[]}}"#).unwrap() };
        endpoint.execute(request).unwrap();
        let before = endpoint.checkpoint();
        let frame = serde_json::json!({"view":"scope","range":{"minimum":-1,"maximum":1},"samples":[0,1,0]});
        endpoint
            .execute(Request {
                schema_version: 1,
                request_id: "frame".into(),
                expected_revision: Some(2),
                command: Command::SurfaceSnapshot {
                    workspace_id: "tv-television".into(),
                    surface_id: "clock".into(),
                    frame: frame.clone(),
                    data: Default::default(),
                },
            })
            .unwrap();
        assert_eq!(endpoint.checkpoint(), before);
        assert_eq!(endpoint.surface_snapshot("clock").unwrap()["frame"], frame);
        endpoint
            .frames
            .get_mut(&("tv-television".into(), "clock".into()))
            .unwrap()
            .2 = std::time::Instant::now() - std::time::Duration::from_secs(4);
        assert_eq!(
            endpoint.surface_snapshot("clock").unwrap()["data"]["state"],
            "stale"
        );
        let restored = Endpoint::restore("firetv-omni", &before.to_string()).unwrap();
        assert_eq!(
            restored.surface_snapshot("clock").unwrap()["data"]["state"],
            "no_data"
        );
        assert!(
            endpoint
                .execute(Request {
                    schema_version: 1,
                    request_id: "wrong".into(),
                    expected_revision: Some(2),
                    command: Command::SurfaceSnapshot {
                        workspace_id: "other".into(),
                        surface_id: "clock".into(),
                        frame,
                        data: Default::default()
                    }
                })
                .is_err()
        );
        assert_eq!(endpoint.checkpoint(), before);
    }
    #[test]
    fn restore_accepts_legacy_ambient_room_checkpoint() {
        let endpoint = Endpoint::restore(
            "firetv-omni",
            r#"{"schema_version":1,"owner":"firetv-omni","revision":18550,"projection":null,"ambient_room":"main_room"}"#,
        )
        .expect("legacy checkpoint should restore");
        assert_eq!(endpoint.snapshot()["revision"], 18550);
    }

    #[test]
    fn real_tv_install_switch_patch_and_restart_use_one_session() {
        let mut endpoint = Endpoint::new("firetv-omni");
        let raw = include_str!("../../../config/deploy/firetv/workspaces.json");
        let request: Request = serde_json::from_str(raw).unwrap();
        endpoint.execute(request).unwrap();
        assert_eq!(
            endpoint.snapshot()["catalog"]["selected_project"],
            "television"
        );
        let before = endpoint.checkpoint();
        let stale = Request {
            schema_version: 1,
            request_id: "stale".into(),
            expected_revision: Some(1),
            command: Command::WorkspaceSwitch {
                name: "clock".into(),
            },
        };
        assert!(endpoint.execute(stale).is_err());
        assert_eq!(endpoint.checkpoint(), before);
        endpoint
            .execute(Request {
                schema_version: 1,
                request_id: "switch".into(),
                expected_revision: Some(2),
                command: Command::WorkspaceSwitch {
                    name: "clock".into(),
                },
            })
            .unwrap();
        let saved = endpoint.checkpoint().to_string();
        let restored = Endpoint::restore("firetv-omni", &saved).unwrap();
        assert_eq!(restored.snapshot(), endpoint.snapshot());
        assert_eq!(restored.snapshot()["catalog"]["selected_project"], "clock");
        assert!(Endpoint::restore("neo", &saved).is_err());
        assert!(Endpoint::restore("firetv-omni", "{}").is_err());
    }
    #[test]
    fn session_launch_attach_detach_is_revision_bound_and_restores_detached() {
        use canvas_core::session_resource::{
            AttachMode, AttachRequest, ControllerProfile, DecodeProfile, DetachRequest,
            LaunchRequest, ResourceScope, Transport,
        };
        let mut endpoint = Endpoint::new("firetv-omni");
        let scope = ResourceScope {
            desktop_id: "fpl".into(),
            project_id: "television".into(),
            resource_kind: "stream".into(),
            resource_id: "komo4".into(),
            revision: Some(1),
            content_id: None,
        };
        let launch = LaunchRequest {
            schema_version: 1,
            request_id: "launch".into(),
            scope: scope.clone(),
            transport: Transport::Hls {
                url: "http://192.168.2.67:18089/komo4.m3u8".into(),
            },
            decode: DecodeProfile::default(),
            adapter_id: "firetv-hls-native".into(),
            controllers: vec![ControllerProfile::TvRemote, ControllerProfile::Gamepad],
            lease_ms: Some(60_000),
        };
        let receipt = endpoint
            .execute(Request {
                schema_version: 1,
                request_id: "launch".into(),
                expected_revision: Some(1),
                command: Command::SessionLaunch {
                    request: launch.clone(),
                },
            })
            .unwrap();
        assert_eq!(receipt["created"], true);
        assert_eq!(receipt["launch_plan"]["package"], "dev.fpl.canvas.tv");
        assert_eq!(
            receipt["launch_plan"]["intent_extras"]["canvas_session_id"],
            receipt["session"]["id"]
        );
        assert_eq!(endpoint.revision, 2);
        assert_eq!(
            endpoint.snapshot()["sessions"]["sessions"][0]["state"],
            "ready"
        );
        let session_id = receipt["session"]["id"].as_str().unwrap().to_owned();

        let attached = endpoint
            .execute(Request {
                schema_version: 1,
                request_id: "attach".into(),
                expected_revision: Some(2),
                command: Command::SessionAttach {
                    request: AttachRequest {
                        schema_version: 1,
                        request_id: "attach".into(),
                        session_id: session_id.clone(),
                        generation: 1,
                        controller: ControllerProfile::Gamepad,
                        mode: AttachMode::Controller,
                        takeover: false,
                        observed_controller_epoch: None,
                        lease_ms: Some(60_000),
                    },
                },
            })
            .unwrap();
        assert_eq!(attached["binding"]["profile"], "gamepad");
        assert!(
            attached["actions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|a| a == "dpad_up")
        );
        assert_eq!(endpoint.revision, 3);
        let binding_id = attached["binding"]["id"].as_str().unwrap().to_owned();

        let detached = endpoint
            .execute(Request {
                schema_version: 1,
                request_id: "detach".into(),
                expected_revision: Some(3),
                command: Command::SessionDetach {
                    request: DetachRequest {
                        schema_version: 1,
                        request_id: "detach".into(),
                        session_id: session_id.clone(),
                        generation: 1,
                        binding_id: Some(binding_id),
                        all_controllers: false,
                    },
                },
            })
            .unwrap();
        assert_eq!(detached["session"]["state"], "detached");

        let restored =
            Endpoint::restore("firetv-omni", &endpoint.checkpoint().to_string()).unwrap();
        let session = &restored.snapshot()["sessions"]["sessions"][0];
        assert_eq!(session["id"], session_id);
        assert_eq!(session["state"], "detached");
        assert_eq!(session["recovered"], true);
        assert!(session["controllers"].as_array().unwrap().is_empty());

        assert!(
            endpoint
                .execute(Request {
                    schema_version: 1,
                    request_id: "stale".into(),
                    expected_revision: Some(1),
                    command: Command::SessionLaunch { request: launch },
                })
                .is_err()
        );
        assert_eq!(endpoint.revision, 4);
    }

    #[test]
    fn stale_mutations_and_unsupported_commands_leave_target_unchanged() {
        let mut endpoint = Endpoint::new("tv");
        assert!(
            endpoint
                .execute(Request {
                    schema_version: 1,
                    request_id: "test".into(),
                    expected_revision: None,
                    command: Command::WorkspaceSwitch {
                        name: "studio".into()
                    }
                })
                .is_err()
        );
        assert_eq!(endpoint.snapshot()["revision"], 1);
        assert!(
            !serde_json::from_str::<serde_json::Value>(&endpoint.dispatch(
                r#"{"schema_version":1,"request_id":"test","command":{"command":"shutdown"}}"#
            ))
            .unwrap()["ok"]
                .as_bool()
                .unwrap()
        );
        assert_eq!(endpoint.snapshot()["owner"], "tv");
    }
    #[test]
    fn arcade_multistore_resolution_returns_typed_launch_plan() {
        let games = r#"{
          "schema":"canvas.arcade.games.v2",
          "source":"fixture:endpoint@1",
          "metadata_only":true,
          "games":[
            {"id":"fixture-epic","title":"Fixture Epic","platform":"Windows",
             "license":"NOASSERTION","store":"epic","authorization":"account-authorization-required",
             "controller":"gamepad","app":"Fixture Epic",
             "content":{"kind":"proton","reference":"/fixture/game.exe",
                        "save_root":"/fixture/saves","prefix":"/fixture/prefix",
                        "launch_adapter":"proton"}}
          ]
        }"#;
        let session = r#"{
          "schema":"fungos.sunshine.session.v1",
          "state":"running",
          "host":{"name":"agora-one","instance":"arcade"},
          "endpoints":[{"class":"lan","host":"192.168.2.67","port":48989}],
          "capture":{"backend":"x11","display":":94"},
          "video":{"resolution":"1920x1080","fps":60},
          "capabilities":["moonlight","gpu.lease","saves.persistent","display.local"],
          "gpu_lease":{"kind":"nvenc-session","exclusive":true,"ttl_ms":180000},
          "apps":[{"name":"Fixture Epic","game_ids":["fixture-epic"],
                   "command":["/host/bin/canvas-game-launch","proton","/fixture/prefix","/fixture/game.exe"],
                   "launch_adapter":"proton","controller":"gamepad"}]
        }"#;
        let mut endpoint = Endpoint::new("fixture");
        let reply = endpoint
            .execute(Request {
                schema_version: 1,
                request_id: "arcade-resolve".into(),
                expected_revision: Some(1),
                command: Command::ArcadeResolveLaunch {
                    game_id: "fixture-epic".into(),
                    games: canvas_core::arcade::GameCatalog::parse(games).unwrap(),
                    session: canvas_core::arcade::HostBinding::from_session_json(session).unwrap(),
                    prefer_local: false,
                    local_node: "agora-one".into(),
                },
            })
            .unwrap();
        assert_eq!(reply["resolution"]["launch_adapter"], "proton");
        assert_eq!(reply["resolution"]["content_kind"], "proton");
        assert_eq!(reply["resolution"]["gpu_lease"]["kind"], "nvenc-session");
        assert_eq!(reply["resolution"]["backend"], "moonlight");
        assert_eq!(
            reply["session"]["launch_plan"]["package"],
            "dev.fpl.canvas.tv"
        );
    }
    #[test]
    fn mu_surface_publish_snapshot_delta_and_intent_acl() {
        use crate::mu_surface::{
            CONTRACT_VERSION, ENVELOPE_SCHEMA, MuDelivery, MuFreshness, MuFreshnessState,
            MuSurfaceEnvelope, MuWidget,
        };
        let mut endpoint = super::Endpoint::new("firetv-omni");
        let widget = MuWidget {
            id: "summary".into(),
            key: "fpl/mycelium/project/overview/summary".into(),
            contract: "soil.mu.status_list.v1".into(),
            spec: serde_json::json!({
                "schema": "soil.mu.status_list.v1",
                "kind": "status_list",
                "title": "Summary",
                "nodes": [{"label": "Open", "state": "good", "detail": "338"}]
            }),
        };
        let snapshot = MuSurfaceEnvelope {
            schema: ENVELOPE_SCHEMA.into(),
            contract_version: CONTRACT_VERSION,
            delivery: MuDelivery::Snapshot,
            base_revision: None,
            project_id: "mycelium".into(),
            page_id: "overview".into(),
            page_key: "fpl/mycelium/project/overview".into(),
            revision: 1,
            source: "dev-origin".into(),
            freshness: MuFreshness::live("2026-12-18T21:00:00Z"),
            widgets: vec![widget.clone()],
            removed: vec![],
        };
        endpoint
            .execute(super::Request {
                schema_version: 1,
                request_id: "mu-snapshot".into(),
                expected_revision: Some(endpoint.revision),
                command: super::Command::MuSurfacePublish {
                    envelope: Box::new(snapshot),
                    allowed_actions: vec!["page.overview".into()],
                },
            })
            .unwrap();
        assert_eq!(endpoint.snapshot()["mu_surface"]["revision"], 1);
        assert_eq!(
            endpoint.snapshot()["mu_surface"]["snapshot"]["delivery"],
            "snapshot"
        );

        let delta = MuSurfaceEnvelope {
            schema: ENVELOPE_SCHEMA.into(),
            contract_version: CONTRACT_VERSION,
            delivery: MuDelivery::Delta,
            base_revision: Some(1),
            project_id: "mycelium".into(),
            page_id: "overview".into(),
            page_key: "fpl/mycelium/project/overview".into(),
            revision: 2,
            source: "dev-origin".into(),
            freshness: MuFreshness {
                state: MuFreshnessState::Live,
                observed_at: Some("2026-12-18T21:00:01Z".into()),
                read_at: Some("2026-12-18T21:00:02Z".into()),
                stale: false,
                reason: None,
            },
            widgets: vec![MuWidget {
                id: "summary".into(),
                key: "fpl/mycelium/project/overview/summary".into(),
                contract: "soil.mu.status_list.v1".into(),
                spec: serde_json::json!({
                    "schema": "soil.mu.status_list.v1",
                    "kind": "status_list",
                    "title": "Summary",
                    "nodes": [{"label": "Open", "state": "good", "detail": "339"}]
                }),
            }],
            removed: vec![],
        };
        endpoint
            .execute(super::Request {
                schema_version: 1,
                request_id: "mu-delta".into(),
                expected_revision: Some(endpoint.revision),
                command: super::Command::MuSurfacePublish {
                    envelope: Box::new(delta),
                    allowed_actions: vec!["page.overview".into()],
                },
            })
            .unwrap();
        let projection = endpoint.snapshot();
        assert_eq!(projection["mu_surface"]["revision"], 2);
        assert_eq!(projection["mu_surface"]["envelope"]["delivery"], "delta");
        assert_eq!(
            projection["mu_surface"]["snapshot"]["widgets"][0]["spec"]["nodes"][0]["detail"],
            "339"
        );

        let allowed = endpoint
            .mu_surface_intent(
                r#"{"schema":"canvas.mu_surface.intent@1","contract_version":1,"project_id":"mycelium","page_id":"overview","page_key":"fpl/mycelium/project/overview","action":"action","target":"page.overview","params":{"key":"ArrowRight"},"request_id":"dpad-1"}"#,
            )
            .unwrap();
        assert_eq!(allowed["accepted"], true);
        let denied = endpoint
            .mu_surface_intent(
                r#"{"schema":"canvas.mu_surface.intent@1","contract_version":1,"project_id":"mycelium","page_id":"overview","page_key":"fpl/mycelium/project/overview","action":"action","target":"shell.exec","params":{},"request_id":"bad-1"}"#,
            )
            .unwrap();
        assert_eq!(denied["accepted"], false);
        assert_eq!(
            endpoint.snapshot()["mu_surface"]["intent"]["accepted"],
            false
        );
    }

}
