# FireTV compositor with per-widget Mu tiles — physical TV receipt

Date: 2026-12-18 evening PT (2026-12-19 UTC). Branch
`feat/firetv-hysteresis-tv-1218`, existing PR #61. Builds on prior
`21fe427` / `738377a` (live Mu overlay+mTLS, data-in revisions, native freeze);
none of that was regressed.

Status: **acceptance met on physical FireTV (`192.168.2.97:5555`,
`AFTTIFF43`, FireOS API 28, armv8l) with same-key in-place install.**

## 1. What changed in this slice

- **Canvas remains a compositor.** The `mycelium` TV workspace now has a real
  WebGPU shader background (`aurora-drift`, speed 0.45; controllable by
  `canvasctl background`) and 36 separate surfaces placed by the shared layout
  solver. Mu tiles are semi-transparent panels (`rgba(8,13,19,0.66)`) over the
  shader; the GPU background is visible around and between tiles. The flat
  full-screen monolithic Mu WebView is no longer used for current `mycelium`.
- **Per-widget Mu tiles / iframes.** New
  `crates/canvas-android/android/dev/fpl/canvas/MuWidgetHost.java` creates one
  isolated WebView per Mu widget surface. Each WebView fetches its own live
  `/mu-widget?project_id=...&page_id=...&widget_id=...&kind=...` document and
  executes `mu_widget_page.js` in its own JS context; the host owns overlay +
  mTLS transport (page JS has no network/file/shell access). Each tile has its
  own `currentRevision` and only receives envelopes for its widget; a typed
  delta that does not name that widget leaves that tile's badge/revision
  untouched.
- **Multi-page Mu state.** `canvas-workspace::endpoint` now keeps independent
  Mu surface state/ACL/intent/head revision per `(project_id, page_id)` and
  exposes `mu_surface_pages` alongside the legacy `mu_surface` latest entry.
  `TvActivity.structuralProjection` ignores `mu_surface_pages` and `mu_surface`
  so data-in revisions update live tiles in place without rebuilding the
  workspace or reloading WebViews.
- **Real kiosk rotation + more widget types.** `config/deploy/firetv/mu-gallery.json`
  now has 7 tiled views / 27 surfaces, adding `timeline-map` with
  `metric_board` (KPI), `span_timeline` (Gantt), `state_timeline`, and
  `network_topology` (map) widgets alongside the existing status/list/event/
  rich-card/diff/time-series/ranked-bar/plot kinds. `TvActivity` page rotation
  advances pages (`Play/Pause` pauses; screenshots below show different pages).
- **Preserved native widgets shown alongside Mu.** New
  `scripts/firetv-compositor-stack.py` generates the TV workspace and typed
  data-in envelopes from canonical `config/deploy/firetv/mu-gallery.json` plus
  preserved native surfaces from the 19 retained workspaces:
  - `preserved` page: native analog clock (preserved `workspace-canvas-sync` /
    `tv-clock`), native text reader (`workspace-canvas-sync` `sync-notes`,
    fixed in `TvActivity` to render `text` instead of "Unsupported"), native
    PDF file reader (`tv-ipfs-reading` Attention PDF, sha256
    `bdfaa68d...`), and a Mu `fleet-status` tile.
  - `native` page: preserved boids, aquarium, conways plus a Mu tile.
  - All 19 project workspaces remain in the catalog (catalog count verified 19;
    rollback workspace `hysteresis-tv-fpl-verk-social-1` retained).
- **canvasctl controls presentation.** `canvas-tvctl` (and therefore
  `canvasctl --android SERIAL`) gained `page next|prev|INDEX`,
  `tile hide SURFACE`, `tile place SURFACE X Y W H` (new
  `PatchOperation::SetPageLayout`), and `background SHADER SPEED`, plus retry
  on stale endpoint revision during concurrent rotation. Existing
  `mu-surface push` carries per-page typed envelopes.

## 2. Physical install and workspace preservation

- APK: `dev.fpl.canvas.tv` `0.1.90-compositor` vc **91**, built from this
  branch on Agora with JDK 17 `javac`/`d8`/`aapt2`/`apksigner`; same signer
  `CN=Android Debug` certificate SHA-256
  `5f082516de99d625914cba6c96688d567a65b6efd421ec2e7464a6b7176f898b`.
  APK SHA-256 `4766c2f2b41688ce9852cd02f0d63eb8e6fdbdb0ca06a04cd2e45c4da2c4872e`
  (local artifact `~/artifacts/firetv-compositor-20261218/canvas-tv-0.1.90-compositor.apk`).
