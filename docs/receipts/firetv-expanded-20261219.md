# FireTV expanded acceptance receipt — physical TV + Loam spore placement

**Marker: `BRIEFING-CUTSCENE-0441`** (acknowledged; added to the current slice without restart, duplicate dispatch, or reboot).

Date: 2026-12-19 05:20 PT. Branch `feat/firetv-hysteresis-tv-1218`, PR #61
(`https://github.com/mycelium-linux/canvas/pull/61`). Code commit **`9386111`**
(`canvas: expand FireTV spore placement, cutscene, audio and VFS tiles`) pushed to PR #61.
No Studio/FireTV reboot. Same-key in-place install; 19 workspaces preserved (including rollback
`hysteresis-tv-fpl-verk-social-1`). Studio disk left with >4.6 GiB free; canary build ran on Agora.

## 1. Visual fixes verified on physical TV (not just local edits)

- **KPI labels unclipped** (`overview-kpis` scoring strip + `kpi-board`): corrected metric-board
  CSS (card padding/flex/line-height) so labels are fully visible at TV distance. See
  `final-pages/page-0.png`, `page-5.png`, `final-pages-contact-expanded.png`.
- **Canonical project half-empty fixed**: `project-summary` now fills the hero with 10 real
  canonical-project rows (tracker counts, work state, Records/VFS inventory, repositories, Loam
  images, Hysteresis views, kiosk cadence, fleet placement). `final-pages/page-0.png`.
- **Controls half-empty fixed**: coverage page uses shared `binary-kpi-side`; Controls sits in the
  full-height narrow column with compact operator controls, and Supported/Unavailable/Data-policy
  fit their slots without clipping. `final-pages/page-6.png`.
- **VFS images/files tiles**: resources page ships real `vfs-images` (59 PNGs / 36.5 MB) and
  `vfs-files` (224 files / 59.9 MB) read from the Pris VFS index; labels/details wrap, no clipped
  fragments. `final-pages/page-1.png`.
- **Fleet telemetry Unavailable removed**: `fleet-status` now shows real host probes (Agora One,
  Pris, Batty timeout, 546 Theseus agents, 2/3 live coverage), `data.state=ready`, no
  `Fleet telemetry: Unavailable` row. `final-pages/page-4.png`.
- **Full rotation audit**: 22 unique rotation/transition frames captured by a 1 s dedupe loop over
  a full 9-page cycle (`tv-transitions/`, `rotation-contact-expanded.png`), plus all 9 final page
  screenshots (`final-pages/page-0..8.png`, `final-pages-contact-expanded.png`). All screens are
  clean, background visible, no fixtures, no metadata/STALE chrome.
- **Scoring tiles**: Project KPIs and KPI-board render real Marbles counts (388/338/39/8; 64/87/2/10%)
  with unclipped labels (`page-0.png`, `page-5.png`).

## 2. Multi-project jumping, layout, and swap evidence

- Project menu opens with full catalog/group view (`Menu` → `OK`; screenshot inspected); the
  authorized control path was exercised in both directions:
  `workspace switch hysteresis-tv-fpl-verk-social-1` → inspect `project_id=hysteresis-tv-fpl-verk-social-1`
  (19 catalog projects still present) → `workspace switch mycelium` → inspect `project_id=mycelium`,
  9 pages / 36 surfaces. See `inspect-after-push.json`, `inspect-final.json` and the TV control
  receipts in `stack-results/`.
- Warm preloaded page swaps measured `13–42 ms` (`warm Mu swap`, `page visible … preloaded=true ms=21/30/42`)
  in `warm-page-swaps.logcat`; final state is Mycelium page 0, rotation running.

## 3. Hysteresis installable spore + placement + healthy anycast + last-good cache

- **Installable spore**: `dev.fpl.hysteresis` 0.1.0 (`spores/hysteresis/`,
  `scripts/build-firetv-spore.py`), package `hysteresis-spore.spore` (1,908,736 bytes,
  sha256 `8e40c34e36511465069af05e5d4105cd8206f880eeee3e0fffc5ca1b5d6fd51a`,
  BLAKE3 `blake3:1d467c6b2c00ebf66e5672a8f15753b554291bd759a029fbac48c6468a2454ed`).
  It carries the Mu widget/surface programs, cutscene page, briefing manifest + 6 MP3 CAS assets
  and `/health`, and declares `[surfaces] web` + `[anycast] hysteresis/hysteresis`.
