# Canvas session transport and adapter licence audit

Date: 2026-12-12  
Epic: `mcp-5746c1b4a8c3398c`  
Scope: the existing Fire TV shell, its current VNC/Hysteresis seams, the macOS
Moonlight adapter, and the planned tvOS/PS5/Xbox counterparts.

This is a source and policy audit. It is **not** a legal opinion, and it does not
claim that an adapter was executed on hardware. SPDX identifiers below come from
the upstream projects' published licence metadata; re-check the exact vendored
`LICENSE` before redistributing a binary.

## Existing surfaces

| Surface | Where it lives | What it actually does | Licence position |
| --- | --- | --- | --- |
| Fire TV HLS playback | `crates/canvas-android` | Android `VideoView`/`MediaPlayer` over private LAN HLS; hardware codec selection is Android's | First-party `LicenseRef-Proprietary`; no third-party media client is linked |
| VNC / RFB | `crates/canvas-media-edge/src/bin/canvas-qemu-stream.rs`, `crates/canvas-mac/src/remote.rs` | QEMU QMP queries the guest's VNC endpoint; the Mac viewer talks RFB to loopback `wayvnc` with an owner-local password | No VNC library is vendored. RFB is a wire protocol; the current code is first-party. A future bundled client must be audited separately (LibVNCServer GPL-2.0+, TigerVNC GPL-2.0, noVNC MPL-2.0, wayvnc ISC) |
| Hysteresis | `crates/canvas-core/src/hysteresis.rs` | Renderer-neutral scope, presence, routing and dashboard policy | First-party `LicenseRef-Proprietary`; no third-party routing/session code |
| Moonlight (macOS) | `crates/canvas-mac/src/reservation.rs` | Starts `/Applications/Moonlight.app/Contents/MacOS/Moonlight` as a separate user-installed process | Moonlight Qt is GPL-3.0-only. The current use is an **external process**, not a linked library; Canvas does not distribute Moonlight |
| Moonlight (Fire TV/Android) | none in this repository | No Moonlight client, no `moonlight-common-c`, no Android game-stream transport | A direct integration would require a licence decision before code |
| Apple TV | `crates/canvas-tvos` | In-process Rust endpoint plus UIKit/CoreGraphics/AVPlayer host; no third-party streaming client | First-party `LicenseRef-Proprietary`; VideoToolbox/AVPlayer are OS services |
| PS5 / Xbox | none | No console SDK, remote-play client or vendor credential is present | Vendor SDKs and remote-play protocols are proprietary; no licence evidence exists |

## Moonlight Android: the decisive gate

Moonlight Android and `moonlight-common-c` are published under **GPL-3.0-only**.
The Canvas APK is distributed under `LicenseRef-Proprietary`. Therefore:

- **Linked/embedded** Moonlight code in the existing APK is refused for the
  proprietary build. A GPL-3.0-compatible Canvas distribution with a complete
  corresponding-source offer is the only in-process route, and that changes the
  distribution model rather than adding a plugin.
- **User-installed Moonlight** is a separate application. Canvas may route an
  explicit intent and observe the foreground result; it does not copy or link
  Moonlight code. This is the least invasive Android route.
- **Separately distributed bridge** is allowed only when the process boundary is
  real, the bridge's source is offered by its own distributor, and Canvas speaks
  a documented protocol. A same-process JNI wrapper is not a process boundary.
- **Sunshine** is a GPL-3.0 host implementation. It remains a separate host
  service; Canvas only speaks the network protocol. Its presence on a host does
  not licence a Moonlight client inside Canvas.

The shared contract encodes this as `IntegrationMode` plus
`LicenseEvidence`, and `license_gate()` fails closed for linked GPL code in a
proprietary build. The built-in policy records are:
`android-moonlight-linked` (denied), `android-moonlight-user-installed`
(allowed), `android-moonlight-external` (allowed only with an enforced process
boundary and source offer).

## VNC and Hysteresis conclusions

- The existing VNC path does not need a GPL library. Keep it as: explicit
  private endpoint, owner-local credential, no discovery, no LAN listener, no
  arbitrary URL. If a future client vendors LibVNCServer/TigerVNC, the GPL-2.0
  obligations apply; if it vendors noVNC, MPL-2.0 file-level obligations apply.
- Hysteresis stays in the shared renderer-neutral core. It owns scope and
  routing, not transport or capture. No new licence surface was introduced by
  this increment.

## Console adapters

| Adapter | Gate | Current decision |
| --- | --- | --- |
| PS5 Remote Play | Sony Interactive Entertainment SDK/NDA plus any remote-play terms | **Denied / unknown** until a signed vendor agreement and redistribution rights are recorded |
| Xbox Remote Play | Microsoft GDK/Xbox remote-play terms | **Denied / unknown** until a signed vendor agreement and redistribution rights are recorded |
| tvOS | First-party host; Apple SDK terms for distribution | **Cleared for development**; TestFlight/App Store signing and review remain separate gates |

No open-source reimplementation of a console remote-play protocol should be
assumed to be licensed merely because source is visible. The gate requires an
explicit `LicenseRef-*` evidence record and a human-owned legal decision.

## Contract invariants added here

`canvas_core::session_resource` now provides:

- bounded resource scope and private-endpoint validation;
- an explicit transport enum (`hls`, `vnc`, `moonlight`, `native`);
- a native-decode profile, with Moonlight refused unless platform-native,
  hardware-required, low-latency H.264/HEVC decode is declared;
- a single-owner controller lease with generation and epoch fencing;
- controller-semantic actions for TV remote, gamepad, keyboard and touch;
- launch/attach/detach receipts and a restart rule that never reports a
  recovered session as live;
- the licence gate described above, with built-in adapter policy records.

## Evidence limits

No Fire TV device was woken or installed to in this increment from this host.
The Rust contract and endpoint transitions were exercised by host tests; the
Android APK packaging host still lacks the SDK/build-tools and the existing
development keystore. See the published receipt for exact commands, artefacts
and blockers.
