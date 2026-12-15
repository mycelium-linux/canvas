//! Measure the renderer-neutral Desktop/Project tree, caches and search.
//!
//! Fixtures are explicit: `--projects 10` means ten Desktops of one Project,
//! `--projects 100` means ten of ten, and `--projects 1000` means ten of one
//! hundred. `--input path` loads an owner-authored projection instead, which is
//! how the actual FPL roster is measured without inventing it here.
use canvas_core::desktop_projection::{
    DesktopProjection, DesktopScope, LayoutCache, LayoutKey, ProjectScope, ProjectionTree,
    SCHEMA_VERSION,
};
use std::{collections::BTreeMap, path::PathBuf, time::Instant};

fn main() {
    let mut total = 100usize;
    let mut input: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--projects" => total = args.next().and_then(|v| v.parse().ok()).unwrap_or(total),
            "--input" => input = args.next().map(PathBuf::from),
            other => panic!("unknown argument {other}"),
        }
    }
    let owner_fixture = input.is_some();
    let projection = match input.take() {
        Some(path) => serde_json::from_slice::<DesktopProjection>(&std::fs::read(path).unwrap())
            .expect("owner projection parses"),
        None => fixture(total),
    };
    let desktops = projection.desktops.len();
    let projects = projection.desktops.iter().map(|d| d.projects.len()).sum::<usize>();
    let mut build = Vec::with_capacity(32);
    let mut operations: BTreeMap<&'static str, Vec<u128>> = BTreeMap::new();
    for _ in 0..32 {
        let started = Instant::now();
        let tree = ProjectionTree::new(projection.clone()).unwrap();
        build.push(started.elapsed().as_micros());
        drop(tree);
    }
    let mut tree = ProjectionTree::new(projection.clone()).unwrap();
    for index in 0..2_000 {
        let started = Instant::now();
        let (_, window) = tree.window(index % 9, 9);
        std::hint::black_box(window.len());
        operations.entry("window9").or_default().push(started.elapsed().as_micros());
    }
    tree.set_query("project");
    for _ in 0..2_000 {
        let started = Instant::now();
        std::hint::black_box(tree.rows().len());
        operations.entry("search_all").or_default().push(started.elapsed().as_micros());
    }
    tree.set_query("project 7");
    for _ in 0..2_000 {
        let started = Instant::now();
        let (_, window) = tree.window(0, 9);
        std::hint::black_box(window.len());
        operations.entry("search_window9").or_default().push(started.elapsed().as_micros());
    }
    tree.set_query("");
    let first_desktop = tree.projection().desktops[0].id.clone();
    tree.toggle_desktop(&first_desktop);
    for _ in 0..2_000 {
        let started = Instant::now();
        let (_, window) = tree.window(0, 9);
        std::hint::black_box(window.len());
        operations.entry("expanded_window9").or_default().push(started.elapsed().as_micros());
    }
    let mut cache = LayoutCache::default();
    let key = LayoutKey {
        principal: tree.projection().principal.clone(),
        desktop_id: tree.projection().desktops[0].id.clone(),
        project_id: tree.projection().desktops[0]
            .projects
            .first()
            .map(|p| p.id.clone())
            .unwrap_or_default(),
    };
    cache.insert(key.clone(), 1, vec![7; 512]).unwrap();
    for _ in 0..20_000 {
        let started = Instant::now();
        std::hint::black_box(cache.get(&key, 1).map(<[u8]>::len));
        operations.entry("cache_get").or_default().push(started.elapsed().as_micros());
    }
    let mut delta = 0u128;
    for generation in 2..502 {
        let started = Instant::now();
        tree.apply(canvas_core::desktop_projection::ProjectionDelta {
            generation,
            acl_epoch: Some(1),
            desktop_upserts: vec![DesktopScope {
                id: tree.projection().desktops[0].id.clone(),
                name: "FPL".into(),
                acl_epoch: 1,
                projects: tree.projection().desktops[0].projects.clone(),
            }],
            desktop_removals: Vec::new(),
        })
        .unwrap();
        delta = delta.saturating_add(started.elapsed().as_micros());
    }
    let stats = |samples: &mut Vec<u128>| {
        samples.sort_unstable();
        let p = |percent: usize| samples[(samples.len() - 1) * percent / 100];
        serde_json::json!({
            "p50_us": p(50), "p95_us": p(95), "p99_us": p(99),
            "max_us": samples.last().copied(), "samples": samples.len()
        })
    };
    let mut build = build;
    let mut result = serde_json::json!({
        "fixture": if owner_fixture { "owner_projection" } else { "synthetic" },
        "desktops": desktops,
        "projects": projects,
        "rows_collapsed": desktops,
        "build": stats(&mut build),
        "delta_apply_avg_us": delta / 500,
        "cache": cache.metrics(),
    });
    for (name, mut samples) in operations {
        result[name] = stats(&mut samples);
    }
    println!("{}", serde_json::to_string_pretty(&result).unwrap());
}

fn fixture(total: usize) -> DesktopProjection {
    let desktops = 10usize;
    let per_desktop = (total / desktops).max(1);
    DesktopProjection {
        schema_version: SCHEMA_VERSION,
        generation: 1,
        acl_epoch: 1,
        principal: "avery".into(),
        desktops: (0..desktops)
            .map(|desktop| DesktopScope {
                id: format!("fpl-desktop-{desktop}"),
                name: format!("FPL Desktop {desktop}"),
                acl_epoch: 1,
                projects: (0..per_desktop)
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
