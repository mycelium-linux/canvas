# Canvas top bar / chrome unification — 2026-12-21 14:45–14:52 PT

Avery: bottom Mission pill/handle overlap not ideal; current
desktop/page + switcher affordance should show in the top bar,
Soil/Mu driven, not baked into the Canvas APK. Headless work must
not steal the TV page: Avery restored Mycelium himself, so all proof
below preserves the live page (layout import without `--activate`)
and renders Mission/FPL offline via `shot_compare.py`.

## Verified live

- Bottom pill removed from every desktop page. The scoped Soil top
  bar is the topmost tile under the APK chrome on Mission control,
  Mycelium, FPL, Project, Puget, Ohm, and Wagar Family pages.
  Layout import owner_rev 25510 → 25511, active page preserved
  (Mycelium desktop, page 7/18 in document order; APK header reads
  8/19 counting overview). No `watching-switcher-handle` placement
  on any target page; verify output lists `watching-topbar-<ctx>`
  first on each.
- Soil/Mu path: `topbar.soil` (mu-ssr-status-tile) → soil-lang SSR
  on agora → hysteresis spore `mu-ssr-topbar.html` (1843 bytes,
  sections=1; loamd reload refused is the known generation-flip
  path, 8899 serves) → `mu_ssr_spec.topbar_specs()` fills tokens →
  `spec-topbar-<ctx>.json` → envelope publish (env_rev 7620–7622)
  → tile renderer. Producer tokens: desktop name, view/path,
  urgent badge, theme bg/accent from `desktop-themes.json`
  (mycelium theme added). No live-data literals in Soil.
- Sync by construction: one scoped widget per desktop
  (`topbar-mission`, `topbar-mycelium`, `topbar-fpl`, …) placed
  only on its own page, mirroring desktop-scoped People identity.
  Preload publishes every bar; the page swap reveals the right
  one, so the name cannot lag a transition or a manual restore
  (the old single pill read "Mission" on the Mycelium page).
  Badges: Mycelium 2 (blocked/invalid directors), FPL 3 (human
  To Dos), Mission 5 (sum); no badge where no count is backed.
  Project bar carries the breadcrumb path from
  `project-nav-state.json` instead of the old breadcrumb tile.
- Switch affordance: `▦ switch desktops · say a desktop` pill at
  the right of the bar on every page; voice/hover/focus semantics
  unchanged (`switcher.py open` fullscreen, name a desktop).
- Refresh loop regenerates top bars each cycle
  (`capacity_policy.py` in `refresh_loop.sh`, tar
  `spec-topbar-*.json`); loop was cleanly restarted for the script
  change (old pid 11570 → new pid 17619) and Canvas was never
  force-stopped. Producers (`fpl_desktop.py`, `mycelium_desktop.py`)
  no longer emit the bottom handle spec; `switcher_handle_spec`
  remains only as a deprecated unplaced alias.
- Screenshots: `tv-topbar-mycelium1449-live.png` (live TV, bar
  reads Mycelium · badge 2 · Mycelium desktop, no bottom pill),
  `tv-topbar-mission1449-page.png` and `tv-topbar-fpl1449-page.png`
  (offline renders, TV untouched; manifests beside them show live
  page Mycelium before/after, unchanged). Before frame:
  `tv-topbar-before-mycelium-live.png`.

## APK boundary (exact, proven by envelope/document inspection)

The native header (`MYCELIUM DESKTOP  PROJECT [Shared infra ▾]
Mycelium desktop · 8/19  Apps  14:48`) cannot be replaced or hidden
from the spore/envelope today:

- Live inspect (owner_rev 25510): document
  `chrome = {"canvas_padding": 0, "surface_gap": 0, "title": "hidden"}`
  — no header/chrome-hide field exists, and `title:"hidden"` is
  already set without hiding the bar. `background={kind:"theme"}`,
  `theme={source:"project"}`.
- tvctl capabilities: `workspace_read`, `workspace_import`,
  `session_launch/attach/detach/inspect`, `arcade_resolve` — no
  chrome, header, or page-set verb. Envelope
  (`mu_surface_publish`, page_key `fpl/shared-infra/project/watching`)
  controls widget payloads only; tile geometry is document-only.
- The PROJECT pill is `catalog.selected_project = "shared-infra"`
  (catalog name "shared infra"); the page label/count and Apps
  affordance are TvActivity selector chrome. Retargeting the
  project id to rename the pill was rejected in `host-layout.md`
  (multi-writer retarget of all surfaces + envelope producer).
- Therefore the Soil top bar reclaims the topmost tile row below
  the APK header (y .003, h .042 of the tile area); tiles below
  shrink via the Hysteresis solver instead of being overlapped.

## APK change to track (dock repo)

In `FuturePresentLabs/dock` (Canvas; identifiers still say dock),
TvActivity selector chrome:

1. Add a document chrome option, e.g. `chrome.header:
   "hidden" | "desktop" | "full"`, so a Soil/Mu top bar can own
   the full top edge and reclaim the native bar height
   (`barHeight()` reservation) instead of stacking under it.
   `"desktop"` could render the current desktop/view + switch
   affordance natively from document data, but Avery's direction
   is Soil/Mu driven, so `"hidden"` + spore top bar is preferred.
2. Keep PROJECT/catalog selection reachable when the header is
   hidden (Apps/overview affordance or a `page.set` / chrome
   intent the spore can invoke), so hiding chrome does not strand
   project switching.
3. A dedicated `page.set` tvctl verb (no document import, no
   WebView disposal) remains owed from `PAGE-SWITCHING.md`; the
   top bar's switch affordance is voice-only until then.

Until that lands, the stacked APK header + Soil top bar is the
verified state; do not guess-inject unknown chrome fields into the
live document.

## Rollback

Agora backup `~/tv-hysteresis-backup.json` (sha256 prefix
923bdfda21de9ea3, pre-import document) plus `.bak-topbar1448`
copies of every edited producer/layout file in this directory.
Re-running the previous `tv_hysteresis_layout.py` +
`hysteresis_layout.py` restores the bottom handle placements;
envelope top-bar widgets are harmless unplaced.
