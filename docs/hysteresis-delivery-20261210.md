# Hysteresis scope dashboards + presence routing — delivery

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
  - right-sized attention scopes: Mission Control exceptions/decisions,
    Desktop outcomes/KPIs, Project milestones/dependencies, Resource
    logs/diffs/notes, with explicit disclosure counts;
  - `fpl.agent-selection@1` payload (`AgentSelection`, `AgentTrigger`,
    `PinRef`, `MentionRef`).
- `canvas-workspace/src/dashboard.rs`
  - converts a dashboard projection into a shared `SharedViewDocument`;
  - emits only the sections owned by the selected attention scope, using the
    same responsive normalized grid and generous gaps for every scope;
  - unavailable sources become `WidgetDataState::NoData` with the exact reason;
  - `snapshot:` sources create no live binding, so owner-supplied values are
    not silently treated as a stream.
- `canvas-workspace/src/bin/canvas-hysteresis.rs`
  - renders an owner context JSON into the shared view document.
- `scripts/hysteresis-records-context.py`
  - read-only owner adapter over canonical `theseus.director.sprint.v1`,
    `theseus.agent.v1`, `theseus.turn.v1`, `theseus.completion.v1` and
    `theseus.director.transition.v1` records;
  - `--attention mission-control|desktop|project|resource` selects the
    scope-specific projection;
  - maps only fields the records carry; no invented project, resource, agent,
    KPI, presence or note.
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
- `crates/canvas-web/mobile/` + `canvas-mobile-canary`
  - Soil Mu/UI renderer (`mu_mobile.soil`) over the same
    `SharedViewDocument` files, not a separate JS dashboard;
  - 390×844 responsive view, compact Mission/Desktop/Project/Resource
    navigation, `<details>` progressive disclosure, CSS-only
    Margin/Agent/Share sheet;
  - FPL SSO authorization-code + PKCE in the Rust host, server-side
    principal/resource ACL before view assembly;
  - loopback-only host for Frontdoor/Tailscale ingress.
- `docs/presence-attention-design.md` and VFS
  `vfs://fpl/presence-attention-design.md`
  - founder requirement for readability, right-sized attention, progressive
    disclosure, whitespace, responsive Mu and no fake metrics.
  - VFS content id `blake3:bae0562a55b4bd4b168b851e598c92479d89857c42c4b0396b12e8ce0312b1c3`.
- Marbles epic `mcp-ffe0872feb2be628` updated with the same requirement.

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

All four are real 1920×1080 Canvas window captures from the running native app,
taken through Canvas's own `screenshot` control command.

`docs/screenshots/hysteresis-mission-control-20261210.png`
- sha256 `0e1715254d67eae14b48e67f0262720f55ddf1a26a1bcd7e6d89e9ab14528ffc`
- Strategic exceptions are aggregated by distinct failure (`wake failed ·
  1227 occurrence(s)`, `running failed · 213 occurrence(s)`), with the real
  `soil:unibus/publish` denial. Decisions are the observed transition events.
  Project milestones, dependencies, logs and diffs are explicitly withheld.

`docs/screenshots/hysteresis-desktop-20261210.png`
- sha256 `b0252ea4227391d4e5627f7fdafac461afb7ce225086e02d38c5c8d87c71a80d`
- Executive outcomes are accepted `theseus.completion.v1` tasks. KPIs are real
  observed counts: active workers, accepted tasks, blocked tasks, queued tasks.
  No value is zero-filled; the detailed project/resource content is withheld.

`docs/screenshots/hysteresis-project-20261210.png`
- sha256 `91f71f0260489f6bc0067c2b2300f6de449d4ab75aea395e2099964e7ba30ccd`
- Milestones and dependencies come from the sprint queue, completed tasks,
  `blocked_tasks` and `task_worktrees`. Work items are exact Marbles task ids.
  Resource logs, diffs and notes are withheld behind the disclosure summary.

