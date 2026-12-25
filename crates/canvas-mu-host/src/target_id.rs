//! Semantic target-ids (Canvas 100x T1): the Rust mirror of
//! `target-ids.js`. One scheme, two implementations, same tests:
//! deterministic from identity (never content/hash/order), lowercase
//! slug segments joined by ':', '/' only inside crumb paths.
//!   shell:back  dock:mission  desktop:fpl  crumb:fpl/transmog
//!   guide:desktop:fpl  launcher:dev.fungos.deadwax  page:deadwax
//!   widget:fpl:todo:add  card:project:transmog  person:ange
//!   todo:<task-id>  feed:<event-id>  flow:margin
//! Personal descriptors are dropped before listing on shared/tv.

// API surface for the resident driver / DCP projection; not every
// builder is called from this binary yet.
#![allow(dead_code)]

pub fn slug(s: &str) -> String {
    let mut out = String::new();
    let mut last_dash = true; // trims leading separators
    for c in s.chars() {
        let c = c.to_ascii_lowercase();
        if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
            out.push(c);
            last_dash = c == '-';
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "unnamed".into()
    } else {
        out
    }
}

pub fn shell(action: &str) -> String {
    format!("shell:{}", slug(action))
}
pub fn dock(name: &str) -> String {
    format!("dock:{}", slug(name))
}
pub fn desktop(id: &str) -> String {
    format!("desktop:{}", slug(id))
}
pub fn crumb(path: &[&str]) -> String {
    let parts: Vec<String> = path.iter().map(|p| slug(p)).collect();
    format!(
        "crumb:{}",
        if parts.is_empty() {
            "canvas".into()
        } else {
            parts.join("/")
        }
    )
}
pub fn guide(row_id: &str) -> String {
    format!("guide:{row_id}")
}
pub fn launcher(app_id: &str) -> String {
    format!("launcher:{}", slug(app_id))
}
pub fn page(page_slug: &str) -> String {
    format!("page:{}", slug(page_slug))
}
pub fn widget(desktop: &str, widget: &str, action: Option<&str>) -> String {
    match action {
        Some(a) => format!("widget:{}:{}:{}", slug(desktop), slug(widget), slug(a)),
        None => format!("widget:{}", slug(widget)),
    }
}
pub fn card(kind: &str, key: &str) -> String {
    format!("card:{}:{}", slug(kind), slug(key))
}
pub fn person(key: &str) -> String {
    format!("person:{}", slug(key))
}
pub fn project(key: &str) -> String {
    format!("project:{}", slug(key))
}
pub fn todo(task_id: &str, action: Option<&str>) -> String {
    match action {
        Some(a) => format!("todo:{}:{}", slug(task_id), slug(a)),
        None => format!("todo:{}", slug(task_id)),
    }
}
pub fn feed(event_id: &str) -> String {
    format!("feed:{}", slug(event_id))
}
pub fn flow(key: &str) -> String {
    format!("flow:{}", slug(key))
}

pub fn is_valid(id: &str) -> bool {
    let mut segs = id.split(':');
    let head = segs.next().unwrap_or("");
    if head.is_empty()
        || !head.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        || !head
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return false;
    }
    let rest: Vec<&str> = segs.collect();
    !rest.is_empty()
        && rest.iter().all(|s| {
            !s.is_empty()
                && s.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
                && s.chars().all(|c| {
                    c.is_ascii_lowercase()
                        || c.is_ascii_digit()
                        || matches!(c, '.' | '_' | '-' | '/')
                })
        })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Descriptor {
    pub target_id: String,
    pub label: String,
    pub role: String,
    pub private: bool,
    pub shared_label: Option<String>,
    pub disabled: bool,
}

/// Redaction at emission: shared/tv drop private descriptors entirely;
/// shared_label (lump label) replaces label when present.
pub fn redact(descriptors: &[Descriptor], audience: &str) -> Vec<Descriptor> {
    let shared = matches!(audience, "shared" | "tv");
    descriptors
        .iter()
        .filter(|d| is_valid(&d.target_id) && !(shared && d.private))
        .map(|d| {
            let mut out = d.clone();
            if shared {
                if let Some(l) = &d.shared_label {
                    out.label = l.clone();
                }
                out.private = false;
                out.shared_label = None;
            }
            out
        })
        .collect()
}

pub fn duplicates(descriptors: &[Descriptor]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut dup = Vec::new();
    for d in descriptors {
        if !seen.insert(d.target_id.clone()) {
            dup.push(d.target_id.clone());
        }
    }
    dup
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(id: &str, private: bool) -> Descriptor {
        Descriptor {
            target_id: id.into(),
            label: id.into(),
            role: "button".into(),
            private,
            shared_label: None,
            disabled: false,
        }
    }

    #[test]
    fn scheme_matches_canon() {
        assert_eq!(shell("back"), "shell:back");
        assert_eq!(dock("mission"), "dock:mission");
        assert_eq!(desktop("FPL"), "desktop:fpl");
        assert_eq!(crumb(&["FPL", "Transmog"]), "crumb:fpl/transmog");
        assert_eq!(guide("desktop:fpl"), "guide:desktop:fpl");
        assert_eq!(
            launcher("dev.fungos.deadwax"),
            "launcher:dev.fungos.deadwax"
        );
        assert_eq!(page("mission-neo"), "page:mission-neo");
        assert_eq!(widget("fpl", "todo", Some("add")), "widget:fpl:todo:add");
        assert_eq!(card("project", "Transmog"), "card:project:transmog");
        assert_eq!(person("Ange"), "person:ange");
        assert_eq!(todo("task-42", None), "todo:task-42");
        assert_eq!(feed("evt-7"), "feed:evt-7");
        assert_eq!(flow("margin"), "flow:margin");
    }

    #[test]
    fn stable_across_rerenders_and_content_changes() {
        // Identity in, same id out — label/content never consulted.
        assert_eq!(card("project", "transmog"), card("project", "transmog"));
        assert_eq!(slug("  Hello, World! "), "hello-world");
        assert_eq!(slug(""), "unnamed");
    }

    #[test]
    fn validity() {
        assert!(is_valid("shell:back"));
        assert!(is_valid("crumb:fpl/transmog"));
        assert!(!is_valid("shell"));
        assert!(!is_valid("Shell:back"));
        assert!(!is_valid("shell:"));
        assert!(!is_valid("shell:back now"));
    }

    #[test]
    fn redaction_drops_personal_on_shared_and_tv() {
        let page = vec![
            d("desktop:fpl", false),
            d("desktop:personal", true),
            d("shell:badge", true),
        ];
        for audience in ["shared", "tv"] {
            let out = redact(&page, audience);
            assert_eq!(out.len(), 1, "{audience}");
            assert_eq!(out[0].target_id, "desktop:fpl");
        }
        assert_eq!(redact(&page, "private").len(), 3);
    }

    #[test]
    fn shared_label_replaces_label() {
        let mut m = d("flow:margin", false);
        m.label = "Margin $2,700".into();
        m.shared_label = Some("Margin lump".into());
        assert_eq!(redact(&[m.clone()], "shared")[0].label, "Margin lump");
        assert_eq!(redact(&[m], "private")[0].label, "Margin $2,700");
    }

    #[test]
    fn uniqueness_check() {
        let page = vec![
            d("shell:back", false),
            d("dock:mission", false),
            d("shell:back", false),
        ];
        assert_eq!(duplicates(&page), vec!["shell:back".to_string()]);
    }
}
