# Canvas BBS presentation profile — libghostty / Kitty spike

Status: isolated spike on top of PR48 (`74a124518e926df9a4d2e4ebeeaa38310ac81529`),
branch `pi/canvas-bbs-profile-1215`. No live BBS activation, no live Studio
interaction, no FireTV changes, no `osascript`/focus manipulation.

## Boundaries and ownership

- **Hysteresis/Soil** owns the declarative BBS profile, Desktop/Project/Space/
  session identity, Theseus/Soil REPL session policy, Unibus/Marbles projections
  and agent-authored Mu TUI panels.
- **Pi/Canvas** owns native rendering, PTY/input transport and the retained GPU
  presentation plumbing. The checked-in `mission-control` BBS workspace,
  `theseus-repl` command and media are explicitly labelled **FIXTURE**.
- Production replacement is tracked in Marbles `dock-7u8v`; shared protocol
  parity/hardening is tracked in `dock-iirk`.

## Audit before implementation

### Soil / Journals Kitty graphics (actual implementation)

The Journals presentation path lives on Soil's
`origin/release/tend-runtime-journals-1211-codeonly` branch, commit
`23a921d02c0a13843f340db09e55c67987c68821`:

- `tools/devex/kitty_present.py` (blob `1c4cb03f1179f34205170499bc596a79d11d87f1`)
  validates the bounded Soil image descriptor (SHA-256/length/MIME/dimensions/
  generation), then **delegates protocol negotiation, placement and cleanup to
  `kitten icat`**:
  - `kitten icat --detect-support --detection-timeout 3`
  - `kitten icat --place <rect> --stdin no <host-authorized asset>`
  - `kitten icat --clear`
- `tools/devex/frame_sequence.py` (blob `5d2eab49c6da291094372088f934f9dd3cf41c8f`)
  plays up to 8 bounded fixture PNGs with the same `kitten icat --clear` /
  `--place` calls.
- There is **no in-tree Kitty graphics parser or placement model in Journals**;
  it is an adapter over the real Kitty terminal protocol. `docs/presentation.md`
  (blob `6349ac96d4d97d62449d99cdf32a61e6ea43233d`) documents the same split.

The actual stream emitted by the Journals path (`kitten icat --transfer-mode
stream --passthrough none ...`) is a Kitty APC such as:

```text
\r ESC[19;15H ESC_G a=T,q=2,f=100,C=1,s=160,v=80;<base64 PNG> ESC\
```

`--transfer-mode stream` emits `f=100` PNG-in-base64 (or compressed RGB when
`--scale-up` re-encodes), and `a=T` transmits and places at the cursor. This is
the exact protocol the Canvas terminal consumes.

### Existing terminal / PTY / WIT / Loam / GFX paths

- `soil:terminal@0.1.0` (`wit/soil-terminal.wit`, Soil `main` blob
  `9143dc08d9207907317cd90baa22e62e0562992c`) is a **host-rendered bounded cell
  grid** contract: a Spore owns VT parsing and submits cells; there is no image
  or placement field today.
- `soil:terminal-screen@0.1.0` is the host-owned PTY + `soil-vt` screen for
  Spores; `soil:mycelium@0.1.0` owns SSH/PTY sessions and `terminal-host` is
  Soil's native window (minifb/8x8 font) over that contract.
- `crates/soil-vt` wraps `ghostty-vt` 0.8 for the host (`Host` publishes
  `Snapshot` cells); it did not expose the Kitty graphics API.
- `crates/soil-scene-gpu` has a fontdue GPU glyph atlas and terminal scene
  renderer (`soil-vt-gpu`, `soil-vt-window`), used by Soil's standalone
  terminal surface. Loam's `wit/` maps the same `soil:surface`/terminal Spore
  capabilities.
- Canvas PR48 already borrowed `soil-vt` + `portable-pty` for
  `ContentSource::Terminal` and rendered cells in an iced canvas, using
  `iced_wgpu`'s retained cryoglyph text atlas. Its `terminal.rs` had no Kitty
  graphics and its workspace document did not hydrate a `SurfaceContent::Terminal`
  resource directly.

**Conclusion:** reuse the real upstream libghostty-vt parser/placement and
Canvas's existing iced/wgpu retained text/image atlas and `LiveImage` media
pipeline; do not implement a second VT or Kitty parser and do not copy
`kitten icat`'s terminal escapes into a fake renderer.

## libghostty-vt qualification