- Installed in place with `adb install -r`; `dumpsys package` reports
  versionCode 91 / versionName 0.1.90-compositor. Workspaces preserved:
  before/after catalog 19 projects including
  `tv-ipfs-reading`, `tv-ipfs-hmm`, `tv-clock`, `workspace-canvas-sync`,
  `tv-cat-toy-boids`, `tv-cat-toy-aquarium`, `conways`, `tv-tardy`,
  `tv-television`, `mycelium`, `hysteresis-tv-fpl-verk-social-1` and others.
- Native library SHA-256
  `034ffa4d1557589d29b4f51a2629d4dbfc1e820c5736a843f063ee7e6905c141`;
  overlay library unchanged `bf0d0c7f7ae7f1234ef04a9b29312543f242ea2d94602b44ca1e730448179dd1`.
- Canary release `0.1.0-wry-compositor-20261218` SHA-256
  `f35d86b5fbecc950fe018141ff3c116b6dba229651fa9222a10357b2b93c78a5`
  adds `/mu-widget` + `/mu-widget.js` while retaining `/mu-surface`,
  `/mu-surface.js`, SSO/health and existing `--render-spore` Loam path.
  Deployed on Agora behind the existing overlay + anycast DNS + mTLS route.

## 3. Live TV evidence

- **Compositor background + per-widget Mu tiles (overview):** screenshot
  `final-overview.png` shows 4 independent tiles (`project-summary`,
  `mycelium-tasks-list`, `project-bars`, `deployment-note`), each with its own
  fallback badge/revision, over the shader background (visible in margins/gaps
  and through translucent panels).
- **Timeline/KPI/map coverage + per-widget isolated revision:** screenshot
  `final-timeline-isolated.png` shows 4 different widget kinds at once:
  `kpi-board` metric_board **rev 22 delta**, `deploy-timeline` span_timeline
  **rev 21 snapshot**, `state-timeline` state_timeline **rev 21 snapshot**,
  `network-map` network_topology **rev 21 snapshot**. Log
  `final-r22-isolated.log`:
  `delivered delta revision=22 widget=kpi-board ... owned_revision=true`
  only; no broadcast/reload to the other three tiles.
- **Preserved clock + file reader alongside Mu:** screenshot
  `final-preserved.png` shows native analog clock, preserved text reader
  (`workspace-canvas-sync` notes), preserved PDF file reader (`Attention Is
  All You Need`) and a Mu `fleet-status` tile together over the shader
  background.
- **Canvasctl changes what shows:** `control-final.log` records accepted
  `background aurora-drift 0.45`, `page 5`, `tile hide timeline-map-network-map`,
  `tile place timeline-map-network-map 0.515 0.53 0.455 0.40`, `page 7`,
  `page 0`, and per-page `mu-surface push` requests. `tile hide/place` remove
  and restore the map tile in the active page layout (screenshot
  `final-timeline-map-hidden.png`).
- **Rotation actually advances:** after unpausing, physical TV active page
  went 0 -> 1 between captures (`final-rotation-a-page0.png` and
  `final-rotation-b-page1.png`; `CanvasRetained: rebuild workspace=mycelium`).
  Earlier run logs show pages resources -> charts-line -> charts-bars -> tables.
- **Pushed data-in revisions still advancing + D-pad intent:** log snippets
  `final-deliver-before-r22.txt` show independent per-widget snapshot rev 20 ->
  21; `final-r22-isolated.log` shows delta rev 22; `final-dpad-log.txt` shows
  `dpad ArrowDown/ArrowRight dispatched` and accepted focus intents
  (revision 21, target `project-summary`, `request_id` round-trip); `inspect`
  records the last accepted intent in `mu_surface_pages.overview.intent`.
- **Preserved widgets inventory (19 workspaces before/after):** clock analog/
  digital, text reader/sync notes, PDF file readers (Attention/HMM), boids,
  aquarium, conways, AirPlay/TV/holodeck/security/tardy streams, arcade
  `signal_view` catalogue, HTML5 `live_image`, scene text and Mu/legacy
  gallery. The `mycelium` compositor adds clock/text/PDF and boids/aquarium/
  conways pages while leaving every original workspace document selectable.

## 4. Screenshots published to VFS (Pris)

VFS root: `/home/ajmwagar/.local/share/fungos/vfs` on Pris. Published under
`vfs://fpl/artifacts/canvas/firetv-mu-compositor-20261218/`:
(Readback `fungos-vfs get --output` of final-overview matched local SHA-256.)

