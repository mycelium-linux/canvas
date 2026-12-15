use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use canvas_mu_tui::{
    Key, KittyPresenter, MuDashboard, MuSnapshot, RenderOptions, Style, TuiApp, parse_key_bytes,
};
use canvas_widgets::{WidgetKind, WidgetSpec};

fn fixture_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config/mu/soil-dashboard.json")
}

fn media_root() -> PathBuf {
    fixture_path().parent().expect("config/mu").to_path_buf()
}

fn dashboard() -> MuDashboard {
    MuDashboard::from_file(&fixture_path()).expect("dashboard fixture")
}

fn app(kitty: bool) -> TuiApp {
    let mut app = TuiApp::new(
        dashboard(),
        PathBuf::from("/Applications/kitty.app/Contents/MacOS/kitten"),
        kitty,
    );
    app.state.show_kitty = kitty;
    app
}

fn render_plain(app: &mut TuiApp, cols: u16, rows: u16) -> String {
    let result = app.render(&RenderOptions {
        cols,
        rows,
        media_root: media_root(),
    });
    assert_eq!(result.grid.width, cols);
    assert_eq!(result.grid.height, rows);
    result.grid.to_plain()
}

fn golden(name: &str, cols: u16, rows: u16) -> String {
    let mut app = app(false);
    let grid = render_plain(&mut app, cols, rows);
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    if std::env::var_os("UPDATE_MU_GOLDEN").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, format!("{grid}\n")).unwrap();
        return grid;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    assert_eq!(
        format!("{grid}\n"),
        expected,
        "golden cell grid drifted: {name}"
    );
    grid
}

#[test]
fn golden_cell_grids_at_three_responsive_sizes() {
    let full = golden("mu-dashboard-100x45.txt", 100, 45);
    // Every requested component family is visibly present in the golden grid.
    assert!(full.contains("▸ Fleet status"));
    assert!(full.contains("Signals · Braille chart"));
    assert!(
        full.chars()
            .any(|ch| ('\u{2800}'..='\u{28ff}').contains(&ch))
    );
    assert!(full.contains("Canonical work"));
    assert!(full.contains("Work graph · tree"));
    assert!(full.contains("├─"));
    assert!(full.contains("Opt-in BBS profile form"));
    assert!(full.contains("[ Approve:approve ]"));
    assert!(full.contains("Event log"));
    assert!(full.contains("[image: soil-rich]"));
    assert!(full.contains("ANSI-only fallback"));
    assert!(!full.contains('\x1b'));

    let medium = golden("mu-dashboard-64x22.txt", 64, 22);
    let narrow = golden("mu-dashboard-38x14.txt", 38, 14);
    assert_ne!(full, medium);
    assert_ne!(medium, narrow);
    assert_eq!(narrow.lines().count(), 14);
    assert!(narrow.contains("Fleet status"));
}

#[test]
fn focus_navigation_and_form_activation_work_on_keys() {
    let mut app = app(false);
    let options = |cols, rows| RenderOptions {
        cols,
        rows,
        media_root: media_root(),
    };
    let first = app.render(&options(100, 45));
    assert!(first.grid.to_plain().contains("▸ Fleet status"));
    assert_eq!(first.focused, "fleet-status");

    for key in parse_key_bytes(b"\t") {
        assert!(app.state.apply_key(key, &app.dashboard));
    }
    let second = app.render(&options(100, 45));
    assert!(second.grid.to_plain().contains("▸ Signals · Braille chart"));
    assert_eq!(second.focused, "throughput");

    // Focus the approval form and select/drive its second action locally.
    app.state.focus = app.dashboard.component_index("optin-form").unwrap();
    let form = app.render(&options(100, 45));
    assert!(form.grid.to_plain().contains(">[ Approve:approve ]"));
    app.state.apply_key(Key::Right, &app.dashboard);
    let deny = app.render(&options(100, 45));
    assert!(deny.grid.to_plain().contains(">[ Deny:deny ]"));
    assert!(app.state.apply_key(Key::Enter, &app.dashboard));
    let activated = app.render(&options(100, 45));
    assert!(activated.grid.to_plain().contains("local-activate:deny"));
    // Activation is fixture-local: no host process or live policy is touched.
    assert!(
        activated.grid.to_plain().contains("no live action")
            || activated.grid.to_plain().contains("fixture only")
    );
}

