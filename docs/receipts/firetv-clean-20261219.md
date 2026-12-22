# FireTV clean tiles + fresh data — physical TV receipt (receipt4)

Date: 2026-12-18 21:15 PT. Branch `feat/firetv-hysteresis-tv-1218`, PR #61.
Code commit: `c79b9c0` (`canvas: remove FireTV stale/metadata chrome and refresh live tiles`).
No Studio reboot. Same-key in-place install; 19 workspaces preserved.

## 1. What changed
- **Tile chrome removed (title + real data only).** `crates/canvas-web/mobile/mu_widget_page.html`/`.js`
  no longer render the freshness pill, revision/delivery text, contract/source/observed meta line,
  or per-tile subtitle/footer. Unsupported/broken tiles render only a minimal `Unavailable` body.
- **Page/tile footer removed.** `MuWidgetHost.java` dropped the bottom two-line fallback/freshness
  badge (`rev`, `STALE`, Wry fallback text, intent receipt text). Cache renders the last-good payload
  immediately without mutating freshness to stale; if no cached or live content exists, a centered
  minimal `Unavailable` label is shown and retried after 1s. Intent receipts are logged, not drawn.
- **Freshness by design, not labels.** Shared HTML/program cache TTL lowered to `1500ms`; each tile
  revalidates in the background every `2000ms` (paused/resumed with the host), template and program
  still fetch in parallel, cached document paints instantly, and pushed Mu revisions apply in place
  via the 250ms projection loop. `firetv-compositor-stack.py` now generates `live` envelopes with
  current read times instead of stale labels; gallery refresh metadata is 3s.
- **Gallery content cleaned.** `config/deploy/firetv/mu-gallery.json` titles/details/bodies have no
  snapshot/observed/source/rev/stale/fallback metadata; `gallery-scatter` is now real daily
  created-vs-closed pairs, `gallery-function` is a minimal unavailable state, and the network map
  data state is ready. Regression guard asserts clean tile titles.
- **Tests.** Agora `cargo test -p canvas-workspace --lib --offline`: **98 passed, 0 failed, 1 ignored**
  (`tests-canvas-workspace.log`). Java compiled with JDK17 and packaged as vc99; no Android Rust lib
  change was needed (reused already-installed vc98 libs with unchanged sha256).

## 2. Physical device / same-key install
- Target `192.168.2.97:5555` `AFTTIFF43` (`brandenburg`), FireOS API 28, `armeabi-v7a`.
- Installed in place with `adb install -r`: `dev.fpl.canvas.tv` **vc99** `0.1.99-clean`;
  APK sha256 `d8e3f1153d45bbd1ef380c129d195fa9e7a66014d34bcc26da69ada410e3a354`;
  signer `CN=Android Debug` SHA-256
  `5f082516de99d625914cba6c96688d567a65b6efd421ec2e7464a6b7176f898b`.
- Workspaces preserved: catalog **19 projects** before/after, including rollback workspace
  `hysteresis-tv-fpl-verk-social-1`. Active canonical workspace `mycelium` has **9 pages / 36
  surfaces** (7 gallery views + preserved + native). No games/Moonlight launched.
- Canary release on Agora: `0.1.0-wry-clean-20261219`, binary sha256
  `7d0ef81063524967ac9741f584d9e4b8714e32dc8b446dfe1156cddacc044273`; `/mu-widget` sha256
  `35b26d44710e6da62512ba52151d917350a564c00d94ff33e890cc2df845474c`, `/mu-widget.js` sha256
  `54a1c00077d23a8d4a6b9f806129914913200fd124f1d9661ab85db8bb792798`; `/health` 200. Only the
  canary service process was restarted (old pid 1128904 -> new pid 1462541); no Studio reboot.

## 3. Physical TV verification
- **No STALE/metadata in any frame.** 25 unique transition frames captured by the running
  `~/tv-shot-loop.sh` (`~/tv-shots/shot-210953…` through `shot-211232…`) during full 9-page
  rotation after the clean import; composed into `rotation-contact-clean.png`. All frames show
  title + real data only; no STALE pill, revision, snapshot/source/observed line, or bottom footer.
  Minimal `Unavailable` appears only on the genuinely source-less fleet-telemetry row and the
  unavailable function plot. Config/template/program/inspect string audits return zero visible
  `STALE`/`snapshot`/`observed`/`source`/`rev`/`fixture` hits.
- **No fixtures.** TV `inspect` JSON has zero `fixture`/`FIXTURE` occurrences; visible gallery data
  is real canonical-project data or minimal unavailable.
- **Data updating (revision push in place).** Paused on `tables`, captured `tables-before-r72.png`,
  then pushed deltas r72, r73, r74, r75 updating `recent-events` with real current host-time events.
  Each revision changed the visible tile in place without reload; r75 delivered in logcat as
  `delivered delta revision=75 widget=recent-events kind=event_log page=tables ... owned_revision=true`.
  Contact sheet `live-updates-contact.png` shows before/r72/r74/r75 changes; final TV page revisions
  include `tables: 75`, others 71 (see `logs/live-update-logcat.txt`).
