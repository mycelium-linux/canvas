# Jarvis briefing on FireTV — physical TV receipt

Date: 2026-12-19 03:50 PT. Branch `feat/firetv-hysteresis-tv-1218`, PR #61 (not merged).
Code commit: `8941c79`. No Studio reboot. Same-key install; 19 workspaces preserved.

## Slice

First briefing: **executive update on the real Mycelium project** (388 Marbles issues: 338 open, 39 review, 8 blocked, 1 in_progress, 2 deferred; 9 Hysteresis pages / 36 surfaces) rendered as a live cutscene: animated diagram build-up (Studio → Agora One → Batty → Pris → Hysteresis → Marbles → FireTV → Canvas → Pris VFS), camera pans/zooms, link draw animations, node highlight/reveal, caption + detailed animated description synced to each narration beat.

- Timeline manifest: `scripts/build-firetv-briefing.py` → `manifest.json` (`canvas.briefing.timeline@1`, 6 beats, nodes/links/camera/reveal/focus/page_index/audio metadata). Served by canary at `https://hysteresis.myc/briefing/manifest`; cutscene page at `/briefing`; audio at `/briefing/audio/<sha>.mp3` from Agora `~/.local/share/canvas-briefing`.
- Pre-generated cached TTS: 6 narration segments generated through Bifrost `fpl/tts-jarvis` (Bifrost on Pris routing to VoxCPM2 Jarvis adapter on Mac via SSH tunnel), then compressed to MP3 and stored content-addressed by sha256 in the manifest and TV local cache (`files/briefing-cache/audio/<sha>.mp3`); preload verified all 6 `audio cache hit` with total preload 918 ms.
- Audio ducking: `BriefingPlayer` requests `AUDIOFOCUS_GAIN_TRANSIENT_MAY_DUCK`; logcat proves `MediaFocusControl requestAudioFocus ...` + `CanvasBriefing: audio focus request=TRANSIENT_MAY_DUCK result=1 duck=true`, and release `abandonAudioFocus` + `audio focus abandoned duck=false`.
- Timed Hysteresis cues: each beat cues a preloaded workspace page (`overview` → `resources` → `charts-line` → `tables` → `coverage`); measured cue-to-visible swaps 44–169 ms (warm page swaps), under the 300 ms target; cutscene overlay stays above page rebuilds.
- Preload / instant swap / no buffering: manifest + cutscene page + all 6 cached MP3 segments + warm next-page Mu/PDF pages preloaded before beat 0; local cache fallback when overlay fetch is slow (verified fallback caches).
- Interruptible pause/cancel: broadcast commands `play`, `pause`, `resume`, `cancel`; physical TV logcat verified `pause beat=0 position_ms=6825`, `resume beat=0 position_ms=6825`, `cancel ... elapsed_ms=15314` restore prior page/rotation.
- Audio playing proof: logcat `audio start beat=N sha=... duration_ms=... cached=true duck=true audio_session=...` and `audio complete beat=N` for all 6 beats; full briefing `done beats=6 cues=6 elapsed_ms=100094`.

## Physical TV verification (AFTTIFF43 192.168.2.97:5555, API 28)

- APK vc108 `0.1.108-polish`, sha256 `6070e7ffa10110c517ea839d2802a603d36a14a03032bab6989f6e630bb4d5d7`.
- Full briefing run: 6/6 beats played; 6/6 page cues; cached=true, duck=true for all beats; logcat `requestAudioFocus ... req=3`, `audio focus request=TRANSIENT_MAY_DUCK result=1 duck=true`, `abandonAudioFocus`, `audio focus abandoned duck=false`; final `restored page=0 rotation_paused=true`.
- Screenshots every beat/transition captured in `~/briefing-shots` (unique frames incl title, canonical model, fleet failover, Marbles flow, surfaces, receipts); contact sheet `briefing-contact.png`
  sha256 `aa5d2237b9d02bbfa3af20e2706f29d36eb61426946650e67ff3483c8b885d95`, BLAKE3 `blake3:b38c2bda8d922c184f90365c4b74cd67ff0475a9b046ce1ac22cb61ea4cadbaf`.
- Pause/resume/cancel logcat: `briefing-run/pause-resume-logcat.txt` sha256 `25618b5f5ed0d3afda555398806fc6f3590003bdd6daac75cb7fb24c08a2d608`; full run logcat `briefing-run/briefing-logcat.txt` sha256 `3955712177e0358ef99fe103705ace758a7ebdfb739e2849b00502620dcbb60b` (VFS CID `blake3:7aeea4616767b54a0fb9eafa0ed530c4a9acc6e080f8f4686c5e311e46a3e678`).
- Swap latency: cue beat page visible 44 ms, 49 ms, 59 ms, 167 ms, 169 ms; full run cue_ms 411–648 ms including audio prep; page-render warm swaps 44–169 ms.
- Canary release on Agora `0.1.0-wry-polish-20261219`, binary sha256 `c7b349019af79b0aa8327063d5966f4e992c3f2a88d291d18fb62ecd64e9e8a7`; `/briefing` sha256 `a095bb088c3e94dbb83ead8a67cb3f5922cbccaa17c4a0ec0ff02a3badfb9490`; `/briefing/manifest` sha256 `c75d7d4fb27cf7e6dfe2f835270dfd75ff4da725263edbb0ff2546db08a03d8a`; `/health` 200.
- No reboot; final TV workspaces 19 preserved, active mycelium 9 pages/36 surfaces, rotation resumed (`paused=false`).

## Artifacts / VFS

- Local: `~/briefing-shots/` (21 unique transition frames), `~/artifacts/firetv-polish-20261219/briefing/` (manifest + 6 MP3), `briefing-contact.png`, `~/briefing-receipt.md`.
- Pris VFS `fpl/artifacts/canvas/firetv-polish-20261219/`:
  - `briefing/manifest.json` and `briefing/audio/*.mp3` (6 cached segments),
  - `briefing-contact.png` sha256 `aa5d2237b9d02bbfa3af20e2706f29d36eb61426946650e67ff3483c8b885d95` / `blake3:b38c2bda8d922c184f90365c4b74cd67ff0475a9b046ce1ac22cb61ea4cadbaf`,
  - manifest `manifest-vfs-sha.txt` sha256 `a09260a05056ca14aa049da40147cc55b50bacf1148ab28951c9013fae21d249` / CID `blake3:a0528506221769d6b861410e2a0d2ebcfd88b22f463e1ccdec2c0cc653d3a4ff`.

## Tracker

`dock-si44` updated with briefing evidence; status stays review (PR #61 not merged).
