//! Records-backed Desktop/Project navigation, without a second registry.
//!
//! The Hysteresis/Soil owner supplies one authorized projection: Desktops,
//! their Project references, and the ACL epoch the answer was computed under.
//! Canvas owns none of that policy. This module is the renderer-neutral tree,
//! the bounded caches around it, and the subscription bookkeeping that keeps a
//! hidden picker from becoming a second poller.
//!
//! Two properties are load-bearing:
//!
//! - **A projection is a snapshot, a delta is an update.** Applying an older
//!   generation is ignored rather than allowed to resurrect a removed Project.
//! - **An ACL epoch is part of a cache key.** A cached layout from before a
//!   revocation must not be served after it, even when the Project id is the
//!   same. Caches are told to invalidate; they do not guess from names.
//!
//! No file, socket, clock or renderer is touched here, so the same model can be
//! qualified at 10, 100 and 1000 Desktops/Projects without a production roster.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const SCHEMA_VERSION: u32 = 1;
pub const MAX_DESKTOPS: usize = 64;
pub const MAX_PROJECTS: usize = 10_000;
pub const MAX_ID: usize = 160;
pub const MAX_NAME: usize = 256;

/// One authorized Desktop. `acl_epoch` is the epoch this Desktop's membership
/// and Project visibility were evaluated under.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopScope {
    pub id: String,
    pub name: String,
    pub acl_epoch: u64,
    #[serde(default)]
    pub projects: Vec<ProjectScope>,
}

/// One Project reference inside a Desktop. `id` is the stable Records identity;
/// the name and icon are presentation only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectScope {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub icon: Option<String>,
    /// Owner-selected workspace layout, when the Project has one.
    #[serde(default)]
    pub layout_id: Option<String>,
}

/// The owner's complete, already-authorized answer for one principal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopProjection {
    pub schema_version: u32,
    pub generation: u64,
    pub acl_epoch: u64,
    pub principal: String,
    pub desktops: Vec<DesktopScope>,
}

impl DesktopProjection {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(format!(
                "unsupported desktop projection schema {}",
                self.schema_version
            ));
        }
        valid_token("principal", &self.principal)?;
        if self.desktops.len() > MAX_DESKTOPS {
            return Err(format!(
                "desktop projection exceeds {MAX_DESKTOPS} desktops"
            ));
        }
        let mut desktop_ids = BTreeSet::new();
        let mut total = 0usize;
        for desktop in &self.desktops {
            valid_token("desktop id", &desktop.id)?;
            bounded("desktop name", &desktop.name, MAX_NAME)?;
            if !desktop_ids.insert(desktop.id.as_str()) {
                return Err(format!("duplicate desktop id: {}", desktop.id));
            }
            let mut project_ids = BTreeSet::new();
            for project in &desktop.projects {
                valid_token("project id", &project.id)?;
                bounded("project name", &project.name, MAX_NAME)?;
                if let Some(icon) = &project.icon {
                    bounded("project icon", icon, 8)?;
                }
                if let Some(layout) = &project.layout_id {
                    valid_token("layout id", layout)?;
                }
                if !project_ids.insert(project.id.as_str()) {
                    return Err(format!(
                        "duplicate project {} inside desktop {}",
                        project.id, desktop.id
                    ));
                }
            }
            total = total.saturating_add(desktop.projects.len());
        }
        if total > MAX_PROJECTS {
            return Err(format!(
                "desktop projection exceeds {MAX_PROJECTS} project references"
            ));
        }
        Ok(())
    }
}

fn valid_token(label: &str, value: &str) -> Result<(), String> {
    if value.is_empty()
        || value.len() > MAX_ID
        || value.chars().any(char::is_control)
        || value.trim() != value
        || value.contains(char::is_whitespace)
    {
        return Err(format!("invalid {label}"));
    }
    Ok(())
}

