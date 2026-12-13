> **Canonical UX correction (2026-12-13):** this slice is content-first. The
> canonical surfaces are Home / Discover / Library / Search; domains (Games,
> Movies, TV, Music, Books, Models) are content filters, not platform/provider
> tabs. The game card is `Space Game`; platform/runtime ("Wii U", "Cemu") are
> detail metadata. Emulator/utility apps stay in Settings/advanced host tools.
> Actions are Play / Resume / Load from canonical Records progress/history.
> Provider/Sunshine details appear only in the detail source line and Settings.
> See the Soil design notes `docs/canonical-ux.md` and
> `docs/soil-trackers.md` in the content proposal.

# Backend-independent Arcade games and typed launch resolution

Status: **implemented in `canvas_core::arcade`; qualified on Agora One with the
MIT Space Game homebrew on RTX 3060 Vulkan, plus a live HEVC NVENC Moonlight
stream. Xenia remains unqualified until a legal XEX test title exists.**

## Why

The first Arcade cut was a metadata-only filename library. A filename implies a
platform and an emulator, so it was not a game identity and it could not launch
anything without a hand-written host/port/app. This slice separates the *game*
from the *backend*.

## Catalog: `canvas.arcade.games.v2`

`config/deploy/firetv/arcade-games.json` is the authoritative catalog. Each
entry is a game, not a transport:

```json
{
  "id": "space-game",
  "title": "Space Game",
  "platform": "Wii U",
  "license": "MIT",
  "controller": "gamepad",
  "content": {
    "kind": "cemu_elf",
    "reference": "…/spacegame/space.elf",
    "save_root": "…/Cemu/mlc01"
  }
}
```

`reference` and `save_root` are **host-side only**. `GameCatalog::task_deck_frame`
renders identity, platform, licence and a controller hint; it never renders a
path, a backend, or a port. `GameCatalog::validate` bounds every field, rejects
duplicates, requires `metadata_only`, and refuses content payloads.

The legacy `config/deploy/firetv/arcade-catalog.json` remains in history but is
no longer the source of the Arcade workspace. `scripts/gen-arcade-workspace.py`
regenerates the existing `task_deck` workspace from the v2 catalog, so FireTV
and Studio share the same shell and surfaces.

## Host binding: session contract + Spore launch capability

`HostBinding::from_session_json` reads the host's live
`fungos.sunshine.session.v1` contract plus two additive fields:

- `capabilities`: `moonlight`, `gpu.lease`, `saves.persistent`, `display.local`
- `apps`: `{name, game_ids[], command[]}` where `command` is the exact **direct
  title** argv (for Cemu, `canvas-cemu -g <content>`, never the emulator UI).

The Sunshine managed Spore emits these from
`resources/canvas-games.json`, matching each game id to the host app's argv.
No credential, PIN, ROM byte, or save path leaves the host.

## Resolution

`resolve_launch(catalog, game_id, host, local_node, prefer_local)` fails closed:

1. unknown game -> `unknown game id`
2. `state != running` -> `host_not_running`
3. no host app advertises the id -> `no_host_app_for_game`
4. no `gpu.lease` capability -> `host_advertises_no_gpu_lease`
5. no LAN/overlay endpoint for remote -> `host_has_no_lan_or_overlay_endpoint`

On success it returns a `ResolvedLaunch` with:

- `backend`: `moonlight` or `local_display`
- chosen LAN-then-overlay endpoint (remote) or the host display (local)
- `host_command` (direct title argv)
- `controller` profile and `saves` policy (`persistent: true`)
- `gpu_lease` (`nvenc-session`, exclusive, TTL, geometry/fps)
- the shared `session_resource::Transport` (`Moonlight` or `Native`)

`ResolvedLaunch::session_request()` builds the `LaunchRequest` only for the
Moonlight backend. Local display launches create no network session.

## Endpoint and FireTV wiring

`canvas_workspace::endpoint::Command::ArcadeResolveLaunch` takes the game id,
the parsed catalog and host binding, and returns `{resolution, session}`. The
Moonlight branch admits the session and returns its receipt; the local branch
returns only the resolution.

The FireTV `TvActivity` now reads bundled `arcade-games.json` and
`arcade-session.json` assets and calls
`nativeArcadeResolveLaunch(gameId, gamesJson, sessionJson, localNode,
preferLocal)`; on `backend=moonlight` it starts the user-installed Moonlight
client with the returned plan. No GPL Moonlight code is linked.

## Qualification receipts (2026-12-12)

- `docs/receipts/arcade-resolve-local-20261212.log` — local-display resolution
  and direct `canvas-cemu -g` exec.
- `docs/screenshots/arcade-space-game-hw-vulkan-20261212.png` — in-game board on
  RTX 3060 hardware Vulkan, driven by the scoped virtual pad.
- `docs/receipts/arcade-stream-status-20261212.txt` — live `hevc_nvenc`,
  8,908,000 bps, 1 client.
- `docs/screenshots/arcade-space-game-moonlight-hevc-20261212.png` — streamed
  title frame on the Moonlight client (HEVC Vulkan decode).
- `docs/receipts/arcade-failure-stopped-20261212.txt` —
  `resolution failed: host_not_running`.
- `docs/receipts/arcade-failure-unknown-20261212.txt` —
  `resolution failed: unknown game id: no-such-game`.
- `docs/receipts/canvas-core-workspace-tests-20261212.txt` — core/workspace
  suites pass.

Published to the authorized Desktop VFS (`desktop: fpl`):

```text
artifacts/canvas/arcade/space-game-hw-vulkan-20261212.png      blake3:dad9015f…
artifacts/canvas/arcade/space-game-moonlight-hevc-20261212.png blake3:7d08ef24…
```

## Exact blockers

1. **Streamed gameplay input on the Sunshine-launched Cemu** did not advance
   the title (local-display Cemu did). The host pad is readable by the
   Sunshine-launched process (supplementary group `sunshine-input` is present),
   so the remaining variable is Sunshine's detached-app input environment/hotplug.
2. **Live contract codec fields.** `session.json` is written at start; the live
   codec/bitrate/client count are visible via `adapter status` (`hevc_nvenc`,
   8,908,000 bps, 1 client) but are not yet refreshed back into the contract
   file. Canvas therefore shows `negotiating` after a stream starts.
3. **Hardware-Vulkan stream source.** Sunshine X11/KMS capture cannot
   initialize on the no-scanout NVIDIA Xorg `:94` (no CRTC/output; all GPU
   connectors disconnected). The hardware-Vulkan receipt is therefore
   local-display; the stream receipt runs on Xvfb `:97` with software Vulkan
   rendering and NVENC encoding.
4. **Xenia** has no legal homebrew XEX test title; the adapter stays
   unqualified. No unauthorized content was downloaded.
5. **APK packaging/signing.** The JNI/Kotlin and asset changes are committed;
   the APK was not rebuilt or installed in this increment.
