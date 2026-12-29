# canvas-dock-host (DockCanvas)

Native macOS Mu host: one NSWindow per display hosting the Mu
WKWebView, plus a wgpu tile overlay (TileView) that composites
native tiles inlined in the Canvas page — Moonlight NV12 frames
and Soil Spore BGRA frames (e.g. Weeper GPUI) handed over as
IOSurface ids on the 127.0.0.1:8919 tile hub. No HTML fallback
for tiles: a missing tile binary or frame path shows the honest
dark error state at the reserved rect.

This crate is deliberately detached from the canvas workspace
(own `[workspace]`, listed in the root `exclude`): it builds
standalone with only crates.io, cross-built on bob via
`build-darwin.sh` (never cargo on Studio). Folding it into the
workspace members is a follow-up; landing the source here is the
canonical home so the live DockCanvas host is not workspace-only.

Protocol, spawn contracts, input shapes, install pattern:
`NOTES-host.md` and the `src/tile.rs` header. Headless proofs:
`canvas-mu-host present-proof` (NV12) and
`canvas-mu-host present-proof-bgra` (Soil portrait 1200x1920).
