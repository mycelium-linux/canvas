//! Minimal project focus switching for Canvas.
//!
//! The renderer keeps one live document per project. A focus switch returns a
//! small plan rather than performing I/O: the stable project reference, the
//! restored layout/page/focus, only the surfaces that are visible now, and the
//! surfaces that can be parked. A monotonic token makes a late hydration result
//! from the previous project harmless.

use canvas_core::Actor;
use serde::{Deserialize, Serialize};

use crate::Layout;
use std::collections::{BTreeMap, BTreeSet};

use crate::session::Workspaces;

/// Stable identity used by the project switcher and by folder state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectRef {
    pub id: String,
    pub name: String,
    /// Stable desktop identity that scopes the project, when the caller has
    /// one. Theseus project refs are `project:<desktop>:<project>`; renderers
    /// that only know a catalog project leave this unset.
    pub desktop_id: Option<String>,
}

impl ProjectRef {
    /// Canonical Theseus project identity for this ref, or the unscoped
    /// `project:<id>` form when the caller has no desktop identity.
    #[must_use]
    pub fn reference(&self) -> String {
        match self.desktop_id.as_deref() {
            Some(desktop) if !desktop.is_empty() => {
                format!("project:{desktop}:{}", self.id)
            }
            _ => format!("project:{}", self.id),
        }
    }
}

/// The parts of a project document a switch restores without reflowing it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutFocus {
    pub active_page: usize,
    pub page_name: String,
    pub focused_surface_id: Option<String>,
    pub revision: u64,
}

/// One bounded focus-switch plan. `token` is the generation a hydration result
/// must quote to be accepted; older completions are stale by construction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FocusPlan {
    pub token: u64,
    pub project: ProjectRef,
    pub previous_project_id: Option<String>,
    pub layout: LayoutFocus,
    pub folder: String,
    pub hydrate: Vec<String>,
    pub park: Vec<String>,
}

/// Per-session project focus state: last token, current project, and the
/// ephemeral project-folder selection that should survive a switch.
#[derive(Debug, Clone, Default)]
pub struct ProjectFocus {
    token: u64,
    current: Option<String>,
    folders: BTreeMap<String, String>,
}

impl ProjectFocus {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn current(&self) -> Option<&str> {
        self.current.as_deref()
    }

    /// Restore the last folder visited in a project, if any.
    #[must_use]
    pub fn folder(&self, project_id: &str) -> &str {
        self.folders
            .get(project_id)
            .map(String::as_str)
            .unwrap_or("")
    }

    /// Record an ephemeral folder choice. Path validation belongs to the
    /// project manifest browser; this only retains the last accepted value.
    pub fn set_folder(&mut self, project_id: &str, folder: impl Into<String>) {
        self.folders.insert(project_id.to_owned(), folder.into());
    }

    /// Switch projects atomically. Validation and selection happen before a
    /// token is issued, so a failed request never invalidates the current plan.
    pub fn request(
        &mut self,
        session: &mut Workspaces,
        actor: Actor,
        project_id: &str,
    ) -> Result<FocusPlan, String> {
        let project = session
            .project_ref(project_id)
            .ok_or_else(|| format!("unknown project {project_id:?}"))?;
        let previous_project_id = self.current.clone();
        let previous_visible = session
            .document()
            .map(|document| visible_surfaces(document.active_layout()))
            .unwrap_or_default();

        session.select(actor, project_id)?;
        let document = session
            .document()
            .ok_or_else(|| format!("project {project_id:?} has no retained document"))?;
        let hydrate = visible_surfaces(document.active_layout());
        let mut park = previous_visible;
        park.retain(|surface| !hydrate.contains(surface));

        self.token = self.token.saturating_add(1);
        self.current = Some(project_id.to_owned());
        Ok(FocusPlan {
            token: self.token,
            project,
            previous_project_id,
            layout: LayoutFocus {
                active_page: document.active_page_index(),
                page_name: document.active_page_name().to_owned(),
                focused_surface_id: document.focused_surface_id.clone(),
                revision: document.revision,
            },
            folder: self.folder(project_id).to_owned(),
            hydrate,
            park,
        })
    }