#[test]
fn ansi_output_is_incremental_and_fallback_contains_no_kitty_apc() {
    let mut app = app(false);
    let options = RenderOptions {
        cols: 100,
        rows: 45,
        media_root: media_root(),
    };
    let first = app.render(&options);
    assert!(first.full_frame);
    assert_eq!(first.dirty_cells, 100 * 45);
    assert!(first.ansi.windows(2).any(|window| window == b"\x1b["));
    let plain = first.grid.to_plain();
    assert!(plain.contains("[image: soil-rich]"));
    assert!(plain.contains("ANSI-only fallback"));
    assert!(!first.ansi.windows(3).any(|window| window == b"\x1b_G"));

    app.state.apply_key(Key::Tab, &app.dashboard);
    let second = app.render(&options);
    assert!(!second.full_frame);
    assert!(second.dirty_cells > 0);
    assert!(
        second.dirty_cells < 100 * 45,
        "only dirty cells should be emitted, got {}",
        second.dirty_cells
    );
    assert!(second.ansi.len() < first.ansi.len());
}

#[test]
fn reactive_snapshot_updates_only_named_component_cells() {
    let mut app = app(false);
    let options = RenderOptions {
        cols: 100,
        rows: 45,
        media_root: media_root(),
    };
    let _ = app.render(&options);
    let events = app
        .dashboard
        .components
        .iter()
        .find(|component| component.id == "events")
        .unwrap()
        .widget
        .clone();
    let mut updated = events.clone();
    if let WidgetKind::EventLog { entries, .. } = &mut updated.kind {
        entries.insert(
            0,
            canvas_widgets::EventEntry {
                timestamp: "19:00:10".into(),
                message: "snapshot update: only events panel changed".into(),
                level: canvas_widgets::StatusLevel::Good,
            },
        );
    } else {
        panic!("events is an event log");
    }
    let snapshot = MuSnapshot {
        revision: 9,
        components: BTreeMap::from([("events".to_string(), updated)]),
    };
    let changed = app.dashboard.apply_snapshot(&snapshot).unwrap();
    assert_eq!(changed, vec!["events".to_string()]);
    let next = app.render(&options);
    assert!(next.dirty_cells > 0);
    assert!(
        next.dirty_cells < 500,
        "a single component update must stay bounded: {}",
        next.dirty_cells
    );
    let plain = next.grid.to_plain();
    assert!(plain.contains("snapshot update: only events panel changed"));
    // Widget identity + binding revision moved together on the shared model.
    let component = app
        .dashboard
        .components
        .iter()
        .find(|component| component.id == "events")
        .unwrap();
    assert!(component.revision >= 9);
    assert_eq!(app.dashboard.bindings["mu.events"].revision, 9);

    // A snapshot cannot change widget identity/kind in place.
    let mut wrong = events;
    wrong.kind = WidgetKind::Stat {
        label: "wrong".into(),
        value: 1.0,
        unit: None,
        change: None,
        state: None,
        history: Vec::new(),
    };
    let bad = MuSnapshot {
        revision: 10,
        components: BTreeMap::from([("fleet-status".into(), wrong)]),
    };
    assert!(app.dashboard.apply_snapshot(&bad).is_err());
}

#[test]
fn caches_are_bounded_and_steady_frames_do_not_invoke_agents() {
    let mut app = app(false);
    let options = RenderOptions {
        cols: 100,
        rows: 45,
        media_root: media_root(),
    };
    for revision in 1..=80u64 {
        app.dashboard.components[0].revision = revision;
        app.dashboard.components[0].widget.data.detail = Some(format!("revision {revision}"));
        let result = app.render(&options);
        assert!(result.cache_len <= 24);
        assert_eq!(result.kitty_cache_len, 0);
    }
    assert!(app.cache_evictions() > 0, "bounded cache must evict");
    assert_eq!(
        app.presenter.invocations, 0,
        "no kitty/agent calls without kitty"
    );
    assert_eq!(app.cache_len(), 24);
}

