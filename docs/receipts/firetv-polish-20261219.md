# FireTV polish follow-up (items 1–13) — physical TV receipt (receipt5, follow-up)

Date: 2026-12-19 03:50 PT. Branch `feat/firetv-hysteresis-tv-1218`, PR https://github.com/mycelium-linux/canvas/pull/61 (not merged).
Code commit: `8941c79` (`canvas: polish FireTV binary tiling, chrome, markdown and Jarvis briefing`).
No Studio reboot. Same-key in-place install; 19 workspaces preserved.

## Delivered

1. **No STALE / metadata / fixture chrome (carried forward).** Tile template/program renders title + real data only; shared HTML/program cache still revalidates in parallel, per-tile background refresh stays live, projection updates apply in place. No fixture data.
2. **Overlay crash guard (carried forward).** `OverlayBridge` guarded load, fail-closed TLS/VPN; both native libs and `assets/conways/*` packaged.
3. **Old background restored (carried forward).** Bundled Undergrowth image behind tiles (`background {"kind":"theme"}`), visible behind tiles in all final page screenshots.
4. **Tasteful chart chrome (carried forward).** Legends only for multi-series, muted y ticks/y-label, x first/last labels/axis name, compact bar captions.
5. **Fast page swaps (carried forward + measured again).** Warm next-page Mu hosts + PDF pre-render; briefing cues show warm page swaps 44–169 ms and all 9-page rotation remains sub-300 ms.
6. **Mixed-size tiling beyond 2x2.** Shared Hysteresis layouts (`binary-kpi-strip`, `binary-kpi-side`, `binary-hero`, `binary-top-small`) in `config/deploy/firetv/mu-gallery.json`; overview adds a 5-tile KPI strip (`Project KPIs`) above a large list + mixed-size tasks/bars/note tiles; timelines page uses a narrow KPI-side + large timeline/map tiles.
7. **Top chrome redesign with Desktop + Project indicator.** Native top bar now shows `STUDIO DESKTOP` + `PROJECT [Mycelium ▾]` + page name / `N / 9` + Paused + clock; project dropdown remains remote-focusable.
8. **CanvasLife WASM startup fixed with real error surface.** Root cause of no `CanvasLife` tag: `loadDataWithBaseURL` main-frame request was blocked by `shouldInterceptRequest` (403 `data:` URL). Fixed to allow `data:`/`about:` and favicon; added `CanvasLife` start/asset/page/console/error logs and visible error surface + retry. Physical TV final run: `CanvasLife: WASM ready generation="2"`, tile renders live game.
9. **Markdown rendering incl. code blocks.** Dependency-free markdown in `mu_widget_page.js` (headings, bold/italic, inline code, fenced code blocks, lists, quotes) + Java `RichCardView` markdown parser for reader. `Canonical model` tile visibly renders fenced JSON code block; preserved reader renders headings, bullets, inline code and fenced Rust block.
10. **Tight padding / denser tiles.** Reduced tile padding/borders/gaps and layout margins; KPI strip, tiles and reader fit more TV-legible content with less wasted chrome.
11. **Dedupe repeated text.** Removed duplicate `Issue counts` tile on bars page (now 3-widget binary layout); shortened repeated project/tile titles; markdown H1 matching tile title is skipped; node detail prefix dedupe; preserved reader H1 matches title so no double heading.
12. **Large headers where appropriate.** Tile titles scale by tile size (`tile-large`/`tile-hero` → 26px; compact/short → 17–18px); reader headings/bullets render larger; chart/data hierarchy remains secondary.
13. **Binary tiling layout variant.** Recursive binary-split layouts (`binary-kpi-strip`, `binary-kpi-side`, `binary-hero`, `binary-hero-three`, `binary-top-small`) assigned per page in shared gallery config; screenshots show asymmetric large + small tiles.

## Physical device / final state

- Target `192.168.2.97:5555` `AFTTIFF43` (`brandenburg`), FireOS API 28, `armeabi-v7a`.
- Installed in place: `dev.fpl.canvas.tv` **vc108** `0.1.108-polish`;
  APK `~/artifacts/firetv-polish-20261219/canvas-tv-0.1.108-polish.apk`;
  sha256 `6070e7ffa10110c517ea839d2802a603d36a14a03032bab6989f6e630bb4d5d7`;
  same signer cert SHA-256 `5f082516de99d625914cba6c96688d567a65b6efd421ec2e7464a6b7176f898b`.
