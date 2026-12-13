# Canvas game Play/Resume and FireTV stream receipt

Date: 2026-12-13 UTC. Scope: ship the canonical game shell's Play/Resume state,
install it on the FireTV, and qualify an actual FireTV-to-host stream with
audio. Cemu gameplay is now verified on the FireTV stream; input was a synthetic host pad, and the physical/remote limitation is recorded below.

## Shipped

- Source: `TvActivity` tracks per-game last-played in `SharedPreferences` and
  shows `Play`/`Resume` in the arcade footer on focus; a launch marks the game.
- APK: `0.1.70-playresume` (versionCode 71), package `dev.fpl.canvas.tv`.
  Built Java-only from `0863698` + the Play/Resume patch, reusing the installed
  0.1.69 native libraries. New local development signing key; old app data was
  backed up and restored. Not a production-signed artifact.
- Canonical workspace: one `Games` surface, one `Space Game` card (`Play · MIT ·
  gamepad`), imported through the app's revision-bound control endpoint. The
  menu label is `Library`; the raw emulator/utility apps are not in the content
  card.
- Screenshots:
  - `docs/screenshots/firetv-games-play-20261212.png` — FireTV Games/Space Game.
  - `docs/screenshots/firetv-cemu-stream-20261212.png` — Cemu title over the
    live FireTV stream.
  - `docs/screenshots/host97-cemu-title-20261212.png` — host source frame.

## Verified

- FireTV Moonlight paired to the arcade instance with one PIN (`firetv`).
- Live stream: `h264_nvenc`, 7,308,000 bps, 1 client; FireTV focus
  `com.limelight/com.limelight.Game`.
- Audio from `sink-sunshine-stereo.monitor`: mean `-14.6 dB`, max `-1.5 dB`,
  non-silent.
- Host Cemu title rendered on the arcade display (`:97`, llvmpipe) and was
  visible in the FireTV stream.

## Gameplay milestone

- Persisted `canvas-arcade.xml` and copied it to `controller0.xml`; Cemu loads it on startup.
- A clean shader cache was generated after preserving the corrupted user cache to
  `~/.cache/Cemu.bak-20261212`; saves were not modified.
- Canvas Play -> Moonlight -> Cemu Space Game launched with `-g space.elf`.
- The synthetic scoped pad pressed A/Try Again: the score changed 20 -> 10 and
  the in-game starfield was captured on the FireTV.
- Gameplay screenshot: `docs/screenshots/firetv-cemu-gameplay-20261212.png`.
- Audio: 7.17 s, mean -17.3 dB, max -6.0 dB.

## Exact blockers

1. **Direct Play-to-game intent.** Moonlight's `Game` activity is not exported;
   Canvas can only start `PcView`. The installed 0.1.69 baseline path opens the
   host app list, not the game directly. A typed direct-launch path needs a
   Moonlight-supported exported intent or a host-side app-launch bridge.
2. **Cemu controller profile was not persisted.** Cemu 2.6 mapped the transient
   X360 pad only after Input Settings → Add (SDLController). The mapping lived in
   memory and was lost when the process exited; no gameplay frame is claimed.
   Next step: create/save a controller profile before launching the title, then
   replay the pad A press.
3. **FireTV remote input not forwarded** to Cemu through Moonlight's default
   path (same limitation recorded in the prior RetroArch qualification).
4. **Sunshine app-launch path** did not start the Cemu app from Moonlight's
   context menu (no `Executing [Cemu Space Game]`), so the stream receipt used
   the host Desktop surface with Cemu already running.
5. **Typed-resolve APK build blocked**: the current Rust tree fails against the
   local `gfx` checkout (`fpl_gfx::voice_popup` missing), so the installed APK
   uses the old JNI. The typed Play/Resume source is committed separately.
6. **Shared content contract not yet the live UI source**: the WIT/Records/VFS
   catalog and backend-only tracker adapters are implemented in the Soil
   proposal branch, but the FireTV shell still reads its arcade workspace.

No Neo access. Founder Sunshine PID 5053 was never signalled; Cemu saves were
not modified.
