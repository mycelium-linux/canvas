# U59a-host — DockCanvas tile overlay + wgpu presentation — NOTES

Built 2026-12-28 (headless only; Studio screens untouched, live
binary pid 5810 not installed/relaunched — coordinator publishes).

## Tree (merged host source)
- `src/main.rs` (829 lines) = live u56b main.rs (773, CanvasNavDelegate
  dark fallback, per-display fullscreen, `CANVAS_MU_FULLSCREEN=0`
  opt-out) + tile hub/serve start + container(webview + TileView
  overlay) + `present-proof` CLI mode. Nav/fullscreen/zoom behavior
  otherwise byte-preserved.
- `src/shell.js` = quadrant-coe host shell.js verbatim
  (sha256 3a13dea4…, quadrant/zoom guard U58 intact).
- `src/launcher.js` = Dec 26 canvas-mu-host launcher (u56b tree had
  no launcher.js beside main.rs; include_str needs it).
- `src/tile.rs` (743) = Dec 26 tile seam extended: frame/stats
  messages, codec, drop-oldest frame slot, killable supervisor with
  stdin, input mapping (mac keycode→VK, modifiers, mouse JSON).
- `src/present.rs` (555) = NV12 wgpu sink; BT.709 shader verbatim
  from canvas-moonlight/src/present.rs; surface + offscreen targets.
- `src/overlay.rs` (654, macOS) = TileView NSView subclass:
  CAMetalLayer + wgpu surface (CoreAnimationLayer target), IOSurface
  import, stats/error labels, key/mouse forwarding, 60 Hz tick.
- `Cargo.toml`: objc2 0.5 + foundation/app-kit/web-kit/quartz-core
  0.2 (macOS), wgpu 27 + pollster 0.4 (all targets).
- `headless/tile-overlay-spec.{html,png}` chrome spec + render.
- `build-darwin.sh` reproducible bob cross-build.

## Protocol (127.0.0.1:8919, CANVAS_TILE_PORT overrides)
Intent/frame/stats JSON-lines as specified in tile.rs header.
Rect = Mu CSS px, top-left origin; overlay converts to NSView
bottom-left points and scales surface by backingScaleFactor.
Launch spawns `$CANVAS_TILE_MOONLIGHT_BIN tile $SUNSHINE_HOST <app>
--screen <screen> [--codec hevc]` (SUNSHINE_HOST default agora LAN
192.168.2.67); selector show spawns `$CANVAS_TILE_SELECTOR_BIN
--windowed-host` (unchanged) and keeps the overlay hidden (engine
presents itself). Cancel/Esc kills tile + hides overlay; Esc is
consumed in the overlay, never exits fullscreen. One tile at a
time; replacement launch kills the previous child. Missing binary
= overlay shows at rect with dark cyan error state + error reply,
never a fake tile. Frame stale >2 s (or none since show) = black
clear + "Waiting for tile frames… Esc to return", never a frozen
last frame presented as live. Stats corner: NSTextField, cyan
#22d3ee on black alpha .82, monospaced 11 pt, bottom-right,
`{fps} fps · {lat} ms host` (sink-measured fps preferred, hub
stats fallback). Reference: RetroArch shelf / Colosseum carousel
calm; deliberate difference: no ribbon chrome, one line.
Input to tile stdin: `{"type":"key","code":VK,"action":1|0,
"modifiers":bits}` (Moonlight bits shift1/ctrl2/alt4/meta8; IJKL
34/38/40/37→I/J/K/L, Z/X/A/S/Q/W, Enter, arrows, letters/digits/
punct; Esc host-consumed), `{"type":"mouse","action":"move|down|up",
"x","y","w","h","button":1|2|3}` tile-rect points, top-left origin.
Overlay grabs first-responder inside the DockCanvas window on show
and on mouse-down only; app focus never leaves DockCanvas.

## Proof (bob bx_grsnebn9, reused idle sandbox; no Studio cargo)
- `cargo test --release` (linux): **17/17** — 10 u56b host tests
  (config/launcher/shell/fallback, quadrant shell.js) + 7 tile
  tests (intent+codec parse, spawn args incl. selector unchanged,
  frame/stats parse, drop-oldest + cancel, missing-binary honest
  error, kind swap, IJKL keymap/input JSON).
- `canvas-mu-host present-proof` (bob, llvmpipe): synthetic NV12
  1920×1080, **60/60 presented, 50.3 fps** upload+render+readback,
  color assertions pass (cyan block, limited-range white, dark
  mid); PPM sha256 97aa7642… (on bob /tmp/u59-present.ppm).
