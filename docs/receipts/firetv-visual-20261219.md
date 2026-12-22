# FireTV visual bugs + cache/perf + visual quality + layouts — physical TV receipt (receipt3)

Date: 2026-12-18 20:40 PT. Branch `feat/firetv-hysteresis-tv-1218`, PR #61.
Pushed commits: `fc1ca3e` (fixtures gone, cache, rotation endpoint, layout variants, visual bug pass) and
`efed6d02b54e396763ace53ade17d8eba8828840` (final polish: tile reveal grouping, reader/PDF dark mode, dense list containment, shared layouts, docs) followed by this receipt commit.
No Studio reboot; disk-frugal (only small Mac artifacts + Agora reuse of existing cargo target dirs and a downloaded zig 0.17.1 toolchain for the canary build).

## 1. Physical device / same-key install
- Target `192.168.2.97:5555` `AFTTIFF43` (`brandenburg`), FireOS API 28, `armeabi-v7a`.
- Installed in place with `adb install -r` (same debug signer SHA-256 `5f082516de99d625914cba6c96688d567a65b6efd421ec2e7464a6b7176f898b`):
  `dev.fpl.canvas.tv` **vc98** `0.1.98-visual`; APK SHA-256
  `37dec4c479cabe9454065ac7d54ea44fc967060ddae7f310ed8933e5bb1e58c8`
  (local `~/artifacts/firetv-visual-20261219/canvas-tv-0.1.98-visual.apk`).
- Workspaces preserved: catalog **19 projects** before/after, including rollback workspace
  `hysteresis-tv-fpl-verk-social-1`; active canonical workspace `mycelium` with **9 pages** /
  36 surfaces (7 gallery views + preserved/native pages). TV `inspect-final.json`
  shows `document.revision 20261219043846`, no `fixture` string anywhere in projection,
  `kiosk_rotation {"paused": true, "revision": 19378}` after final pause. No games/Moonlight launched.
- Canary release `0.1.0-wry-visual-20261219` SHA-256
  `953baddb2939bbc328815c4e6f651dd19c7388eb569c2b1f4fbbba3d17baf483`, built from
  `~/work/hysteresis-render-loam-1217` (retains `--render-spore`) with the updated
  `mu_widget_page.html` / `mu_widget_page.js` from branch commit `efed6d0`; served on
  Agora `127.0.0.1:8898` behind existing overlay/anycast/mTLS. `/health` 200; TV live
  tiles fetched `/mu-widget` and `/mu-widget.js` over the overlay (logcat).

## 2. Items 1–6 (Marbles visual bugs) — fixed & verified on physical TV
1. **Rotation paused/stuck** (`mcp-1bc5a1cfe8575596`): kiosk advances every 12s across 9 pages; verified full rotation capture `rotation-contact-final.png` and `final-pages/page-0..8.png`. Pause/resume is explicit and reachable from D-pad Play/Pause **and** `canvasctl`: added endpoint `SetKioskRotation { paused }` + snapshot `kiosk_rotation`, Java applies new revision to `PageRotation.setPaused`; `canvas-tvctl rotation pause|resume|toggle`. Physical evidence: pause held page 1 for 14s (`inspect-pause-before.json` == `inspect-pause-held.json` page 1 paused=true), header showed `· Paused`; `rotation resume` advanced to page 2 within 15s (`inspect-resume.json` paused=false). `canvasctl-rotation-pause.json`/`resume.json` published.
2. **Unsupported placeholder tile** (`mcp-41b136f0aec18c49`): removed `Unsupported on TV:` placeholder branch; unknown content kinds are skipped gracefully and logged (`CanvasPresentation Skipping unsupported...`), text reader renders as a dark RichCardView, no placeholder appeared in any captured frame/inspect.
3. **Reader white/unreadable** (`mcp-803215c16aaf5f54`): PDF page raster now dark-inverted (`PdfPageView` ColorMatrix filter), dark rounded panel, 2-line full title (no ellipsis) and compact Previous/Fit/Zoom/Next controls that fit; preserved text reader is a dark card with full title and readable body (see `final-pages/page-7.png`).
4. **Mu tiles left-half/flat blue/no WebGPU** (`mcp-557ecd1fc31cd34c`): gallery uses shared 2x2 layout slots spanning ~0.025..0.975 width/height; WebGPU `aurora-drift` shader background (speed 0.45) visible around/between tiles via transparent WebViews; all 4 tiles render on every kiosk page.
5. **Title/footer truncation & duplication** (`mcp-452da04456091c51`): Mu tile title wraps fully (no nowrap ellipsis), verbose per-tile meta is condensed to kind/contract/state/observed, page footer removed and replaced by a single permanent two-line fallback/freshness footer (`Mu tile · direct WebView fallback (Wry unavailable) / FireOS API28 armv7 · overlay+mTLS · rev N · STALE`) with no duplicate/overlap; status details/data counts trimmed so rows no longer clip mid-line.
6. **Black select-stream flash + toy text overflow** (`mcp-e469be9cdf5d0a2c`): startup status prompt no longer shown (status hidden initially; no-url launch hides it); tiles are hidden until cached content paints and revealed together after a rebuild, so no black/placeholder flash. Conways label is wrapped inside a bounded box with compact 3-line footer; native toy page captured clean (`final-pages/page-8.png`).

