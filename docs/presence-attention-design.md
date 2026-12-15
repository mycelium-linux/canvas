# Presence-attention design — right-sized scope detail

Epic: `mcp-ffe0872feb2be628` (Presence-driven agent hierarchy and universal
interaction routing).
Status: implemented in Canvas PR #40 (`canvas-hysteresis-presence-20261210`);
proposed in VFS before this edit.

## Founder priority

Readability and right-sized attention. A person should see the decision or
exception that belongs to their scope, not the same firehose at every level.
Detail is progressively disclosed as the scope narrows, and whitespace is part
of the interface rather than leftover space.

| Scope | Default attention | Deliberately withheld |
| --- | --- | --- |
| Mission Control | Strategic exceptions and decisions | Project milestones, resource logs, diffs |
| Desktop | Executive outcomes and real KPIs | Project milestones, dependencies, resource logs |
| Project | Operational milestones and dependencies | Resource logs, diffs, notes |
| Resource | Detailed logs, diffs and notes | Wider portfolio rollups |

## Rules

1. **No fake metrics.** A KPI is shown only with an observed value, source and
   observation time. Missing values render as `NoData` with the reason, never
   as zero, a demo row, or a perpetual spinner.
2. **One scope, one job.** Mission Control is not a project dashboard. Desktop
   is not a resource transcript. Project is not a log viewer. Resource is the
   only scope that shows raw logs, diffs and notes by default.
3. **Progressive disclosure.** A scope reports what it intentionally hides and
   how many narrower rows remain. The Canvas view generator emits only the
   scope's own sections; the other sections remain explicitly unavailable.
4. **Whitespace and responsive Mu.** Every scope uses the same normalized,
   responsive grid with generous gaps. `materialize` fits each view to the
   current displays; a narrow frame reflows rather than overlapping.
5. **Canonical sources only.** Theseus records provide outcomes, transitions,
   turns, completions and sprint state. Marbles remains authoritative for task
   identity and dependency status. VFS owns evidence CIDs. No second task,
   annotation, metric or agent database.
6. **Honest routing.** Presence determines the default recipient; explicit
   summon/mention overrides it; a pin prevents accidental rerouting. A stale,
   out-of-scope, unvoiced or unavailable recipient is refused, not replaced by
   a plausible fallback.

## Canvas mapping

- `canvas_core::hysteresis::AttentionScope`
- `ScopeContent` with `Observed<Vec<_>>` fields for exceptions, outcomes, KPIs,
  milestones, dependencies, logs, diffs and notes.
- `canvas_workspace::dashboard::view` chooses the scope's sections and layout.
- `scripts/hysteresis-records-context.py --attention mission-control|desktop|
  project|resource` reads real Theseus records read-only.
- Actual screenshots for all four scopes are in the Canvas PR.

## Acceptance

- Real screenshots at Mission Control, Desktop, Project and Resource.
- A KPI with no observed value is `NoData`, not `0`.
- A project view does not render resource logs; a Mission Control view does not
  render project milestones.
- Responsive fit on the 1920×1080 capture and the 1280×800 window.
- CI passes; no credential, auth, reboot or unrelated deployment change.


## Mobile canary

The same `SharedViewDocument` data renders at 390×844 through Soil Mu/UI
(`core/ui.soil` components in `crates/canvas-web/mobile/mu_mobile.soil`) and the
`canvas-mobile-canary` Rust host. There is no JavaScript dashboard.

Identity is FPL SSO (`https://sso.fpl.dev`, authorization code + PKCE). The Rust
host validates the principal through `userinfo`, enforces the configured
email/company/team/resource ACL before assembling the view bundle, and only then
invokes `soil-lang` to render HTML. Anonymous data access is 401; cross-tenant
scope access is 403; the denied scope never reaches Soil.

Qualified URL:

```
https://agora-one.tail5ba253.ts.net:8444/
```

The actual SSO handoff reaches `https://sso.fpl.dev/login`. Full authorized login
still requires the owner's passkey or magic-link mailbox.

The normal public Frontdoor/Palisade ingress is blocked: Geode has no stored
Cloudflare API secret (`lease refused ... no secret stored`), the Cloudflare
ingress reports `Invalid tunnel secret`, and the Palisade route receiver at
`134.209.208.195` times out on SSH/443/9443. No DNS, Funnel or public exposure
was created. Actual WebKit screenshots and the deployment receipt are in
`docs/hysteresis-mobile-canary-20261210.md`.
