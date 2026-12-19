# FireTV background restore + overlay crash guard + chart axes + pre-rendered page swap — physical TV receipt (receipt5)

Date: 2026-12-18 22:15 PT. Branch `feat/firetv-hysteresis-tv-1218`, PR #61.
Code commit: `c2e0237` (`canvas: restore FireTV background, guard overlay load, pre-render page swaps and chart axes`).
No Studio reboot. Same-key in-place install; 19 workspaces preserved.

## 1. Items 1–5

1. **No STALE badges / rev/source/footer metadata; data stays fresh.**
   - `mu_widget_page.html` / `.js` render title + real data only; no pill, rev, contract, snapshot/source/observed line, footer, or per-tile metadata. Canary template/program grep audits are clean (`template_clean`, `program_clean`).
   - Freshness stays by design: shared HTML/program cache TTL 1500ms, per-tile background revalidation every 2000ms, parallel template/program GETs, cached instant paint, pushed Mu revisions applied in place via the 250ms projection loop. Stack generator emits `live` freshness with current read times; `workspace-import` background theme revision persisted.
   - All final 9 page screenshots and the full-rotation contact sheet show only titles + real data (one explicit `Unavailable` row where the source is genuinely absent); no STALE/metadata/fixture text in visible frames.
2. **Crash fix: guarded `libcanvas_overlay.so` load; crash-free soak.**
   - `OverlayBridge.java` wraps `System.loadLibrary("canvas_overlay")` in try/catch with a `LOADED` flag and guarded `status()/info()/start()/stop()` wrappers; missing/broken native library fails closed instead of throwing `UnsatisfiedLinkError`.
   - `OverlayTls.waitUntilOverlayReady` fails fast when unavailable; `OverlayVpnService` uses guarded wrappers for status/info/start/stop.
   - Final APK packages both `lib/armeabi-v7a/libcanvas_android.so` and `libcanvas_overlay.so`; app assets include `assets/conways/*` (an interim package omitted conways assets; final vc103 includes them and `CanvasLife: WASM ready generation="4"` was verified).
   - Fresh-process full 9-page rotation + wrap on vc103: `crash_lines=0` in `logs/rotation-soak-vc103-logcat.txt` and final logcat crash scan; TV process pid 29519 stayed alive.
3. **Old background image restored behind tiles.**
   - Identified pre-aurora default from commits `176af7d` / `f19b870`: bundled `undergrowth.png` (sha256 `ee09769ff6f3594a862c6d77ed56949d3fb4eefbb1a561bab684da95b8190302`), the Canvas `kind: "theme"` background.
   - `scripts/firetv-compositor-stack.py` now emits `"background": {"kind": "theme"}` for the canonical `mycelium` compositor workspace; `TvActivity` shows the bundled Undergrowth image behind transparent Mu WebView tiles. The GPU shader path remains for workspaces that explicitly select a shader.
   - Physical proof: `final-pages/page-0.png` .. `page-8.png` and `final-pages-contact.png` all show the Undergrowth image behind tiles; `inspect-final.json` reports `background: {"kind":"theme"}`.
4. **Tasteful chart legends / axis labels.**
   - `mu_widget_page.html/.js` add muted TV-legible chart chrome only where useful: legend only for multi-series plots; y-axis min/mid/max ticks + y-label/unit; x-axis first/last labels + x-label; bar charts show compact x/y captions (`status` / `issues`) without forcing legends on single-series bars.
   - Physical proof: `final-pages/page-2.png` (line charts: legends + y ticks + date/day axes + `events`/`issues`/`net issues`) and `final-pages/page-3.png` (bars captions + scatter `created`/`closed` axes/ticks).
