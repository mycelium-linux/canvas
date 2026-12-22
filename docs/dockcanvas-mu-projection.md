# DockCanvas Mu projection

Status: pure projection core implemented in `canvas_core::mu_projection`
(2026-12-21, branch `feat/dockcanvas-mu-projection-1221`); the Mu surface
host inside the iced DockCanvas app and the MCP/REPL registration are the
remaining steps, listed below. Nothing here renders Mu yet, and nothing
here changes Studio's RunAtLoad launch: DockCanvas stays up across the
next reboot exactly as installed today, and this core is what lets it
project Mu instead of replicating native KPIs/tasks/clock per display.

## What the core does

DockCanvas registers as one screen target in the one layout registry,
next to the TV and the browser:

- `ScreenRegistration::dockcanvas_studio(displays, now)` — screen id
  `dockcanvas-studio`, profile forced to `desk-multidisplay`, displays
  with geometry/orientation/primary as the host enumerates them
  (Studio: 1920x1200, 1920x1200 primary, 1200x1920 vertical).
  Re-registration after a host restart preserves the held page.
- `LayoutRegistry` — every screen's registration + held page, heartbeat
  intake, and `statuses()` with stale flags. A dead host shows stale,
  never absent and never live.

The placements envelope is the TV/browser wire shape, unchanged:
`widget_id` (instance id, e.g. `topbar-fpl`, `projects-card`,
`people-fpl`, `unibus-feed-fpl`, `fpl-todos-card`), universal `widget`
plus `filter` parameter (`todos-card` + `{"desktop":"fpl"}` — one
universal widget, never a per-desktop/per-display copy), normalized
`bounds` in milliunits of the assigned display, `layer`, and the opaque
Mu `spec` body.

`project` / `refresh` turn an envelope into per-display placements:

- **Omit-no-data**: missing/empty spec (empty `clock-card`) is dropped
  and reported in `omitted`, never rendered blank.
- **Page hold**: refresh takes the held page by reference and cannot
  move it. Placements addressed to another desktop/project are dropped
  and reported (`page_hold`); Mission/next-up is cross-desktop by
  design and survives the hold. Refresh holds Avery's page.
- **Stale flagged**: envelope age, publisher heartbeat age, and screen
  heartbeat age past the policy bounds (30s / 15s / 15s) set
  `stale` + `stale_reasons` on the projection and on every placement.
  Stale placements are still returned so the host can badge/dim them;
  they are never presented as silently-live frozen frames.
- **Assignment is data**: `DeskPolicy::studio_desk()` role rules put
  the focused desktop on the primary landscape, Mission/next-up on the
  remaining landscape, and feed/people on the vertical; the
  widget→affinity table names universal widgets only. A placement
  whose role has no display falls back to the focused display with
  `fallback: true` reported. Changing the desk shape is a policy edit.

One-call switch (the only thing that moves the held page):

```json
{"screen_id": "dockcanvas-studio", "desktop_id": "fpl", "project_id": "kurt"}
{"screen_id": "dockcanvas-studio", "desktop_id": "puget"}
{"screen_id": "dockcanvas-studio", "clear": true}
```

`switch_and_project` validates before mutating (unknown desktop/screen
changes nothing; `puget` canonicalizes to `puget-audio` through the
shared roster), applies the switch, and returns the recomputed
placements in the same call, including whether a requested focus widget
actually placed. The MCP tool is `canvas_switch_screen` with
`SwitchCommand` arguments; the Soil codemode/REPL form is
`(canvas/switch-screen :screen "dockcanvas-studio" :desktop "fpl"
:project "kurt")`. Same command/result shapes, so an MCP call and a
live REPL action cannot drift. The handler fetches the envelope for the
page being switched to inside the same call; a racing old-page envelope
is page-held out and reported, not an error.

## Where this plugs into `crates/canvas/src/main.rs` (read 2026-12-21)

Grounded in the current code; line numbers are this branch's base
(`e79af61`) and will drift, names are the anchor.

- **State**: `struct App` (main.rs:1185) already carries `displays:
  Vec<DisplayInfo>` (1213), `selected_display_ids` (1219),
  `desktop_id: String` (1255), `screen_profile: ScreenProfile` (1259,
  resolved in `App::new` at 1475 from `CANVAS_SCREEN_PROFILE`), and
  `windows: BTreeMap<iced::window::Id, Rect>` (1332). The projection
  state lands as one more field next to `screen_profile`:
  `mu_registry: canvas_core::mu_projection::LayoutRegistry` plus the
  latest `Projection`. Registration is built in `App::new` from
  `displays` (map `DisplayInfo { id, frame, primary }` to
  `DisplaySpec::new(id, frame.width, frame.height, primary)`), which
  is also where the heartbeat starts.
- **Window per display already exists**: `main()` (17915) runs
  `iced::daemon(boot, App::update, daemon_view)` (17971); the boot
  closure opens one window per `app.selected_display_frames()` (4079)
  via `canvas_window_settings(frame, kiosk)` (17446) and records each
  in `app.windows`. `App::replace_host_windows` (4063) redoes that set
  when the display target changes. No new windowing is needed for the
  projection: each `Projection.displays[]` entry is keyed by the same
  display id the window was opened for, and the host keeps the
  `window::Id → display_id` association alongside `windows`.