## 3. Items 7–11 (Avery additions)
7. **No fixtures in kiosk** (`dock-iz65`): removed all `FIXTURE` titles/sources and `provenance=sample` from `config/deploy/firetv/mu-gallery.json`; replaced with real authorized snapshots/derived real data or explicit honest-unavailable tiles (e.g. scatter/function show `no_data` + reason). `canvas-workspace` test asserts no `Provenance::Sample` or `FIXTURE` source; TV `inspect` JSON contains no `fixture` text. Charts: `marbles-activity` + derived net line + real daily created/closed timeseries + honest-unavailable function; bars: real issue counts/status ranked bar + honest-unavailable scatter; tables: fleet honest snapshot, real agents/events/delivery note; timeline: real commit-timestamp timeline + state/topology snapshots. Stale-labelled `STALE` everywhere.
8. **Loading too slow — per-tile last-good cache + parallel HTTP** (`dock-ut7t`): `MuWidgetHost` now caches each widget's last-good typed payload (`files/mu-cache/payload-*.json`) and the immutable page/program (`page-<hash>.html`), renders cache immediately marked STALE, and runs an origin single-flight background refresh with **parallel** template/program GETs; a document reload resets revision delivery state so it never stalls on waiting-for-revision. **Measured before/after** (see `before-after-notes.txt`, `after-load.log`): before, 4-concurrent WebView fetches split into pairs ~8–9s apart (e.g. 19:23:23 first pair -> 19:23:32 second pair; screenshots blank left tiles); after, cached document loads in 0.22–0.32s after rebuild and tiles finish/deliver in ~0.86–1.02s cold WebView construction (~0.43–0.65s steady-state rotation), with background refresh not blocking render. First-ever live fetch without cache remains slower (~6s observed) and is honestly stale-labelled until live revision arrives.
9. **Loam on Android TV local HTML** (`dock-upgp`): **blocked, proven with logs** — host `loam` is an x86-64 Linux ELF (`file` output in `loam-proof/host-loam-proof.log`); TV `armeabi-v7a` has no `loam`/`loamd`/`soil`/`soil-lang`/`wasmtime`/`wasmer` binaries (`loam-proof/tv-runtime-proof.log`); APK contains only `libcanvas_android.so`, `libcanvas_overlay.so`, conways wasm assets (`loam-proof/apk-contents.log`); Loam presentation window crate uses desktop `tao 0.37` + `wry 0.57` and surface crate uses `wasmtime 50`/`winit 0.30` with no Android host/AndroidX/Kotlin package. Placement policy recorded: TV = presentation/input/local cache; Agora/Batty = Loam/data gravity. Shipped fastest local-cache path (#8): local WebView HTML/JS + cached last-good typed data. No false claim of Loam Wasm execution on TV.
10. **Visual quality** (`dock-7vqc`): TV-distance typography/spacing/contrast pass across Mu tiles (larger titles/body/rows, rounded dark translucent panels, teal border/focus, amber STALE pill, clean 2-line footer, contained bars/KPIs/timeline/map, complete 4-row lists), dark reader/PDF, contained Conways footer, native aquarium flash toned to subtle tint. Audited every frame in 17-frame full-rotation contact sheet + 9 stable page screenshots.
11. **Layout variants via shared Hysteresis definitions + canvasctl** (`dock-m72e`): shared layouts `grid-2x2`, `hero-left`, `hero-top` in `config/deploy/firetv/mu-gallery.json`; stack generator consumes `default_layout`/`layouts` (no TV-hardcoded geometry); applied each variant on physical TV with `canvasctl tile place` from those definitions, captured and compared `layouts/final-grid-2x2.png`, `final-hero-left.png`, `final-hero-top.png` (commands in `layouts/commands-final.log`). Chosen: **`grid-2x2`** — best balance/legibility for mixed widgets; hero-left/hero-top clipped dense list/card content in smaller slots. Restored default grid via fresh shared stack import.

## 4. Tests / validation
- `cargo test -p canvas-workspace --lib --offline` on Agora: **109 passed, 0 failed, 1 ignored** (`tests-final.log`).
- Java shim compiled with JDK 17 + d8/aapt2/apksigner; APK verified/installed same-key vc98.
- Physical TV: 9-page rotation advancing, pause/resume via canvasctl, cache/freshness logs, inspect 19 workspaces/9 pages/no fixtures, screenshots audited clean (white-pixel recheck for all 9 final pages; final rotation contact sheet).

## 5. Screenshots/logs published to Pris VFS
VFS root `/home/ajmwagar/.local/share/fungos/vfs` on `pris`; namespace prefix
`fpl/artifacts/canvas/firetv-visual-20261219/`. Full manifest also at
`manifest-vfs-sha.txt` (CID `blake3:7521eedaac9199884ddfeba10622dbef422a53a6302ec4c1635c97c9f657c3a6`).

| VFS path | bytes | sha256 | BLAKE3 CID |
| --- | ---: | --- | --- |
| `final-pages/page-0.png` | 576289 | `d9901974c51805b559ffb9df41fbf261b0f968b7d91b1ec2e010a8a9c2db1b89` | `blake3:902d43bead5014626a3bb9b3f472f5a4e54549ae117d3e282f9c0db9e24c0010` |
| `final-pages/page-1.png` | 622108 | `8bca421a3b0ef7c5f9267c4f06a7113f5a38e237f525aa8a6eb34a5e24a68bb9` | `blake3:342af19d2d56ab34a8152ca92ff8b79ba7a5ae2a8053379205b5cae331f26098` |
| `final-pages/page-2.png` | 433829 | `dff30534e66e38cac38d8ff3109d69ebe359c771ed1d35133c4a6c7d666a0e60` | `blake3:7b269da657f1a6c8dcfdd7fd933299d03e4e5f458869b989c019490dddcca241` |
| `final-pages/page-3.png` | 436442 | `62ac08723a438f93f65bcd99a37b62f35f9b66165dbc130d37f3cf5afd7c3d17` | `blake3:1a236b08dc1ad2f851c9abd90b3e21def0c2ab7670c470103922c70531944648` |
| `final-pages/page-4.png` | 623123 | `44bb9cfc5b46407c279b0152d16ea77159c92d681899d8a09b101fd8b3c8a245` | `blake3:794d87b6f52fc8905793fd4a60c14f02928c98d6242dbaaed3d5a4456f4d10eb` |
| `final-pages/page-5.png` | 399194 | `9bfba7b52a3e05b422821e888fbe58eb4f2c8b42d70d3797d99de1a2161fbc13` | `blake3:68fd549c21b4d1613e29d759c67931fe2b112737e6e12607b84c51098b50366e` |
| `final-pages/page-6.png` | 648817 | `3089bb823321ff2ea81d49d8b316439d33111a0764305e9bbba45697241da009` | `blake3:985fee58008636a4ef3b5c195690d41866a9b110a3cb4e7bb66f939ffdd92f05` |
| `final-pages/page-7.png` | 516071 | `a71cc2534233487ed7e54bf61c5857dad7118920e84b46bca74073009528ae90` | `blake3:2bd1e084465b644db5e30ef7497fb88453a45531b1cbcbeceb6c9923edd0c561` |
| `final-pages/page-8.png` | 236871 | `18ccf5fc1b574360252252c8600bf7338e9a15592842d6a5f561a08ef45219f6` | `blake3:3ab6e2d3e05ade89bb5e8e5ba47b71fc53a0e83c47da53b3a38d3b8a5dd3d786` |
| `layouts/final-grid-2x2.png` | 565233 | `355428ec4f1a3a3a80cfec6fef8b738f26db8c03d87a2712c210ecc28184ed13` | `blake3:b220b4bf01f260e0e5d4f5068045ade72be4bd04ed5720f87f1904b24e5c21da` |
| `layouts/final-hero-left.png` | 472331 | `96b8ec0f102221cb5652b724df831164fc6cdea882eed57b39f93cd967536600` | `blake3:5323b028dc7c5908ee3a2189c16b6c5856b70d907f91278741263e1fb24b3990` |
| `layouts/final-hero-top.png` | 490482 | `927c8f6a828fe759cb40aecddab56b280af00fbe681e777996f3a54c692f9eb4` | `blake3:0f088fb1213cd725b2048556a6d727874fde7d900fbc95a66bfb418205f842d5` |
| `rotation-contact-final.png` | 1797598 | `49f557921e85489c63d663a1a6e631a5ba405fd36a09a8e479108c00eec5cc54` | `blake3:a4a1939b05a260a27a426910e60613718b60f28e0f9540c89c43580025d2d0a9` |
| `after-load.log` | 6528 | `2dec90b131c15cd57849b8e110bb17cc2564c8660f0829689f3a40804b715e21` | `blake3:335ca4c55332b317448a10ea23637d6b146c472c408d0594d29d34f4112b9f67` |
| `before-after-notes.txt` | 1297 | `7d8b7afe64222e6ec84bc0ae6c2e086c1d01c5c4f8f2ba78ce43d06749080f8e` | `blake3:6cc1cc651ab2332de9763cb5f2a4b59b3078499d8e433c95fe6a57e9178d06c7` |
| `loam-proof/host-loam-proof.log` | 3167 | `f8b70e698c546d2e1e56216b7ae0eef3433f466bc8485b998ee52efa962218b5` | `blake3:6f0489ae84c154e4cf694a23e298b0891b6d1fc3fcc0184c31f881a3f52ebe6d` |
| `loam-proof/tv-runtime-proof.log` | 415 | `898bb96b1b0e72632f809c4ff9dd4684a9fd353ac7cc451a96ea77940701e774` | `blake3:73bba0c08057f48ae56ce9b39701f62cc2d8159ec7edeef71994dd69836fceaf` |
| `loam-proof/apk-contents.log` | 290 | `14e7debb30541a6d658304d1386d08e5ffd8e31190f4dfedc0ad7ded7c6303c6` | `blake3:195d7eb3a76d9e4a0146fcf395f5027e732d8f2f613eab81a383cdbbf3861a18` |
| `tests-final.log` | 393 | `6a2de74b35b55d81d4cb93f63f574d3609ed407d1b59be15e80c5debc76da6c1` | `blake3:df01c7b06693bfa50cbb742130b651a227e04e742b42f14eb7fa02aa0540f114` |
| `layouts/commands-final.log` | 2313 | `b6f623c28162f96f885e2403971194fead9d817cbfc2b2e9f5bd40cb1ad78fa6` | `blake3:a117796945aa84a7c2a5947e402048e578034c4c67e63fd7be6ad45b65049989` |

## 6. Marbles / tracker updates
- Bugs 1–6: `mcp-1bc5a1cfe8575596`, `mcp-41b136f0aec18c49`, `mcp-803215c16aaf5f54`, `mcp-557ecd1fc31cd34c`, `mcp-452da04456091c51`, `mcp-e469be9cdf5d0a2c` — evidence appended and closed/updated against this receipt.
- Tasks 7–11: `dock-iz65` (7 no fixtures), `dock-ut7t` (8 cache/parallel refresh), `dock-upgp` (9 Loam blocker + local cache), `dock-7vqc` (10 visual quality), `dock-m72e` (11 layout variants) — evidence appended and closed/updated.
- Parent task `dock-si44` updated via `mb update dock-si44 --append-notes` (status remains review; PR #61 branch pushed; not merged).

## 7. Verified vs not claimed
**Verified:** physical same-key vc98 install preserving 19 workspaces/rollback; 9-page kiosk rotation advancing; explicit pause/resume via canvasctl + header Paused; no fixture/sample data in config/inspect; per-tile disk cache render + parallel refresh timings measured before/after; WebGPU background visible with full 2x2 tiled coverage; clean titles/footers/no duplication; dark readable PDF + text reader; contained Conways label; layout variants captured and chosen grid-2x2 via shared definitions; tests 109 passed; VFS published with readback CIDs.

**Not claimed:** Loam/Wasm presentation-spore execution on the TV (blocked, logs above); Wry-on-FireOS runtime (existing blocker; labelled direct WebView fallback remains); durable Loam spore cache on TV (this slice uses local WebView payload/page cache); first-ever live fetch latency (slower until cache warms); all 47 canonical widget kinds rendered live (honest unavailable tiles remain explicitly labelled); live/fresh canonical telemetry (snapshots remain stale-labelled with observed timestamps); PR merge (task remains in review). During a page rebuild, tiles are hidden until cached content paints and then revealed together, so a transition frame can briefly show the compositor shader background (~0.55s hold + cached paint) with no placeholder text or black flash.
