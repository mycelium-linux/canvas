# Canvas BBS / Mu TUI first-class backend — isolated candidate

Status: isolated candidate on top of merged PR50 (`c78717b`, which includes
PR48 `74a1245` and libghostty BBS terminal). Worktree
`/Users/ajmwagar/src/fungOS/canvas-mu-tui`, branch `pi/canvas-mu-tui-1215`.
No live BBS/Studio activation, no app swap/install, no `osascript`/focus or
FireTV action.

## Boundaries and coordination

- **Canonical Mu/Soil owner** — `dock-qecw` (successor): adopt/upstream the
  shared declarative component policy, canonical `soil.mu.*` TUI/reactive
  binding contract and replace the labelled fixtures with owner-authorized live
  bindings.
- **Hysteresis/Soil BBS profile** — `dock-7u8v`: owns production
  Desktop/Project/Space/session identity and Mu TUI panel placement.
- **Pi/Canvas** — owns native rendering/input/transport plumbing only. This
  candidate adds a separate cell-grid/ANSI presenter crate (`canvas-mu-tui`);
  native libghostty emulation remains in `crates/canvas/src/terminal.rs` with
  no dependency from the Mu TUI crate on libghostty.

## Audit of existing Mu / Soil paths

- `ajmwagar/soil` `origin/master` `2bd4e601`:
  - `core/ui.soil` blob `1463318b` — shared declarative HTML component builders
    (`ui/card`, `ui/stack`, `ui/table`, `ui/form`, `ui/input`, `ui/select`,
    `ui/sparkline`, `ui/badge`, etc.).
  - `lib/mu.soil` blob `7b294958` (`mu/version` 2.1.0) and
    `lib/mu_api.soil` blob `64d53a31` (api 1.2.0) — typed
    `soil.mu.plot.v1` and `soil.mu.reactive.v1` specs, source of truth for Mu
    computation/provenance; no TUI renderer yet.
  - `docs/libraries/mu.md` blob `d6d016c5` — canonical Mu presentation API.
- `ajmwagar/spores` `69ace57`: `spores/tui` (ratatui dashboard, ANSI bytes out)
  is a separate TUI Spore, not the Mu component model and not hooked to Canvas
  widget identity or reactive bindings.
- Canvas already has `canvas_widgets::WidgetSpec` as a durable declarative
  component model with stable ids, data provenance and live graphical renderer;
  `canvas-workspace` publishes those widgets with stable ids and bindings.
- **Minimal candidate choice:** reuse `WidgetSpec` as the component body and
  add a thin `soil.mu.dashboard.v1` wrapper (stable component id, binding id,
  revision, media descriptor). One fixture file (`config/mu/soil-dashboard.json`)
  is the single source: the BBS workspace fixture embeds the exact same
  `WidgetSpec` JSON under the same ids, while the Mu TUI process renders those
  same components to terminal cells. Adopting this wrapper into canonical Soil
  policy is `dock-qecw`; no second graphical component schema was invented inside
  Soil.

## libghostty backend (unchanged from PR50)

- Upstream `ghostty-vt` / `ghostty-vt-sys`
  `0.8.0+ghostty.1.4.0-main.83fb956`, Ghostty commit
  `83fb95624b0439ee660c2679b43b38c8b63769cd`, Apache-2.0 crate / MIT Ghostty.
- PR50 `crates/canvas/src/terminal.rs` owns the real PTY, libghostty cell
  state, key/mouse/resize encoders, bounded Kitty image storage, PNG stream
  decoder and placement snapshot. `canvas-mu-tui` only writes ANSI cell diff
  bytes and (when enabled) the existing Journals `kitten icat
  --transfer-mode stream --passthrough none` Kitty stream; libghostty does the
  parsing/placement and Canvas's iced/wgpu atlas draws cells/images.

## Mu TUI coverage in this candidate

- **Shared identity/data bindings:** `soil.mu.dashboard.v1` with 7 components:
  `fleet-status` (status list), `throughput` (time series), `queue-table`
  (table), `work-tree` (hierarchy/tree), `optin-form` (approval/form),
  `events` (event log), `rich-media` (Kitty rich media). Every component has a
  stable `id` and `binding`; the same ids/`WidgetSpec` bodies are widget
  surfaces in `mu-bbs-workspaces.json` for graphical Canvas.
- **Terminal cell layout:** responsive vertical panel layout with header,
  focus-aware scrolling, box drawing, Unicode/ASCII-safe clipping, selected-row
  markers and focus marker `▸`.
- **Focus/keyboard navigation:** Tab/Shift-Tab and Left/Right cycle components;
  Up/Down move row/field selection; Enter/Space activates local form/row state;
  `g` toggles Kitty; `q` exits. Raw PTY mode restores termios on exit.
- **Unicode/Braille charts:** time series rendered with Braille `U+2800..28FF`
  subpixel cells and series legend/range; histogram/ranked/metric bars use
  Unicode block characters; gauges use block meter.
