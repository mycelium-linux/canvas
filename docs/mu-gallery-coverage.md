# Mycelium project views — canonical widget coverage and renderer parity

Date: 2026-12-18. Canonical project:
`marbles.project@1` entity `project/["mycelium"]` in Records book
`fpl/avery/marbles`, revision
`blake3:626ad64e892ec2e08d7fdca03d7faeccb7f6bafa0494fac5717de1f1a973ccaa`.
Marbles tracker project key is `mycelium` (1:1 with that canonical project ID).
No new project record or duplicate tracker was created.

`config/deploy/firetv/mu-gallery.json` is a Hysteresis view/page collection
for that existing project (`fpl.hysteresis.workspace@1`, `selected_project:
mycelium`). For project scope the transport adapter now uses the canonical
project ID directly (`mycelium`); no `hysteresis-tv-*` product identity is
invented. The kiosk interval in `config/deploy/firetv/menu.json` is an opt-in
display preference for project `mycelium` (`12000` ms), not a new project type.

## Views (7 tiled pages, 28 placements, 27 unique surfaces)

FireTV compositor update (2026-12-18 evening): the TV renders each Mu widget as
its own isolated WebView tile/iframe (`/mu-widget` + `/mu-widget.js`) over the
WebGPU shader background, with per-widget typed revisions. The gallery config
gained `timeline-map` (KPI board, span timeline, state timeline, network map);
the TV workspace stack adds preserved native pages for the retained `clock`,
text reader, PDF file reader, boids, aquarium and conways surfaces.

1. `overview` — **Mycelium · project overview**: canonical `project-summary`
   (Records/Marbles/VFS/ACL), real `mycelium-tasks-list` (actual project tasks),
   real `project-bars` (388 project issues: 338 open, 39 review, 8 blocked,
   1 in_progress, 2 deferred), and `deployment-note` (canonical model/ACL note).
2. `resources` — **Mycelium · resources**: `mycelium-resources` (typed
   associations), `mycelium-images` (Loam Images), `mycelium-repositories`
   (source references), `mycelium-unavailable` (explicit missing associations).
3. `charts-line` — real `marbles-activity` and derived net `gallery-line`
   from the authorized Marbles snapshot; `throughput` is the same real daily
   created/closed series in `time_series` form; `gallery-function` is an
   explicit honest-unavailable tile (synthetic waveform removed).
4. `charts-bars` — real `project-bars`, real `gallery-bars` (same canonical
   issue-status counts in a second view), real `runtimes` ranked-bar of the
   same issue statuses, and honest-unavailable `gallery-scatter`.
5. `tables` — existing FPL `agents` status widget (reused, read-only),
   `fleet-status` honest snapshot (no live probe), `recent-events` real
   delivery-event snapshot, and `ops-rich-code` real delivery-note snapshot.
6. `timeline-map` — real `kpi-board` snapshot (project issue shares),
   `deploy-timeline` actual branch commit timestamps from git log,
   `state-timeline` snapshot-derived lanes, and `network-map` topology snapshot
   from verified deployment receipts (stale-labelled, not a live probe).
7. `coverage` — explicit supported/unavailable kinds, real-data policy, and
   kiosk/display controls. No synthetic sample tile is presented in the kiosk.

Existing canonical project metadata, task, activity and agent widgets are
reused; the gallery adds views without replacing the canonical project model.

## Typed project resource associations

All references reuse existing project linkage/ACL artifacts; references never
grant access, and paths do not infer ownership. Missing associations are shown
explicitly unavailable. This is a view-level clarification, not a full project
model migration or a new registry.

| Association | Actual authorized source | View state |
| --- | --- | --- |
| Project + Marbles tracker | `fpl/avery/marbles` `project/["mycelium"]` revision `blake3:626ad64e...`; 388 issues read 2026-12-18T19:28:13Z | Shown |
| Records | same `fpl/avery/marbles` book/entity | Shown |
| VFS | `vfs://fpl/projects/fpl/mycelium/image-links.json`; authorized FPL Desktop only | Shown; path grants nothing |
| Loam Images | `mycelium.project_image_link.v1` link `dev` (`fpl-dev`), `link_grants_access=false`, CID `blake3:b10f71a8...`; live-image artifacts `vfs://fpl/artifacts/projects/mycelium/mycelium-3iy2/live-image-session.json` (CID `blake3:1cc327d7...`) and `mycelium-bgrp` (CID `blake3:238ee05d...`) | Shown; prod/other desktop denied |
| Repositories | existing artifact `identity.repository_refs`: `mycelium-linux/mycelium` (PR 100), `mycelium-linux/canvas` (PR 39), `mycelium-linux/loam` (PR 265/266) | Source identity shown; branches/commits unavailable as typed project linkage |
| Spores | no authorized typed Spore package identity/version/install reference in existing project linkage | Explicit unavailable |
| Agents | existing FPL observed `agents` status_list widget from `theseus:agents` snapshot | Shown; fleet source, not inferred project ownership |
| Hysteresis views | these 7 project views plus preserved standard project widgets and preserved native TV pages | Shown |

