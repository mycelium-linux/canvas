# FireTV Mu Gallery project — 2026-12-18

Status: **canonical Soil/Mu gallery definition, shared web/Android renderer
parity, signed same-key FireTV candidate vc77, additive TV workspace import
without switching the visible page, and Agora VFS artifacts verified.**

## Project definition (one source of truth)

`config/deploy/firetv/mu-gallery.json` is a canonical
`fpl.hysteresis.workspace@1` Mu bundle (`project_id` derived by the existing
adapter as `hysteresis-tv-fpl-mu-gallery`) with 20 surfaces across 5 tiled
pages:

1. `overview` — **Overview · KPIs & Status** (`fleet-status` FIXTURE, real
   `project-summary` authorized snapshot, `deployment-note` authorized receipt
   note, `recent-events` FIXTURE).
2. `charts-line` — **Charts · Line & Sparkline** (real `marbles-activity` 14d
   snapshot, `throughput` FIXTURE, `gallery-line`/`gallery-function` FIXTURE
   previews from the existing Mu Gallery/Journals source).
3. `charts-bars` — **Charts · Bars & Scatter** (real `project-bars` authorized
   snapshot, `gallery-bars`/`gallery-scatter` FIXTURE previews, `runtimes`
   `ranked_bar` FIXTURE).
4. `tables` — **Lists · Status · Rich Card** (real `tree`, `child`, `agents`
   snapshot; `ops-rich-code` `rich_card` FIXTURE).
5. `coverage` — **Coverage · Supported & Unavailable** (explicit supported
   kinds, explicit unavailable kinds, fixture policy, kiosk controls).

Every fixture title/source begins `FIXTURE` and has `provenance=sample`. Real
metrics come from the existing authorized Hysteresis/Mu snapshot read
`2026-12-18T00:15:06Z`; freshness is honestly labelled `Stale` while cached;
no timestamp or live telemetry is fabricated. The 47 canonical `WidgetKind`
values are inventoried in `docs/mu-gallery-coverage.md`; unavailable kinds are
named explicitly rather than rendered as fake controls or charts.

## Shared renderers (no duplicate UI/app)

- **Web Soil definition** `crates/canvas-web/mobile/mu_mobile.soil`:
  `status_list`, `event_log`, `rich_card`, `time_series` (line sparkline with
  samples/min/max), `ranked_bar`, and `soil.mu.plot.v1`
  `bars`/`line`/`scatter`/`function` (line and function use the SVG sparkline;
  scatter uses shared bar-row fallback), visible page indicator, 10-foot
  responsive layout with no clipping at 1920x1080.
- **Native FireTV Android** consumes the same JSON through the existing
  endpoint projection (`canvas-workspace::hysteresis_projection`), with native
  `StatusListView`, `RichCardView`, `TrendView`, and new `RankedBarView`; no
  bespoke gallery Activity or network/data path was added.
- **Kiosk opt-in**: `config/deploy/firetv/menu.json` adds only
  `page_rotation_ms["hysteresis-tv-fpl-mu-gallery"] = 12000`; existing
  `taig-simulator` remains 15000. `PageRotation` supports pause/resume and
  manual step override; FireTV handles Play/Pause, Rewind/Fast-forward, visible
  `page N / M` plus `Paused`, and keeps the existing D-pad workspace menu page
  buttons as manual overrides.
- `canvas-tvctl ...` text transport accepts `hysteresis PATH --no-activate`
  for additive workspace import without changing the selected workspace.

## Validation

- `cargo test -p canvas-workspace --lib`: **105 passed, 0 failed, 1 ignored**
  (includes all `hysteresis_projection` and gallery 5-page/20-surface tests).
- `cargo build --manifest-path crates/canvas-android/Cargo.toml --bin
  canvas-tvctl --features shared-workspaces`: passed on Bob/Agora.
- `PageRotationTest`: boundary, wrap, disable, manual defer, pause/resume,
  override, slow cadence, workspace reset passed.
- Web harness: all 5 pages rendered through the existing Soil
  `mu_mobile.soil` with the canonical bundle in headless Chromium on Agora at
  1920x1080; screenshots verified no clipping and line/bar/status/card pages.
- APK packaging: `javac -source 8 -target 8` against Android API 33, `d8
  --min-api 24`, `aapt2`, `zipalign`, `apksigner` all passed on Agora.
