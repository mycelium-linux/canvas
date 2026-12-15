# Shared session resource contract

`canvas_core::session_resource` is the shared launch/attach/detach seam used by
the Fire TV endpoint and the planned tvOS/console hosts.

## Lifecycle

1. `session_launch` admits a bounded `ResourceScope` and a transport. It returns
   the authoritative session id/generation and a controller-friendly launch
   plan. Launching the platform app is the adapter's job, not this contract's.
2. `session_attach` attaches a display-only viewer or a single controller lease.
   A second controller attachment is refused unless it presents the observed
   lease epoch and asks to take over.
3. `session_detach` releases a named binding or all bindings. The session record
   is retained until its lease expires; expiry refuses attach and requires a new
   launch.
4. A process restart restores records as `detached`/`recovered`. Nothing is
   reported live until a fresh attach.

All mutations are revision-bound at `canvas_workspace::endpoint`. Reads
(`session_inspect`) do not change the revision.

## Controller-friendly actions

`ControllerProfile` maps to a bounded set: `dpad_up/down/left/right`, `confirm`,
`back`, `menu`, `play_pause`, `home`, `mute`. The attach receipt returns the
actions admitted for that profile. A platform host may render its own key
caps, but the shared contract is the authority for what the session exposes.

## Native decode

Moonlight sessions require:

```json
{
  "backend": "platform_native",
  "codecs": ["h264", "hevc"],
  "hardware_required": true,
  "low_latency": true,
  "max_width": 1920,
  "max_height": 1080
}
```

The Android shell reports its actual hardware codecs through
`NativeDecode.describe()` and `nativeRegisterDecodeProfile()`. `inspect` returns
`device_decode` so a controller can build a truthful launch request. The probe
does not open or configure a codec.

## Licence gate

`license_gate(adapter, distribution)` fails closed. The important case is a
GPL-3.0-only Moonlight Android/`moonlight-common-c` adapter linked into the
proprietary APK: it is denied. User-installed Moonlight, a separately
distributed process-boundary bridge, or a GPL-compatible Canvas build with a
source offer are the only admitted routes. PS5/Xbox vendor adapters are denied
until a `LicenseRef-*` evidence record is cleared.

See `docs/audits/session-transport-licensing-20261212.md` and
`docs/tv-session-resource-adapters.md`.
