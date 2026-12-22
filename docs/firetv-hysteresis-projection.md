# FireTV canonical Hysteresis/Mu projection transport

Status: **host transport + adapter verified with shared-session tests; signed
candidate and isolated emulator capture recorded in the delivery receipt. No TV
install, launch, workspace switch or input change was performed.**

## What this is

The installed FireTV APK already accepts revision-bound `workspace_import` and
renders shared Canvas widgets/pages. Hysteresis/Soil already owns the live
Desktop/Project workspace policy and Mu widget projection (`hysteresis.myc`,
`scripts/hysteresis-mobile-bundle.py`, `lib/hysteresis.soil`). This slice joins
them without moving policy or application UI into the Android shell:

```text
canonical Soil/Loam Hysteresis bundle (fpl.hysteresis.workspace@1)
        -> canvasctl --android SERIAL / canvas-tvctl SERIAL
             -> canvas_workspace::hysteresis_projection (transport adapter)
                  -> existing authenticated 127.0.0.1:27841 endpoint
                       -> existing APK workspace_import (activate)
```

The adapter does not fetch data, compute metrics, choose projects, or own a
layout policy. It preserves canonical widget IDs, titles, page order/membership,
status nodes, plot series/table rows, provenance/source text and observation
time. Mu `soil.mu.status_list.v1` maps to the existing Canvas `status_list`
widget; `soil.mu.plot.v1` `line` maps to `time_series`; `bars` maps to a readable
`status_list` over the canonical typed table rows (the existing APK has no
native bar-chart widget). Unknown schemas/kinds fail explicitly rather than
rendering invented data. Optional canonical `pages[].placements` normalized
rectangles are honored verbatim; when omitted, only the existing APK fallback
grid is used to place canonical order.

## Command

On an owner host that already has an authorized projection document (for
example the existing Hysteresis bundle script output, or a Loam/Soil Spore
projection saved to an owner-private file):

```sh
printf 'hysteresis /path/to/hysteresis-projection.json\n' \
  | canvasctl --android 192.168.2.97:5555
```

The equivalent standalone controller command is:

```sh
printf 'hysteresis /path/to/hysteresis-projection.json\n' \
  | canvas-tvctl 192.168.2.97:5555
```

It performs one `inspect` for the target revision, translates the bounded JSON
(4 MiB max), then sends one revision-bound `workspace_import` with
`activate: true` (or `activate: false` when the text command includes
`--no-activate`). Every write is transactional; invalid input or a stale target
revision leaves the previous TV workspace untouched. No ADB install or
foreground change is performed by the command.

For project scope, the canonical `selected_project` identity (for example
`mycelium`) is used directly as the Canvas project/workspace identity rather
than inventing a `hysteresis-tv-*` product project. Desktop scope retains a
presentation-only transport id because desktop is not a canonical project. A
dashboard/view collection is therefore a view on the existing canonical
project, not a new project record.

## Transport and trust boundary

- **Canonical source:** the authorized Hysteresis/Mu projection is produced by
  the existing Soil/Loam lifecycle (`hysteresis.myc` / live bundle). No parallel
  dashboard backend, registry or widget data source is introduced.
- **Host edge path:** normal DNS/Mycelium Frontdoor (`https://hysteresis.myc`)
  and the existing iroh-tun/frontdoor placement path are used on the host when
  the host fetches a live projection. The APK and adapter contain no hardcoded
  IP address, host route, bearer token, or TLS bypass. `.myc` certificates are
  verified by the host trust store; SSO/ACL remains the owner's responsibility.
- **Device path:** the existing app-private, token-gated loopback control
  endpoint over an authorized ADB forward. No LAN listener or new protocol is
  added. Thin edge devices without local DNS/Frontdoor continue to use the
  authorized host transport; a native iroh-tun client in Android is an
  owner-gated follow-up, not silently emulated here.

## Prior state and evidence

- Installed TV inventory (read-only, 2026-12-18): `192.168.2.97:5555`
  `AFTTIFF43`, `dev.fpl.canvas.tv` `0.1.71-layout` (`versionCode=72`), first
  install `2026-12-12 17:35:17`, last update `2026-12-12 18:36:42`.
- Existing APK source: canonical `master` Android/Java shell plus the unmerged
  FireTV feature line `feat/canvas-play-resume-apk-1212` (`2f1080c`,
  `0.1.73-spore` `versionCode=74`, not installed). Earlier Hysteresis control
  tooling was on `feat/firetv-canvasctl-control-1213` (`d8352a0`) and
  `pi/canvasctl-hysteresis-1213` (`6321584`), not on canonical `master`.
- Existing host-projector gap fixed here: `canvas-tvctl` on `master` could
  install a raw Canvas request but had no canonical Hysteresis bundle command,
  and did not request the target revision for `workspace_import`. The adapter
  and CLI command close that gap without changing the APK protocol.
- Build-system repair: `crates/canvas-android/Cargo.toml` on `master`
  inherited `fpl-gfx` from an enclosing workspace while declaring itself a
  standalone workspace; it now pins the same canonical gfx rev as the root.

## Verification

```sh
cargo test -p canvas-workspace hysteresis_projection
cargo test -p canvas-workspace --lib
cargo check --manifest-path crates/canvas-android/Cargo.toml \
  --bin canvas-tvctl --features shared-workspaces
```

Executed through the existing Bob remote path on Agora (`fpl-bob remote --host
agora-one`) because the local Bob registry was unreachable. The policy-owner
task remains `mcp-5746c1b4a8c3398c` plus the Hysteresis presentation lane tasks;
no duplicate task or architecture was created.
