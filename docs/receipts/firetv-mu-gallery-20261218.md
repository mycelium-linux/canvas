# Mycelium project views (Mu Gallery correction) — 2026-12-18

Status: **canonical project identity corrected to existing `mycelium`; six
Hysteresis views are rendered by the shared web/Android Mu projection with
actual authorized project resources and explicit unavailable associations.**

## Canonical identity and correction

- Canonical project: `marbles.project@1` entity `project/["mycelium"]` in
  Records book `fpl/avery/marbles`; revision
  `blake3:626ad64e892ec2e08d7fdca03d7faeccb7f6bafa0494fac5717de1f1a973ccaa`.
- Marbles tracker project key: `mycelium` (1:1 with the canonical project ID).
- No new project record, duplicate registry, standalone Hysteresis project or
  separate Mu Gallery application was created.
- Earlier synthetic owner-local transport ID `hysteresis-tv-fpl-mu-gallery` was
  removed from configuration. `hysteresis_projection` now uses the canonical
  project ID directly for project scope; only desktop scope retains a
  presentation transport ID. This is transport mapping, not product identity.
- `config/deploy/firetv/mu-gallery.json` is now a view/page collection on
  canonical project `mycelium`, preserving existing project metadata/task/
  activity/agent widgets while adding gallery views.

## Views and actual authorized resources

`config/deploy/firetv/mu-gallery.json` — **6 pages, 24 placements, 23 unique
surfaces**:

1. `overview` — **Mycelium · project overview** (`project-summary`,
   `mycelium-tasks-list`, `project-bars`, `deployment-note`).
2. `resources` — **Mycelium · resources** (`mycelium-resources`,
   `mycelium-images`, `mycelium-repositories`, `mycelium-unavailable`).
3. `charts-line` — **Charts · Line & Sparkline** (existing real activity widget
   + labelled fixtures).
4. `charts-bars` — **Charts · Bars & Scatter** (real Mycelium issue counts +
   labelled fixtures).
5. `tables` — **Lists · Status · Rich Card** (existing FPL observed agents
   widget + labelled fixture examples).
6. `coverage` — **Coverage · Supported & Unavailable** (explicit widget kinds,
   resource omissions, policy, kiosk controls).

Real canonical project data read from authorized Records/Marbles and FPL
Desktop VFS at 2026-12-18T19:28:13Z: 388 Mycelium issues (338 open, 39 review,
8 blocked, 1 in_progress, 2 deferred). Loam Image `dev` link
(`mycelium.project_image_link.v1`, `link_grants_access=false`, CID
`blake3:b10f71a8...`), two existing fixture live-image artifacts, and three
repository source refs from
`vfs://fpl/artifacts/projects/mycelium/mycelium-3iy2/live-image-session.json`
are shown. Spores and repository branch/commit association are explicitly
unavailable because the existing project linkage has no such typed association.
References never grant access; paths infer no ownership; no full project-model
migration was implemented.

## Shared renderers and presentation

- Web Soil renderer `crates/canvas-web/mobile/mu_mobile.soil`: line/function SVG
  sparklines, ranked bars, status/event/rich cards, visible `page N / 6`
  indicator, 10-foot layout with no clipping at 1920x1080.
- Native FireTV consumes the same JSON through
  `canvas-workspace::hysteresis_projection`; project scope maps to canonical
  `mycelium`, with native `StatusListView`, `RichCardView`, `TrendView`,
  `RankedBarView`.
- `config/deploy/firetv/menu.json`: `page_rotation_ms["mycelium"] = 12000` and
  menu item `Mycelium` (no standalone Gallery project). Kiosk is opt-in per
  display; pause/resume, manual step override and visible indicator remain.
- `canvas-tvctl ... hysteresis PATH --no-activate` still supports additive
  import without switching the visible workspace.

## Validation

- `cargo test -p canvas-workspace --lib hysteresis_projection`: **6/6 passed**
  (canonical project ID `mycelium`, 5 additional pages, 23 surfaces, 4 tiled
  placements per view, shared widget kinds, sample/snapshot provenance).
