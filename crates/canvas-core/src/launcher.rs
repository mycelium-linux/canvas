//! App switcher/launcher core: pure model, no GUI/transport ownership.
//!
//! Avery 2026-12-22: small launcher to open spores (Deadwax, Scribe,
//! Weeper, Synesthesia, ...) from native Canvas, keyboard-first on
//! desktop/Neo, TV view-only, private apps hidden on shared surfaces,
//! and fast. This module owns ranking/gating/recents so every host
//! (iced shell, Mu webview host, Blitz) shares one behavior; hosts own
//! pixels and the actual open action.

use serde::{Deserialize, Serialize};

/// Performance budget for the launcher path. Hosts measure against
/// these; exceeding one is a defect to report, not a vibe.
pub mod budget {
    /// Keybind/click to launcher first frame.
    pub const OPEN_MS: u64 = 50;
    /// One search keystroke to re-ranked rows (512-entry catalog).
    pub const SEARCH_MS: u64 = 5;
    /// Enter to spore surface first frame (cached/warm).
    pub const LAUNCH_WARM_MS: u64 = 300;
    /// Launcher resident memory over the host baseline.
    pub const MEMORY_KIB: u64 = 16 * 1024;
    pub const MAX_ENTRIES: usize = 512;
    pub const MAX_RECENTS: usize = 12;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceKind {
    /// Mu tile/page composed by Hysteresis (Blitz or webview mode).
    Mu,
    /// Web surface hosted in WKWebView.
    Web,
    /// Native Canvas surface (terminal, BBS, ...).
    Native,
    /// Command spore; opens via its declared workspace/surface.
    Command,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Health {
    Healthy,
    Degraded,
    Down,
    /// Not installed / not built yet. Shown honestly, never launchable.
    Missing,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppEntry {
    /// Spore id, e.g. `dev.fpl.deadwax`.
    pub id: String,
    pub name: String,
    pub summary: String,
    pub surface: SurfaceKind,
    pub health: Health,
    pub running: bool,
    /// Private apps disappear on shared/audience surfaces.
    pub private: bool,
    /// Host the spore runs on, when fleet-placed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// Open target: Mu page id, URL, or native surface id. Hosts must
    /// validate against their catalog before acting; never a shell line.
    pub target: String,
}

impl AppEntry {
    pub fn launchable(&self) -> bool {
        !matches!(self.health, Health::Missing | Health::Down)
    }
}

/// Who is looking. Shared = audience present or unknown (fail-reserved,
/// per Personal desktop presence direction); TV never types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Audience {
    Private,
    Shared,
    Tv,
}

impl Audience {
    pub fn can_type(self) -> bool {
        matches!(self, Audience::Private)
    }
    fn sees(self, entry: &AppEntry) -> bool {
        match self {
            Audience::Private => true,
            Audience::Shared | Audience::Tv => !entry.private,
        }
    }
}

/// Fuzzy score: subsequence match with bonuses for prefix, word starts,
/// and consecutive runs. `None` = no match. Allocation-free on the
/// haystack (chars compared case-insensitively in place) so a keystroke
/// over 512 entries stays inside budget::SEARCH_MS.
pub fn fuzzy_score(query: &str, haystack: &str) -> Option<i32> {
    if query.is_empty() {
        return Some(0);
    }
    let mut score = 0i32;
    let mut q = query.chars();
    let mut want = q.next()?;
    let mut prev_matched = false;
    let mut prev_boundary = true;
    let mut first = true;
    for ch in haystack.chars() {
        if ch.eq_ignore_ascii_case(&want) {
            score += 10;
            if prev_matched {
                score += 15;
            }
            if prev_boundary {
                score += 20;
            }
            if first {
                score += 25;
            }
            prev_matched = true;
            match q.next() {
                Some(next) => want = next,
                None => return Some(score),
            }
        } else {
            prev_matched = false;
            score -= 1;
        }
        prev_boundary = matches!(ch, ' ' | '-' | '_' | '.' | '/');
        first = false;
    }
    None
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Recents {
    /// Most-recent-first spore ids.
    pub ids: Vec<String>,
}

impl Recents {
    pub fn record(&mut self, id: &str) {
        self.ids.retain(|existing| existing != id);
        self.ids.insert(0, id.to_string());
        self.ids.truncate(budget::MAX_RECENTS);
    }
    fn rank(&self, id: &str) -> Option<usize> {
        self.ids.iter().position(|existing| existing == id)
    }
}

/// Ranked, audience-filtered view of the catalog for one query.
/// Empty query = recents first, then running, then name. Non-empty =
/// fuzzy score, ties broken by recents then running then name.
/// Missing/down apps stay visible (honest) but sink below launchable.
pub fn rank<'a>(
    entries: &'a [AppEntry],
    query: &str,
    recents: &Recents,
    audience: Audience,
) -> Vec<&'a AppEntry> {
    let mut scored: Vec<(i64, &AppEntry)> = entries
        .iter()
        .filter(|entry| audience.sees(entry))
        .filter_map(|entry| {
            let base = if query.is_empty() {
                0
            } else {
                // Name weighted over summary; id searchable too
                // ("deadwax" finds dev.fpl.deadwax).
                let name = fuzzy_score(query, &entry.name);
                let id = fuzzy_score(query, &entry.id).map(|s| s - 30);
                let summary = fuzzy_score(query, &entry.summary).map(|s| s - 60);
                [name, id, summary].into_iter().flatten().max()?
            };
            let mut total = i64::from(base) * 1000;
            if let Some(pos) = recents.rank(&entry.id) {
                total += (budget::MAX_RECENTS - pos) as i64 * 10;
            }
            if entry.running {
                total += 50;
            }
            if !entry.launchable() {
                total -= 100_000;
            }
            Some((total, entry))
        })
        .collect();
    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.name.to_lowercase().cmp(&b.1.name.to_lowercase()))
            .then_with(|| a.1.id.cmp(&b.1.id))
    });
    scored.into_iter().map(|(_, entry)| entry).collect()
}