- **Placement across Loam instances**: installed with `loam install` on **agora-one**,
  **pris**, and **batty** (`application/hysteresis` leases from all three nodes; local `/health`
  returned `{"ok":true,"spore":"dev.fpl.hysteresis","health":"ready"}` on each). Proof in
  `placement-proof.txt`; stale legacy canary leases were withdrawn/left to expire on agora/batty
  so each node has one owner lease.
- **Anycast DNS healthy origin**: TV overlay probe resolved `hysteresis.myc` to
  `fd7a:115c:a1f0:0:5aab:28ee:ebe3:a67f` (agora gateway), `https=200` with
  `body={"ok":true,"spore":"dev.fpl.hysteresis","health":"ready"}` (`placement-proof.txt`).
  While all origins were stopped the same probe logged `404 No app is registered at this name`;
  after restart it recovered to `200` with the spore health body.
- **Cache last-good, not Unavailable (real withdrawal test)**: with canary + all three Loam
  servers stopped for 10 s, TV logcat shows `live widget refresh failed` followed by
  `live refresh failed; retaining cached tile` (`cache-proof-logcat.txt`), and the screen still
  rendered all last-good tiles (`tv-cache-offline.png`), not `Unavailable`. Services were restored
  and health re-probed 200. No DNS-only proof claimed.

## 4. Briefing cutscene, pre-generated voice, gain/ducking and loudness proof

- **Cutscene/manim-ngx feel**: `briefing_page.html`/Android fallback now has a curved animated
  constellation graph with moving link pulses, per-beat reveal/focus/dim state, staggered node
  cards, beat rail, real-data stat cards (388 issues / 338 open / 9 pages / 36 surfaces), evidence
  chips per beat, camera drift/zoom, title-card/hud transitions, and deterministic progress rail.
- **Pre-generated cached TTS + timed cues**: all 6 narration segments are pre-generated via
  Bifrost `fpl/tts-jarvis` and cached by sha256 locally on TV; full physical run:
  `preload complete beats=6 audio_segments=6`, all 6 `audio start … cached=true`, all 6
  `audio complete`, `done beats=6 cues=6 elapsed_ms=162496`, restored `page=0 rotation_paused=true`.
  Cue logs: title 471 ms, core 447 ms, fleet 538 ms, issues 865 ms, surfaces 917 ms, receipt 619 ms
  (measured under concurrent 1 s screenshot capture; warm page swaps separately 13–42 ms).
- **Audio route / gain proof**: physical FireOS has no Isochrone sink, so the Android platform
  speech/media sink is used with the same source-local gain/duck contract (stated in logs).
  Logcat proves `requestAudioFocus … TRANSIENT_MAY_DUCK result=1 duck=true`, explicit
  `gain=1.0`, `duck_gain=0.25`, `ducked=false`, and `abandonAudioFocus` on finish. TV media
  stream volume was raised from 10/100 to 60/100 for audible verification (no master-volume
  mutation); a capture after raising it logs `stream_volume=60/100` with `gain=1.0`.
- **Loudness actual-output proof** (`briefing-audio-proof.json`, sha256
  `f4245c63172568a1379359e0f1afc378f3952595df6d43cbbf32290a1e6cd460`,
  BLAKE3 `blake3:1555a8d1c4c45ada7858087a35a0710e5af8f6cbf679e8885f103225cfca21ad`):
  - `fpl/tts-jarvis` source segments were quiet at `-23.9…-28.7 LUFS`; two-pass ITU-R BS.1770
    `loudnorm` → MP3 normalized them to `-16.8…-17.8 LUFS` with true peak `-1.8…-1.9 dBFS`
    (`+6.4…+11.1 dB` applied).
  - **Alternate model comparison, same path**: `fpl/tts-fast` (macOS `say`, Samantha) run
    through the same Bifrost `/v1/audio/speech` → loudnorm → MP3 → sha256 CAS path normalized
    to `-16.3…-16.6 LUFS`, true peak `-1.9…-2.7 dBFS` (`-0.7…+0.3 dB` gain); alt manifest/audio
    in `briefing-alt/`. Decision: retain `fpl/tts-jarvis` for the British baritone clone/voice
    consistency; loudness route is verified independent of model (route out before refining model).