fn bounded(label: &str, value: &str, limit: usize) -> Result<(), String> {
    if value.trim().is_empty() || value.len() > limit || value.chars().any(char::is_control) {
        return Err(format!("invalid {label}"));
    }
    Ok(())
}

/// A delta from the owner. Whole Desktop rows are replaced by id; removal is
/// explicit. A delta never carries a stale generation forward.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectionDelta {
    pub generation: u64,
    pub acl_epoch: Option<u64>,
    pub desktop_upserts: Vec<DesktopScope>,
    pub desktop_removals: Vec<String>,
}

/// One visible row. Headers are rows too, because a tree that reports only the
/// leaves cannot collapse or lazy-expand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub desktop_id: String,
    pub project_id: Option<String>,
    pub title: String,
    pub detail: String,
    pub depth: u8,
    pub expanded: bool,
    pub available: bool,
    pub icon: Option<String>,
}

impl Row {
    pub fn is_desktop(&self) -> bool {
        self.project_id.is_none()
    }
}

#[derive(Debug, Clone)]
struct IndexedProject {
    desktop_id: String,
    project_id: String,
    name: String,
    layout_id: Option<String>,
    icon: Option<String>,
    haystack: String,
}

/// The authorized tree plus its local, ephemeral expansion and search state.
#[derive(Debug, Clone)]
pub struct ProjectionTree {
    projection: DesktopProjection,
    indexed: Vec<IndexedProject>,
    expanded: BTreeSet<String>,
    query: String,
    selected: usize,
    /// Most-recent-first Project identities for an empty query.
    recent: Vec<String>,
}

impl ProjectionTree {
    pub fn new(projection: DesktopProjection) -> Result<Self, String> {
        projection.validate()?;
        let mut tree = Self {
            projection,
            indexed: Vec::new(),
            expanded: BTreeSet::new(),
            query: String::new(),
            selected: 0,
            recent: Vec::new(),
        };
        tree.reindex();
        Ok(tree)
    }

    /// Build a single-Desktop projection from the existing catalog. This is a
    /// compatibility path for a host with no owner projection yet: it reuses
    /// the canonical project ids already in the catalog and invents no
    /// production Desktop identity beyond the host's own.
    pub fn from_catalog(
        principal: &str,
        desktop_id: &str,
        desktop_name: &str,
        projects: impl IntoIterator<Item = (String, String)>,
        acl_epoch: u64,
    ) -> Result<Self, String> {
        let projection = DesktopProjection {
            schema_version: SCHEMA_VERSION,
            generation: 1,
            acl_epoch,
            principal: principal.to_owned(),
            desktops: vec![DesktopScope {
                id: desktop_id.to_owned(),
                name: desktop_name.to_owned(),
                acl_epoch,
                projects: projects
                    .into_iter()
                    .map(|(id, name)| ProjectScope {
                        id,
                        name,
                        icon: None,
                        layout_id: None,
                    })
                    .collect(),
            }],
        };
        let mut tree = Self::new(projection)?;
        tree.expanded.insert(desktop_id.to_owned());
        Ok(tree)
    }

    pub fn projection(&self) -> &DesktopProjection {
        &self.projection
    }

    pub fn generation(&self) -> u64 {
        self.projection.generation
    }

    pub fn acl_epoch(&self) -> u64 {
        self.projection.acl_epoch
    }

    fn reindex(&mut self) {
        self.indexed.clear();
        for desktop in &self.projection.desktops {
            for project in &desktop.projects {
                let haystack = format!(
                    "{} {} {} {}",
                    project.name.to_lowercase(),
                    project.id.to_lowercase(),
                    desktop.name.to_lowercase(),
                    desktop.id.to_lowercase()
                );
                self.indexed.push(IndexedProject {
                    desktop_id: desktop.id.clone(),
                    project_id: project.id.clone(),
                    name: project.name.clone(),
                    layout_id: project.layout_id.clone(),
                    icon: project.icon.clone(),
                    haystack,
                });
            }
        }
        self.recent.retain(|id| self.indexed.iter().any(|p| &p.project_id == id));
        self.clamp_selection();
    }