- Physical TV screenshot after deployment confirms the existing visible
  `hysteresis-tv-fpl-verk-social-1` overview is still shown; TV was not
  switched to the gallery.

## FireTV deployment

- Target: `192.168.2.97:5555`, AFTTIFF43, serial `G9V1TE102071013L`, API 28;
  display override `1920x1080` preserved; no display reset.
- Candidate: `dev.fpl.canvas.tv` `0.1.76-mugallery`, versionCode `77`,
  multi-ABI `armeabi-v7a` + `x86_64`; same existing signer
  `CN=Canvas Play Resume Debug` SHA-256
  `849fb92da6567e3880dc8d2c82b07b7b2fafff2d5c6b128b7f898a29d5f29e40`.
- APK SHA-256:
  `91d16487803969c44a474cb512280be9a0f51b7c6edb7e6e75d8c243c5c99edf`.
- In-place upgrade `adb install -r` succeeded (vc76 -> vc77), no uninstall and
  no data loss. App was relaunched; endpoint revision `18552`.
- Additive import used `canvas-tvctl` `--no-activate`: catalog `17 -> 18`
  projects, `hysteresis-tv-fpl-mu-gallery` present, active/selected document
  remains `hysteresis-tv-fpl-verk-social-1` page 0 with 4 surfaces. 16 prior
  retained workspaces plus Social-1 preserved.

## Agora VFS publication

Root: `/home/ajmwagar/.local/share/fungos/desktops/fpl` (authorized FPL
Desktop VFS on Agora-One). Prefix:
`vfs://fpl/artifacts/canvas/firetv-mu-gallery-20261218/`.

Per-page PNGs (all 1920x1080, `image/png`):

| Page | VFS path | Size | BLAKE3 CID | SHA-256 |
| --- | --- | ---: | --- | --- |
| Overview | `mu-gallery-overview.png` | 175749 | `blake3:355ebc42377436fc4e3b0bdf26fbc7b1b40df52f672f1e4734808ab693bd050d` | `a63ddd92d69bf99ecc0b5793a7e6eaaae39d8fb600c3d937371d22b871bfe375` |
| Charts line | `mu-gallery-charts-line.png` | 136518 | `blake3:8945a7944e2af1a96287f5e9bf7b4a238f6ac4ecebb19cd597a4403f3447c30a` | `490ffeedaf12ada0a2ca256d0518a4c37c8efb244b921321bf4850ac9999d01d` |
| Charts bars | `mu-gallery-charts-bars.png` | 145551 | `blake3:8d10d01bf1373e76e58110669b5a237e528986404925cd43f12f64410c0f16b3` | `9819f12b55fde525f998e3e9c69eaa5a8a2d1191d52acd52dcfa02360422a7e8` |
| Lists/status/card | `mu-gallery-tables.png` | 166061 | `blake3:03f5746121494f994117449f6b875305f48f3ebde170a0fa47b8bbd1e7c7d6b6` | `90d535350180bf2710ae5ccaa288b28ef02a4c1fe492cec0d92386d024d00827` |
| Coverage | `mu-gallery-coverage.png` | 188177 | `blake3:aa15202a6eb0fc4e7b638a209cc3c00aa9929a2b93a76d7b1e7ef444a441445f` | `aefeeed375b6d5d811d4c598c3c9c3efee135c9c0efc858bed4c5eecb458f21e` |

Additional published evidence: `canvas-tv-0.1.76-mugallery.apk`,
`mu-gallery.json`, `mu-gallery-coverage.md`, `tv-after-gallery-add-still-social1.png`,
`inspect-before.json`, `inspect-after.json`, `inspect-final.json`,
`tv-import-gallery.json`, and this receipt (`REPORT.md`).

## Freshness / remaining work

- Gallery real-data pages honestly remain `Stale` because no records-capable
  Soil REPL is available for a live Loam/Hysteresis refresh; the canonical
  cached snapshot is shown and labelled.
- The gallery workspace is installed and selectable on the physical TV, but
  the visible page was intentionally not switched. Founder approval to switch
  the visible TV to `hysteresis-tv-fpl-mu-gallery` is the remaining step.
- P1 lanes (embedded Moonlight/licence gate, Arcade multistore metadata,
  font/controller/fullscreen hardening) remain separate and untouched.