`docs/screenshots/hysteresis-resource-20261210.png`
- sha256 `2ca139d10cae60db7d4aca63f533bb759ef89cd179d4ae2b039fd733a801f184`
- Detailed scope: readable `theseus.turn.v1` log lines, completion evidence as
  the diff/evidence reference, and an explicit notes `No data` because no
  canonical note store is deployed. The route is refused because the selected
  worker is `done`; Canvas does not fabricate a live recipient.

## Mobile canary

Working URL (tailnet only, existing Frontdoor behind Tailscale Serve):

```
https://agora-one.tail5ba253.ts.net:8444/
```

- Soil Mu/UI renderer; no JavaScript dashboard; `script-src 'none'`.
- FPL SSO client `mcp_A6dofdztkrYZpKlRAWnnr2NR_p0DWyKZG6nXj_Uktzo`,
  issuer `https://sso.fpl.dev`, authorization code + PKCE.
- `GET /health` → `{"auth":"FPL SSO","ok":true,"issuer":"https://sso.fpl.dev"}`
- Anonymous `/api/views` → 401; anonymous `/` → explicit FPL SSO sign-in page.
- Cross-tenant ACL test principal → 403; owner/matching engineer → 200.
- WebKit/Safari-engine 390×844 screenshots, no console errors.
- Valid Let's Encrypt certificate for `agora-one.tail5ba253.ts.net`.
- Normal public Frontdoor/Palisade ingress remains blocked: Geode has no
  Cloudflare API secret, `cloudflared-fpl-ingress` reports `Invalid tunnel
  secret`, and `134.209.208.195` SSH/443/9443 time out. No DNS/Funnel change.
- Mobile screenshots:
  `docs/screenshots/hysteresis-mobile-mu-{mission-control,desktop,project,resource,sheet}-20261210.png`,
  plus login, SSO and forbidden captures.
- Deployment receipt: `docs/hysteresis-mobile-canary-20261210.md`.

## Tests run

```
cargo test -p canvas-core --lib
# 191 passed; 0 failed

cargo test -p canvas-workspace --lib
# 94 passed; 0 failed; 1 ignored

cargo build -p canvas --bin canvas --bin canvasctl --features lua-scenes
# Finished dev profile

cargo build -p canvas-workspace --bin canvas-hysteresis
# Finished dev profile

cargo build -p canvas --bin canvas-mobile-canary --features lua-scenes
# Finished dev profile

/home/ajmwagar/src/fungOS/soil/target/release/soil-lang   --prelude <soil-root>/core/prelude.soil   <soil-root>/core/ui.soil   <soil-root>/std/bindings/wasi-cli.soil   crates/canvas-web/mobile/mu_mobile.soil -- mission_control <bundle-json>
# renders Soil Mu HTML
python3 -m py_compile scripts/hysteresis-records-context.py
```

The branch was exercised end to end: native Canvas opened all four views with
four or five materialized surfaces each; the Soil Mu mobile view rendered all
four scopes in Chromium and WebKit; anonymous, owner/ACL and cross-tenant
requests returned 200/401/403 as expected; and the real SSO handoff reached
`https://sso.fpl.dev/login`.

Local `scripts/cp-server-selftest.sh` could not run because this host has no
`lua`/`luac` binary; hosted CI installs Lua and runs that selftest. This is a
tooling gap, not a source failure.

## Coordination outcome

The site-editor lane (`pi:agora-one:e64c1a2a`, epic
`mcp-68c7ac5070365745`) supplied the shared interface and now has durable
resource-scoped `theseus.session.v1` / `session-start-scoped` work in its branch.
The annotation WIT/Records persistence is still not deployed, so Canvas keeps
the typed substrate and refuses to claim a live annotation store. The contract
is recorded in `docs/hysteresis-presence-annotation-contract.md`.

## Not claimed

- No live annotation persistence/reanchor adapter.
- No site-editor or Surf files changed.
- No credential, auth, reboot, OTA, or unrelated deployment change.
- No fake presence, agent, resource or activity value is rendered.
