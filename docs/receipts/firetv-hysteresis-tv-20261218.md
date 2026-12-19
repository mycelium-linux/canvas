# FireTV canonical Hysteresis/Mu projection transport — 2026-12-18

Status: **P0 host adapter + CLI transport tested; signed multi-ABI candidate
built and captured on an isolated headless Android emulator. No founder TV
install, launch, input, workspace switch or focus change was performed.**

## Source

Branch `feat/firetv-hysteresis-tv-1218` on canonical `master`
(`8979199`):

- `1d90ce1` canonical `fpl.hysteresis.workspace@1` / Mu bundle projector +
  `canvas-tvctl hysteresis PATH` revision-bound `workspace_import`; repair
  standalone `canvas-android` `fpl-gfx` pin to canonical `0d7c35b`.
- `9d9efd1` gate optional gfx `voice_popup` to match pinned gfx revision;
  document transport/runbook.
- `7560624` add typed `Provenance::Snapshot` so completed owner observations
  keep their state instead of degrading to `no_data` without transient frames.
- `94fabda` omit JSON-null status detail on the TV shell.

## Candidate

- `dev.fpl.canvas.tv` `0.1.74-hysttv`, versionCode `75`, minSdk 24,
  targetSdk 28, multi-ABI `armeabi-v7a` + `x86_64`.
- APK SHA-256 `f94e4d46a4f85b55c88dbb57f10407e96adbd25dc0267602ee97f52f50a38af4`.
- Signer CN `Canvas Hysteresis TV Candidate 1218`, SHA-256
  `0f8c66dedda30e65f43f80f282ca0e2bf48c42839a78f9f61612864d5684fab8`
  (fresh dev candidate key; not upgrade-compatible with installed
  `0.1.71-layout` / `Canvas Play Resume Debug` key).

## Emulator proof

Headless Agora Android API 28 x86_64 1920x1080 emulator, fresh app data,
canonical `config/deploy/firetv/workspaces.json`, then existing live
Hysteresis/Mu bundle cached from `hysteresis.myc` (schema
`fpl.hysteresis.workspace@1`, revision `1797551122`) imported through
`canvas-tvctl emulator-5554`; projected widgets `tree`, `child`, `activity`,
`agents` all `state=ready, provenance=snapshot`; page switch to activity
accepted. Screenshots show honest `Stale` status because cached live bundle
was read 00:15:06Z and captured 04:58Z; no timestamp was fabricated.

Tests: `cargo test -p canvas-widgets -p canvas-workspace --lib` → 55 + 103
passed, 1 pre-existing ignored; `canvas-tvctl` check/build pass. Pre-existing
clippy debt in `canvas-core`/`canvas-workspace` remains unrelated.

## VFS receipts

Published under `vfs://fpl/artifacts/canvas/firetv-hysteresis-tv-1218/`
(`fungos-vfs --root /Users/ajmwagar/.local/share/fungos/vfs ls ...`):

- `REPORT.md` `blake3:cf8371b9dcee446cf1a4bcfa81b37fb2b725b7c193949814cb772e36abd17245`
- `canvas-tv-0.1.74-hysttv.apk` `blake3:3b8f0c3d194b616f0d4af1091a3da5aeb23e392b907a52a0f91817b3ef864244`
- `emulator-project-overview.png` `blake3:7853011e6217b1d14f6d2aa7f9b3764cce2a3c2bec1aa99bba41ee7a7a023276`
- `emulator-project-activity.png` `blake3:d33c1226b6876fd96657f5aa0bb2834c547692645e99d50df233e5a4a1796f83`
- `canonical-hysteresis-projection-live.json` `blake3:ec893a1eb8ebc11c68f40febf0777ed40cf32e4ee7155538a676bea4a8e1cf2a`
- `emulator-inspect-after.json` `blake3:2e9555b4e1dd933528e827fdd443960ef71db90e7aace0b1cb19280bb4f9e29b`
- `tests.txt` `blake3:d1d708c900884138f67f4174539a4a12035567e6eced084fd0aef5a8ea601403`
- `MANIFEST.sha256` `blake3:5941020ac148500ab763b2fb02ff8edfe87028131bf6a249efbd543fd347e538`

Remaining choices: no TV install was done; same-key upgrade requires
recovering the original `Canvas Play Resume Debug` keystore or an approved
data-preserving reinstall decision. Continuous refresh stays with Loam/Soil
scheduling; P1 embedded Moonlight licensing/decoder, multistore library cards
(Loam `arcade-library` `3316a25`), controller forwarding/font/focus work are
separate existing lanes and were not duplicated.