5. **Fast page swaps: preload/pre-render next page + warm WebView pool + instant cache paint.**
   - `TvActivity` pre-renders the next page's Mu widget hosts in a hidden container (warm WebView reuse, already loaded from cache/projection) and pre-renders a PDF surface for the next page; on page swap it consumes and reparents those warm hosts with reveal hold 0. Heavy Conways WebView detach is deferred after the new page attaches so it cannot block the swap.
   - Measured before (vc99, `logs/baseline-before-logcat.txt`): visible latency derived from rebuild→delivery plus 550ms reveal hold: **min 550 / median 738 / max 914 ms** across the 9-page rotation.
   - Measured after (vc103, `logs/rotation-soak-vc103-logcat.txt`, fresh process full rotation): **min 33 / median 50 / max 87 ms** visible for all 9 transitions, all preloaded (`page1 57, page2 48, page3 50, page4 51, page5 48, page6 46, page7 54, page8 87, page0 wrap 33 ms`); warm PDF swap 52 ms. Startup/no-preload page0 rebuild (not a rotation swap) 228–324 ms. Target sub-300ms visible is met for every rotation transition (see `swap-latency-before-after.txt`).

## 2. Physical device / same-key install
- Target `192.168.2.97:5555` `AFTTIFF43` (`brandenburg`), FireOS API 28, `armeabi-v7a`.
- Installed in place with `adb install -r`: `dev.fpl.canvas.tv` **vc103** `0.1.103-bgswap`;
  APK sha256 `20f26636e464a1b4cc11f2bf634db02fcb10dea67a49776a5f3c765f8eccf6ec`;
  signer `CN=Android Debug` SHA-256 `5f082516de99d625914cba6c96688d567a65b6efd421ec2e7464a6b7176f898b`.
- Workspaces preserved: catalog **19 projects** before/after, including rollback workspace `hysteresis-tv-fpl-verk-social-1`; active canonical workspace `mycelium` has **9 pages / 36 surfaces** and background `{"kind":"theme"}`. Final inspect shows `kiosk_rotation.paused=false` (rotation advancing).
- Canary release on Agora: `0.1.0-wry-bgswap-20261219`; binary sha256 `cf8670f79499a8f1a349abff2458acb720707672b3b5a8e306cacb335a787a6c`; `/mu-widget` sha256 `fed41f775fbd2110f17221fe7b7986839c3841eefc445261997a7d53dcad281f`; `/mu-widget.js` sha256 `f551db4e3e4b97b4cfd23c91425d1d23b061ae896303650cf45ba10a26e8a10a`; `/health` 200. Only the canary process was replaced; no Studio reboot.

## 3. Validation / screenshots
- Static: JDK17 `javac` all Android Java sources compiled (rc=0); `node --check mu_widget_page.js` OK; `python3 -m py_compile scripts/firetv-compositor-stack.py` OK; generated stack reports background `{'kind':'theme'}`, 9 pages / 36 surfaces; canary template/program clean grep; APK contains both native libs, `classes.dex`, `assets/canvas-menu.json`, and all `assets/conways/*`.
- Physical TV: fresh-process full 9-page rotation + wrap with filtered logcat (`logs/rotation-soak-vc103-logcat.txt`), 0 crash lines; screenshot loop `~/tv-shots` captured every transition; contact sheet `rotation-contact-vc103.png` (12 transition frames covering pages 0–8 and wrap) and `final-pages-contact.png` (9 stable pages) audited clean; every page screenshot is 1920×1080, non-white, background visible, no STALE/metadata/fixture chrome.
- `inspect-final.json`: 19 workspaces, active mycelium, 9 pages / 36 surfaces, background theme, `kiosk_rotation {"paused": false, "revision": 19729}`.

## 4. Artifacts published to Pris VFS
Namespace `fpl/artifacts/canvas/firetv-bg-swap-20261219/` on `pris`
(`/home/ajmwagar/.local/share/fungos/vfs`). Full 66-artifact manifest at `manifest-vfs-sha.txt`
(sha256 `a1959ee24a0df1e05616641ae5b8f6e594d401d29908841127d81e79e9f994f0`, BLAKE3 CID `blake3:f969f1f25124b0067a54deb00cc90e9041c612f85d256221d35ce851c02906c6`).

