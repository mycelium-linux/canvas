# Canvas BBS presentation profile — isolated qualification receipt (2026-12-15)

Code commit: `95acd180878df10c1ba65072a6d8fc3ba4712ef7`
Base: PR48 merge `74a124518e926df9a4d2e4ebeeaa38310ac81529` (`fix/canvas-maximize-display-1214`)
Branch: `pi/canvas-bbs-profile-1215`
PR: https://github.com/mycelium-linux/canvas/pull/50
Artifact set (local): `/Users/ajmwagar/artifacts/dock-bbs-profile-1215/`
VFS root: `/Users/ajmwagar/.local/share/fungos/vfs`
VFS prefix: `artifacts/dock-bbs-profile-1215/` (76 files)

## What was delivered

- Upstream `libghostty-vt` qualification and audit: `docs/bbs-libghostty-spike.md`.
- Native Canvas terminal surface over `ghostty-vt 0.8.0+ghostty.1.4.0-main.83fb956`
  cell state, key/mouse encoders, PTY resize/scrollback, bounded Kitty graphics
  storage + PNG stream decode and placement snapshot; rendered with the existing
  iced/wgpu retained text/image atlas and existing `LiveImage` GPU media path.
- Workspace `SurfaceContent::Terminal` hydration from the committed project
  catalog resource.
- Isolated three-monitor BBS fixture/qualification: left Mission Control
  (Labelled FIXTURE), middle Theseus/Soil REPL (real PTY + actual Journals
  `kitten icat --transfer-mode stream` graphic), portrait Unibus/Marbles
  (FIXTURE) + native GPU media. All non-live data is clearly labelled.
- Headless scripted regression and metrics in `trace.json`, `manifest.json`,
  final display PNGs and `stitched-final.png` (5040x1920).

## Published CIDs (blake3)

VFS root: `/Users/ajmwagar/.local/share/fungos/vfs`, prefix `artifacts/dock-bbs-profile-1215/`.

- `REPORT.md` — `blake3:87b328b2f6f2ba02e314558127a993efe14b65fd63e9e293262547ef1d13f0e2`
- `trace.json` — `blake3:048959b3c1fc75396efad0fb23a3d8b1a3942ef85bc811593363b80279a0aab6`
- `manifest.json` — `blake3:6d171fd060dc277018e9405ab9af29362356d2478a17f3b4c9ec2804717a1e53`
- `stitched-final.png` — `blake3:3e3fac08859226818b9b82a32b3dc330eddd4764dce78e6a9273cb48e36a5024`
- `frame-0016-final-d1.png` (left) — `blake3:b485261047b60d23596495c93e964c893ac3ec8026a93b8ffa26815c73fc9034`
- `frame-0017-final-d2.png` (middle) — `blake3:83cdff731181125400b72eb35898dc91d012a40cde2cc1f7aa92664865eea709`
- `frame-0018-final-d3.png` (portrait) — `blake3:759ba7ebcbeffb7516fc3cb6171e87330ec2bad15d9a7e0cead59b96b02ce5ff`
- `journals-kitty-presentation.ansi` — `blake3:a390e93d1dfdd7e30ce0fb3499c215b49d7b8b5c90dbfc8ecda96570cac7fdab`
- `bbs-theseus-repl-fixture.sh` — `blake3:ad76efefed9f4981d190e2ad4e77617d151d4abb1176245f73d13760fc82d6cb`
- `bbs-unibus-media.png` — `blake3:8c0b546c784b270cad7e29860f45c00b60064b6dcbc1ef0a147e2e94b283830f`
- `isolation-before.txt` — `blake3:420a33960947d1c279b96a0f4043c5b852da22ab69dba1425e0a6c9584549c85`
- `isolation-after.txt` — `blake3:030050db51dcca85143a78f1d15bfd260ee585a24d900f1459ef1d939d5cbb46`

The full 76-file listing is `fungos-vfs --root /Users/ajmwagar/.local/share/fungos/vfs ls artifacts/dock-bbs-profile-1215`.
`manifest.json` carries SHA-256 and byte lengths for every artifact.

## Verification

- `cargo test --release -p canvas --bin canvas --features lua-scenes`:
  **157 passed, 0 failed** (includes 5 terminal/libghostty/Kitty/PTY tests).
- `./scripts/canvas-qualify-bbs.sh crates/canvas/tests/fixtures/bbs-headless-scenario.json /Users/ajmwagar/artifacts/dock-bbs-profile-1215`:
  16 frame passes / 48 display frames, **0 bad/blank**, **0 sentinel**, **0 duplicate
  transition/switch stalls** (6 expected steady repeats), final sentinel 0.0,
  Metal Apple M1 Max IntegratedGpu headless (no window surface), per-display
  p95 render left 146.7ms (cold outlier) / middle 14.1ms / portrait 15.4ms
  (full aggregate in `trace.json`), CPU user 2332.1ms + system 495.0ms,
  RSS 290,324,480 bytes (276.9 MiB), `kitty_mode=actual-kitten-icat-stream`.
- Studio regression on the same release binary:
  `./scripts/canvas-qualify-headless.sh crates/canvas/tests/fixtures/studio-headless-scenario.json /tmp/canvas-studio-final`
  -> 86 frames / 258 display frames, **0 bad/blank**, **0 duplicate**, **0 stalls**,
  final sentinel 0.0, CPU user 15631.6ms + system 3436.7ms, RSS 379,797,504 bytes.
- Live baseline unchanged: Canvas PID `47809`, workspace store SHA-256
  `c0f5e950a200c74404b4a23c85ff1027739a34416eb1fc0859ccf102f3958ed1`
  before/after; private sockets only; no `osascript`, focus capture, live
  Studio/FireTV interaction or live BBS activation.

## Boundaries and successors

Hysteresis/Soil owns the production declarative BBS profile and Mu TUI panels;
Pi/Canvas implemented native plumbing and labelled fixtures only. Successors
registered in `fpl/avery/marbles`:

- `dock-7u8v` — Hysteresis/Soil-owned BBS declarative profile and
  agent-authored Mu TUI panels (preserve Desktop/Project/Space/session identity;
  replace fixtures; separate founder approval before live activation).
- `dock-iirk` — shared Soil WIT/soil-vt Kitty placement parity, media hardening,
  clear/virtual/source-rect/animation coverage and Journals integration tests.

Remaining gaps: shared Soil/Loam WIT has no Kitty placement field yet; the
`ghostty-vt` bool medium setters return an error in this version so defaults
remain; source-rect cropping / virtual placements / animations are recorded but
not fully painted; Hysteresis/Soil profile and Mu TUI panels are fixtures.