    /// Build a plan from an already selected document, without a `Workspaces`
    /// session. Native Canvas already owns its workspace store, so this keeps
    /// the same token/layout/hydration rules without a second store.
    #[must_use]
    pub fn plan_for(
        &mut self,
        project: ProjectRef,
        previous: Option<&crate::WorkspaceDocument>,
        document: &crate::WorkspaceDocument,
    ) -> FocusPlan {
        let previous_project_id = self.current.clone();
        let mut park = previous
            .map(|document| visible_surfaces(document.active_layout()))
            .unwrap_or_default();
        let hydrate = visible_surfaces(document.active_layout());
        park.retain(|surface| !hydrate.contains(surface));
        self.token = self.token.saturating_add(1);
        self.current = Some(project.id.clone());
        FocusPlan {
            token: self.token,
            project,
            previous_project_id,
            layout: LayoutFocus {
                active_page: document.active_page_index(),
                page_name: document.active_page_name().to_owned(),
                focused_surface_id: document.focused_surface_id.clone(),
                revision: document.revision,
            },
            folder: self.folder(&document.project_id).to_owned(),
            hydrate,
            park,
        }
    }

    /// A hydration completion is accepted only for the current token and
    /// project. A stale result is ignored rather than focusing an old surface.
    #[must_use]
    pub fn accepts(&self, token: u64, project_id: &str) -> bool {
        token == self.token && self.current.as_deref() == Some(project_id)
    }

    /// Reset after an owner/catalog replacement. Tokens never restart at zero,
    /// so an old in-flight result cannot become current again.
    pub fn reset(&mut self) {
        self.current = None;
        self.folders.clear();
    }
}

/// Visible surfaces in the active layout. Stack surfaces are lazy: only the
/// active stack surface hydrates, while the rest stay parked and retain their
/// frames/bindings in the document.
#[must_use]
pub fn visible_surfaces(layout: &Layout) -> Vec<String> {
    let mut ids = BTreeSet::new();
    collect(layout, &mut ids);
    ids.into_iter().collect()
}