| VFS path | bytes | sha256 | BLAKE3 CID |
| --- | ---: | --- | --- |
| `final-overview.png` | 570080 | `7961120ae13a938ad0b075332da1a90e11b16d85a10c4f2a9e8525ec4d0d528b` | `blake3:bd43efd5efee886d71de05abfbcdd1118e128fe5527022ac52473968411c7459` |
| `final-preserved.png` | 490529 | `f85ea224a4acea14547c1ccf5edb97a3862f484f1cfbf5dc60fdb84dcfc97c87` | `blake3:ac756947a29f2d645fc1810a00abc91348a0af908d111116c98be5fcfcd1d208` |
| `final-timeline-isolated.png` | 419542 | `7218a43282d8787c48ecd2af124d89947f050362e37739306a1e4e1db669dba9` | `blake3:d848a93cf7b7aa4f3e47fb61f5cb88f8c5ba6bc03aede25719b79d93f66e2778` |
| `final-timeline-map-hidden.png` | 324810 | `1402770883d668e1194ec11ce910102e477ef62ce83d897eab6350776ce804b4` | `blake3:72f0f9375f4d815c3d3b278b202ec769334c737ef3df3ab00a16db42bb8a2a40` |
| `final-rotation-a-page0.png` | 584867 | `c27ee9008cc7a9fbc4f300d557835970e62f604d5d901cef74296395283979c8` | `blake3:ce152eb749f0840648e89b81a332aaf4bc61555818725be82c2a578e8d9b9136` |
| `final-rotation-b-page1.png` | 547600 | `d308e880c4db1ff1e7f72746b848818c24ccae65d09dbef1b4b5e38710b54baf` | `blake3:feaa96e6b03e6f8c633e1a9e1cc679c921d2075813111faa3b436cb4d24f326d` |
| `control-final.log` | 1473 | `3df5538e0d825d26840c9f3fe0871c849235dd58f957c8908abdae7b7cde7766` | `blake3:aef1464c89142266a73d9371642d43f5d6af830e446bfbc519cd9a78630ac3dd` |
| `final-r22-isolated.log` | 260 | `5af37b181b158323c556ff6f3cd41e909f3a3b7a550a3a14b0b70e9e71312153` | `blake3:855148bae6c91ab3b2944233ff1749ed5547b3bfc10d770c24b0bb95c16d545b` |
| `final-dpad-log.txt` | 525 | `4129326140a62d083f50c379c1c75cd5da054e8f12bef264243aeda41d0a0f89` | `blake3:e883a1112d0990fdddf6e6389f3c6a232e22bf632089de2c1761de77ef73c249` |

## 5. Tests / validation run

- Agora `cargo test -p canvas-workspace --lib --offline`: **109 passed, 0
  failed, 1 ignored** (includes updated `mu_gallery_project_projects_all_pages...`
  with 27 surfaces and new kinds).
- `cargo build --release --lib --target armv7-linux-androideabi --features
  android-native-video` for `canvas-android` succeeded.
- `cargo build --release -p canvas --bin canvas-mobile-canary --features
  lua-scenes` succeeded on Agora; `cargo build --bin canvas-tvctl --features
  shared-workspaces` succeeded locally (macOS) and Linux; Java compiled with
  JDK 17 and packaged with the same debug signer.
- APK in-place install/launch and physical TV logs/listener checks executed on
  `192.168.2.97:5555`; no Studio reboot or Dolt/remote rewrite was performed.

## 6. Verified vs not claimed

- **Verified:** physical same-key in-place TV install preserving 19 workspaces
  and rollback; WebGPU shader background visible with per-widget Mu WebView
  tiles; independent per-widget snapshot/delta revisions (rev20 -> 21 -> 22
  isolated to kpi-board); clock + text reader + PDF file reader shown alongside
  Mu; canvasctl page/background/visibility/placement commands accepted;
  kiosk rotation advancing between pages/screenshots; D-pad focus intents
  accepted/logged; screenshots published to VFS with SHA-256 + BLAKE3 and
  readback match; commit `c39cc74` on PR #61 branch
  `feat/firetv-hysteresis-tv-1218` pushed; Marbles task `dock-si44` updated via
  `mb update dock-si44 --append-notes` in records book `fpl/avery/marbles`
  (status review, receipt note appended, history event recorded).
- **Not claimed:** Wry-on-FireOS runtime (still blocked by Kotlin/AndroidX/Tao;
  labelled direct WebView fallback remains); every canonical widget kind
  rendered (explicit unavailable list stays explicit); durable offline cache on
  TV; PR merge (task remains review).