- Workspaces preserved: **19** before/after including rollback `hysteresis-tv-fpl-verk-social-1`; active `mycelium`, **9 pages / 36 surfaces**, overview layout **5 slots**, background `{"kind":"theme"}`.
- Final inspect: `active_page` advancing, `kiosk_rotation {"paused": false, "revision": 21244}` after resume; final logcat crash scan 0 `FATAL EXCEPTION` / `UnsatisfiedLinkError` / `AndroidRuntime`.
- Canary served from Agora user service `mycelium-canary-hysteresis.service` (systemd), release `0.1.0-wry-polish-20261219`, binary sha256 `c7b349019af79b0aa8327063d5966f4e992c3f2a88d291d18fb62ecd64e9e8a7`; `/mu-widget` sha256 `bb658aaf7b4fcf61481b7bf9586be208dbd68219bb1759be061d1f0095bece86`; `/mu-widget.js` sha256 `58ce102570a5275cbb061219f70b8d4b072538400dcc3e8879ec88e590251ea8`; `/briefing` sha256 `a095bb088c3e94dbb83ead8a67cb3f5922cbccaa17c4a0ec0ff02a3badfb9490`.
- Live TV fetch verified through overlay/mTLS after DNS/overlay repair: `parallel HTTP refresh origin=https://hysteresis.myc template_bytes=10278 program_bytes=24953 fetch_ms=544`; tiles retain cached tile during transient network loss.
- Fleet/DNS stability repair (no reboot): restored bare `hysteresis.myc` via `service_aliases` + `service_index_peers` in DNS policy (Agora node), restarted `mycelium-dns`/`mycelium-dns-fleet`; filtered expired peer leases in `/usr/local/libexec/mycelium/mycelium-tv-wrapper` so `iroh-tun` no longer restart-loops trying dead Batty (Agora gateway stable, RTT ~4 ms). Batty SSH remained unreachable during the slice; canary build ran via `fpl bob remote --host agora-one --detach` (Bob content-addressed build), packaging done locally after Agora Android tools became unavailable, failover placement followed rather than blind Studio disk build.

## Screenshots / validation

- Final 9-page contact sheet: `final-pages-contact.png` (all 1920×1080, background visible behind tiles, no STALE/metadata/fixture chrome):
  sha256 `3ff5559b566763de4779d7f916aff928b3603c22dea64cebc0fea6281bf9ea35`, BLAKE3 `blake3:afef9332105c76ed98b181c611a4be580ae8672702740012bdcfa405d1ba78a5`.
- Key screenshots: `final-pages/page-0.png` sha256 `8f9c54fa302e40abb47b2ff09961239410f6b7debe369ce447638814cf0d7909`; `page-7.png` sha256 `bd8b2c1bf1f393e6b8dc32eb8af0e124d52e3492c7dfb9865572860f9394b5c6`; `page-8.png` sha256 `af0aaddb5384aed46eefb6f7ea594375d9ab4012c989042e7b773392dbf07225`.
- Static checks: JDK17 `javac` all Android sources rc=0; `node --check mu_widget_page.js` OK; Python generator/briefing builder `py_compile` OK; APK `apksigner verify` OK.
- `inspect-final.json` sha256 `ae9f278321166bb092fbc4ce7046bb7a20cccf1efc2e0f4b6d8cb9868f760dca`.

## VFS (Pris)

Published under `fpl/artifacts/canvas/firetv-polish-20261219/` on Pris VFS (`/home/ajmwagar/.local/share/fungos/vfs`).
27-artifact manifest `manifest-vfs-sha.txt`: sha256 `a09260a05056ca14aa049da40147cc55b50bacf1148ab28951c9013fae21d249`,
VFS CID `blake3:a0528506221769d6b861410e2a0d2ebcfd88b22f463e1ccdec2c0cc653d3a4ff`.
Artifacts include final page screenshots, briefing contact sheet, briefing manifest + 6 cached MP3 TTS segments, briefing/pause-resume logcat, install notes and final inspect. Local APK not uploaded to VFS.

## Tracker

`dock-si44` updated with receipt5 follow-up evidence; status remains review (PR #61 not merged).
