# Backend-independent Arcade games and typed launch resolution

Status: host contract and Canvas resolution are extended for itch.io, GOG, Epic
and standalone titles. Existing Steam and FireTV entries are preserved.

## Catalog: `canvas.arcade.games.v2`

`config/deploy/firetv/arcade-games.json` is the authoritative display catalog.
Each entry is a game, not a transport:

```json
{
  "id": "space-game",
  "title": "Space Game",
  "platform": "Wii U",
  "license": "MIT",
  "store": "standalone",
  "authorization": "open-license",
  "app": "Cemu Space Game (open-source homebrew)",
  "controller": "gamepad",
  "content": {
    "kind": "cemu_elf",
    "reference": "…/spacegame/space.elf",
    "save_root": "…/Cemu/mlc01",
    "launch_adapter": "cemu"
  }
}
```

`reference`, `save_root`, `prefix`, `working_dir`, `arguments` and
`browser_profile` are **host-side only**. `GameCatalog::task_deck_frame`
renders identity, platform, licence and a controller hint; it never renders a
path, a backend, or a port. `GameCatalog::validate` bounds every field, rejects
duplicates, requires `metadata_only`, and refuses content payloads.

Content kinds: `cemu_elf`, `cemu_title`, `libretro`, `disc_image`,
`native_linux`, `wine`, `proton`, `browser`, `standalone`.

Launch adapters: `cemu`, `xenia`, `retroarch`, `native_linux`, `wine`,
`proton`, `browser`, `steam`. When `launch_adapter` is omitted it is derived
from the content kind, so pre-extension catalogs remain valid.

## Host binding: session contract + Spore launch capability

`HostBinding::from_session_json` reads the host's live
`fungos.sunshine.session.v1` contract plus additive fields:

- `capabilities`: `moonlight`, `gpu.lease`, `saves.persistent`, `display.local`
- `apps`: `{name, game_ids[], command[], controller?, launch_adapter?}` where
  `command` is the exact **direct title** argv.
- `gpu_lease`: `{kind, exclusive, ttl_ms}` (optional; defaults to
  `nvenc-session`, exclusive, 120000 ms).

The Sunshine managed Spore emits these from `resources/canvas-games.json`,
matching each game id to the host app argv. No credential, PIN, game byte, or
save path leaves the host.

## Resolution

`resolve_launch(catalog, game_id, host, local_node, prefer_local)` fails closed:

1. unknown game -> `unknown game id`
2. `state != running` -> `host_not_running`
3. no host app advertises the id -> `no_host_app_for_game`
4. no `gpu.lease` capability -> `host_advertises_no_gpu_lease`
5. no LAN/overlay endpoint for remote -> `host_has_no_lan_or_overlay_endpoint`

On success `ResolvedLaunch` includes `content_kind`, `launch_adapter`,
`backend`, chosen endpoint, `host_command`, controller profile, persistent
saves policy, bounded `gpu_lease`, and the shared session `Transport`.
Browser titles default to `keyboard_mouse`; a host app or catalog entry may
override the controller profile.

`ResolvedLaunch::session_request()` builds the shared `LaunchRequest` only for
the Moonlight backend. Local display launches create no network session.
`Command::ArcadeResolveLaunch` admits the Moonlight session and returns its
receipt; the local branch returns only the resolution.

## Host inventory and launch adapters

The host Spore `dev.fungos.sunshine.managed` owns:

- `scripts/canvas-game-inventory.py` — read-only itch/GOG/Epic/standalone
  manifest inventory with optional canonical VFS/Records metadata import;
- `scripts/canvas-game-launch.sh` — native Linux, Wine, Proton and browser
  launch adapters (plus unchanged Cemu/Xenia/RetroArch resources);
- `resources/canvas-games.json` — canonical host launch metadata.

Existing Steam resources in `com.valvesoftware.steam.managed` and the FireTV
config/runtime are preserved; no second registry is introduced.

## Qualification

Disposable fixtures only: no personal game launch, save write, store login,
purchase, paid compute or Neo. See
`spores/sunshine-managed/docs/CANVAS_ARCADE.md` and the receipts for the
read-only Agora One inventory and fixture test evidence.
