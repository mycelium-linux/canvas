//! Dynamic lane windows (2026-12-20, Avery): Canvas is not a static Mu
//! slideshow. Lanes are windows driven by live Hysteresis/Unibus events:
//! a lane start pops a window up, animates, and takes focus; updates
//! land in place on the same window; voice ("bring up Puget", "show the
//! Kurt lane") focuses by project; on boot/switch the current lanes are
//! recreated from a live snapshot instead of rotating pages.
//!
//! This module is the host-independent reducer. Transports (Unibus
//! subscription, Hysteresis envelope poll, MCP snapshot) feed
//! [`LaneEvent`]s in; hosts (TV, Studio desk, Muse Space) render the
//! resulting windows and apply [`WindowEffect`]s. Identity is the stable
//! `lane_id`; revisions are monotonic per lane; duplicate event ids are
//! deduped so at-least-once delivery never double-spawns.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaneEventKind {
    Started,
    Updated,
    Blocked,
    Completed,
    Failed,
    Heartbeat,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaneEvent {
    /// Globally unique delivery id; duplicates are dropped.
    pub event_id: String,
    pub kind: LaneEventKind,
    /// Stable lane identity, e.g. director/job/session id.
    pub lane_id: String,
    pub project_id: String,
    pub desktop_id: String,
    pub title: String,
    pub status: String,
    pub summary: String,
    /// Monotonic per lane; older revisions never overwrite newer state.
    pub revision: u64,
    pub observed_at_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowAnimation {
    /// New window: scale/opacity pop-in, then focus ring settles.
    SpawnPop,
    /// Existing window brought forward by voice or a blocked event.
    FocusPulse,
    /// Content changed in place; subtle highlight, no motion of frame.
    UpdateHighlight,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaneWindow {
    pub lane_id: String,
    pub project_id: String,
    pub desktop_id: String,
    pub title: String,
    pub status: String,
    pub summary: String,
    pub revision: u64,
    pub focused: bool,
    pub animation: WindowAnimation,
    /// Stacking order; higher is nearer the viewer. Focus raises.
    pub z: u64,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    /// Terminal lanes stay visible briefly, then the host may close.
    pub terminal: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "effect")]
pub enum WindowEffect {
    Spawned { lane_id: String },
    Focused { lane_id: String },
    UpdatedInPlace { lane_id: String },
    Closed { lane_id: String },
    Deduped { event_id: String },
    IgnoredStaleRevision { lane_id: String },
    /// Voice asked for a project with no window: host recreates it from
    /// the live snapshot / subscription, never invents a fixture.
    RequestRecreate { project_id: String },
}

#[derive(Debug, Clone, Default)]
pub struct LaneWindowManager {
    windows: Vec<LaneWindow>,
    seen_events: HashSet<String>,
    next_z: u64,
    /// TV shows fewer, larger windows; desk shows more. Overflow closes
    /// the oldest terminal window first, then the oldest unfocused.
    pub max_windows: usize,
}

impl LaneWindowManager {
    pub fn new(max_windows: usize) -> Self {
        Self { max_windows: max_windows.max(1), ..Default::default() }
    }

    pub fn windows(&self) -> &[LaneWindow] {
        &self.windows
    }

    pub fn focused(&self) -> Option<&LaneWindow> {
        self.windows.iter().find(|w| w.focused)
    }

    fn raise(&mut self, lane_id: &str, animation: WindowAnimation) {
        self.next_z += 1;
        let z = self.next_z;
        for w in &mut self.windows {
            w.focused = w.lane_id == lane_id;
            if w.focused {
                w.z = z;
                w.animation = animation;
            }
        }
    }

    fn evict_overflow(&mut self, effects: &mut Vec<WindowEffect>) {
        while self.windows.len() > self.max_windows {
            let victim = self
                .windows
                .iter()
                .filter(|w| !w.focused)
                .min_by_key(|w| (!w.terminal, w.updated_at_ms))
                .map(|w| w.lane_id.clone());
            match victim {
                Some(lane_id) => {
                    self.windows.retain(|w| w.lane_id != lane_id);
                    effects.push(WindowEffect::Closed { lane_id });
                }
                None => break,
            }
        }
    }

    /// Apply one live event. Started spawns + focuses; Blocked/Failed
    /// raise for attention; Updated/Heartbeat land in place without
    /// stealing focus; Completed/Failed mark terminal in place.
    pub fn apply(&mut self, event: LaneEvent) -> Vec<WindowEffect> {
        if !self.seen_events.insert(event.event_id.clone()) {
            return vec![WindowEffect::Deduped { event_id: event.event_id }];
        }
        let mut effects = Vec::new();
        let existing = self.windows.iter().position(|w| w.lane_id == event.lane_id);
        match existing {
            None => {
                self.next_z += 1;
                let z = self.next_z;
                for w in &mut self.windows {
                    w.focused = false;
                }
                self.windows.push(LaneWindow {
                    lane_id: event.lane_id.clone(),
                    project_id: event.project_id,
                    desktop_id: event.desktop_id,
                    title: event.title,
                    status: event.status,
                    summary: event.summary,
                    revision: event.revision,
                    focused: true,
                    animation: WindowAnimation::SpawnPop,
                    z,
                    created_at_ms: event.observed_at_ms,
                    updated_at_ms: event.observed_at_ms,
                    terminal: matches!(event.kind, LaneEventKind::Completed | LaneEventKind::Failed),
                });
                effects.push(WindowEffect::Spawned { lane_id: event.lane_id });
                self.evict_overflow(&mut effects);
            }
            Some(idx) => {
                if event.revision < self.windows[idx].revision {
                    return vec![WindowEffect::IgnoredStaleRevision { lane_id: event.lane_id }];
                }
                let w = &mut self.windows[idx];
                w.project_id = event.project_id;
                w.desktop_id = event.desktop_id;
                w.title = event.title;
                w.status = event.status;
                w.summary = event.summary;
                w.revision = event.revision;
                w.updated_at_ms = event.observed_at_ms;
                w.animation = WindowAnimation::UpdateHighlight;
                if matches!(event.kind, LaneEventKind::Completed | LaneEventKind::Failed) {
                    w.terminal = true;
                }
                effects.push(WindowEffect::UpdatedInPlace { lane_id: event.lane_id.clone() });
                if matches!(event.kind, LaneEventKind::Started | LaneEventKind::Blocked | LaneEventKind::Failed) {
                    self.raise(&event.lane_id, WindowAnimation::FocusPulse);
                    effects.push(WindowEffect::Focused { lane_id: event.lane_id });
                }
            }
        }
        effects
    }

    /// Recreate the current lanes from a live snapshot (boot, desktop
    /// switch, reconnect). Existing windows keep identity; the most
    /// recently updated active lane takes focus. No fixtures: an empty
    /// snapshot is an honest empty desktop.
    pub fn recreate(&mut self, snapshot: Vec<LaneEvent>) -> Vec<WindowEffect> {
        let mut effects = Vec::new();
        for event in snapshot {
            effects.extend(self.apply(event));
        }
        if let Some(lane_id) = self
            .windows
            .iter()
            .filter(|w| !w.terminal)
            .max_by_key(|w| w.updated_at_ms)
            .map(|w| w.lane_id.clone())
        {
            self.raise(&lane_id, WindowAnimation::FocusPulse);
            effects.push(WindowEffect::Focused { lane_id });
        }
        effects
    }

    /// Voice/command: "bring up <project>", "pull up <project>",
    /// "show the <project> lane". Focuses the newest window for that
    /// project, or asks the host to recreate it from live state.
    pub fn bring_up(&mut self, utterance: &str) -> Vec<WindowEffect> {
        let Some(project) = parse_bring_up(utterance) else {
            return Vec::new();
        };
        let target = self
            .windows
            .iter()
            .filter(|w| w.project_id.eq_ignore_ascii_case(&project)
                || w.desktop_id.eq_ignore_ascii_case(&project)
                || w.title.to_ascii_lowercase().contains(&project.to_ascii_lowercase()))
            .max_by_key(|w| w.updated_at_ms)
            .map(|w| w.lane_id.clone());
        match target {
            Some(lane_id) => {
                self.raise(&lane_id, WindowAnimation::FocusPulse);
                vec![WindowEffect::Focused { lane_id }]
            }
            None => vec![WindowEffect::RequestRecreate { project_id: project }],
        }
    }
}

/// Extract the project from a bring-up utterance. Returns the raw
/// remainder normalized to a slug; matching is case-insensitive.
pub fn parse_bring_up(utterance: &str) -> Option<String> {
    let text = utterance.trim().trim_end_matches(['.', '!', '?']).to_ascii_lowercase();
    for prefix in ["bring up ", "pull up ", "show me ", "show ", "open ", "focus "] {
        if let Some(rest) = text.strip_prefix(prefix) {
            let rest = rest
                .strip_prefix("the ")
                .unwrap_or(rest)
                .strip_suffix(" lane")
                .unwrap_or(rest.strip_prefix("the ").unwrap_or(rest))
                .strip_suffix(" project")
                .unwrap_or(rest.strip_prefix("the ").unwrap_or(rest));
            let slug = rest.trim().replace(' ', "-");
            if !slug.is_empty() {
                return Some(slug);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(id: &str, kind: LaneEventKind, lane: &str, rev: u64, at: u64) -> LaneEvent {
        LaneEvent {
            event_id: id.into(),
            kind,
            lane_id: lane.into(),
            project_id: "canvas".into(),
            desktop_id: "mycelium".into(),
            title: format!("Lane {lane}"),
            status: "running".into(),
            summary: "working".into(),
            revision: rev,
            observed_at_ms: at,
        }
    }

    #[test]
    fn lane_start_pops_and_focuses_update_lands_in_place() {
        let mut m = LaneWindowManager::new(4);
        let fx = m.apply(ev("e1", LaneEventKind::Started, "a", 1, 100));
        assert_eq!(fx, vec![WindowEffect::Spawned { lane_id: "a".into() }]);
        assert_eq!(m.focused().unwrap().animation, WindowAnimation::SpawnPop);
        m.apply(ev("e2", LaneEventKind::Started, "b", 1, 200));
        assert_eq!(m.focused().unwrap().lane_id, "b");
        // Update to a lands in place, does not steal focus.
        let fx = m.apply(ev("e3", LaneEventKind::Updated, "a", 2, 300));
        assert_eq!(fx, vec![WindowEffect::UpdatedInPlace { lane_id: "a".into() }]);
        assert_eq!(m.focused().unwrap().lane_id, "b");
        assert_eq!(m.windows().len(), 2);
    }

    #[test]
    fn dedupe_and_stale_revision_never_double_spawn_or_regress() {
        let mut m = LaneWindowManager::new(4);
        m.apply(ev("e1", LaneEventKind::Started, "a", 5, 100));
        assert!(matches!(m.apply(ev("e1", LaneEventKind::Started, "a", 5, 100))[0],
            WindowEffect::Deduped { .. }));
        assert!(matches!(m.apply(ev("e2", LaneEventKind::Updated, "a", 4, 200))[0],
            WindowEffect::IgnoredStaleRevision { .. }));
        assert_eq!(m.windows().len(), 1);
        assert_eq!(m.windows()[0].revision, 5);
    }

    #[test]
    fn blocked_raises_voice_brings_up_recreate_focuses_newest_active() {
        let mut m = LaneWindowManager::new(4);
        let fx = m.recreate(vec![
            ev("e1", LaneEventKind::Started, "a", 1, 100),
            ev("e2", LaneEventKind::Started, "b", 1, 200),
        ]);
        assert!(fx.contains(&WindowEffect::Focused { lane_id: "b".into() }));
        m.apply(ev("e3", LaneEventKind::Blocked, "a", 2, 300));
        assert_eq!(m.focused().unwrap().lane_id, "a");
        assert_eq!(parse_bring_up("bring up Puget Audio").as_deref(), Some("puget-audio"));
        assert_eq!(parse_bring_up("show the kurt lane").as_deref(), Some("kurt"));
        let fx = m.bring_up("bring up canvas");
        assert!(matches!(fx[0], WindowEffect::Focused { .. }));
        let fx = m.bring_up("pull up transmog");
        assert_eq!(fx, vec![WindowEffect::RequestRecreate { project_id: "transmog".into() }]);
    }

    #[test]
    fn overflow_closes_oldest_terminal_first() {
        let mut m = LaneWindowManager::new(2);
        m.apply(ev("e1", LaneEventKind::Completed, "a", 1, 100));
        m.apply(ev("e2", LaneEventKind::Started, "b", 1, 200));
        let fx = m.apply(ev("e3", LaneEventKind::Started, "c", 1, 300));
        assert!(fx.contains(&WindowEffect::Closed { lane_id: "a".into() }));
        assert_eq!(m.windows().len(), 2);
    }
}