| VFS path | bytes | sha256 | BLAKE3 CID |
| --- | ---: | --- | --- |
| `rotation-contact-vc103.png` | 1229645 | `d8f78030bc2f691460261baf1e386fd8f685b43df9341009bf02d1e54f411b36` | `blake3:24863d208f7c65e9818c4725cca8b5c59638587d1b8db66d877d79d8dab45ffa` |
| `final-pages-contact.png` | 1073020 | `f7e2ee95b588d10c7151c844c251bd96989ba7558826bf1cbade8c143173e7c3` | `blake3:b99d49b78f6e50d4ec6115f66302bb6c42674c39f40b0237be3233d5b485821d` |
| `final-pages/page-0.png` | 675730 | `f45c022dae9896b5e86ff236415884dcb6d161a1f8747e0b2ecbd18171ef5153` | `blake3:c6e0b4a6111c4d45143f81a115028c97f2237669317851f45b92c33f78d343fb` |
| `final-pages/page-2.png` | 508794 | `940aa6745a2a2337ed66c8c79a6f66f255f1eb2df25f4738a9475132b2062f40` | `blake3:b06e8b0795120c4fe1c63bdfa6e8ed80b7c7eab31455a90cfb76c1e6856cc44a` |
| `final-pages/page-3.png` | 498222 | `bd9d8d6f95698235a4d17b158a5ab37688855f6633a4108c93e667cbc7034482` | `blake3:2be47fb8bcb222a7cc1d2ad1a956797232539ca12bb1deca07fb33b15e77a79a` |
| `final-pages/page-7.png` | 585151 | `dad99c009e968df3a177de1fdbaa5ee9aa766528929f435447b262b260a39787` | `blake3:58a06aa16231c05c477484ae84ae4d8b2cba1aeb3f458b09d0a7576933555c8e` |
| `final-pages/page-8.png` | 336884 | `955e5c19a4342bc238a806b1ae3e4c258bd5040f57410e46f5378300ee44a6f7` | `blake3:0781638d8fbc51ddd3f390ad71c64db73e8d78a64a52507f6a2595390a082915` |
| `swap-latency-before-after.txt` | 1304 | `31a0e5e58207914b894db884ff65693e515ea90b26c5b61d0b719d5849d4befe` | `blake3:883d38755a5f678b656360e244c4ce40938517502bf0f7c16f69f6f55865f157` |
| `install-and-release.txt` | 1538 | `6b8a6b308ffc793c37afaea69ca7cf3c992f26d445278cd7108b062e60053885` | `blake3:a25e1fc0316282ea91a18bdc520d76fe04263ac08e519d8105e48839da652461` |
| `logs/rotation-soak-vc103-logcat.txt` | 6644 | `89e1d6098ba62bbfca1eb4d6d0e8eb1e054c045538e2cb04ca1ef844a824f389` | `blake3:c1bcc3ec0de8b9e7a9c880b688a294b05970d11f642c345cfe2947992746e7bb` |
| `logs/static-checks.txt` | 1073 | `0884dcaa5ff542a338ae98ccb922c5dff08055482725fc21d12cb7672817d66d` | `blake3:047830cbf0b4c9d258a10158984d0eb166c7801fdc256051a0f159c7c2b87f70` |
| `inspect-final.json` | 28246 | `dacfd25ec3c28a21d8a74f80c5f2089977f0e8fbf554b2f1b3118b30bb8b85fa` | `blake3:85012506119896e2f7aaa65f1097cacd5206061353151fb7c326abb4d96e86ae` |

Local APK artifact: `~/artifacts/firetv-bg-swap-20261219/canvas-tv-0.1.103-bgswap.apk` (sha256 above; not uploaded to VFS).

## 5. Tracker
- `dock-si44` updated with receipt5 evidence (PR #61 branch pushed; status remains review/not merged).
- This receipt file is also published at `fpl/artifacts/canvas/firetv-bg-swap-20261219/receipt5.md`.
