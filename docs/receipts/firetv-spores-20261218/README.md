# FireTV Canvas Spore selector and remote Spore UI slice — 2026-12-18

## What was built

- **Soil/Mu remote selector page** (`crates/canvas-web/mobile/tv_spores.soil`, `tv_spores.js`): canonical-registry Spore rail (Arcade first, installed/authorized labels), Arcade artwork grid, title/alias search, All/Installed/Ready/Owned-not-installed filters, focus/D-pad navigation, explicit Play / Reconnect / Quit / Back, Moonlight handoff receipt/state, and no unauthorized spore opens. Soil renders layout/cards; JS is limited to focus/filter/search and typed `canvas.mu_surface.intent@1` host actions.
- **Gateway surface**: `canvas-mobile-canary` routes `/tv-spores` (Soil-rendered snapshot), `/tv-spores.js`, and `/tv-spores/registry` (canonical registry projection for host validation). Snapshot input is `--tv-spores-snapshot`; no client-selectable URL.
- **Host action handling in new APK**: `TvActivity` + `MuSurfaceHost` + `OverlayTls` validate selector identity/actions, fetch canonical registry from `https://hysteresis.myc/tv-spores/registry`, open only installed/authorized spores, call canonical `https://arcade.myc/api/arcade/session/play|quit` over the existing overlay/mTLS client, launch `com.limelight/com.limelight.PcView` for the Moonlight handoff, and return to the previous Canvas workspace on Back.
- **Workspace/menu**: `config/deploy/firetv/tv-spores-workspace.json` defines `spores` workspace with `mu_surface` origin `https://hysteresis.myc/tv-spores`; `menu.json` gains Spores.
- **Fixture**: `config/deploy/firetv/tv-spores-fixture.json` uses canonical library shape + official Arcade portrait artwork data URIs and canonical registry fixture entries (Arcade, Mycelium, Spore Browser, unauthorized Hysteresis).

## Headless qualification (1920x1080 Chromium, disposable fixture)

`preview/tv-spores-headless-proof.json`: **passed** (14/14 checks).
- 4 spores, Arcade first/active; 8 game cards; focus visible `solid 4px`.
- D-pad ArrowRight moves focus to next card with visible outline; Enter sends `arcade.play`, calls fixture canonical `/api/arcade/session/play`, records `com.limelight/com.limelight.PcView` handoff, page shows `Moonlight handoff` + `GAME READY`.
- Title search `house` -> House Party; alias `itch-house-party` -> House Party; Installed 8; Ready 4; Owned/not installed 0 + explicit empty state.
- Reconnect explicit sends `arcade.reconnect` and handoff; Quit explicit sends `arcade.quit` -> `/api/arcade/session/quit` -> stopped.
- Spore open sends `spore.open` for authorized Mycelium; unauthorized Hysteresis produces no intent and shows not authorized; Back sends `back`.
- 0 console/page errors; screenshots desktop/grid, ready+handoff, ready filter, empty filter.

## Signed artifact and deployment gate

- Built signed same-signer `canvas-tv-0.1.91-spores.apk` (versionCode 92, versionName 0.1.91-spores) with installed Rust `.so` libs from vc90; SHA-256 below. **Not installed on physical FireTV.**
- Exact deployment gate: explicit founder approval required before touching physical FireTV; require no active Moonlight/streaming session; same-signer `adb install -r` preserves app data/pairings; deploy updated `canvas-mobile-canary` + snapshot and import `tv-spores-workspace.json` through existing authenticated endpoint; only then launch/verify. No physical APK update, input, or stream interruption was performed here.
23e0d4c8fe17791b11a064cd69b8abc7598f0ac818fd67a29967b66d922db430  /Users/ajmwagar/artifacts/canvas-firetv-spores-1219/canvas-tv-0.1.91-spores.apk
3f499f08402a2abece3b165a8f2989675d049c4050d133581977b985c29526d6  /Users/ajmwagar/artifacts/canvas-firetv-spores-1219/preview/tv-spores-desktop-1920.png
470056700c279bf440f0f86b5f0d33096c22ec2b1144b3c86e316935381d21ac  /Users/ajmwagar/artifacts/canvas-firetv-spores-1219/preview/tv-spores-ready-handoff-1920.png