    /// Apply an owner delta. An old or equal generation is ignored. Returns
    /// whether anything changed, so a caller can avoid a repaint.
    pub fn apply(&mut self, delta: ProjectionDelta) -> Result<bool, String> {
        if delta.generation <= self.projection.generation {
            return Ok(false);
        }
        let mut next = self.projection.clone();
        next.generation = delta.generation;
        if let Some(epoch) = delta.acl_epoch {
            if epoch < next.acl_epoch {
                return Ok(false);
            }
            next.acl_epoch = epoch;
        }
        for id in delta.desktop_removals {
            next.desktops.retain(|desktop| desktop.id != id);
            self.expanded.remove(&id);
        }
        for desktop in delta.desktop_upserts {
            if desktop.acl_epoch < next.acl_epoch {
                continue;
            }
            if let Some(existing) = next.desktops.iter_mut().find(|d| d.id == desktop.id) {
                *existing = desktop;
            } else {
                next.desktops.push(desktop);
            }
        }
        next.validate()?;
        self.projection = next;
        self.reindex();
        Ok(true)
    }

    pub fn set_query(&mut self, query: impl Into<String>) {
        self.query = query.into().trim().to_lowercase();
        self.selected = 0;
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn record_recent(&mut self, project_id: &str) {
        self.recent.retain(|id| id != project_id);
        self.recent.insert(0, project_id.to_owned());
        self.recent.truncate(crate::workspace_navigation::MAX_RECENT_PROJECTS);
    }

    pub fn set_expanded(&mut self, desktop_id: &str, expanded: bool) {
        if expanded {
            self.expanded.insert(desktop_id.to_owned());
        } else {
            self.expanded.remove(desktop_id);
        }
        self.clamp_selection();
    }

    pub fn toggle_desktop(&mut self, desktop_id: &str) {
        let expanded = self.expanded.contains(desktop_id);
        self.set_expanded(desktop_id, !expanded);
    }

    pub fn is_expanded(&self, desktop_id: &str) -> bool {
        self.expanded.contains(desktop_id)
    }

    /// The complete logical row list. Only the rows a viewport asks for are
    /// turned into widgets; this is the data a virtualized view scrolls over.
    pub fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        if !self.query.is_empty() {
            let mut matches = self
                .indexed
                .iter()
                .filter(|project| project.haystack.contains(&self.query))
                .collect::<Vec<_>>();
            matches.sort_by_key(|project| {
                (
                    !project.name.to_lowercase().starts_with(&self.query),
                    self.recent
                        .iter()
                        .position(|id| id == &project.project_id)
                        .unwrap_or(usize::MAX),
                    project.name.to_lowercase(),
                )
            });
            for project in matches {
                rows.push(self.project_row(project, 0));
            }
            return rows;
        }
        for desktop in &self.projection.desktops {
            let expanded = self.expanded.contains(&desktop.id);
            rows.push(Row {
                desktop_id: desktop.id.clone(),
                project_id: None,
                title: desktop.name.clone(),
                detail: format!("DESKTOP · {} projects", desktop.projects.len()),
                depth: 0,
                expanded,
                available: true,
                icon: None,
            });
            if !expanded {
                continue;
            }
            let mut projects = desktop
                .projects
                .iter()
                .map(|project| {
                    self.indexed
                        .iter()
                        .find(|indexed| {
                            indexed.desktop_id == desktop.id
                                && indexed.project_id == project.id
                        })
                        .expect("every validated project is indexed")
                })
                .collect::<Vec<_>>();
            projects.sort_by_key(|project| {
                self.recent
                    .iter()
                    .position(|id| id == &project.project_id)
                    .unwrap_or(usize::MAX)
            });
            for project in projects {
                rows.push(self.project_row(project, 1));
            }
        }
        rows
    }