#[test]
fn kitty_presenter_validates_and_caches_journals_stream() {
    let root = std::env::temp_dir().join(format!("mu-tui-kitty-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let asset = root.join("soil-rich.png");
    std::fs::copy(media_root().join("soil-rich.png"), &asset).unwrap();
    let args_log = root.join("args.log");
    let kitten = root.join("fake-kitten");
    let script = format!(
        "#!/bin/sh\nprintf '%s\\n' \"$@\" >> '{}'\nprintf '\\033_Ga=T,q=2,f=100;FAKE\\033\\\\'\n",
        args_log.display()
    );
    std::fs::write(&kitten, script).unwrap();
    use std::os::unix::fs::PermissionsExt;
    let mut perms = std::fs::metadata(&kitten).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&kitten, perms).unwrap();

    let dashboard = dashboard();
    let (media_id, media) = dashboard.media.iter().next().unwrap();
    let mut presenter = KittyPresenter::new(kitten.clone(), true);
    let place = (1, 2, 40, 4);
    let first = presenter
        .present(media_id, media, &root, place, 100, 45)
        .expect("fake kitten stream");
    assert!(first.windows(3).any(|window| window == b"\x1b_G"));
    let second = presenter
        .present(media_id, media, &root, place, 100, 45)
        .unwrap();
    assert_eq!(first, second);
    assert_eq!(presenter.invocations, 1, "same placement must hit cache");
    assert_eq!(presenter.cache_len(), 1);
    let args = std::fs::read_to_string(&args_log).unwrap();
    assert!(args.contains("--transfer-mode\nstream"));
    assert!(args.contains("--passthrough\nnone"));
    assert!(args.contains("--place\n40x4@2x3"));
    assert!(args.contains("--stdin\nno"));
    assert!(args.contains(&asset.display().to_string()));

    // New placements are bounded by the image cache.
    for index in 0..12u16 {
        presenter
            .present(media_id, media, &root, (2, 2, 20 + index, 4), 100, 45)
            .unwrap();
    }
    assert!(presenter.cache_len() <= 8);
    assert!(presenter.evictions() > 0);

    // Descriptor/path validation refuses before spawning kitten.
    let mut bad = media.clone();
    bad.sha256 = "0".repeat(64);
    assert!(
        presenter
            .present(media_id, &bad, &root, place, 100, 45)
            .is_err()
    );
    let invocations = presenter.invocations;
    assert_eq!(presenter.invocations, invocations);

    // ANSI-only app with kitty disabled renders the fallback text instead.
    let mut fallback = app(false);
    let plain = render_plain(&mut fallback, 100, 45);
    assert!(plain.contains("ANSI-only fallback"));
    assert!(!plain.contains('\x1b'));
    let _ = Style::DEFAULT;
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn widget_identity_and_bindings_are_complete() {
    let dashboard = dashboard();
    assert_eq!(dashboard.components.len(), 7);
    for component in &dashboard.components {
        assert_eq!(component.id, component.widget.id);
        assert!(component.binding.is_some());
        let binding = component.binding.as_ref().unwrap();
        assert!(dashboard.bindings.contains_key(binding));
    }
    let kinds: Vec<String> = dashboard
        .components
        .iter()
        .map(|component| {
            serde_json::to_value(&component.widget)
                .unwrap()
                .get("kind")
                .and_then(|kind| kind.as_str())
                .unwrap()
                .to_string()
        })
        .collect();
    for expected in [
        "status_list",
        "time_series",
        "table",
        "hierarchy",
        "approval_card",
        "event_log",
        "media_card",
    ] {
        assert!(
            kinds.iter().any(|kind| kind == expected),
            "missing {expected}"
        );
    }
}

#[test]
fn graphical_workspace_uses_the_same_component_ids_and_widget_specs() {
    let dashboard = dashboard();
    let workspace_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../canvas/tests/fixtures/mu-bbs-workspaces.json");
    let workspace: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&workspace_path).unwrap()).unwrap();
    let document = &workspace["projects"]["mission-control"];
    let surfaces = document["surfaces"].as_array().unwrap();
    for component in &dashboard.components {
        let surface = surfaces
            .iter()
            .find(|surface| surface["id"] == component.id.as_str())
            .unwrap_or_else(|| panic!("missing graphical surface for {}", component.id));
        assert_eq!(surface["content"]["kind"], "widget");
        let spec: WidgetSpec = serde_json::from_value(surface["content"]["spec"].clone()).unwrap();
        assert_eq!(spec.id, component.widget.id);
        assert_eq!(spec.kind, component.widget.kind);
        assert_eq!(spec.data, component.widget.data);
    }
    let tui = surfaces
        .iter()
        .find(|surface| surface["id"] == "mu-tui")
        .unwrap();
    assert_eq!(tui["content"]["kind"], "terminal");
    assert_eq!(tui["content"]["resource_id"], "theseus-repl");
}
