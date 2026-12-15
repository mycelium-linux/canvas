# Gaming reservation UX

Canvas presents the canonical Mycelium reservation ledger and the existing
Pulse reconciliation run. It does not add a scheduler, placement registry,
lease, or mutation path.

## Canonical sources

| Fact | Canonical owner | Read surface |
|---|---|---|
| Node reservations, grants, epochs, expiry | `myceliumd` / `mycelium-service-lease::reservation` | `mycelium reservation status --json` |
| Periodic reconcile actions | existing Pulse action `system.reservation-reconcile` | `mycelium pulse runs system.reservation-reconcile --limit 1 --json` |
| Placement fence and drain gates | `placement::Store`, `drain::Drain` | never projected as UI authority |
| Mutation | Pulse timer or operator | `mycelium reservation reconcile --write --json` |

`crates/canvas-core/src/gaming_reservation.rs` parses those bounded JSON
documents, fails closed on a foreign schema, evaluates expiry against a supplied
millisecond clock, and produces a small presentation payload. The planner ledger
stores `granted_at` and `expires_at` in Unix seconds; the projection normalizes
them to milliseconds before comparing with the supplied clock. The Lua binder
`gaming-reservation-v1` renders that payload as an event log titled with the
reserved node (for example `Gaming reservation — agora-one`).

## UX states

- **ready** — an unexpired node reservation or an active workload grant is
  present. Each entry shows node/owner/priority/reason or
  workload/node/owner/epoch/state and the remaining time.
- **warning** — a reservation is within five minutes of expiry, a grant is
  draining or near expiry, or the latest Pulse reconcile did not report `ok`.
- **critical** — a reservation or active grant has expired, or Pulse reconcile
  failed. The detail says reconciliation is required; nothing is released
  automatically by Canvas.
- **no_data** — no active node reservation or workload grant is present. Terminal
  `released` grants are summarized as history and never imply an active
  reservation. An empty ledger says so explicitly.
- **error** — the canonical status could not be read. No reservation is
  fabricated.

## Mutation boundary

`ReservationAction::Refresh` is always safe. `ReservationAction::Reconcile`
returns `ConfirmationRequired` unless the caller passes an explicit operator
confirmation, and only then yields the canonical argv:

```sh
mycelium reservation reconcile --write --json
```

Rendering a card, binding a workspace, or opening the workspace never invokes
that action. Placement fencing, drain verification, VFS/Records watermarks and
target-epoch advancement remain owned by `myceliumd` and the existing Pulse
action.

## Contract

The binder consumes `canvas.gaming.reservation.v1` with `schema`,
`state`, `title`, `detail`, `source`, `updated_at_ms`, `evaluated_at_ms`, and
`entries`. No policy, ledger authority, credentials, or host paths are included
in the binder payload.