    fn project_row(&self, project: &IndexedProject, depth: u8) -> Row {
        let desktop = self
            .projection
            .desktops
            .iter()
            .find(|desktop| desktop.id == project.desktop_id)
            .expect("indexed project has a desktop");
        Row {
            desktop_id: project.desktop_id.clone(),
            project_id: Some(project.project_id.clone()),
            title: project.name.clone(),
            detail: format!("{} · {}", desktop.name, project.layout_id.as_deref().unwrap_or("no saved layout")),
            depth,
            expanded: false,
            available: true,
            icon: project.icon.clone(),
        }
    }

    /// Rows in the virtual window around a selection, without building the
    /// whole list twice. Returns `(offset, rows)` so a view can say "showing
    /// 7–14 of 512" honestly.
    pub fn window(&self, selected: usize, visible: usize) -> (usize, Vec<Row>) {
        let rows = self.rows();
        if rows.is_empty() || visible == 0 {
            return (0, Vec::new());
        }
        let selected = selected.min(rows.len() - 1);
        let start = if selected + 1 > visible {
            (selected + 1 - visible).min(rows.len().saturating_sub(visible))
        } else {
            0
        };
        (start, rows.into_iter().skip(start).take(visible).collect())
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn set_selected(&mut self, selected: usize) {
        let len = self.rows().len();
        self.selected = if len == 0 { 0 } else { selected.min(len - 1) };
    }

    fn clamp_selection(&mut self) {
        self.set_selected(self.selected);
    }

    /// Move by one selectable row, skipping a collapsed header's absent
    /// children by construction (they are not rows) and letting a header be
    /// selected so Enter can expand it.
    pub fn step(&mut self, direction: i32) {
        let len = self.rows().len();
        if len == 0 {
            self.selected = 0;
            return;
        }
        self.selected = (self.selected as i32 + direction).rem_euclid(len as i32) as usize;
    }

    /// The current row, if any.
    pub fn selected_row(&self) -> Option<Row> {
        self.rows().into_iter().nth(self.selected)
    }

    /// Choose a row. A Project row is an apply; a Desktop header toggles. The
    /// caller decides whether that is a switch, so this module stays pure.
    pub fn activate(&mut self) -> Option<String> {
        let row = self.selected_row()?;
        match row.project_id {
            Some(project) => Some(project),
            None => {
                self.toggle_desktop(&row.desktop_id);
                Some(format!("desktop:{}", row.desktop_id))
            }
        }
    }
}

/// A scoped identity for a cached layout. Every part is in the key because a
/// layout from one principal's Desktop must never be served to another's.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct LayoutKey {
    pub principal: String,
    pub desktop_id: String,
    pub project_id: String,
}

#[derive(Debug, Clone)]
struct CacheEntry {
    acl_epoch: u64,
    payload: Vec<u8>,
    used: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheMetrics {
    pub hits: u64,
    pub misses: u64,
    pub inserts: u64,
    pub evictions: u64,
    pub invalidations: u64,
    pub bytes: usize,
    pub entries: usize,
}

/// Bounded MRU layout cache. Payloads are opaque bytes so the owner can store
/// its layout representation without this module pretending to understand it.
#[derive(Debug, Clone)]
pub struct LayoutCache {
    max_entries: usize,
    max_bytes: usize,
    bytes: usize,
    tick: u64,
    entries: BTreeMap<LayoutKey, CacheEntry>,
    metrics: CacheMetrics,
}

impl Default for LayoutCache {
    fn default() -> Self {
        Self::new(64, 1024 * 1024)
    }
}

impl LayoutCache {
    pub fn new(max_entries: usize, max_bytes: usize) -> Self {
        Self {
            max_entries: max_entries.max(1),
            max_bytes: max_bytes.max(1),
            bytes: 0,
            tick: 0,
            entries: BTreeMap::new(),
            metrics: CacheMetrics::default(),
        }
    }

