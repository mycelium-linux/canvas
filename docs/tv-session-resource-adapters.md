# tvOS native counterpart and console adapter plan

Status: **contract and licence plan; no console SDK, no tvOS device install, no
vendor agreement.**

The shared owner is `canvas_core::session_resource`. It is renderer-neutral and
already used by the Fire TV endpoint. Platform hosts own only lifecycle, focus,
input and native decode.

## tvOS counterpart

1. **Host ABI (next slice).** Extend `canvas_tvos_request` with the same
   `session_launch`, `session_attach`, `session_detach` and `session_inspect`
   commands already exposed by `canvas_workspace::endpoint`. Keep the 64 KiB
   request/response bound and revision checks.
2. **Native surface.** UIKit owns the focus engine; AVPlayer/VideoToolbox own
   HLS and low-latency video decode. The tvOS host declares
   `DecodeProfile { backend: PlatformNative, hardware_required: true,
   low_latency: true, ... }`. It never claims a Moonlight transport until a
   native or separately licensed adapter exists.
3. **Controller semantics.** Map the Siri Remote to `TvRemote` actions
   (`dpad_*`, `confirm`, `back`, `menu`, `play_pause`, `home`, `mute`) and a
   paired gamepad to `Gamepad`. Attach one controller lease; display-only
   viewers may attach concurrently.
4. **Restart rule.** A recovered session is `detached` and `recovered: true`.
   The shell must attach again; it must not restore a stale player as live.
5. **Distribution gate.** Development/ad-hoc simulator signing is not App Store
   distribution. TestFlight/App Store review, export compliance and the Apple
   developer team remain separate owner gates.

## PS5 adapter

- **Integration mode:** `VendorSdk` only. No protocol reimplementation is
  admitted without a written licence that covers the protocol and
  redistribution.
- **Evidence required before code:** `LicenseRef-Sony-PS5-SDK`, `status:
  cleared`, a signed basis, redistribution scope, and the owner's approval.
- **Decode:** native console decoder profile; the contract still requires
  platform-native, low-latency H.264/HEVC for game transports.
- **Controller:** `Gamepad` profile with the bounded action set; no vendor
  credential is stored in the Canvas repository.
- **Default decision:** denied. The built-in `ps5-remote-play` descriptor is
  `LicenseStatus::Unknown`, so `license_gate()` refuses it.

## Xbox adapter

- **Integration mode:** `VendorSdk` only, under Microsoft GDK/Xbox remote-play
  terms.
- **Evidence required:** `LicenseRef-Microsoft-GDK` with redistribution scope
  and owner approval. A public sample or reverse-engineered protocol is not
  evidence of a distribution licence.
- **Decode/controller:** same native-decode and gamepad requirements.
- **Default decision:** denied. The built-in `xbox-remote-play` descriptor is
  `LicenseStatus::Unknown`.

## Common acceptance gates

- Host tests for launch idempotence, controller epoch fencing, detach, expiry
  and recovered-session downgrade.
- A disposable host fixture proving the launch plan and controller actions.
- A device/simulator screenshot only after the platform build host is available;
  a screenshot is not proof of codec performance or vendor licensing.
- No adapter is enabled by discovery or advertisement alone. A licence-cleared
  descriptor and an owner request are both required.

## Moonlight on console-like clients

The same Moonlight gate applies to any platform: GPL-3.0-only code is not linked
into a proprietary Canvas build. Use a user-installed client, a separately
distributed bridge with an enforced process boundary, or a GPL-compatible
distribution with a source offer. The tvOS host has no Moonlight integration in
this slice.
