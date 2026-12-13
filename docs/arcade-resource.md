> **Superseded for launch (2026-12-12):** the backend-independent game
> catalog and typed resolution are in `docs/arcade-games-resolution.md`. This
> file remains as the metadata-only library history.

# Arcade resource on Canvas TV

Status: **controller-navigable metadata library and live RetroArch/Sunshine
qualification; no ROMs, saves or game content are distributed or embedded.**

## Catalog boundary

The Arcade library is generated from the authorized public metadata of
`github.com/ajmwagar/arcade` at commit
`4d3d8addb0c635919aa2cdc4bfee7681220cee4f`. Only platform, title, filename and
extension metadata are retained in `config/deploy/firetv/arcade-catalog.json`
and the generated workspace. The clone used for metadata was deleted after
extracting names; no ROM or save payload is in this repository, the VFS
receipts, the APK, or the Fire TV app data.

`canvas_core::arcade` validates that a catalog is `metadata_only`, bounds every
field, refuses path separators, and builds a shared `LaunchRequest` for the
user-installed Moonlight client. ROM and save paths remain host-side.

## Fire TV library

The `arcade` workspace is a controller-navigable `task_deck`, four games per
page, with pages for the remaining metadata. The existing Canvas shell is
preserved: the same `dev.fpl.canvas.tv` package, activity, signing identity and
endpoint are upgraded in place.

Pressing OK on a game:

1. creates a shared session resource through `arcade_launch`;
2. returns a Moonlight launch plan with `com.limelight/.PcView`;
3. starts the user-installed Moonlight app. Canvas does not link GPL Moonlight
   code into the proprietary APK.

The Arcade host descriptor (`arcade-host.json`) names the Sunshine LAN endpoint
and application. It contains no credentials, PIN, ROM path, or save path.

## Host worker

The Sunshine managed Spore (`sunshine-managed`) owns one isolated host instance.
For the test it was started with:

```sh
sunshine-managed-adapter.sh start --instance arcade --bind lan --capture x11 \
  --display :97 --port 48989 --web-port 48990 --resolution 1920x1080 \
  --fps 60 --bitrate 20000 --no-lease
```

RetroArch 1.22.2 and the Nestopia/Snes9x/Gambatte/Genesis Plus GX cores were
installed from the host package manager. RetroArch was launched in its menu
with no content and streamed through Sunshine. The managed instance and the
disposable Xvfb/RetroArch processes were stopped after qualification.

The adapter reported `state=running`, `active_clients=1`, `actual_codec=
h264_nvenc`, and a negotiated bitrate of about 7.3 Mbps. The host has no
authorized ROM/save root in this increment, so no game content was launched.

## Live qualification

- Real Fire TV 1080p frames showed the Arcade grid and the live RetroArch menu.
- Canvas `arcade_launch` created the shared session and returned the Moonlight
  plan; Moonlight connected to the managed Sunshine host.
- A host-side controller qualification was already recorded by the Sunshine
  Spore (virtual Xbox pad, button and axis events).
- Fire TV remote key injection did **not** reach RetroArch through Moonlight's
  default mapping: the client consumed D-pad/back for its own UI. A physical
  gamepad or a reviewed Moonlight input-capture setting is still required for
  end-to-end Fire TV controller proof.

## Remaining blockers

1. **Host-side ROM/save root:** provide an authorized private root and launch a
   specific core/content. No ROM content was used or claimed here.
2. **Physical Fire TV controller:** remote D-pad is not forwarded by Moonlight's
   default client; qualify a Bluetooth gamepad or approve/configure input
   capture. The Sunshine-side virtual-pad path is already qualified.
3. **Pairing:** Moonlight pairing is per Sunshine state; restarting the instance
   may require a new one-PIN pairing. The host worker owns that short-lived PIN.
4. **Distribution signing:** the in-place APK still uses the existing
   development certificate. Production/Fire TV distribution signing is separate.
5. **Code landing:** branch `canvas-firetv-session-install` is local; push needs
   repository credentials.