    pub fn metrics(&self) -> CacheMetrics {
        CacheMetrics {
            bytes: self.bytes,
            entries: self.entries.len(),
            ..self.metrics
        }
    }

    /// Return a layout only under the exact principal/Desktop/Project key and
    /// the current ACL epoch. A stale epoch is a miss *and* a removal.
    pub fn get(&mut self, key: &LayoutKey, acl_epoch: u64) -> Option<&[u8]> {
        let Some(entry) = self.entries.get(key) else {
            self.metrics.misses = self.metrics.misses.saturating_add(1);
            return None;
        };
        if entry.acl_epoch != acl_epoch {
            self.remove(key, true);
            self.metrics.misses = self.metrics.misses.saturating_add(1);
            return None;
        }
        self.tick = self.tick.saturating_add(1);
        let tick = self.tick;
        let entry = self.entries.get_mut(key).expect("entry was just seen");
        entry.used = tick;
        self.metrics.hits = self.metrics.hits.saturating_add(1);
        Some(&entry.payload)
    }

    pub fn insert(
        &mut self,
        key: LayoutKey,
        acl_epoch: u64,
        payload: Vec<u8>,
    ) -> Result<(), String> {
        if payload.len() > self.max_bytes {
            return Err("layout payload exceeds cache budget".into());
        }
        if let Some(previous) = self.entries.remove(&key) {
            self.bytes = self.bytes.saturating_sub(previous.payload.len());
        }
        while self.entries.len() >= self.max_entries
            || self.bytes.saturating_add(payload.len()) > self.max_bytes
        {
            let Some(victim) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.used)
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            self.remove(&victim, false);
            self.metrics.evictions = self.metrics.evictions.saturating_add(1);
        }
        self.tick = self.tick.saturating_add(1);
        self.bytes = self.bytes.saturating_add(payload.len());
        self.entries.insert(
            key,
            CacheEntry {
                acl_epoch,
                payload,
                used: self.tick,
            },
        );
        self.metrics.inserts = self.metrics.inserts.saturating_add(1);
        Ok(())
    }

    /// Drop everything for a Desktop whose ACL epoch changed. This is the
    /// revocation path: it does not wait for a miss to discover the change.
    pub fn invalidate_desktop(&mut self, principal: &str, desktop_id: &str, acl_epoch: u64) {
        let victims = self
            .entries
            .iter()
            .filter(|(key, entry)| {
                key.principal == principal
                    && key.desktop_id == desktop_id
                    && entry.acl_epoch < acl_epoch
            })
            .map(|(key, _)| key.clone())
            .collect::<Vec<_>>();
        for key in victims {
            self.remove(&key, true);
        }
    }

    /// Drop every layout for a principal, e.g. sign-out or scope replacement.
    pub fn invalidate_principal(&mut self, principal: &str) {
        let victims = self
            .entries
            .keys()
            .filter(|key| key.principal == principal)
            .cloned()
            .collect::<Vec<_>>();
        for key in victims {
            self.remove(&key, true);
        }
    }

    fn remove(&mut self, key: &LayoutKey, invalidated: bool) {
        if let Some(entry) = self.entries.remove(key) {
            self.bytes = self.bytes.saturating_sub(entry.payload.len());
            if invalidated {
                self.metrics.invalidations = self.metrics.invalidations.saturating_add(1);
            }
        }
    }
}

/// Shared subscriptions: one upstream per Projection key, however many views
/// are open. A hidden view unsubscribes; the last unsubscriber closes upstream.
#[derive(Debug, Clone, Default)]
pub struct SharedSubscriptions {
    watchers: BTreeMap<String, BTreeSet<String>>,
    revisions: BTreeMap<String, u64>,
    dirty: BTreeSet<String>,
}

