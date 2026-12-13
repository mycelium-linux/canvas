# Fire TV Soil Spore surface adapter

Status: APK built and statically verified, not installed on the founder TV.

## What changed

- `SoilSurface.java` activates an app-private Spore image from
  `files/spore/active.json` and hot-swaps it when `module` or `revision`
  changes. It polls and watches the directory, so a Loam image/policy revision
  does not require an APK rebuild. An optional `sha256` binds the module bytes
  to the Loam artifact that was delivered.
- Lifecycle is create/update/close/reconnect/rollback: a failed new activation
  leaves the previous good surface running; removing `active.json` rolls back
  to the embedded Canvas guest; three consecutive frame failures recreate the
  active image from the last good record.
- `TvActivity` materializes `content.kind == "soil"` as a `SoilSurface` in the
  existing Canvas layout, and disposes/pauses it with the rest of the workspace.
- D-pad/OK/Back/Home map to normalized keys `1..7`; input carries the native
  surface generation and is refused when stale.
- The embedded Canvas guest and all existing session launch/media/workspace
  import paths are preserved through `nativeCreate`/`nativeInput`.

The native runtime change is in Soil commit `da6b0fd`
(`soil-android: activate dynamic soil:surface Spore images`). This Canvas side
only supplies the app-private activation record and the platform presenter.

## APK

- Package `dev.fpl.canvas.tv`, version `0.1.73-spore` (`versionCode=74`).
- Built from `feat/canvas-play-resume-apk-1212` + this change; the Canvas native
  library is the existing 0.1.71 library, so playback/session code is unchanged.
- New `libsoil_android.so` is ARMv7 Android 24, built with NDK r26d.
- Signed with the same debug certificate as 0.1.71 (`CN=Canvas Play Resume
  Debug`, SHA-256 `849fb92d...f29e40`) so an upgrade is signature-compatible.
- SHA-256 `2f616ee038c431b1d6fe643756700582e090231fd79a554565a907f3cbd5d1d4`.

## Activation record

```json
{"module":"surface-probe-v1.wasm","revision":"probe-1","sha256":"<loam artifact sha256>"}
```

`module` must be a plain `.wasm` name inside `files/spore/`. Write the record
atomically (`active.json.new` then rename) through the authorized app-private
path. Changing `revision` or `module` reloads the image. `sha256` is optional
for compatibility but is required when the record claims a Loam digest; a
mismatch is refused before the image is instantiated. Removing `active.json`
rolls back to the embedded Canvas guest.

## Verification performed

- `cargo test -p soil-runtime surface --lib`: 3/3 pass (create/present/input/
  stale-generation rejection/close; v1→v2 image reload; wrong-extent refusal).
- `javac -source 8 -target 8` against Android API 33: pass.
- APK `apksigner verify`: pass; same certificate as the installed 0.1.71.
- APK `aapt2 dump badging`: correct package/version/SDK.
- Exported JNI symbols for all new methods present in the ARMv7 library.
- Java lifecycle source inspection covers digest refusal, failed-update
  rollback (old handle retained), activation-record removal (embedded guest
  restoration), and bounded reconnect after repeated frame failures.

## Remote Loam transport

The checked-in Loam `soil:surface` transport is Canvas `ui.sock`/`control.sock`
over same-uid Unix sockets. It is not reachable from the Fire TV app sandbox,
and adding a LAN/public listener would create a parallel protocol and violate
the existing authorization boundary. The supported path is therefore the
on-device Soil runtime with the Loam artifact delivered through the existing
app-private control/ADB path. Remote `loamd` execution remains a Soil/Loam
owner decision; it is not silently emulated here.

## Not yet performed

No install, launch, focus change, or workspace switch on `192.168.2.97:5555`.
There is no spare Android device or emulator on this host. Device surface
create/update/input/close and on-device live reload remain an install-window
test.

## Install and rollback

Install (only in an agreed window, never while a founder stream is active):

```sh
adb -s 192.168.2.97:5555 install -r canvas-tv.apk
```

Rollback to the exact installed 0.1.71, same signature, data preserved (the previous 0.1.72-spore artifact remains available separately):

```sh
adb -s 192.168.2.97:5555 install -r /tmp/canvas-apk-layout/canvas-tv.apk
```

Before upgrade, record `dumpsys package dev.fpl.canvas.tv` and pull the current
APK as a second rollback source. After upgrade, verify version 74, foreground
Canvas, then push fixtures:

```sh
adb push surface-probe-v1.wasm /data/local/tmp/
adb shell run-as dev.fpl.canvas.tv mkdir -p files/spore
adb shell run-as dev.fpl.canvas.tv cp /data/local/tmp/surface-probe-v1.wasm files/spore/
adb shell "run-as dev.fpl.canvas.tv sh -c 'printf %s \"{\\\"module\\\":\\\"surface-probe-v1.wasm\\\",\\\"revision\\\":\\\"probe-1\\\"}\" > files/spore/active.json.new && mv files/spore/active.json.new files/spore/active.json'"
```

Then open the `soil` workspace, verify the blue frame, send D-pad and confirm
the green channel changes, push v2 with `revision: probe-2`, and confirm the
orange frame without reinstalling.
