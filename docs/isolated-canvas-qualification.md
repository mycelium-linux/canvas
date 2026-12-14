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

The Linux/Weston path remains `crates/canvas/src/bin/canvas-workspace-capture.rs`
(one window today). The canonical harness must extend it to:

1. start Weston headless with a private `XDG_RUNTIME_DIR`;
2. start Canvas with the virtual topology and private state/cache;
3. drive deterministic input through the private canvasctl/Loam IPC;
4. capture each of the three windows (or one stitched frame sequence);
5. record GPU/CPU/RSS/physical-footprint and frame traces;
6. publish PNG/JSON to VFS with exact CIDs and accessible URLs.

Headless Playwright is the mobile/web arm. An isolated macOS VM is used only for
native AppKit/window behavior that Linux cannot prove; no live session.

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
