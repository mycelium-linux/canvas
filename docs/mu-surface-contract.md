# Mu surface contract — `canvas.mu_surface@1`

Status: **host-side contract implemented and tested; Wry/WebView host integration
and live FireTV transport are not yet proven.** This document records the clean
data-in contract and the placement/transport evidence so desktop and FireTV
hosts can share one surface definition.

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
- Payload contracts reuse existing code rather than a parallel schema:
  `soil.mu.status_list.v1`, `soil.mu.plot.v1` (`bars`/`line`/`scatter`/
  `function`), and `canvas.widget.v2` (validated by `canvas_widgets::WidgetSpec`).
  Unknown contracts fail validation. Page and widget keys preserve the web Mu
  identities (`hysteresis/page-key`, `hysteresis/surface-key`).
- Envelope/widget/revision/size bounds are enforced; transport encryption, TLS
  hostname validation and auth remain host responsibilities.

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

- **Wry is the primary host decision**, but is not yet wired into the FireTV APK.
  Code evidence: `wry 0.57.3` Android sources require the Kotlin
  `WryActivity`/`RustWebView`/`Ipc`/`RustWebViewClient`/`RustWebChromeClient`
  glue and AndroidX (`appcompat`, `webkit`, `activity`, `lifecycle`, `core`)
  plus `tao`/`ndk` looper/native-activity binding. The current FireTV APK is a
  pure-Java `android.app.Activity` packaged with `javac`/`d8`/`aapt2` and has
  no Kotlin/AndroidX runtime; the Agora build host has no `kotlinc` or AndroidX
  jars and no cached `wry`/`tao` crates. `loam-window`'s Wry host is desktop
  only. Therefore Wry cannot be dropped into this armv7 API28 APK without a
  separate Kotlin/AndroidX host build; no Wry-on-FireOS run is claimed.
- **Direct WebView fallback** is the allowed next host only after the same
  contract is implemented in the shell; it is not yet active on TV because the
  live overlay/DNS transport below is not available on the device.
- **Blitz** verdict: existing `spikes/blitz-wasm` and `spikes/blitz-html` are
  desktop/wasm probes pinned to `blitz-html = 0.3.0-beta.2`; no Android/FireTV
  build, wgpu surface or Mu-subset parity exists. Bounded successor spike filed;
  it does not block the Wry/WebView slice.

## Placement matrix (design accepted, device proof pending)

| Plane | Proposed responsibility | Current proof / gap |
| --- | --- | --- |
| FireTV Loam (device-local) | Mu/Hysteresis presentation spore (Soil), Wry/WebView surface host, D-pad/focus/kiosk lifecycle, presence/wake, local read-model/last-good cache, offline stale interaction, bounded armv7 RAM/thermal/storage budget | **Not run**: no Loam/Soil runtime or signed presentation spore installed on TV; no FireOS Wasmtime JIT/W^X vs AOT/Pulley measurement; no offline cache implementation. |
| Nearest gateway (Studio/Agora/Pris chosen by overlay/anycast) | Records scan/aggregation, Marbles, directors/agents, heavy Mu data prep, VFS, Frontdoor/Hysteresis origin, inference; data gravity/trust stays there | **Partial/gap**: Agora currently publishes one `hysteresis.myc` service lease (`agora-one`, loopback:8898 + tailnet:8444), not a multi-replica anycast pool; Mycelium resolver is localhost-only (`service_address: null`); Frontdoor route is local; no nearest-gateway selection or placement receipt for this spore. |
| Placement policy | Affinity (device class/display/input), CPU/RAM/GPU/thermal, latency, data gravity, capability/trust, offline behavior, migration/failover; Pulse/Loam places and moves | **Gap**: existing Loam manifest `Placement` is only `devices`/`requires`; Mycelium authority placement selectors exist but are not declared for this presentation spore; no resource-budget or migration policy proof. |

No placement or offline proof is claimed until those gaps are closed and a
placement receipt exists.