- **View path**: `daemon_view` (17432) delegates to `App::view(window)`
  (13807), which looks up the window's viewport rect, then renders
  `Layout::Canvas { placements }` sorted by layer, projecting each
  surface into the viewport with `project_to_viewport` (13888) and
  drawing it via `App::surface_widget` (11923). A projected Mu
  placement enters exactly there: `view` asks the latest `Projection`
  for this window's display, and each `ProjectedPlacement` becomes one
  absolutely-positioned element at its milliunit bounds scaled to the
  viewport, in layer order, with the stale badge when `stale` is set.
  That replaces the replicated native KPI/task/clock content on the
  desk; it does not add a second layout system.
- **Control path**: `enum Message` (786) + `App::update` is where a
  `Message::MuEnvelope(PlacementEnvelope)` (refresh) and
  `Message::MuSwitch(SwitchCommand)` (one-call switch) land, calling
  `mu_projection::refresh` / `switch_and_project` and storing the
  resulting `Projection`. The MCP registration is one more entry in
  `control_tools()` in `crates/canvas/src/mcp.rs` (464), next to
  `canvas_display_target` / `canvas_place_surface`, forwarding
  `SwitchCommand` over the existing owner-local control socket and
  returning the `SwitchReceipt` JSON.

## What the Mu surface host still needs (not faked here)

`App::surface_widget` matches on `enum ContentSource` (292): image,
PDF, markdown, terminal, spore, scene, data-viz, stream, live
image/video, external surface, and native `Widget { spec:
canvas_widgets::WidgetSpec }`. There is no Mu variant, and
`crates/canvas/Cargo.toml` has no webview dependency (no `wry`, no
WKWebView binding; the macOS deps are `objc2-app-kit`/`objc2-foundation`
for window management). The Mu HTML that exists in-tree is
`crates/canvas-web/mobile/mu_surface_page.js` — a presentation-only
page receiving typed `canvas.mu_surface@1` envelopes over a host bridge,
built for the mobile canary, not embedded in the iced app. So the
rendering host is a real decision, with two honest routes:

1. **Webview per display (actual Mu HTML/Soil, as on TV/browser).**
   Add a WKWebView child view per DockCanvas window (via `objc2` +
   WebKit bindings, or `wry` if its window model can be subordinated
   to the iced daemon's windows), load the same Mu surface page the
   browser screen loads, and feed it the projected placements/specs
   for that display. Needs: webview lifecycle tied to
   `replace_host_windows`, focus/HID routing (desk is pointer/keyboard;
   typing goes to the focused widget, never the TV), resize/scale per
   display, crash/reload of a webview without taking the daemon down,
   and proof the page holds Avery's page across refresh (the core
   guarantees the placements; the page must not navigate itself).
2. **Native Mu rendering in iced.** A new `ContentSource::Mu` variant
   rendered in `surface_widget` from the spec body. Needs a spec→iced
   renderer covering every widget kind the TV shows, kept in lockstep
   with the Mu Soil library forever — the bespoke-copy failure mode
   the universal-widget rule exists to prevent. Only defensible if the
   spec is a small closed vocabulary rendered by one shared table.

Recommendation: route 1, one webview per display hosting the same Mu
surface as `canvas.myc`, because the widgets, specs, and page-hold
behavior then exist exactly once. Either route must render the
`stale` flag visibly and must not invent data for omitted placements.

Also still needed, whichever route: the envelope producer wiring
(fetch/subscribe the placements envelope for the held page from the Mu
origin, heartbeat it, feed `Message::MuEnvelope`), and the
`canvas_switch_screen` MCP + Soil REPL registrations above.

## Bounded Mac build steps (when Studio load drops)

Studio load was ~98 on 2026-12-21 evening: no cargo on Studio and no
overlay bootstrap until it drops. Then, bounded and in order:

1. Fetch this branch on Studio; confirm RunAtLoad agent untouched
   (`launchctl print` for the DockCanvas agent; do not unload it).
2. `cargo test -p canvas-core mu_projection` and
   `cargo clippy -p canvas-core --all-targets -- -D warnings`;
   `cargo fmt --all --check`.
3. Wire the `App` field + registration in `App::new` (no rendering
   change yet); `cargo build -p canvas --features lua-scenes`
   (the `canvas` bin requires `lua-scenes`). Restart DockCanvas once,
   verify the registry status shows `dockcanvas-studio` /
   `desk-multidisplay` / 3 displays and the desk looks unchanged.
4. Add `Message::MuEnvelope`/`MuSwitch` + `canvas_switch_screen` MCP
   tool; verify one call switches desktop and returns placements,
   and a refresh for another desktop is page-held out.
5. Land the Mu surface host (route 1) behind the projection in
   `App::view`; screenshot all three displays: focused desktop on
   main, Mission/next-up on the second landscape, feed/people on the
   vertical, no replicated KPI/clock, empty widgets absent, stale
   badge visible when the producer is paused.
6. Reboot check only after 3–5 verify live: RunAtLoad brings
   DockCanvas back on the held page with Mu projected.
