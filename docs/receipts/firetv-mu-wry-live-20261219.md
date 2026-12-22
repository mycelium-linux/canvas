# FireTV live Mu surface via overlay/mTLS — physical TV receipt

Date: 2026-12-19T02:0xZ (2026-12-18 ~18:0x PT). Branch
`feat/firetv-hysteresis-tv-1218`, implementation commit
`21fe427a7b1424c8aa7820fd7daca29e073bc686` (pushed to
`mycelium-linux/canvas`, existing PR #61 branch).

Status: **acceptance met on the physical FireTV for the labelled direct WebView
fallback host; Wry-on-FireOS remains unavailable and is documented below.**

## 1. Physical device and same-key install

- Target: `192.168.2.97:5555` `AFTTIFF43` (`brandenburg`), FireOS API 28,
  armv8l / `armeabi-v7a`.
- APK: `dev.fpl.canvas.tv` `0.1.84-wrymu`, versionCode **85**,
  minSdk 24 / targetSdk 28, same signer as prior installed app
  (`CN=Android Debug`, certificate SHA-256
  `5f082516de99d625914cba6c96688d567a65b6efd421ec2e7464a6b7176f898b`).
- APK SHA-256:
  `e4ddbb66492d5e66e3f6aa3248f035c252a2d357b9330feefb6a0032cf2deadc`
  (local artifact `~/artifacts/wry-firetv-20261218/canvas-tv-0.1.84-wrymu.apk`,
  built on Agora with `javac`/`d8`/`aapt2`/`apksigner` from
  `crates/canvas-android` + `libcanvas_android.so` SHA-256
  `5c420a87c7d83861aa5bd337b72aff7e9b237d85315901196a07c24ea72169a2`
  + overlay `libcanvas_overlay.so` SHA-256
  `bf0d0c7f7ae7f1234ef04a9b29312543f242ea2d94602b44ca1e730448179dd1`).
- Installed in place with `adb install -r`; lastUpdateTime
  `2026-12-18 17:56:16`; workspaces preserved (19 catalog projects, including
  rollback workspace `hysteresis-tv-fpl-verk-social-1`). Active/selected
  workspace is canonical `mycelium`, whose document is now a single
  `mu_surface` surface (`mu-gallery`, origin
  `https://hysteresis.myc/mu-surface`, page `overview`, page key
  `fpl/mycelium/project/overview`). No games or Moonlight launch was performed.
- APK `assets/` contains only `canvas-menu.json` and existing conways assets;
  **no Mu document/program or gallery snapshot is bundled**.

## 2. Surface engine and clean `canvas.mu_surface@1` contract

- **Wry blocker (code/build evidence):** `wry 0.57.3` Android requires Kotlin
  `WryActivity`/`RustWebView`/`Ipc`/`RustWebViewClient`/`RustWebChromeClient`
  glue + AndroidX (`appcompat`, `webkit`, `activity`, `lifecycle`, `core`) and
  Tao/NDK native-activity/looper binding. The same-key APK is a pure-Java
  `android.app.Activity` (`javac` + `d8` + `aapt2`); Agora has no `kotlinc`,
  AndroidX jars, or cached `wry`/`tao` crates. Wry cannot be added to this
  armv7 API 28 same-key APK without a separate Kotlin/AndroidX native host
  build; no Wry-on-FireOS run is claimed.
- **Direct WebView fallback (labelled as such)** is implemented in
  `crates/canvas-android/android/dev/fpl/canvas/MuSurfaceHost.java` and
  `OverlayTls.java` with the identical bridge contract:
  - The Java host fetches the live document and program itself from
    `https://hysteresis.myc/mu-surface` + `/mu-surface.js` over the verified
    userspace overlay + static anycast DNS + mTLS device certificate
    (`OverlayVpnService`/`OverlayBridge`/`canvas_overlay.so`); page JavaScript
    never receives credentials and has network loads blocked
    (`setBlockNetworkLoads(true)`, request interception, meta CSP
    `default-src 'none'`), no file access, and only `CanvasMuBridge.postIntent`.
  - Host pushes versioned `canvas.mu_surface@1` snapshot/delta envelopes via
    `mu_surface_publish` through the authenticated TV endpoint; the page renders
    typed widget specs and emits typed `canvas.mu_surface.intent@1` actions.
    Rust `MuSurfaceState::authorize_intent` validates identity, widget
    membership and ACL before receipt/effect.
  - Badge is permanently labelled
    `Mu surface · direct WebView fallback (Wry unavailable FireOS API28 armv7) · overlay+mTLS · https://hysteresis.myc/mu-surface · rev N · freshness`.
- **Live route proof (not redoing overlay/anycast/mTLS/failover acceptance):**
  TV overlay service auto-started by `TvActivity`, selected gateway `agora`
  (also peer `batty` alive), DNS `fd7a:115c:a1f0::53`, mTLS device identity
  `CN=device:firetv-afttiff43`; probe `/health` returned 200
  `{"auth":"FPL SSO","issuer":"https://sso.fpl.dev","ok":true}`. On the gateway,
  `canvas-mobile-canary` (release `0.1.0-wry-mu-20261218`, remembered at
  `/home/ajmwagar/.mycelium/software/canvas-mobile-canary/current`) serves the
  static presentation-only `/mu-surface` + `/mu-surface.js` program on
  `127.0.0.1:8898` behind the existing route. TV logcat from launch:
  `CanvasMu: GET https://hysteresis.myc/mu-surface via
  fd7a:115c:a1f0:0:5aab:28ee:ebe3:a67f bytes=4617`,
  `GET https://hysteresis.myc/mu-surface.js ... bytes=10630`,
  `live document loaded ... bytes=15239`; no bundled assets.

## 3. Pushed data revision and D-pad intent proof

Final delivery run (vc85, same app process, no reload/reinstall):

- Control endpoint accepted snapshot/rev5 then delta/rev6 via
  `mu_surface_publish` (`final-mu-rev1-snapshot-result.json` /
  `final-mu-rev5-delta-result.json`; payloads `mu-rev1-snapshot.json`,
  `mu-rev6-delta.json` include rev6 base 5 delivery delta).
- Logcat (`~/artifacts/wry-firetv-20261218/final-logcat-canvasmu.txt`):
  - `CanvasMu: delivered snapshot revision=5 page=overview origin=https://hysteresis.myc/mu-surface source=hysteresis.myc`
  - `CanvasMu: delivered delta revision=6 page=overview origin=https://hysteresis.myc/mu-surface source=hysteresis.myc`
  - No second document GET/reload occurred between snapshot and delta; the
    delta applied in place and the screenshot shows `revision 6 · delta` plus
    the updated `Revision 6 typed delta applied in place ... without page reload
    or APK reinstall` rich-card and `DATA-IN DELTA r6` node.
- D-pad round-trip logged on the same page:
  - `CanvasMu: dpad ArrowDown dispatched to Mu page`
  - `CanvasMu: intent {"accepted":true,"action":"focus","request_id":"dpad-1797645799004-1","revision":6,"target":"deployment-note"}`
  - `CanvasMu: dpad ArrowRight dispatched to Mu page`
  - `CanvasMu: intent {"accepted":true,"action":"focus","request_id":"dpad-1797645803167-2","revision":6,"target":"mycelium-tasks-list"}`
  - `inspect` after the key shows `data.mu_surface.intent =
    {"accepted":true,"action":"focus","revision":6,"target":"mycelium-tasks-list",...}`.
- **Data honesty:** pushed gallery overview widgets are the canonical project
  snapshot read `2026-12-18T19:28:13Z` (records/Marbles/VFS/ACL from
  `fpl/avery/marbles`), explicitly labelled `STALE · stale=true` with reason
  `canonical project snapshot read 2026-12-18T19:28:13Z; typed delta r6 applied
  ...`; these four overview widgets contain no fixtures presented as live. The
  data-in push revisions are operator proof deltas labelled as such, not
  claimed telemetry.

## 4. Screenshot published to VFS

- Content: physical TV `1920x1080` screenshot of the actual Mu Gallery surface
  rendering `revision 6 · delta` over the live hysteresis.myc document/program,
  with canonical overview widgets, stale label, and the labelled WebView
  fallback badge.
- Authoritative healthy node: Pris (`pris`) FPL Desktop VFS root
  `/home/ajmwagar/.local/share/fungos/vfs` (Studio/Agora disks were full; no
  data was deleted).
- VFS path:
  `vfs://fpl/artifacts/canvas/firetv-mu-wry-20261218/tv-mu-gallery-live-rev6.png`
- Size: `345868` bytes, media type `image/png`, version 1, hydration present.
- **BLAKE3 CID:**
  `blake3:b614fdd722f71ed420249be31f8e36df7cf93ed58bc3ffbfaeaffec76973d3f4`
- **SHA-256:**
  `5f2cbd46ad5445ce73b039988465df121677627e7f4337a430951778a203b5d1`
  (Pris `fungos-vfs get --output` readback matched local screenshot SHA-256).

## 5. Native deprecation, freeze, and migration matrix

Committed in `21fe427a7b1424c8aa7820fd7daca29e073bc686`:

- `docs/firetv-native-widget-deprecation.md` inventories every native
  widget/renderer/projection type with file paths and duplicated Mu kind,
  plus the migration matrix and explicit gaps.
- `@Deprecated` + `LEGACY native fallback … Frozen: bugfix-only` markers added
  to all native FireTV renderer classes/helpers
  (`StatusListView`, `TrendView`, `RankedBarView`, `RichCardView`,
  `AnalogClockView`, digital clock branch, `PdfSurface`/`PdfPageView`/
  `PdfViewport`, `ConwaysView`, `BoidsView`, `SignalView`, `StreamTileView`,
  `MattedVideoView`, `LibraryView`, `RecordTile`, `ReferenceControls`,
  `RecordSounds`, `MapRasterLayer`, `MapFramePump`, plus Rust native helpers
  `clock.rs`, `boids.rs`, `signals.rs`, `map_raster.rs`, `map_motion.rs`,
  `music.rs`, `assets.rs`).
- Native projection adapter `crates/canvas-workspace/src/hysteresis_projection.rs`
  remains frozen/legacy-marked. `package-info.java` documents the freeze/gate.
- `TvActivity` labels materialized `mu_surface` workspaces `· Mu`, shows
  `Legacy native fallback · not Mu` on legacy projections, and the new
  `MuSurfaceHost` badge always identifies the direct WebView fallback; native
  fallback is never presented as Mu.

## 6. Placement: which spores/processes run where

- **On the physical TV (presentation/input/cache):** `dev.fpl.canvas.tv`
  `TvActivity` Java shell + `MuSurfaceHost` direct WebView fallback with
  in-memory last-good typed Mu state/stale marking; `OverlayVpnService` +
  `libcanvas_overlay.so` userspace overlay member (iroh-tun/1 peer, static
  anycast DNS route, gateway RTT selection/failover). No Loam/Soil Wasm
  runtime or signed presentation spore is installed on TV yet; offline cache is
  in-memory last-good only.
- **On the nearest gateway (Agora):** `canvas-mobile-canary`
  (`hysteresis-spore-presentation`, 127.0.0.1:8898 behind Frontdoor/mTLS)
  serving the live Mu document/program; Records/Marbles/theseus agent scans,
  director/worker state, heavy Mu data prep, VFS and Frontdoor origin remain on
  the gateway. Existing verified overlay/anycast/mTLS/failover was not redone;
  only the canary service was updated/restarted to add the two static
  presentation routes.

## 7. Verified vs not claimed

- **Verified:** same-key FireTV install preserving workspaces/rollback; live
  document/program from `hysteresis.myc` over overlay/anycast/mTLS with no
  bundled Mu assets; typed `canvas.mu_surface@1` snapshot + delta applied in
  place without page reload/APK reinstall; physical TV screenshot published
  with CID+SHA; D-pad focus intent round-trip accepted and logged by Rust ACL;
  native widget/projection inventory, freeze markers, migration matrix, and
  commit/push.
- **Not claimed:** Wry-on-FireOS runtime (blocked by Kotlin/AndroidX/Tao as
  above; fallback used); full Loam/Soil presentation spore runtime, device
  Wasmtime/AOT budget measurement, or durable offline cache on TV; all six
  gallery pages/47 widget kinds rendered live (only overview with four
  canonical snapshot widgets was captured; the page program handles the core
  status-list/plot/rich-card/event-log contracts); live fresher-than-snapshot
  project telemetry (canonical snapshot is honestly marked stale); full
  placement-scheduler/migration policy proof; PR merge/close (task remains in
  review on branch commit `21fe427...`).