- **Tables / tree / forms / logs:** aligned Unicode table with scroll
  selection; hierarchy rendered with `├─`/`└─` tree connectors; approval form
  with scope fields and approve/deny controls (local fixture activation only);
  severity-colored event log.
- **Kitty rich graphics through Journals implementation:**
  `KittyPresenter` validates the bounded `MuMedia` descriptor (MIME, byte
  length <= 8 MiB, dimensions, SHA-256) and dashboard-relative path, then
  invokes the same `kitten icat --transfer-mode stream --passthrough none
  --use-window-size ... --place ... --stdin no <asset>` path Journals uses;
  results cached by descriptor+placement. The BBS qualification uses the real
  installed `kitten`; the middle monitor screenshot contains the placed graphic.
  If Kitty is disabled/unavailable/invalid, the panel renders an explicit
  ANSI-only fallback with alt text/dimensions/reason and no Kitty APC.
- **Reactive updates / dirty cells:** `MuSnapshot` patches named components only
  (kind/identity changes refused); each component carries a revision and binding
  revision; `Grid::render_ansi_diff` emits only changed cells with cursor moves.
  Unit tests prove one-component updates change bounded cells; PTY proof mutates
  the snapshot file on a live pty and observes the changed cell grid.
- **Bounded caches / no per-frame agent calls:** bounded LRU panel grid cache
  (24 entries) and bounded Kitty stream cache (8 entries); panel cache keyed by
  widget id/revision/geometry/local state. Kitty subprocess runs only on
  cache-miss descriptor/placement change, never per steady frame; no agent
  invocation exists anywhere in the render loop.
- **Headless golden cell-grid tests:** committed goldens at 100x45, 64x22,
  38x14 plus focus/form, ANSI incremental, reactive snapshot, cache bound,
  Journals Kitty command/cache/validation, and graphical-workspace id/spec parity
  tests.

## Verification / tooling

- `rustfmt` resolved via existing toolchain: `cargo fmt --version` =
  `rustfmt 1.11.0-stable (0ef1bc3860 2026-11-09)`; `cargo fmt -p canvas-mu-tui`
  and `cargo fmt -p canvas-mu-tui -- --check` pass. (The pre-existing whole
  workspace/vendor has unrelated fmt drift; only the new crate is formatted to
  avoid unrelated churn.)
- `cargo build --release -p canvas-mu-tui`
- `cargo test --release -p canvas-mu-tui` (8 tests, 0 failed)
- `scripts/mu-tui-pty-qualify.py` interactive real-PTY + actual `kitten icat`
  stream + snapshot/resize/key proof
- `scripts/canvas-qualify-mu-tui.sh` private-root headless GPU three-monitor
  qualification with the identical dashboard rendered graphical (left) and TUI
  (middle), Kitty rich media + coverage panel (portrait), scripted workspace
  switch away/back, CPU/GPU/RSS metrics and PNG fixture-color verification.
- `scripts/bbs-mu-tui-profile-opt-in.py` dry-run/apply/rollback staging; tested
  on a private graphical workspace store copy (byte-for-byte rollback); refuses
  live Studio store without explicit `--allow-live --founder-approved`; no live
  activation performed.

## Known gaps / blockers

- Canonical Soil owner adoption/upstream of `soil.mu.dashboard.v1` and the TUI
  component/binding policy (`dock-qecw`); this candidate intentionally uses the
  existing Canvas `WidgetSpec` body to avoid a second graphical component model.
- Production Hysteresis/Soil BBS profile and live data bindings (`dock-7u8v`);
  dashboard/workspace/REPL/data are clearly labelled FIXTURE/sample.
- Live Studio activation and installing/signing the app bundle remain separate
  founder-approved release-gate steps; the candidate qualification uses release
  binaries and headless/PTY proof only. No FireTV/tvOS action.
- Mu TUI forms/logs/tables are read-only/navigation-first with fixture-local
  activation; live mutating actions require owner policy.

## Reversible opt-in profile

`mu-bbs-workspaces.json` is a separate workspace document under project
`mission-control`; existing graphical projects (`eval`, `dock`, `studio`,
`security`) are preserved in the same store. Opt-in staging:

```sh
# inspect only (no writes)
python3 scripts/bbs-mu-tui-profile-opt-in.py \
  --workspace-store <private-or-approved-store>/workspaces.json

# stage with timestamped backup (prints exact rollback command)
python3 scripts/bbs-mu-tui-profile-opt-in.py \
  --workspace-store <private-or-approved-store>/workspaces.json --apply

# rollback verbatim
python3 scripts/bbs-mu-tui-profile-opt-in.py \
  --workspace-store <private-or-approved-store>/workspaces.json \
  --rollback <backup-path>
```

The live Studio store is refused unless both `--allow-live` and
`--founder-approved` are supplied; this task never supplied them.
