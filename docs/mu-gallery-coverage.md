# Mu Gallery project — canonical widget coverage and renderer parity

Date: 2026-12-18. Canonical project bundle:
`config/deploy/firetv/mu-gallery.json` (`fpl.hysteresis.workspace@1`, project
`mu-gallery`, derived FireTV project ID `hysteresis-tv-fpl-mu-gallery`).
The same bundle is rendered by the existing Soil `mu_mobile.soil` web view and
translated by `canvas_workspace::hysteresis_projection` into the existing
FireTV workspace endpoint. No duplicate app, Python generator, or bespoke
Android gallery Activity is introduced.

## Pages (5, 4 tiled surfaces each, kiosk 12 s)

1. `overview` — **Overview · KPIs & Status**: `fleet-status` (FIXTURE), real
   `project-summary` (authorized snapshot), `deployment-note` (authorized
   receipt note), `recent-events` (FIXTURE).
2. `charts-line` — **Charts · Line & Sparkline**: real `marbles-activity`
   (authorized snapshot 14-day line), `throughput` (`time_series` FIXTURE),
   `gallery-line` / `gallery-function` (bounded FIXTURE previews derived from
   existing `lib/mu.soil` Mu Gallery/Journals specs).
3. `charts-bars` — **Charts · Bars & Scatter**: real `project-bars`
   (authorized snapshot counts), `gallery-bars` / `gallery-scatter` (FIXTURE
   previews from existing Mu Gallery source; scatter presents as bar rows on
   both shared renderers), `runtimes` (`ranked_bar` FIXTURE).
4. `tables` — **Lists · Status · Rich Card**: real `tree`, `child`, `agents`
   (8 of 24 observed agents shown) from the authorized snapshot; `ops-rich-code`
   (`rich_card` FIXTURE).
5. `coverage` — **Coverage · Supported & Unavailable**: explicit supported
   kinds, explicit unavailable kinds (grouped), coverage policy, and kiosk
   controls.

Fixtures reuse existing `config/widgets/*.json` specs and existing
`lib/mu.soil` Mu Gallery/Journals specs. Every fixture title/source begins with
`FIXTURE`; `data.provenance=sample` so Android labels it `Sample` instead of
claiming live telemetry. Real pages use the existing authorized Hysteresis/Mu
snapshot (`read 2026-12-18T00:15:06Z`) and are labelled `Stale` honestly while
cached.

## Canonical widget inventory (47 `canvas_widgets::WidgetKind` values)

| Group | Canonical kinds | Shared Mu project status | Responsible renderer / note |
| --- | --- | --- | --- |
| Supported shared | `status_list`, `event_log`, `rich_card`, `time_series`, `ranked_bar` | **Supported** | Same JSON spec consumed by Soil `mu_mobile.soil` and Android native (`StatusListView`, `RichCardView`, `TrendView`, `RankedBarView`) |
| Mu Gallery dialect | `soil.mu.plot.v1` kinds `bars`, `line`, `scatter`, `function` | **Supported / partial** | Web renders bars/scatter as bar rows and line/function as line rows; Android maps bars/scatter to `ranked_bar`, line/function to `time_series` (shared presentation parity) |
| Charts not supported by shared renderers | `pie_chart`, `stacked_bar`, `sankey`, `hierarchy`, `metric_board`, `distribution`, `histogram`, `heatmap`, `spectral_waterfall`, `quant`, `chart`, `rate_bars` | **Unavailable (explicit)** | Native desktop has visuals; shared Mu/Android shell lacks renderers; named on coverage page |
| Tables / trees / timelines | `table`, `span_timeline` (Gantt/flame/waterfall), `state_timeline`, `dag_graph`, `neural_graph`, `network_topology`, `spatial_tracks` | **Unavailable (explicit)** | Named on coverage page; `status_list` rows cover tree/list content honestly |
| Controls / inputs | `approval_card`, `command_palette`, `launcher`, `module`, `wiki_race_hud`, `wiki_race_trace` | **Unavailable (explicit)** | No fake controls; named on coverage page |
| Media / sensors | `media_card`, `media_transport`, `model_telemetry`, `lyrics_display`, `cdg_viewer`, `daw_deck`, `mix_field`, `meter`, `gauge`, `stat`, `ticker`, `clock`, `text`, `status`, `signal_view`, `hyperspace_shader` | **Unavailable on shared Mu project** | Some have native Android-only renderers (`clock`, `signal_view`, PDF/stream/boids/aquarium/conways content); not in shared Mu web definition yet and listed explicitly |
| Native-only content kinds (not WidgetKind) | `asset`/PDF, `stream`, `conways`, `scene` | **Unavailable on shared Mu project** | Existing FireTV workspaces retain them; this gallery does not invent network streams or assets |

### Renderer parity details

- **Web Mu (`crates/canvas-web/mobile/mu_mobile.soil`)**: renders
  `status_list`, `event_log`, `rich_card`, `time_series` (normalized to an
  SVG line sparkline with min/max/range), `ranked_bar`, and
  `soil.mu.plot.v1` `bars`/`line`/`scatter`/`function` (line and function use
  the SVG sparkline; scatter uses bar rows as the shared fallback).
  Page tabs and `page N / M` indicator are visible; unsupported specs show an
  explicit unavailable message, never fake data.
- **FireTV Android (`crates/canvas-android/android/dev/fpl/canvas`)**:
  `StatusListView` renders `status_list`, `time_series`, and `event_log`;
  `RichCardView` renders `rich_card`; `RankedBarView` renders `ranked_bar`.
  `provenance=sample` shows `Sample`; stale real snapshot shows `Stale`.
  Existing native `signal_view`/clock/toy/PDF/stream workspaces are untouched.
- **Kiosk rotation**: existing `menu.json page_rotation_ms` is extended with
  only this project (`hysteresis-tv-fpl-mu-gallery`: 12000 ms). Existing
  `taig-simulator` remains 15000 ms. `PageRotation` adds pause/resume, manual
  `step` override, and the Android shell shows `page N / 5 · Paused`, handles
  Play/Pause to pause/resume, Rewind/Fast-forward to step pages, and retains
  the existing D-pad workspace-menu page buttons as manual overrides.
- **Preserved workspaces**: new project is additive; the 16 existing retained
  workspaces plus Social-1 stay in the catalog. No visible workspace was
  switched during validation.
