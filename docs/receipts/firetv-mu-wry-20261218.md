# FireTV Mu surface / Wry + live transport correction — 2026-12-18

Status: **blocked on live FireTV proof; host-side clean contract slice landed;
bundled HTML source of truth removed; native projection fallback restored as
interim visible state.** This receipt supersedes the bundled-HTML interim vc80
surface. It does not claim Wry-on-FireOS, live data-in, or placement acceptance.

## What was built

- `crates/canvas-workspace/src/mu_surface.rs` implements the versioned
  `canvas.mu_surface@1` host-to-page envelope and `canvas.mu_surface.intent@1`
  page-to-host typed intent contract: project/page/widget identity, revision
  dedupe/delta/base-revision/resync, explicit live/stale/unavailable freshness
  with last-good retention, reused `soil.mu.status_list.v1` /
  `soil.mu.plot.v1` / `canvas.widget.v2` payload validation, and ACL/action
  validation for navigate/focus/action intents. Tests: 3/3 pass.
- Removed the bundled `assets/mu-gallery/` HTML snapshot and `project_html`
  path from the worktree; TV was restored from the HTML asset workspace to the
  existing canonical `mycelium` native projection fallback (23 surfaces, kiosk
  rotation retained).
- Same-key FireTV APK `dev.fpl.canvas.tv` `0.1.80-nativefallback` vc81
  (SHA-256 `65c8a80f82900e3413560851450c4ddb85590b1e4f140dfecb46e2b5a52016a6`,
  signer `CN=Canvas Play Resume Debug`) installed in place; APK contains no
  `assets/mu-gallery` entries. Catalog 19 preserved; active workspace
  `mycelium` page 3 native fallback; rollback remains
  `hysteresis-tv-fpl-verk-social-1`.
- Fallback screenshot:
  `/Users/ajmwagar/artifacts/firetv-mu-gallery-switch-20261218/tv-native-fallback-after-html-rollback.png`
  (1920x1080, SHA-256 `36168f60b72b105af0bab656aaa71054824d7d7fb0106720be04866d70a8004d`).

## Engine decision / Wry-on-FireOS blocker (code evidence)

- Wry 0.57.3 is the primary requested host. Its Android backend
  (`$CARGO_HOME/registry/src/.../wry-0.57.3/src/android/`) requires Kotlin glue
  `WryActivity.kt` (extends `androidx.appcompat.app.AppCompatActivity`),
  `RustWebView.kt`, `Ipc.kt`, `RustWebViewClient.kt`, `RustWebChromeClient.kt`,
  AndroidX WebKit/Activity/AppCompat/Lifecycle/Core, and Tao/NDK native
  activity/looper binding. The current FireTV APK is a pure-Java
  `android.app.Activity` built with `javac` + `d8` + `aapt2`; it has no Kotlin
  runtime or AndroidX jars. Agora has no `kotlinc` and no AndroidX jars, and
  `wry`/`tao` are not in its cargo cache. `loam-window` is a desktop-only Wry
  host. Therefore Wry cannot be introduced into this armv7 API28 APK without a
  new Kotlin/AndroidX native host build; direct Android WebView fallback is the
  permitted host only when it implements this exact contract. No fallback live
  surface is claimed yet (see transport blocker).
- Blitz verdict: `spikes/blitz-wasm` and `spikes/blitz-html` are desktop/wasm
  probes pinned to `blitz-html = 0.3.0-beta.2`; no Android/FireTV build, wgpu
  surface or Mu-subset parity exists. Bounded Blitz spike filed as successor;
  it does not block the Wry/WebView slice.

## Live transport evidence / gaps

- TV device: `192.168.2.97:5555`, FireOS 9 / API 28, `armv8l`, Ethernet
  `NOT_VPN`, DNS `1.1.1.1`/`9.9.9.9`; `ping hysteresis.myc` -> unknown host.
  `com.amazon.webview.chromium` exists; no app VpnService or iroh-tun client is
  present in the current APK/tree.
- Host overlay: `iroh-tun` is a standalone host process (`mycelium0` on Agora,
  `utun220` on Studio) with `/48` ULA routes `fd7a:115c:a1f0::/48`; no Android
  TUN/VpnService or userspace overlay join is implemented for FireOS. The
  existing Mycelium service proxy is a host-loopback SOCKS/HTTP over iroh path,
  not on the TV.
- Service catalog: Mycelium currently publishes one `hysteresis.myc` service
  lease (`agora-one`, endpoints `http://127.0.0.1:8898` and
  `https://agora-one.tail5ba253.ts.net:8444`, application
  `hysteresis-spore-presentation`), not a multi-replica anycast pool. Agora DNS
  resolver is `localhost-only` (`service_address: null`); dnsmasq has no
  anycast `<fleet-prefix>::53` listener, and `hysteresis.myc` is not in the
  DNS zone/records. The Frontdoor route is local to Agora.
- Consequence: `https://hysteresis.myc/` cannot currently be resolved or
  reached from the FireTV over the required overlay/anycast path. No hardcoded
  IP, LAN-only route, public DNS or bundled snapshot was substituted to fake
  live proof. Smallest next transport slice is a FireOS overlay join (existing
  VpnService or userspace iroh-tun proxy), anycast DNS service address, and
  multi-node Frontdoor/Hysteresis service leases.

## Placement matrix / gaps

Placement is first-class design, not yet proven. Details and the TV/gateway
responsibility matrix are recorded in `docs/mu-surface-contract.md`. Current
facts: Loam manifest `Placement` supports only `devices`/`requires`; no
resource-budget, CPU/RAM/thermal, affinity, data-gravity, offline-cache or
migration policy is declared for a Mu/Hysteresis presentation spore; no Loam or
Soil Wasm runtime is installed/proven on FireTV; no placement receipt exists.
No all-on-TV or all-remote claim is made.

## Validation

- `cargo test -p canvas-workspace --lib`: 108 passed, 0 failed, 1 ignored.
- `mu_surface` tests: 3/3 passed (snapshot/delta/dedupe/resync/stale-last-good;
  ACL/intent bounds; live/stale flag integrity).
- APK packaging: vc81 same signer, no bundled mu-gallery assets; TV native
  fallback restored and visible.

## Requested acceptance status

- Wry structural surface contract: **host-side Rust contract implemented; Wry
  host not yet wired/buildable in current Java APK.**
- Live Mu HTML over hysteresis.myc/anycast/DNS/iroh-tun on physical TV:
  **not met — transport gaps above; no fake proof.**
- Data revision pushed into live TV page without reload: **not met** (no live
  surface/transport on TV yet).
- D-pad intent round-trip logged: **contract validation tested in Rust; not
  yet exercised from a live Wry page on device.**
- Placement proof (TV vs gateway, resource usage, offline/reconnect): **not
  met — design matrix recorded, no device proof.**