## Canonical widget inventory (47 `canvas_widgets::WidgetKind` values)

| Group | Canonical kinds | Shared view status | Responsible renderer / note |
| --- | --- | --- | --- |
| Supported shared | `status_list`, `event_log`, `rich_card`, `time_series`, `ranked_bar` | **Supported** | Same JSON spec consumed by Soil `mu_mobile.soil` and Android native (`StatusListView`, `RichCardView`, `TrendView`, `RankedBarView`) |
| Mu Gallery dialect | `soil.mu.plot.v1` kinds `bars`, `line`, `scatter`, `function` | **Supported / partial** | Per-widget Mu web tile renders bars/scatter as bar rows and line/function as SVG sparklines; Android maps bars/scatter to `ranked_bar`, line/function to `time_series` |
| Per-widget Mu KPI/timeline/map | `metric_board`, `stat`, `gauge`, `span_timeline`, `state_timeline`, `network_topology`, `neural_graph`, `dag_graph`, `table`, `heatmap`, `rich_card` markdown/diff | **Supported in Mu tile renderer** | Own WebView per widget; Android native fallback stays frozen/legacy and does not gain new kinds |
| Charts unavailable on shared views | `pie_chart`, `stacked_bar`, `sankey`, `hierarchy`, `distribution`, `histogram`, `spectral_waterfall`, `quant`, `chart`, `rate_bars` | **Unavailable (explicit)** | Named on coverage view |
| Tables / trees / timelines not in gallery | `dag_graph`, `neural_graph`, `spatial_tracks` (renderer has graph/map path; not in default 7 pages) | **Not shown by default** | Explicitly outside default page set; no fake data |
| Controls / inputs | `approval_card`, `command_palette`, `launcher`, `module`, `wiki_race_hud`, `wiki_race_trace` | **Unavailable (explicit)** | No fake controls |
| Media / sensors | `media_card`, `media_transport`, `model_telemetry`, `lyrics_display`, `cdg_viewer`, `daw_deck`, `mix_field`, `meter`, `gauge`, `stat`, `ticker`, `clock`, `text`, `status`, `signal_view`, `hyperspace_shader` | **Unavailable on shared Mu view** | Existing native-only workspaces remain untouched; named explicitly |
| Native-only content kinds | `asset`/PDF, `stream`, `conways`, `scene` | **Unavailable on shared Mu view** | Existing retained workspaces untouched |

## Data honesty, cache and layouts

There are no synthetic sample/fixture tiles in the kiosk. Every tile is either
an authorized canonical-project snapshot (observed 2026-12-18T19:28:13Z;
existing Hysteresis activity/agent data retains its own observed_at
2026-12-18T00:15:06Z) or an explicit honest-unavailable tile. Cached tile data
is labelled `STALE`; no timestamp or live telemetry is fabricated.

Each Mu tile keeps its last-good typed payload and the immutable page/program
in app-private storage (`files/mu-cache`), renders instantly from cache on
rotation, and refreshes the page/program with parallel HTTP GETs in the
background. Layout variants live in the shared `layouts` map in
`config/deploy/firetv/mu-gallery.json` (`grid-2x2` default, `hero-left`,
`hero-top`) and are applied by the shared stack generator or `canvasctl tile
place`; no geometry is hardcoded in TV code. `grid-2x2` was chosen after
screenshotting all three on the physical TV: it gives every widget enough
height for complete rows while keeping gaps/background visible.

## Fixtures and freshness (retired)

Historical fixture examples were removed from the kiosk (2026-12-18 follow-up).
`config/deploy/firetv/mu-gallery.json` now contains no `FIXTURE` title, source
or `provenance=sample`; `canvas-workspace` tests assert this.

## Kiosk / presentation

`config/deploy/firetv/menu.json` sets `page_rotation_ms["mycelium"] = 12000`;
existing `taig-simulator` remains 15000. `PageRotation` supports pause/resume
and manual step override; FireTV handles Play/Pause, Rewind/Fast-forward, shows
`page N / 9` on the compositor workspace (7 gallery views + preserved/native
pages) plus `Paused`, and retains D-pad view buttons as overrides. `canvasctl
--android` text commands `page next|prev|N`, `rotation pause|resume|toggle`, `tile hide|place`, and
`background SHADER SPEED` control page selection, kiosk pause/resume,
visibility/placement and the compositor background over the same authenticated
TV endpoint. Menu
item is `Mycelium` mapping to project ID `mycelium`; there is no standalone
Gallery project. The prior synthetic transport workspace
`hysteresis-tv-fpl-mu-gallery` remains only as a hidden retired catalog alias
on the previously deployed TV; it is not a product project or menu item.
