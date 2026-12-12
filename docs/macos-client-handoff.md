# macOS Canvas client and Moonlight handoff

Status: **Neo audit, pairing and live HEVC/VideoToolbox stream qualified; Studio
audited second. Native Canvas shell retained. No second shell.**

## Host and clients

- Host: Agora One, Sunshine founder instance `100.80.85.86:47989`, web UI
  `https://100.80.85.86:47990`, capture display `:95` (1920x1080).
- Host resources live in the managed instance `apps.json`:
  `RetroArch 2048 (public domain)`, `RetroArch Freedoom (open source)`,
  `Minecraft Prism Launcher (login)`, `Minecraft Java 1.8.9/1.12.2/26.4`.
  Minecraft Prism instances are host-side under
  `~/.local/share/PrismLauncher/instances`; Microsoft login is required and no
  offline/cracked auth is configured. No ROM or save payload is distributed by
  Canvas.
- Neo: macOS 26.5.1 arm64, GUI user `ajmwagar`, official
  `/Applications/Moonlight.app` 6.2.0 signed by
  `Developer ID Application: Cameron Gutman (45U78722YL)`, installed
  `/Users/ajmwagar/Applications/Canvas.app` (`dev.fpl.canvas.shell` 0.1.0,
  ad-hoc). This is the first client.
- Studio: macOS 15.0.1 arm64, GUI user `ajmwagar`, official Moonlight 6.1.0
  signed by the same Developer ID, installed
  `/Users/ajmwagar/Applications/DockCanvas.app` (`dev.fpl.dock.canvas` 0.1.0,
  ad-hoc). Studio is the second client; no stream was started there during this
  increment.

## Shared contract extension

`canvas_core::session_resource` now declares:

- `Platform::MacOs`;
- `macos-videotoolbox-native` (first-party, cleared);
- `macos-moonlight-linked` (GPL-3.0-only, **denied** for the proprietary shell);
- `macos-moonlight-user-installed` (GPL-3.0-only, external process, cleared);
- `ControllerProfile::KeyboardMouse` and pointer/scroll actions;
- `macos_native_decode()` with platform-native, hardware-required, low-latency
  H.264/HEVC and 4K capability bounds;
- `macos_moonlight_handoff(host, app)` returning the shared launch request.

`canvas_mac::session` exposes `native_decode()`, `moonlight_request()` and a
direct `moonlight_command()` for the existing shell. The existing Canvas macOS
Launch menu still uses `open -a Moonlight`; that keeps current UI behavior while
the shared handoff is available to the next focused UI slice. No Moonlight
source or library is linked into Canvas.

## Exact Neo launch instructions

1. Open Moonlight.
2. Add host `100.80.85.86` with the default port (`47989`). Do not use `48989`;
   that belongs to a separate disposable instance.
3. Pair; Moonlight displays a 4-digit PIN.
4. On Agora, approve exactly that pending request for the founder instance:

```sh
/home/ajmwagar/work/sunshine-managed-spore-1212/spores/sunshine-managed/scripts/sunshine-managed-adapter.sh \
  pair --instance founder --pin <PIN> --name neo-macos
```

5. Select `RetroArch 2048 (public domain)` or `RetroArch Freedoom (open source)`.
   For Minecraft, select `Minecraft Prism Launcher (login)` once and complete the
   legitimate Microsoft login on the host; then the versioned instances are
   available.

Direct CLI handoff:

```sh
/Applications/Moonlight.app/Contents/MacOS/Moonlight stream 100.80.85.86 \
  "RetroArch 2048 (public domain)" --1080 --fps 60 --bitrate 20000 \
  --display-mode windowed --video-codec HEVC --video-decoder hardware
```

If Moonlight reports `Found unexpected PC "Agora Canvas"` and marks the host
offline, remove the saved host and add it again after the founder instance is
the only Sunshine listener. The host state UUID used by mDNS is
`DCFC9907-2253-7823-F816-B5BD955F8284`; the HTTP serverinfo may advertise a
different generation value. Use the GUI manual-add path rather than editing
defaults blindly.

## Qualification

- Pairing was approved on the founder instance as `neo-macos`.
- Neo Moonlight logs show live HEVC Main/Main10 decode through
  `videotoolbox_vld` / `hevc_videotoolbox`, Metal renderer, 1920x1080x60,
  audio coreaudio, and input stream started.
- Host status during the stream: `state=running`, `active_clients=1`,
  `actual_codec=hevc_nvenc`, negotiated bitrate about 14,988 kbps.
- Host-side screenshots of the streamed RetroArch 2048 frame are in
  `macos-client/host/`.
- Keyboard/mouse injection from the Neo SSH session did not reach RetroArch;
  the Moonlight game window did not become frontmost under SSH automation.
  A local user window/focus or a physical controller is still required for
  end-to-end input proof.

## Exact blockers

1. **Neo input focus** — SSH-launched Moonlight decodes and streams, but
   keyboard/mouse events from the remote automation context did not focus the
   Moonlight game window. Qualify at the physical Neo console or with a
   Bluetooth/USB gamepad.
2. **Moonlight discovery/UUID** — the founder host’s mDNS UUID and HTTP
   serverinfo generation differed; a stale saved host produced
   `Found unexpected PC "Agora Canvas"` until the saved UUID was aligned.
3. **Minecraft auth** — host-side Prism Launcher requires the founder’s
   Microsoft login; no offline/cracked authentication.
4. **Studio** — Moonlight 6.1.0 is installed and the host is reachable, but the
   founder instance was actively used by another qualification client. Studio
   pairing/stream remains second and was not run concurrently.
5. **Signing** — Canvas apps are ad-hoc signed; macOS Gatekeeper distribution,
   Developer ID and notarization are separate release gates. Moonlight is
   Developer ID signed, not redistributed by Canvas.
6. **Code landing** — local branch `canvas-firetv-session-install`; push needs
   repository credentials.
