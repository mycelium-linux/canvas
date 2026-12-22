# Mu surface contract — `canvas.mu_surface@1`

Status: **live on the physical FireTV via the labelled direct WebView fallback
host (Wry unavailable on FireOS API 28 armv7); document/program fetched live
from `https://hysteresis.myc/mu-surface` over the verified overlay/anycast/mTLS
route, typed revisions pushed through the TV endpoint, and D-pad intents
authorized by the Rust ACL. No bundled Mu assets are packaged in the APK.**

## Ownership

- **Canvas host** owns the Wry/WebView surface lifecycle, focus/D-pad/kiosk,
  remote BACK, transport/credentials, ACL checks and placement. On desktop this
  is a Wry host (same surface contract); on FireOS it is Wry when the build/device
  supports it, otherwise a direct Android WebView host implementing the same
  contract in the shell language (the current APK is Java; the founder's Kotlin
  fallback requirement is a contract-parity requirement, not a second contract).
- **Mu page** owns HTML/Soil presentation only. It receives typed revisions over
  host IPC; it does not fetch records, Marbles, VFS or Loam APIs and receives no
  ambient filesystem/shell/network capability.
- **Data origin** is the live authorized `hysteresis.myc` Frontdoor/Hysteresis
  origin or Loam IPC/Records subscriptions, never a bundled snapshot and never
  JS-side API scraping with cookies. If disconnected, the host marks the last
  good frame stale explicitly; it never presents cached data as live.

## Host -> page envelope

`crates/canvas-workspace/src/mu_surface.rs` implements `canvas.mu_surface@1`
(`contract_version: 1`) with strict deserialization and bounds:

```json
{
  "schema": "canvas.mu_surface@1",
  "contract_version": 1,
  "delivery": "snapshot",
  "base_revision": null,
  "project_id": "mycelium",
  "page_id": "overview",
  "page_key": "fpl/mycelium/project/overview",
  "revision": 1797627300,
  "source": "hysteresis.myc",
  "freshness": {
    "state": "live",
    "observed_at": "2026-12-18T20:15:06Z",
    "read_at": "2026-12-18T20:15:10Z",
    "stale": false,
    "reason": null
  },
  "widgets": [
    {
      "id": "project-summary",
      "key": "fpl/mycelium/project/overview/project-summary",
      "contract": "soil.mu.status_list.v1",
      "spec": { "schema": "soil.mu.status_list.v1", "kind": "status_list", "nodes": [] }
    }
  ],
  "removed": []
}
```

- `delivery` is `snapshot` or `delta`; a delta must name `base_revision` equal
  to the current revision. A duplicate revision is idempotent; an older revision
  is ignored; a gap/transport drop forces a full snapshot resync. Applying a
  delta or snapshot updates the page/widget state atomically and deduplicates.
- `freshness.state` is `live`, `stale` or `unavailable`. `live` cannot carry
  `stale: true`; stale/unavailable must carry `stale: true` and a bounded reason.
  `transport_dropped()` retains last-good widgets and labels them stale.
- The host validates **bounds and provenance, not taxonomy**. It keeps no list
  of contracts it recognises. A contract names itself in `contract`, and a
  self-describing spec must agree with that name; the contract that defines a
  shape owns checking it. `canvas.widget.v2` remains a *delegation* to
  `canvas_widgets::WidgetSpec`, which carries its own kind list and its own rule
  that a kind from a newer Canvas degrades to a placeholder while a typo fails
  loudly. Page and widget keys preserve the web Mu identities
  (`hysteresis/page-key`, `hysteresis/surface-key`).
- Consequently an unheard-of contract — a Spore's own, say — is accepted rather
  than refused, and the renderer degrades it to a labelled empty state instead
  of failing the surface. A widget can therefore ship without a Canvas release.
  What this does **not** relax: a spec whose `schema` contradicts its `contract`
  is still refused, because that is how a widget silently renders as something
  else.
- Envelope/widget/revision/size bounds are enforced and do not depend on the
  contract — bounded identifiers, an object spec, `MAX_VALUE_BYTES`,
  `MAX_WIDGETS`. Transport encryption, TLS hostname validation and auth remain
  host responsibilities.

## Page -> host intents

`canvas.mu_surface.intent@1` (`contract_version: 1`) is the only page-originated
message. Every intent names the same project/page/page key and one typed action:

