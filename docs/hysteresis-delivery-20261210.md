# Hysteresis Desktop/Project dashboard + presence routing — delivery

Date: 2026-12-10
Worker: `canvas-hysteresis-presence-20261210`
Base: `canvas-p0-multimon` at `a3b3565`
Commit: see this file's commit in the branch.

## What landed

- `canvas-core/src/hysteresis.rs`
  - canonical `Scope` (`desktop_id`, `project_id`, `resource_kind`,
    `resource_id`, `revision`, `content_id`) aligned to
    `fpl.resource-ref@1`;
  - typed `AgentRegistry` with Mission Control / Desktop / Project / Resource
    roles and channel capabilities;
  - presence routing with explicit summon/mention > pin > verified presence;
  - fail-closed refusals for stale/low-confidence presence, cross-Desktop
    scope, missing channel capability, unavailable pinned agent, unknown agent;
  - Desktop/Project dashboard projection with explicit `Observed` vs
    `Unavailable` values;
  - `fpl.agent-selection@1` payload (`AgentSelection`, `AgentTrigger`,
    `PinRef`, `MentionRef`).
- `canvas-workspace/src/dashboard.rs`
  - converts a dashboard projection into a shared `SharedViewDocument`;
  - unavailable sources become `WidgetDataState::NoData` with the exact reason;
  - `snapshot:` sources create no live binding, so owner-supplied values are
    not silently treated as a stream.
- `canvas-workspace/src/bin/canvas-hysteresis.rs`
  - renders an owner context JSON into the shared view document.
- `scripts/hysteresis-records-context.py`
  - read-only owner adapter over canonical `theseus.director.sprint.v1`,
    `theseus.agent.v1` and `theseus.completion.v1` / transition records;
  - maps only fields the records carry; no invented project, resource, agent,
    presence or note.
- `canvas-core/src/annotations.rs`
  - typed Canvas-side substrate for the single proposed
    `soil:annotations@0.1.0` contract: annotation/thread/reply/share/assignment
    payloads, idempotency + revision CAS, inherited and explicit ACL decisions,
    no-escalation share validation, revoked/expired denial, and weak re-anchor
    becoming an explicit orphan. No database or publish authority.
- `docs/hysteresis-presence-annotation-contract.md`
  - coordinated `fpl.resource-ref@1`, `fpl.agent-selection@1`,
    `fpl.margin.tab-intent@1`, and the shared `soil:annotations@0.1.0` WIT /
    `annotations/<desktop>/<project>/<kind>/<resource_id>/...` Records keys.
    No second annotation database.

## Actual data used for the screenshots

Host: `agora-one`. Records root:
`~/.local/share/theseus/records/records.sqlite3` (read-only).

- Project: `mycelium-program`.
- Director: `director:mycelium-program` from
  `theseus.director.sprint.v1`.
- Resource workers: live `theseus.agent.v1` records whose parent is the
  Director, scoped to their actual Marbles task.
- Resources: exact Marbles task ids from the sprint queue/current task/worktree
  table.
- Activity: actual `theseus.director.transition.v1` events for the sprint
  (including the real `soil:unibus/publish` denied errors).
- Notes: deliberately `No data`; the shared annotation store is not deployed.

## Screenshots

`docs/screenshots/hysteresis-project-20261210.png`
- sha256 `3df191f81b0e8662083fcc3656ac39e6fe6056251b717b573918d10bd58bd727`
- 1920×1080 Canvas window capture.
- Presence route: explicit mention of `director:mycelium-program`.
- Seven scoped agents (one Director, six resource workers), six Marbles task
  resources, six observed transition events, and an explicit notes `No data`.

`docs/screenshots/hysteresis-desktop-20261210.png`
- sha256 `8bba86394de9faa4f40debb6a1e1e0590a3dc97b8b985027ebc9519d36f20793`
- 1920×1080 Canvas window capture.
- Desktop scope: no presence observed, so the route is refused with
  `No recipient · no identified presence`; the dashboard still shows the
  desktop's agents/resources. It does not fabricate a recipient.

Both were captured through the real Canvas `screenshot` control command, not a
headless browser mock.

## Tests run

```
cargo test -p canvas-core --lib
# 191 passed; 0 failed

cargo test -p canvas-workspace --lib
# 93 passed; 0 failed; 1 ignored

cargo build -p canvas --bin canvas --bin canvasctl --features lua-scenes
# Finished dev profile

cargo build -p canvas-workspace --bin canvas-hysteresis
# Finished dev profile
```

The branch was also exercised end to end: the app opened both views with five
materialized surfaces each, and the screenshot control returned `ok`.

Local `scripts/cp-server-selftest.sh` could not run because this host has no
`lua`/`luac` binary; hosted CI installs Lua and runs that selftest. This is a
tooling gap, not a source failure.

## Coordination outcome

The site-editor lane (`pi:agora-one:e64c1a2a`, epic
`mcp-68c7ac5070365745`) replied with the interface above and confirmed:

- no Surf branch/commit exists from that lane;
- the native site-editor is blocked on the missing resource-scoped Theseus
  runtime (no resource id/ACL in session creation, no draft/checkpoint/publish
  authority, no ACP listener, no Bob/Fab preview adapter);
- no shared `soil:annotations` WIT or Records ACL schema is deployed.

Canvas therefore exposes the routing/dashboard projection and refuses to claim a
live annotation store. The annotation contract is recorded for the runtime lane.

## Not claimed

- No live annotation persistence/reanchor adapter.
- No site-editor or Surf files changed.
- No credential, auth, reboot, OTA, or unrelated deployment change.
- No fake presence, agent, resource or activity value is rendered.