fn collect(layout: &Layout, ids: &mut BTreeSet<String>) {
    match layout {
        Layout::Empty => {}
        Layout::Surface { surface_id } => {
            ids.insert(surface_id.clone());
        }
        Layout::Split { first, second, .. } => {
            collect(first, ids);
            collect(second, ids);
        }
        Layout::Stack {
            active_surface_id, ..
        } => {
            ids.insert(active_surface_id.clone());
        }
        Layout::Canvas { placements } => {
            for placement in placements {
                ids.insert(placement.surface_id.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CATALOG: &str = r#"{"schema_version":1,"projects":[
        {"id":"studio","name":"Studio","theme":{"source":"coherence","mode":"light","accent":"brand"},"resources":[]},
        {"id":"dock","name":"Dock","theme":{"source":"coherence","mode":"dark","accent":"info"},"resources":[]}
    ]}"#;

    fn document(
        project: &str,
        revision: u64,
        layout: Layout,
        folder_focus: Option<&str>,
    ) -> String {
        serde_json::json!({
            "schema_version":1,
            "id":format!("workspace-{project}"),
            "project_id":project,
            "revision":revision,
            "theme":{"source":"project"},
            "surfaces":[
                {"id":"editor","title":"Editor","content":{"kind":"widget","spec":{"schema_version":2,"id":"editor","kind":"status_list","title":"Editor","nodes":[]}}},
                {"id":"terminal","title":"Terminal","content":{"kind":"widget","spec":{"schema_version":2,"id":"terminal","kind":"status_list","title":"Terminal","nodes":[]}}},
                {"id":"browser","title":"Browser","content":{"kind":"widget","spec":{"schema_version":2,"id":"browser","kind":"status_list","title":"Browser","nodes":[]}}}
            ],
            "layout":layout,
            "focused_surface_id":folder_focus
        })
        .to_string()
    }

    fn session() -> Workspaces {
        let mut session = Workspaces::from_catalog(CATALOG, "studio").unwrap();
        session
            .install_document(&document(
                "studio",
                1,
                Layout::Canvas {
                    placements: vec![
                        crate::Placement {
                            surface_id: "editor".into(),
                            bounds: crate::NormalizedRect {
                                x: 0.0,
                                y: 0.0,
                                width: 0.5,
                                height: 1.0,
                            },
                            layer: 0,
                        },
                        crate::Placement {
                            surface_id: "terminal".into(),
                            bounds: crate::NormalizedRect {
                                x: 0.5,
                                y: 0.0,
                                width: 0.5,
                                height: 1.0,
                            },
                            layer: 0,
                        },
                    ],
                },
                Some("terminal"),
            ))
            .unwrap();
        session
            .install_document(&document(
                "dock",
                1,
                Layout::Stack {
                    surface_ids: vec!["browser".into(), "editor".into()],
                    active_surface_id: "browser".into(),
                },
                Some("browser"),
            ))
            .unwrap();
        session
    }

    #[test]
    fn cold_and_warm_switch_restore_layout_and_visible_surfaces() {
        let mut session = session();
        let mut focus = ProjectFocus::new();
        let cold = focus.request(&mut session, Actor::Human, "dock").unwrap();
        assert_eq!(cold.project.name, "Dock");
        assert_eq!(cold.layout.active_page, 0);
        assert_eq!(cold.layout.focused_surface_id.as_deref(), Some("browser"));
        assert_eq!(cold.hydrate, vec!["browser"]);
        assert_eq!(cold.park, vec!["editor", "terminal"]);

        let warm = focus.request(&mut session, Actor::Human, "studio").unwrap();
        assert_eq!(warm.project.name, "Studio");
        assert_eq!(warm.hydrate, vec!["editor", "terminal"]);
        assert_eq!(warm.park, vec!["browser"]);
    }

    #[test]
    fn stale_hydration_tokens_are_ignored() {
        let mut session = session();
        let mut focus = ProjectFocus::new();
        let first = focus.request(&mut session, Actor::Human, "dock").unwrap();
        let second = focus.request(&mut session, Actor::Human, "studio").unwrap();
        assert!(second.token > first.token);
        assert!(!focus.accepts(first.token, &first.project.id));
        assert!(focus.accepts(second.token, &second.project.id));
    }

    #[test]
    fn failed_switch_keeps_current_focus_and_token() {
        let mut session = session();
        let mut focus = ProjectFocus::new();
        let before = focus.request(&mut session, Actor::Human, "dock").unwrap();
        assert!(
            focus
                .request(&mut session, Actor::Human, "missing")
                .is_err()
        );
        assert_eq!(focus.current(), Some("dock"));
        assert!(focus.accepts(before.token, "dock"));
    }

    #[test]
    fn folder_projection_survives_project_switches() {
        let mut session = session();
        let mut focus = ProjectFocus::new();
        focus.set_folder("studio", "crates/canvas");
        let plan = focus.request(&mut session, Actor::Human, "studio").unwrap();
        assert_eq!(plan.folder, "crates/canvas");
        focus.request(&mut session, Actor::Human, "dock").unwrap();
        let back = focus.request(&mut session, Actor::Human, "studio").unwrap();
        assert_eq!(back.folder, "crates/canvas");
        assert_eq!(focus.folder("dock"), "");
    }

    #[test]
    #[ignore = "manual Studio latency receipt"]
    fn focus_switch_benchmark() {
        use std::time::Instant;

        let cold = Instant::now();
        let mut session = session();
        let mut focus = ProjectFocus::new();
        focus.request(&mut session, Actor::Human, "dock").unwrap();
        let cold_elapsed = cold.elapsed();

        let iterations = 2_000u32;
        let mut durations = Vec::with_capacity(iterations as usize);
        let warm = Instant::now();
        for index in 0..iterations {
            let id = if index % 2 == 0 { "studio" } else { "dock" };
            let started = Instant::now();
            focus.request(&mut session, Actor::Human, id).unwrap();
            durations.push(started.elapsed());
        }
        let warm_elapsed = warm.elapsed();
        durations.sort_unstable();
        let percentile = |p: usize| durations[(durations.len() - 1) * p / 100];
        let burst = Instant::now();
        let mut last = None;
        for _ in 0..256 {
            last = Some(focus.request(&mut session, Actor::Human, "dock").unwrap());
        }
        let burst_elapsed = burst.elapsed();
        assert!(last.is_some_and(|plan| focus.accepts(plan.token, "dock")));
        println!(
            "focus-switch benchmark: cold={cold_elapsed:?} warm_avg={:?} p50={:?} p95={:?} iterations={iterations} burst_256={burst_elapsed:?}",
            warm_elapsed / iterations,
            percentile(50),
            percentile(95)
        );
    }

    #[test]
    fn desktop_scoped_project_refs_match_the_theseus_identity() {
        let scoped = ProjectRef {
            id: "studio".into(),
            name: "Studio".into(),
            desktop_id: Some("mac-studio".into()),
        };
        assert_eq!(scoped.reference(), "project:mac-studio:studio");
        let unscoped = ProjectRef {
            id: "studio".into(),
            name: "Studio".into(),
            desktop_id: None,
        };
        assert_eq!(unscoped.reference(), "project:studio");
    }

    #[test]
    fn reset_drops_project_and_folder_projection_without_reusing_tokens() {
        let mut session = session();
        let mut focus = ProjectFocus::new();
        let plan = focus.request(&mut session, Actor::Human, "dock").unwrap();
        focus.set_folder("dock", "src");
        focus.reset();
        assert!(focus.current().is_none());
        assert_eq!(focus.folder("dock"), "");
        assert!(!focus.accepts(plan.token, "dock"));
        let next = focus.request(&mut session, Actor::Human, "dock").unwrap();
        assert!(next.token > plan.token);
    }
}