/// Warm/prefetch candidates when the launcher opens or a row gains
/// focus: top launchable rows, so Enter lands on a warm surface
/// (pull-through cache / pre-render) instead of a cold load.
pub fn prefetch<'a>(ranked: &[&'a AppEntry], limit: usize) -> Vec<&'a AppEntry> {
    ranked
        .iter()
        .filter(|entry| entry.launchable() && !entry.running)
        .take(limit)
        .copied()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, name: &str, health: Health, private: bool) -> AppEntry {
        AppEntry {
            id: id.into(),
            name: name.into(),
            summary: String::new(),
            surface: SurfaceKind::Mu,
            health,
            running: false,
            private,
            host: None,
            target: name.to_lowercase(),
        }
    }

    fn catalog() -> Vec<AppEntry> {
        vec![
            app("dev.fpl.deadwax", "Deadwax", Health::Healthy, false),
            app("dev.fpl.scribe", "Scribe", Health::Healthy, true),
            app("dev.fpl.weeper", "Weeper", Health::Missing, true),
            app("dev.fpl.synesthesia", "Synesthesia", Health::Degraded, false),
            app("fpl.twenty", "Twenty", Health::Healthy, false),
        ]
    }

    #[test]
    fn fuzzy_subsequence_and_prefix() {
        assert!(fuzzy_score("dw", "Deadwax").is_some());
        assert!(fuzzy_score("dead", "Deadwax").unwrap() > fuzzy_score("dax", "Deadwax").unwrap());
        assert!(fuzzy_score("xyz", "Deadwax").is_none());
        assert_eq!(fuzzy_score("", "Deadwax"), Some(0));
    }

    #[test]
    fn search_finds_named_spores() {
        let entries = catalog();
        let recents = Recents::default();
        for (query, want) in [
            ("dead", "Deadwax"),
            ("scr", "Scribe"),
            ("syn", "Synesthesia"),
            ("twenty", "Twenty"),
        ] {
            let ranked = rank(&entries, query, &recents, Audience::Private);
            assert_eq!(ranked[0].name, want, "query {query}");
        }
    }

    #[test]
    fn shared_and_tv_hide_private() {
        let entries = catalog();
        let recents = Recents::default();
        for audience in [Audience::Shared, Audience::Tv] {
            let ranked = rank(&entries, "", &recents, audience);
            assert!(ranked.iter().all(|e| !e.private));
            assert!(!audience.can_type() || audience == Audience::Shared);
        }
        assert!(!Audience::Tv.can_type());
    }

    #[test]
    fn missing_visible_but_sinks_and_not_launchable() {
        let entries = catalog();
        let ranked = rank(&entries, "", &Recents::default(), Audience::Private);
        let weeper = ranked.iter().find(|e| e.name == "Weeper").unwrap();
        assert!(!weeper.launchable());
        assert_eq!(ranked.last().unwrap().name, "Weeper");
    }

    #[test]
    fn recents_first_on_empty_query() {
        let entries = catalog();
        let mut recents = Recents::default();
        recents.record("fpl.twenty");
        recents.record("dev.fpl.deadwax");
        let ranked = rank(&entries, "", &recents, Audience::Private);
        assert_eq!(ranked[0].name, "Deadwax");
        assert_eq!(ranked[1].name, "Twenty");
    }

    #[test]
    fn prefetch_skips_running_and_missing() {
        let mut entries = catalog();
        entries[0].running = true;
        let ranked = rank(&entries, "", &Recents::default(), Audience::Private);
        let warm = prefetch(&ranked, 3);
        assert!(warm.iter().all(|e| e.launchable() && !e.running));
    }

    #[test]
    fn search_512_entries_within_budget() {
        let entries: Vec<AppEntry> = (0..budget::MAX_ENTRIES)
            .map(|i| app(&format!("dev.fpl.app{i}"), &format!("App {i}"), Health::Healthy, false))
            .collect();
        let start = std::time::Instant::now();
        for _ in 0..20 {
            let ranked = rank(&entries, "ap4", &Recents::default(), Audience::Private);
            assert!(!ranked.is_empty());
        }
        let per_keystroke = start.elapsed() / 20;
        assert!(
            per_keystroke.as_millis() < u128::from(budget::SEARCH_MS),
            "search took {per_keystroke:?} per keystroke"
        );
    }
}