- `navigate` — target page id, validated as a bounded token;
- `focus` — target widget id, checked against widgets currently on the page;
- `action` — target action id, checked against the host's ACL/allowlist for the
  surface.

`params` is bounded (at most 16 string key/value entries, bounded values).
The host validates identity, action allowlist and ACL before performing any
effect; a rejected intent is logged and never executed.

`MuSurfaceState::apply` and `MuSurfaceState::authorize_intent` implement this
state machine with tests for snapshot/delta/dedupe/resync/stale-last-good and
intent bounds/ACL/page/widget checks (`cargo test -p canvas-workspace --lib
mu_surface`).

## Surface/engine status (2026-12-18)

- **Wry is the primary host decision**, but remains unavailable in the
  same-key FireTV APK. Code evidence: `wry 0.57.3` Android sources require the
  Kotlin `WryActivity`/`RustWebView`/`Ipc`/`RustWebViewClient`/
  `RustWebChromeClient` glue and AndroidX (`appcompat`, `webkit`, `activity`,
  `lifecycle`, `core`) plus `tao`/`ndk` looper/native-activity binding. The
  FireTV APK is a pure-Java `android.app.Activity` packaged with
  `javac`/`d8`/`aapt2` and has no Kotlin/AndroidX runtime; the Agora build host
  has no `kotlinc`/AndroidX jars and no cached `wry`/`tao` crates. Therefore Wry
  cannot be dropped into this armv7 API28 APK without a separate
  Kotlin/AndroidX host build; no Wry-on-FireOS run is claimed.
- **Direct WebView fallback is live on the physical FireTV API 28 armv7** in
  `MuSurfaceHost.java` + `OverlayTls.java`, explicitly labelled
  `Mu surface · direct WebView fallback (Wry unavailable FireOS API28 armv7)`.
  It implements the identical `canvas.mu_surface@1` bridge contract: the Java
  host fetches the live document and program from `https://hysteresis.myc/`
  (`/mu-surface`, `/mu-surface.js`) over the verified userspace overlay +
  static anycast DNS + mTLS device certificate; WebView has network loads
  blocked and no file/ambient capability; the page receives only typed
  host-pushed revisions and emits only typed intents through
  `CanvasMuBridge.postIntent`, which the Rust endpoint ACL validates. Snapshot
  and delta revisions apply in place without page reload or APK reinstall, and
  D-pad focus intents round-trip with an accepted receipt.
- **Blitz** verdict: existing `spikes/blitz-wasm` and `spikes/blitz-html` are
  desktop/wasm probes pinned to `blitz-html = 0.3.0-beta.2`; no Android/FireTV
  build, wgpu surface or Mu-subset parity exists. Bounded successor spike filed;
  it does not block the Wry/WebView slice.

## Placement matrix (design accepted, device proof pending)

| Plane | Proposed responsibility | Current proof / gap |
| --- | --- | --- |
| FireTV Loam (device-local) | Presentation/input/live-surface cache, WebView fallback host, D-pad/focus/kiosk lifecycle, presence/wake, local last-good stale labelling | **Proven presentation/input plane on TV** with the Java host + `canvas.mu_surface@1` live page + userspace overlay member. No Loam/Soil/Wasm time runtime or signed presentation spore installed on TV; no offline cache beyond in-memory last-good + stale label; no armv7 RAM/thermal budget measurement. |
| Nearest gateway (Studio/Agora/Pris chosen by overlay/anycast) | Records scan/aggregation, Marbles, directors/agents, heavy Mu data prep, VFS, Frontdoor/Hysteresis origin, inference; data gravity/trust stays there | **Running on gateway (Agora)**: `canvas-mobile-canary` on 127.0.0.1:8898 serves the live Mu document/program; Records/Marbles/director data prep stays off-TV; TV control endpoint accepts typed publishes. Existing single `hysteresis.myc` lease via anycast DNS + overlay; no new placement scheduler. |
| Placement policy | Affinity (device class/display/input), CPU/RAM/GPU/thermal, latency, data gravity, capability/trust, offline behavior, migration/failover; Pulse/Loam places and moves | **Design recorded; device placement evidence limited to TV presentation/input vs gateway prep.** No Loam manifest resource-budget/migration policy proof; full offline reconnect not claimed. |

No full placement-scheduler or offline proof is claimed until those policy gaps
are closed; the physical TV proof is the presentation/input surface plus
gateway data/data-in boundary.
