# Isolated Canvas qualification (stop-the-line)

Status: **mandatory** for Studio visual/performance regressions. The live Studio
session is not a test surface.

## Rule

Until a candidate has an isolated receipt **and** explicit founder approval:

- do not run `osascript`, activate/focus Canvas, or synthesize keys;
- do not switch workspaces, restart/swap the installed app, or capture a screen
  that requires focus;
- do not touch FireTV/tvOS.

Read-only inspection of existing logs, workspace JSON, and already-captured
artifacts is allowed. An isolated run owns a private runtime root, socket,
workspace store, caches, and process; it must not connect to the live control
socket.

## Deterministic topology

`CANVAS_VIRTUAL_DISPLAYS` accepts the same `DisplayInfo` JSON the control surface
publishes. Exact Studio wall:

```json
[
  {"id":"left","name":"DELL U2415 (3)","frame":{"x":0,"y":0,"width":1920,"height":1200},"primary":true},
  {"id":"middle","name":"DELL U2415 (2)","frame":{"x":1920,"y":0,"width":1920,"height":1200},"primary":false},
  {"id":"portrait","name":"DELL U2415","frame":{"x":3840,"y":0,"width":1200,"height":1920},"primary":false}
]
```

The parser rejects empty, duplicate, or zero-size displays. Add
`visible_frame` only when the test is specifically about menu-bar/Dock insets.

## Private run

```sh
export CANVAS_CONFIG_DIR=/tmp/canvas-qual-$$/runtime
export CANVAS_WORKSPACE_STORE_PATH=/tmp/canvas-qual-$$/workspaces.json
export CANVAS_VIRTUAL_DISPLAYS="$(cat topology.json)"
mkdir -p "$CANVAS_CONFIG_DIR"
chmod 700 "$CANVAS_CONFIG_DIR"
```

The canonical host-GPU arm is now `canvas --headless-qualify`, driven by
`scripts/canvas-qualify-headless.sh` and the deterministic fixtures in
`crates/canvas/tests/fixtures/studio-headless-*`. It uses the real `App`, real
`view`, retained Lua bar/dock scenes and the real private control socket with a
`wgpu` Metal headless renderer (`iced_wgpu::Renderer` with `Shell::headless`),
never opening an AppKit window or touching the live socket/state/cache. The
Linux/Weston path remains `crates/canvas/src/bin/canvas-workspace-capture.rs`.

The harness:

1. refuses to run unless `CANVAS_CONFIG_DIR`, `CANVAS_WORKSPACE_STORE_PATH`,
   `CANVAS_VIRTUAL_DISPLAYS` and `CANVAS_HEADLESS=1` are private;
2. verifies the exact three-display Studio topology and refuses a CPU/fallback
   GPU adapter;
3. drives real `canvasctl` subprocesses over the private Unix socket;
4. renders all three windows and a desk-wide stitched frame at deterministic
   transition progress 0/15/30/45/60/100% (eased factors recorded);
5. records per-display and aggregate offscreen render/capture time with
   p50/p95/p99, separating UI draw from wgpu screenshot/capture/readback,
   process CPU, RSS, adapter identity, PNG/SHA-256 and sentinel-transparency
   detection (the clear colour simulates the macOS wallpaper behind a
   transparent Canvas window);
6. classifies any duplicate transition frames as expected quantization/no-visual
   delta versus a stall after a state change;
7. writes `trace.json` + `manifest.json` for VFS publication.

`scripts/canvas-contact-sheet.py` composes the key transition frames and the
before-fix subset into contact sheets from the trace and PNGs.

```sh
cargo build --release -p canvas --bin canvas --bin canvasctl --features lua-scenes
./scripts/canvas-qualify-headless.sh \
  crates/canvas/tests/fixtures/studio-headless-scenario.json /tmp/canvas-qual
```

`CANVAS_QUALIFY_SCALE=1.6` reproduces the live Studio appearance scale. The
script refuses to proceed if the live workspace store changes or if the live
Canvas PID inventory changes. Headless Playwright remains the mobile/web arm.
An isolated macOS VM is used only for native AppKit/window behavior that the
headless renderer cannot prove; no live session.

## Required regression sequence

1. Cold start on the Theme/Undergrowth background.
2. Twenty repeated switches between two real workspaces, then back.
3. A switch to a shader/gradient/image workspace and back.
4. Bar/dock hover, press, drag, maximize, minimize and restore.
5. Record every frame timestamp, document revision, surface lifetime, GPU
   resource reuse, and any blank/duplicate frame.
6. Assert the pre-PR46 Undergrowth image is unchanged
   (`sha256 ee09769ff6f3594a862c6d77ed56949d3fb4eefbb1a561bab684da95b8190302`)
   and that no arbitrary tint/color-space path recolors it.

## Release gate

A candidate is eligible for live Studio only when:

- the isolated sequence has zero blank/duplicate frames and no revision-order
  violations;
- before/after PNGs for all three displays and the transition sequence are in
  VFS with CIDs;
- CPU/GPU/RSS/physical footprint and frame times are recorded before/after;
- the exact commit, test commands, and signed app SHA are in the receipt;
- rollback is signed and exercised;
- Hysteresis/Soil owner signs off on the canonical shell/policy boundary;
- the founder explicitly approves the candidate. Merging code is not approval.

## Current live inventory (read-only, 2026-12-14)

- `47809` `/Users/ajmwagar/Applications/DockCanvas.app/Contents/MacOS/dock-canvas`
  — leave the current session alone; do not kill/restart/swap.
- `83904` `dock-canvas-mcp http 8084` — pre-existing service; leave alone.
- No benchmark scripts, Weston, Playwright, or isolated capture process was left
  running.

The installed candidate is **not** a qualified candidate under this gate. Its
receipt is in `/Users/ajmwagar/artifacts/dock-zhny-1214/`; the P0 Studio receipt
is tracked in `dock-studio-yellow-flip-p0`.


## BBS presentation profile arm

`scripts/canvas-qualify-bbs.sh` reuses the same private-root headless harness
with the exact Studio three-display topology to qualify the labelled BBS
profile fixture: real PTY + libghostty cell state on the middle monitor,
actual Soil/Journals `kitten icat` stream placement, native GPU media on the
portrait monitor, and a scripted workspace-switch regression. See
`docs/bbs-libghostty-spike.md` and `docs/receipts/bbs-profile-20261215.md`.


## Mu TUI arm

`scripts/canvas-qualify-mu-tui.sh` qualifies the Mu TUI first-class backend on
the same private-root exact three-display harness: one shared
`config/mu/soil-dashboard.json` renders as graphical widgets on the left and as
a cell-grid Mu TUI on a real PTY/libghostty terminal in the middle, with a
Kitty rich-media placement through the Journals `kitten icat` adapter and a
native GPU media panel on the portrait display. See `docs/bbs-mu-tui.md`.