- Darwin cross (`build-darwin.sh`: zig 0.14.1 + make_stubs.py 32
  frameworks incl. Metal/QuartzCore/IOSurface): **Mach-O 64-bit
  arm64, 6,317,792 bytes, sha256
  e4897de70a42d88c6c66066b1cf909e9f373d4f72df232ba477c7ceb48b7a9c4**
  at bob `~/u59a/host/target/aarch64-apple-darwin/release/canvas-mu-host`
  (sandbox TTL to 2026-12-29T04:19Z; rebuild via script after).
  Binary not pulled into workspace (boat exec output truncates at
  ~8k chars; chunked pull impractical) — coordinator rebuilds or
  pulls from bob before TTL.
- Anti-slop: `detect.py headless/tile-overlay-spec.html` PASS
  0 P0/P1 (1 P2 spacing-scale, justified: mirrors native label
  metrics). Spec PNG rendered headless (PIL), labelled not-live;
  viewed firsthand, calm cyan/black, no cutoff.

## Install steps for coordinator (exact; do not run from here)
1. Rebuild/pull binary above; verify sha256.
2. Stage tile binary (U59 tile lane) and set in the LaunchAgent
   environment (`dev.fpl.dock-canvas` plist EnvironmentVariables):
   `CANVAS_TILE_MOONLIGHT_BIN=<tile path>`,
   `CANVAS_TILE_SELECTOR_BIN=<selector path>` (if carousel native),
   `SUNSHINE_HOST=192.168.2.67`, `CANVAS_TILE_PORT=8919` (default).
   Existing env (CANVAS_MU_SCREENS=studio-1,studio-2,studio-3 etc.)
   unchanged.
3. Install like U56b (install.py precedent): back up
   `~/Applications/DockCanvas.app/Contents/MacOS/dock-canvas`,
   copy new binary, `codesign --force --deep --sign -`, verify,
   bootout/bootstrap/kickstart the LaunchAgent — under live_guard
   with Avery's go, preserving pages studio-1 fpl-transmog-studio-1
   / studio-2 weeper-studio-2 / studio-3
   acquisition-personal-studio-3; verify .screens.json freshness
   and `canvas-mu-host tile: intent server 127.0.0.1:8919` +
   `tile overlay ready studio-N (hidden)` in the host log.
4. Smoke (Avery watching): POST launch intent for studio-1 with a
   rect; expect overlay at rect, stats corner, IJKL input, Esc
   returns without leaving fullscreen. Frame path needs the tile
   sending IOSurface frame lines to 8919 (tile lane contract).

## Known limits / honest gaps
- Live composite unproven until install (no Studio contact by
  design): IOSurfaceLookup/lock + Metal surface present are
  compile-verified only. First live smoke is the proof.
- Selector frames are not composited (overlay hidden for selector;
  engine windowed-host unchanged). BGRA selector IOSurface frames
  would need a second pipeline — named follow-up, not faked.
- Rect assumes CSS px == NSView points (WKWebView 1:1); if Mu page
  zoom differs on a screen, rect lands scaled — verify at smoke.
- App names with escaped quotes are not parsed (flat hand parser,
  same as Dec 26 seam).
- Mouse is absolute-in-rect; relative-look games need tile-side
  handling or a follow-up grab mode.

## Soil tile kind (Weeper seat slice, 2026-12-28 21:29 PT)
`TileKind::Soil`: intent `{"kind":"soil","action":"show","screen":
"studio-2","app":"<spore-dir>","appdata":"<appdata-root>","origin":
"http://127.0.0.1:23373","x":0,"y":0,"w":1200,"h":1920}` spawns
`$CANVAS_TILE_SOIL_BIN spore run <app> --surface tile --size
1200x1920 [--appdata-root ...] [--allow-origin ...]` with
`CANVAS_TILE_SCREEN` + `CANVAS_TILE_PORT` in the child env. Frames
are single-plane BGRA IOSurfaces (`format:"bgra"`, pixel-format
fourcc checked, multi-planar refused) composited by `BgraSink`
beside the NV12 sink on the same wgpu device. Input is per-kind:
Soil gets named-key + absolute surface-pixel pointer + scroll
JSON-lines; Moonlight keeps VK/relative-mouse. Mouse scaling uses
the last presented frame size (portrait 1200x1920), never a
hardcoded 1920x1080. No HTML fallback: missing soil binary/frames
= the same honest dark-cyan error/stale state as Moonlight.
Install pattern addition (prepare only, gate-gated): LaunchAgent
`dev.fpl.dock-canvas` EnvironmentVariables gains
`CANVAS_TILE_SOIL_BIN=<soil path>` beside CANVAS_TILE_MOONLIGHT_BIN.
Headless proof: `canvas-mu-host present-proof-bgra` (1200x1920).
