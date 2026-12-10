# Shared presence and annotation contract (Canvas side)

Status: interface coordinated with the native site-editor lane
(`pi:agora-one:e64c1a2a`, epic `mcp-68c7ac5070365745`) on 2026-12-10. The
site-editor lane reports the resource-scoped Theseus runtime and the shared
`soil:annotations` persistence seam are **not deployed**. Canvas therefore
implements the pure routing/dashboard projection and this contract only; it does
not create a second annotation database or a competing WIT.

Epic: `mcp-fd292b18b9567f1a` (Margin / universal feedback).
Source docs: `vfs://fpl/presence-agent-hierarchy.md`,
`vfs://fpl/margin-sidebar-design.md`, `vfs://fpl/margin-universal-feedback-spec.md`.

Attention scopes and progressive disclosure are specified in
`vfs://fpl/presence-attention-design.md` (also `docs/presence-attention-design.md`).

## Canonical resource identity — `fpl.resource-ref@1`

```json
{
  "schema": "fpl.resource-ref@1",
  "desktop_id": "fpl",
  "project_id": "engineering-intelligence",
  "resource_kind": "site",
  "resource_id": "fab-site:player-aerospace",
  "revision": 12,
  "content_id": "blake3:..."
}
```

- `resource_id` is opaque, never a URL or host path.
- `revision` is the mutable CAS revision.
- `content_id` is the optional immutable VFS content identity for a saved
  revision.
- Canonical scope key: `desktop_id/project_id/resource_kind/resource_id`.

Canvas's `canvas_core::hysteresis::Scope` carries these fields and validates
them. `Dashboard` and the agent registry are scoped by the same key.

## Scoped agent selection — `fpl.agent-selection@1`

```json
{
  "schema": "fpl.agent-selection@1",
  "scope": {
    "schema": "fpl.resource-ref@1",
    "desktop_id": "fpl",
    "project_id": "engineering-intelligence",
    "resource_kind": "site",
    "resource_id": "fab-site:player-aerospace",
    "revision": 12,
    "content_id": "blake3:..."
  },
  "agent_id": "theseus:resource-worker:abc123",
  "trigger": "presence",
  "channel": "chat",
  "summon_id": null,
  "mention": null,
  "pin": null
}
```

`trigger` is `presence | summon | mention | pin`. Canvas owns the decision and
emits the selection; the Margin/Agent shell consumes `agent_id` and does not
reroute chat or voice.

Precedence in `canvas_core::hysteresis::route`:

1. explicit `summon` / `mention`;
2. `pin` (fails closed rather than falling back if the pinned agent is
   unavailable or out of scope);
3. verified, fresh presence default;
4. otherwise refuse with a typed reason.

Chat and voice are channels to the same agent identity. An agent must expose the
requested channel capability.

## Margin / Agent / Share tab intent — `fpl.margin.tab-intent@1`

```json
{
  "schema": "fpl.margin.tab-intent@1",
  "tab": "agent",
  "scope": { "schema": "fpl.resource-ref@1", "desktop_id": "fpl", "project_id": "engineering-intelligence", "resource_kind": "site", "resource_id": "fab-site:player-aerospace", "revision": 12, "content_id": "blake3:..." },
  "mode": "review",
  "selected": { "kind": "node", "id": "hero-heading", "revision": 12, "content_id": "blake3:..." },
  "agent": { "schema": "fpl.agent-selection@1", "agent_id": "theseus:resource-worker:abc123", "trigger": "presence", "channel": "chat", "summon_id": null, "mention": null, "pin": null },
  "share": null,
  "publish": "explicit-only"
}
```

`tab`: `margin | agent | share`.
`mode`: `view | review | edit`.
No tab intent implies publish authority. Review, edit and publish remain
separate authorities.

## Annotation substrate — proposed `soil:annotations@0.1.0`

The site-editor lane proposed this single shared WIT; Canvas will consume it and
will not add a second annotation schema:

```wit
package soil:annotations@0.1.0;

interface annotations {
  record resource-ref {
    desktop-id: string,
    project-id: string,
    resource-kind: string,
    resource-id: string,
    revision: u64,
    content-id: option<string>
  }
  // create/get/list/reply/assign/share/revoke/reanchor/
  // propose-resolution/accept/reopen/subscribe
}
```

Records remains authoritative for thread, ACL and assignment state. VFS owns
immutable resource content/evidence. Unibus owns notifications/outbox. No
separate annotation database is created by Canvas.

### Required payload fields

- Stable annotation ID; author principal; Desktop/Project/resource scope.
- Immutable resource revision/content id; typed selector and quoted context.
- Evidence, thread/replies, severity, owner, assignee, status, task references.
- Provenance and adapter kind; confidence and orphan state for reanchoring.
- Idempotency key and revision CAS for every mutation.
- ACL inherited from the resource; explicit revocable shares; no privilege
  escalation.

### Records keys (proposal for the runtime lane)

The site-editor lane's current contract uses the shared key prefix
`annotations/<desktop>/<project>/<kind>/<resource_id>/...`:

- `annotations/<scope>/thread/<annotation_id>` — authoritative thread/status.
- `annotations/<scope>/reply/<annotation_id>:<reply_id>` — append-only replies.
- `annotations/<scope>/share/<annotation_id>:<principal_id>` — scoped share/ACL.
- `annotations/<scope>/index` — bounded resource index.
- `annotations/<scope>/event/<annotation_id>:<sequence>` — outbox/audit event.

The typed substrate is implemented in Canvas. Until the runtime lane ships the
WIT and Records ACL persistence, Canvas refuses to claim a live annotation store;
it has no database, transport or publish authority of its own.

## What Canvas delivers now

- `canvas-core/src/hysteresis.rs` — scope, agent registry, presence routing,
  explicit/pin precedence, refusals, dashboard projection, `AgentSelection`.
- `canvas-core/src/annotations.rs` — the typed Canvas-side annotation substrate:
  `fpl.resource-ref@1`, annotation/thread/reply/share/assignment payloads,
  idempotency and revision CAS, inherited+explicit ACL decisions, no-escalation
  share validation, and an uncertainty rule that turns a weak re-anchor into an
  orphan rather than moving it silently.
- `canvas-workspace/src/dashboard.rs` — shared `SharedViewDocument` adapter with
  explicit `NoData` reasons, no fabricated values.
- `canvas-workspace/src/bin/canvas-hysteresis.rs` — owner-context renderer.
- `scripts/hysteresis-records-context.py` — owner adapter reading canonical
  `theseus.director.sprint.v1`, `theseus.agent.v1` and `theseus.completion.v1`.
- Tests for scope/ACL, explicit/pin precedence, stale presence, channel
  capability, cross-Desktop refusal and honest dashboard states.

## Not claimed

- No live annotation WIT, Records ACL, reanchor adapter or publish authority.
- No site-editor or Surf file was changed.
- No fake presence, agent, resource or activity value is rendered.

## Run the dashboards

```sh
# Owner context from canonical Theseus records (read-only).
python3 scripts/hysteresis-records-context.py \
  --project mycelium-program --desktop agora-one --explicit director \
  > /tmp/hysteresis-context.json

# Render one shared view. `canvas-hysteresis` prints the view JSON; it does not
# write runtime state by itself.
target/debug/canvas-hysteresis < /tmp/hysteresis-context.json \
  > "$CANVAS_CONFIG_DIR/views/hysteresis/project.json"

# Open the materialized view in a running Canvas.
echo 'view hysteresis/project' | canvasctl
```

The matching Desktop view is produced with `--scope desktop`; it omits the
explicit target and therefore shows a refused route when no verified presence
was observed. Both views use `snapshot:` sources: the values are already in the
widget and `materialize` creates no live binding for them.