- Shared web renderer rendered all 6 view pages through existing
  `mu_mobile.soil` in headless Chromium at 1920x1080; screenshots checked for
  no clipping and canonical project/resource content.
- `PageRotationTest` continues to cover pause/resume, manual step, wrap,
  disable and slow cadence.

## Agora VFS artifacts

Root: `/home/ajmwagar/.local/share/fungos/desktops/fpl`.
Prefix: `vfs://fpl/artifacts/canvas/firetv-mycelium-views-20261218/`.

| View | File | Size | BLAKE3 CID | SHA-256 |
| --- | --- | ---: | --- | --- |
| Mycelium overview | `mycelium-overview.png` | 241481 | `blake3:518172159331df84fd7e26eb46218fc1e33d2962b8007078bbcee32423952fba` | `730252d38f4f8293375a2a24d721aa564600fd7f834db8025334fadb672fb336` |
| Mycelium resources | `mycelium-resources.png` | 186775 | `blake3:304d7ef30566245f170a4573046bfde113a0fe07f49b119252e80688d19b3344` | `5119a2a2ef39a9f05bfe87a89143b1ce2c388ad78515a2780980b11daaa808bb` |
| Charts line | `mycelium-charts-line.png` | 137273 | `blake3:4a332be534a0867d9caf9ff776ae490c0e9b4b49991c232e63d193e07d6f65f4` | `fd3af5c614db8c9c79ab11bce50b8128e7f43b81908db882fe3e14e1dd02bb05` |
| Charts bars | `mycelium-charts-bars.png` | 140549 | `blake3:d195f24aaa8736351589813afb2e4a70ea1977a60ff4e204b8cf3b07f68310a8` | `865fe8e84acf64738c9e3dcd334b3aaa8091b37093f7f1d369159c400a7f4eff` |
| Lists/status/card | `mycelium-tables.png` | 169477 | `blake3:fd91fb10b9039f2873672de85f8ca670c4b18ee2376d0e3bcb28671a86ed6140` | `b1694f9dab1f1eeb235c6ac86fe6da40df11e263f475fb1137e26dffccabafe2` |
| Coverage | `mycelium-coverage.png` | 209265 | `blake3:882196164ffac8ab82937365eb64b8710e4431c44e2f219625a5c31b74461b05` | `4e455fd5c2da4d2f331c93f3af20441196614d3593c0184f5445fe58eafdf4e1` |

Published alongside: `config/deploy/firetv/mu-gallery.json`,
`docs/mu-gallery-coverage.md`, this receipt (`REPORT.md`).

## FireTV correction deployment

- Same-signer multi-ABI candidate `dev.fpl.canvas.tv` `0.1.78-myceliumviews`
  vc79 (menu-only correction over vc77) installed in place on `192.168.2.97:5555`
  (AFTTIFF43, API 28, display override preserved). APK SHA-256:
  `a919df01cd3b4c0d8c315b826565731d0eda7e7cbe2beac9f089e432ebbc1746`; signer
  `CN=Canvas Play Resume Debug` SHA-256 `849fb92d...`.
- Canonical project workspace `mycelium` imported with `--no-activate` through
  the existing app-private endpoint: endpoint revision `18552 -> 18553`,
  catalog `18 -> 19`, `mycelium` present. Active/selected workspace remained
  `hysteresis-tv-fpl-verk-social-1` page 0; TV was not switched or given UI
  input. Screenshot after vc79 confirms the same Social-1 overview remains
  visible (`vfs://fpl/artifacts/canvas/firetv-mycelium-views-20261218/tv-after-mycelium-import-still-social1.png`).
- The previous synthetic transport workspace `hysteresis-tv-fpl-mu-gallery`
  cannot be deleted by the existing endpoint (no workspace-delete command); it
  remains a retired hidden catalog alias in `hidden_projects`, not a product
  project/menu item, and is not selected.
- Live Hysteresis refresh still needs a records-capable Soil REPL; cached
  project data is honestly labelled Stale.
- Architecture clarification is recorded in existing project-model work
  `mycelium-r8xj`; no full migration, new project record, duplicate task or
  registry was created.