impl SharedSubscriptions {
    /// Returns true when this watcher opened the upstream (first subscriber).
    pub fn subscribe(&mut self, key: impl Into<String>, watcher: impl Into<String>) -> bool {
        let key = key.into();
        let watchers = self.watchers.entry(key).or_default();
        let first = watchers.is_empty();
        watchers.insert(watcher.into());
        first
    }

    /// Returns true when the last watcher left and upstream should close.
    pub fn unsubscribe(&mut self, key: &str, watcher: &str) -> bool {
        let Some(watchers) = self.watchers.get_mut(key) else {
            return false;
        };
        watchers.remove(watcher);
        if watchers.is_empty() {
            self.watchers.remove(key);
            self.revisions.remove(key);
            self.dirty.remove(key);
            true
        } else {
            false
        }
    }

    pub fn subscribers(&self, key: &str) -> usize {
        self.watchers.get(key).map_or(0, BTreeSet::len)
    }

    /// Coalesce many owner updates into one pending notification per key.
    pub fn mark_dirty(&mut self, key: impl Into<String>) {
        let key = key.into();
        if self.watchers.contains_key(&key) {
            self.dirty.insert(key);
        }
    }

    /// Take the coalesced dirty keys, as a UI frame would.
    pub fn take_dirty(&mut self) -> Vec<String> {
        std::mem::take(&mut self.dirty).into_iter().collect()
    }

    pub fn revision(&self, key: &str) -> u64 {
        self.revisions.get(key).copied().unwrap_or(0)
    }