- **Rotation advancing.** Resumed rotation at mark `210952`, then advanced through all 9 pages
  (0→1→2→3…) and back; `inspect-after-rotation.json` shows `active_page` 2, `kiosk_rotation.paused=false`;
  contact sheet frames cover overview, resources, charts-line, charts-bars, tables, timeline-map,
  coverage, preserved, native and transitions.
- **Refresh timings (22 cached page-tile loads from `logs/rotation-logcat.txt`).**
  - cache document load: min **132ms**, median **156ms**, max **322ms**
  - snapshot delivery: min **394ms**, median **462.5ms**, max **591ms**
  - page finished: min **385ms**, median **457ms**, max **588ms**
  - HTML/program parallel fetch over TV overlay path: 6 refreshes, min 8660ms / median 8687.5ms /
    max 8885ms (cache paints instantly and pushed data revisions apply without waiting for this).
- **Transient note.** Two transition frames in the contact sheet include the pre-existing WebGPU
  background warm-warning overlay during crossfade; tile content itself is clean (no stale/metadata
  text, no fixture data). Not introduced by this slice and not part of the requested tile cleanup.

## 4. Artifacts published to Pris VFS
Namespace `fpl/artifacts/canvas/firetv-clean-20261219/` on `pris`
(`/home/ajmwagar/.local/share/fungos/vfs`). Full 60-file manifest at `manifest-vfs-sha.txt`
(sha256 + BLAKE3 CID per file). Key artifacts:

| VFS path | bytes | sha256 | BLAKE3 CID |
| --- | ---: | --- | --- |
| `rotation-contact-clean.png` | 1854327 | `31a1043f34174b50d00f2857c132c091b4e58072b39f89d0a35a14044bca11ce` | `blake3:e84c36cca21eda3a4fb4e43fe0c4135d726cfb355dba74d98bb340824eb6333d` |
| `live-updates-contact.png` | 735605 | `cb8b150effb68c514c99b5ecd503fda244e36336d690bf20a7bf4cdecffb38d0` | `blake3:3ba5d670c78344dbeaa0a3d6e2ab97c990cbdd42eb71cf977dd9ad7a5f42bf97` |
| `live-updates/tables-before-r72.png` | 494661 | `631d23998b7d16ce48251c2f29137c1184fd07bd1ef6db59c17f751d7a99741f` | `blake3:cbb174a1b9af3030d4b518639c28886cbca4c473730d4120416093d85c1582f2` |
| `live-updates/tables-after-r75.png` | 463834 | `44597464e44af6fe67e6517c44cfdd765b7e9a7f810befcb957891b67ca774e9` | `blake3:8b1883bbe4627a1ac907558d01444eae402f9f98c391941275541e1b24aefa7b` |
| `install-and-release.txt` | 1887 | `74dd4032a67303a71c864201171d9897e777795abdc1a24643f65103bd8387b1` | `blake3:ddb490d20035bbbcb77ad185e71d76a215ef519ee0aa6505e682588d31290de6` |
| `refresh-timings.txt` | 294 | `fa4b200d2131467886d589de4498a62f230292de7c46ff0d5c497974bcf92aab` | `blake3:39c567446981968c43369bf6dcc1de03b6320878aed1fd92daf2eb189572ee76` |
| `tests-canvas-workspace.log` | 9545 | `ca9e5bd2226b2682bdca1178c0e8519d3b74ca27afaf9e24e433e9166331053a` | `blake3:8b294ca0ac475846ba5098ddddb2b90d73db33eaa20015ecf020b4ed786ecd16` |
| `inspect-final.json` | 116777 | `1b12dd2fb8d3223301e88437ba951af271219720167c5a84b9e20235d8ff113d` | `blake3:6eaf59cedee2cb51d29b689bbb787db873768a5f2200cc44441fb2c5d545239d` |
| `logs/live-update-logcat.txt` | 9742 | `94da9290b847a4b1ae4a55184552be4aed8909e98a9132b9b02abd1b67124d9c` | `blake3:768a100b86b410bc3a5e4c1fae724d8fa62d966dd3c1343e7a532100d8c588d6` |
| `logs/rotation-logcat.txt` | 322195 | `48dbe5d0b3885bf462dc45168addb42d439056b4ccccf8d450a11e2657c61abd` | `blake3:e3d7756b5171e90ac0122f6ee99e75e3ab3a37b2a8aaff9302b70acdc555bfd2` |
| `canary-clean.log` | 120 | `46237cb9a21bc28183b0015d2a0d61cf65d322fd0ab1d58fc0bc5dc003f6156c` | `blake3:e881b07439d6f72ba4908ad57ec49da376c7d04cdf9b0200c7d24ae8a186c976` |

All 25 transition screenshots are published under `tv-shots/` in the same namespace and listed in
`manifest-vfs-sha.txt`; stack/delta/push JSON and full logs are published alongside.

## 5. Tracker
- `dock-si44` updated with this receipt (status review; PR #61 branch pushed; not merged).