- Crates: `ghostty-vt` / `ghostty-vt-sys`
  `0.8.0+ghostty.1.4.0-main.83fb956` (already pinned in PR48's `Cargo.lock`
  through `soil-vt`; Canvas now depends on the crates directly).
- Ghostty source: commit `83fb95624b0439ee660c2679b43b38c8b63769cd`
  (`GHOSTTY.lock`), tarball SHA-256
  `ed57ae9b95581c88f2614e976c1d3f146c02d443a3c26139200eb9de6e645eb4`.
- Licenses: `ghostty-vt` / `ghostty-vt-sys` crate **Apache-2.0** (fork of
  `libghostty-rs` 0.2.2, MIT OR Apache-2.0); Ghostty source **MIT**
  (`LICENSE-GHOSTTY`). Compatible with Canvas `LicenseRef-Proprietary` output
  and Soil's `Apache-2.0 OR MIT`.
- Toolchain: Rust edition 2024 / minimum rustc 1.96; Zig 0.17 (local
  `zig 0.17.1` used; Soil pins its own Zig via `.cargo/config.toml`).
- API used directly:
  - `terminal::{Terminal, Options, Event, ScrollViewport}` and
    `render::{RenderState, RowIterator, CellIterator}` for cell state.
  - `key::{Encoder, Event, Key, Mods, Action}` with
    `set_options_from_terminal` for Kitty keyboard/legacy encoding.
  - `mouse::{Encoder, Event, EncoderSize}` with `set_options_from_terminal`
    for SGR/X10 etc. mouse reporting.
  - `kitty::graphics::{set_png_decoder, RustPngDecoder, PlacementIterator}`
    plus `Terminal::kitty_graphics`, `Graphics::image`,
    `PlacementIteration::placement_render_info`, `Image::{format,data,width,height,generation}`.
- Feature flags: `kitty-graphics` (default) and `png` (uses `png` crate for
  `f=100` PNG transfer).

## What this spike implements

1. `crates/canvas/src/terminal.rs` now drives libghostty-vt directly on the
   emulator thread: bounded Kitty storage (32 MiB), PNG decoder, APC bound,
   cell snapshot with bold/italic/underline/faint/inverse/selection, Kitty
   image + placement snapshot, key and mouse encoders, real PTY resize and
   scrollback. A bounded real-PTY test verifies interactive input and
   `SIGWINCH`/`stty size` resize.
2. Canvas's existing `TerminalGrid` iced canvas paints the libghostty cell state
   with the existing retained text atlas; Kitty placements are drawn from the
   existing iced image/texture path using libghostty's resolved viewport pixel
   geometry, above/below text by z-layer.
3. `SurfaceContent::Terminal { resource_id }` now hydrates from the committed
   project catalog and opens a real PTY + libghostty surface; mouse events are
   forwarded when the program enabled mouse tracking, otherwise the wheel
   scrolls terminal scrollback.
4. The isolated BBS qualification uses the existing `canvas --headless-qualify`
   private-root harness (extended with step `settle_ms` and headless draining
   of terminal chunks/live-image fixtures) across the exact three-display wall:
   - left: Mission Control fixture panel (Desktop/Project/Space/session identity)
   - middle: real PTY running the labelled Theseus/Soil REPL fixture and the
     actual `kitten icat` Journals stream placed in libghostty
   - portrait: Unibus/Marbles fixture rail + native GPU `LiveImage` fixture
   - headless scripted workspace switch regression and CPU/GPU/RSS metrics.

## Verified compatibility and known gaps

- Verified: actual `kitten icat --transfer-mode stream --passthrough none`
  output (PNG `f=100`, `a=T`) parses through libghostty into a 160x80 RGBA
  image and one viewport placement; unit test and three-monitor screenshot both
  show the placed graphic.
- Gaps / successors:
  - `soil:terminal` WIT carries cells only; Kitty placements are not yet in the
    shared Soil/Loam contract (`dock-iirk`).
  - `ghostty-vt`'s medium-file/temp/shm bool setters return an error from
    libghostty in this version, so the defaults remain; stream-only is what
    Journals uses. Harden in the shared protocol successor.
  - Source-rect clipping, virtual/unicode placements, animations and explicit
    image-clear sequencing are recorded but not fully rendered; full-frame
    Journals placements and terminal deletion events are supported by the
    emulator storage.
  - The declarative BBS profile, Theseus/Soil REPL and Mu TUI panels are
    fixtures pending Hysteresis/Soil ownership (`dock-7u8v`).
  - No live BBS activation without separate founder approval.