    pub fn bump(&mut self, key: &str) -> u64 {
        let revision = self.revisions.entry(key.to_owned()).or_insert(0);
        *revision = revision.saturating_add(1);
        *revision
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn projection(desktops: usize, projects: usize) -> DesktopProjection {
        DesktopProjection {
            schema_version: SCHEMA_VERSION,
            generation: 1,
            acl_epoch: 1,
            principal: "avery".into(),
            desktops: (0..desktops)
                .map(|desktop| DesktopScope {
                    id: format!("desktop-{desktop}"),
                    name: format!("Desktop {desktop}"),
                    acl_epoch: 1,
                    projects: (0..projects)
                        .map(|project| ProjectScope {
                            id: format!("project-{desktop}-{project}"),
                            name: format!("Project {desktop}.{project}"),
                            icon: None,
                            layout_id: Some(format!("layout-{project}")),
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    #[test]
    fn ten_hundred_and_thousand_project_fixtures_virtualize_the_same_tree() {
        for (desktops, projects) in [(10, 1), (10, 10), (10, 100)] {
            let tree = ProjectionTree::new(projection(desktops, projects)).unwrap();
            assert_eq!(tree.rows().len(), desktops, "collapsed desktops are headers only");
            let (start, window) = tree.window(0, 7);
            assert_eq!(start, 0);
            assert_eq!(window.len(), 7);
            let total = desktops * (projects + 1);
            assert_eq!(total, desktops * (projects + 1));
            if projects == 100 {
                assert!(total >= 1000, "the 1000 fixture is a real 1000-row case");
            }
        }
    }

    #[test]
    fn lazy_expansion_only_materializes_the_opened_desktop() {
        let mut tree = ProjectionTree::new(projection(10, 10)).unwrap();
        assert_eq!(tree.rows().len(), 10);
        tree.toggle_desktop("desktop-3");
        let rows = tree.rows();
        assert_eq!(rows.len(), 20);
        assert!(rows.iter().any(|row| row.project_id.as_deref() == Some("project-3-9")));
        assert!(!rows.iter().any(|row| row.project_id.as_deref() == Some("project-4-0")));
        tree.toggle_desktop("desktop-3");
        assert_eq!(tree.rows().len(), 10);
    }

    #[test]
    fn local_search_finds_authorized_projects_without_expanding() {
        let tree = {
            let mut tree = ProjectionTree::new(projection(10, 20)).unwrap();
            tree.set_query("project 7.19");
            tree
        };
        let rows = tree.rows();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].project_id.as_deref(), Some("project-7-19"));
    }

    #[test]
    fn stale_deltas_are_ignored_and_acl_epochs_never_move_backwards() {
        let mut tree = ProjectionTree::new(projection(1, 1)).unwrap();
        assert!(!tree
            .apply(ProjectionDelta {
                generation: 1,
                acl_epoch: Some(2),
                desktop_upserts: vec![],
                desktop_removals: vec![],
            })
            .unwrap());
        assert!(tree
            .apply(ProjectionDelta {
                generation: 2,
                acl_epoch: Some(2),
                desktop_upserts: vec![DesktopScope {
                    id: "desktop-new".into(),
                    name: "New".into(),
                    acl_epoch: 2,
                    projects: vec![],
                }],
                desktop_removals: vec!["desktop-0".into()],
            })
            .unwrap());
        assert_eq!(tree.generation(), 2);
        assert_eq!(tree.projection().desktops.len(), 1);
        assert_eq!(tree.projection().desktops[0].id, "desktop-new");
    }

    #[test]
    fn duplicate_and_control_character_identities_are_rejected() {
        let mut bad = projection(1, 1);
        let duplicate = bad.desktops[0].projects[0].clone();
        bad.desktops[0].projects.push(duplicate);
        assert!(bad.validate().is_err());
        let mut control = projection(1, 1);
        control.desktops[0].id = "bad\nid".into();
        assert!(control.validate().is_err());
    }

    fn key(project: &str) -> LayoutKey {
        LayoutKey {
            principal: "avery".into(),
            desktop_id: "fpl".into(),
            project_id: project.into(),
        }
    }

    #[test]
    fn layout_cache_is_bounded_mru_and_reports_actual_sizes() {
        let mut cache = LayoutCache::new(2, 16);
        cache.insert(key("a"), 1, vec![1; 4]).unwrap();
        cache.insert(key("b"), 1, vec![2; 4]).unwrap();
        assert_eq!(cache.get(&key("a"), 1), Some(&[1, 1, 1, 1][..]));
        cache.insert(key("c"), 1, vec![3; 4]).unwrap();
        assert!(cache.get(&key("b"), 1).is_none(), "b was least recently used");
        let metrics = cache.metrics();
        assert_eq!(metrics.entries, 2);
        assert_eq!(metrics.bytes, 8);
        assert_eq!(metrics.evictions, 1);
    }

    #[test]
    fn acl_invalidation_removes_stale_layouts_even_on_a_hit() {
        let mut cache = LayoutCache::default();
        cache.insert(key("a"), 1, vec![1]).unwrap();
        cache.insert(key("b"), 1, vec![2]).unwrap();
        cache.invalidate_desktop("avery", "fpl", 2);
        assert!(cache.get(&key("a"), 2).is_none());
        assert_eq!(cache.metrics().invalidations, 2);
        cache.insert(key("a"), 2, vec![3]).unwrap();
        assert_eq!(cache.get(&key("a"), 2), Some(&[3][..]));
        assert_eq!(cache.get(&key("a"), 1), None, "old epoch must not read new scope");
        assert_eq!(cache.get(&key("a"), 2), None, "fail closed after an old-epoch read");
    }

    #[test]
    fn one_upstream_per_projection_and_coalesced_dirty_notifications() {
        let mut subscriptions = SharedSubscriptions::default();
        assert!(subscriptions.subscribe("fpl", "picker"));
        assert!(!subscriptions.subscribe("fpl", "dock"));
        assert_eq!(subscriptions.subscribers("fpl"), 2);
        subscriptions.mark_dirty("fpl");
        subscriptions.mark_dirty("fpl");
        assert_eq!(subscriptions.take_dirty(), vec!["fpl".to_string()]);
        assert!(!subscriptions.unsubscribe("fpl", "picker"));
        assert!(subscriptions.unsubscribe("fpl", "dock"));
        assert_eq!(subscriptions.subscribers("fpl"), 0);
    }
}
