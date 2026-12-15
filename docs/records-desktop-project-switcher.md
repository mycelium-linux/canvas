# Records-backed Desktop/Project switcher

Status: implementation + 2026-12-14 qualification. Owner policy remains with
Hysteresis/Soil; Canvas owns rendering, input plumbing and bounded caches.

## Boundary

Canvas reads one already-authorized projection. It does not enumerate Desktops,
derive membership, or decide Project visibility.

- Contract: `crates/canvas-core/src/desktop_projection.rs`
  (`schema_version: 1`, `principal`, `generation`, `acl_epoch`, Desktops,
  Projects).
- Publisher: Hysteresis/Soil writes `switcher/projection.json` under the Canvas
  runtime root (or another authorized transport later).
- Missing/invalid projection: Canvas falls back to the existing catalog under
  the host's own Desktop identity. This is a compatibility path, not a second
  registry and not a fabricated multi-Desktop roster.
- Principal mismatch is refused; Canvas never renders another principal's
  authorized subset.

## What Canvas implements

- Incremental generation/ACL deltas: stale generations are ignored and an ACL
  epoch never moves backwards.
- Lazy tree expansion: collapsed Desktops are header rows only; expanding one
  materializes only its Projects.
- Local search over the authorized projection, independent of expansion state.
- Virtualized picker window (bounded rows, not one widget per Project).
- Bounded MRU layout cache keyed by `(principal, Desktop, Project)`, with
  explicit ACL invalidation and fail-closed epoch reads.
- Shared subscription bookkeeping: one upstream per projection key; hidden
  consumers unsubscribe and coalesced dirty notifications are taken once.
- Ctrl-P opens the project picker; `OpenProjectPicker` is the explicit control
  plane equivalent. Existing Ctrl-Shift-P / Ctrl-Space still open the general
  launcher.
- A Project authorized by the projection is admitted to the presentation
  catalog before the workspace store validates, so a Records-only project is
  not refused as "unknown".

## Visible-first media

- A project switch hydrates only surfaces in the incoming active layout; parked
  surfaces stay in the document and decode when a page/focus reveals them.
- Hidden, minimized or non-visible live sources do not claim decoders.
- Live video holds camera cadence only while its source lifecycle is `Live`.
  A stale/reconnecting source retains its last frame and is noticed again on the
  idle tick.
- The control socket wakes the event loop through a channel. It does not wait
  for the render tick, which was the 1 s IPC tail measured before this change.

## Idle cadence

`Motion::idle_tick_ms` defaults to 5000 ms. Nothing animating means nothing to
redraw; transitions, backgrounds, terminals, live Spores and live video each
shorten cadence explicitly. Global hotkeys are event-driven through a
background watcher on the native callback flag, not polled from the render tick.

## Qualification (2026-12-14, Studio, 3 displays, 4 surfaces)

See `/Users/ajmwagar/artifacts/dock-zhny-1214/REPORT.md` for the full receipt.
Headline p95 values (fresh socket per RPC, installed signed app):

| Path | p50 | p95 | p99 |
|---|---:|---:|---:|
| warm switch, 300 alternating | 17.6 ms | 49.0 ms | 108.1 ms |
| cold provision switch | 18.3 ms | 18.3 ms | 18.3 ms |
| inspect, 200 | 7.9 ms | 12.5 ms | 19.4 ms |

Idle one-core CPU over 10 one-second samples: static visible 0.46%, live-wall
visible 0.51%, live-wall hidden 0.24%. Target `<1%` met; peak one-second sample
is 2.2-2.4% during the 5 s clock repaint.

Model fixtures (10/100/1000 Projects and the actual FPL projection) are in the
artifact directory. At 1000 Projects, search p95 was 592 us and a 9-row expanded
window p95 was 43 us.

## Open blockers

- The repository contains the contract and fallback, but the Hysteresis/Soil
  owner has not yet published a live multi-Desktop projection with ACL epochs.
  Until it does, the picker shows the catalog compatibility projection.
- GPU memory and per-process network counters were not available from the
  installed app and are reported as unmeasured, not estimated.