- Full run log: `briefing-run-logcat.txt`; excerpt `briefing-audio-log-excerpt.txt`; 29 unique
  cutscene/transition frames in `briefing-transitions/`, contact sheet
  `briefing-contact-expanded.png` (sha256 `b13bb7db4209c47dc7e3b03f1c330ba1d845e9e51ac4f346d3a90a57cfee2f0c`,
  BLAKE3 `blake3:9b686742992562d2d2cb4704bc0c750b8b68bb455995972ddca190dde17e3373`).

## 5. Physical device / APK / source state

- Physical TV `192.168.2.97:5555` `AFTTIFF43` (`brandenburg`), FireOS API 28, `armeabi-v7a`.
- APK in-place same signer: **vc109 `0.1.109-expanded`**, sha256
  `b58f716021d634c19e02db2c701fb59cfb5f0e5614c67dd31d7abca88cbaa08f`; cert SHA-256
  `5f082516de99d625914cba6c96688d567a65b6efd421ec2e7464a6b7176f898b`; 19 workspaces preserved.
- Canary on Agora release `0.1.0-hysteresis-expanded-20261219` binary sha256
  `9f28f3dd692635a22d72e50805303f0727e0ac3cb315bca9ebb8f712a567a21c`; serves new Mu template
  `6b8006796edace59af219e98eb6a612581df5cc764e1a53ae9860d24a38f3efb`, page/briefing assets and
  `/briefing-manifest` (`a8071ded1ed1f2f1fc4d2bf5cb594a4c82d24b657951214f0ec3fb41311621b0`).
- Final TV inspect (`inspect-final.json`, sha256
  `3ced5ea1ffe98b938455f0ef3b1de2a6f4e044d27b71fd1dc99bbcd7d8aa2130`,
  BLAKE3 `blake3:f3685983601709b9a9bb8694d27f1b680cd127d7ebd5e77ba0e97ac0e2f29681`):
  19 workspaces, mycelium 9 pages / 36 surfaces, revision 21627.
- Key final-page sha256 (all published in `manifest-vfs-sha.txt`):
  page-0 `d3aaba2d…`, page-1 `8f73b0f6…`, page-2 `b62a8b2b…`, page-3 `880d6b82…`,
  page-4 `fae1a22b…`, page-5 `7515eaae…`, page-6 `0876ea2c…`, page-7 `8e47284d…`,
  page-8 `5e4a635a…`; final-pages contact sha256
  `104a068bbb2edb686c04266999c6d77eef65f48bb1239c79f0c52515035fccef`
  (`blake3:67206fa60e814df20847e6b122166740f4780d525016830ce0dbe19948b51a7d`);
  rotation contact sha256 `dc1783a33be87b9944ef56d1d1149dc41d2686182f0a5dbf4071167328b9d258`
  (`blake3:3d0808396ae2fe1b175861a8e524014c28e4d43720e87bb8bf70392993e988e3`).

## 6. Pris VFS publication

Published under `fpl/artifacts/canvas/firetv-expanded-20261219/` on Pris VFS:
91 files in `manifest-vfs-sha.txt` (sha256 **`05b4274a82f1aa79e2ff8497a2dd617b6c45c8e2bcab685531dac8dd10a1d8fe`**,
manifest size 21,407 bytes; BLAKE3 CID **`blake3:71ba5bbb4a9b02ecedd5c85144958f9b8133572264dd4983929d9b70a9a23d89`**).
All transition screenshots, final pages, contact sheets, briefing manifests/audio (primary + alt),
receipt proofs, inspect JSON, spore package and logs are in the manifest with per-file sha256 +
BLAKE3 CIDs. Receipt itself copied to `~/expanded-receipt.md` and repo
`docs/receipts/firetv-expanded-20261219.md`.

## 7. Tracker

`dock-si44` updated via `mb update --append-notes` with this receipt, commit `9386111`, VFS manifest
CID/sha256, and BRIEFING-CUTSCENE-0441 marker; status remains **review** (PR #61 not merged).
