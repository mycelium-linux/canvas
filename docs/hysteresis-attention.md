# Hysteresis attention showcase

Status: selection core implemented in `canvas_core::attention`
(2026-12-21, branch `feat/hysteresis-attention-1221`); producer wiring
into the live Mu origin and the MCP/REPL tool registration are the
remaining deployment steps, listed below. Nothing here presents
fixture data as live attention.

## What it does

The Mu sizing contracts and layout solver decide how big a widget is.
`attention::select` decides which candidate surfaces earn the page, in
what order, from live attention signals, per screen profile:

| Screen | Profile | Tile cap | Grid |
| --- | --- | --- | --- |
| Fire TV | `tv-10foot` | 5 | 2 |
| Neo laptop | `laptop` (new, explicit override) | 9 | 3 |
| Studio desk | `desk-multidisplay` | 24 | 6 |

Same candidates, same signals, same ranking head on every screen; only
the cap (and density/type via the profile) differs. Overflow is
explicit (`duplicate_group`, `beyond_profile_cap`, `no_data`), never
silent. Next-up caps at 3 shown / 7 retained (`cap_next_up`).

## Signals (sources that exist today)

`SignalKind` owns weight, decay half-life and staleness bound once;
producers grade strength 0..=1000 and name the narrowest scope they
observed (surface > project > desktop > global).

| Kind | Producer today | Adapter |
| --- | --- | --- |
| FocusProject / FocusDesktop / ExplicitPin | Hysteresis focus state (below) | `FocusState::signals` |
| VoiceSummon | voice bring-up intent | direct signal |
| Discussion | Omi/conversation/decision fire-stream (`signal_append.py`, conversation-events) | `signal_from_discussion` |
| TaskOverdue / TaskDueSoon | Marbles human + Kaneo human-plane (`next_up.py` inputs) | `signal_from_task_due` |
| CalendarNext | wagar.cc agenda / on-deck queue (`calendar_ondeck.py`) | `signal_from_calendar_next` |
| PresenceCall | presence producer (`presence_producer.py`) | `signal_from_presence` |
| BlockedAgent / ProjectActivity | working-set agent reports, feed/firehose | `signal_from_agent_attention` |
| FeedRecency | feed pipeline events | direct signal |

Honest degradation: a missing source is an absent signal; a stale
signal contributes zero and is counted in `Showcase.stale_signals`; a
candidate with no backing data is omitted with its reason even when
pinned. Every placed surface carries its contribution breakdown, and
the red badge derives from overdue/blocked contributions.

Hysteresis proper: incumbents keep the working-set admission margin
(`working_set::ADMISSION_MARGIN`), so a newcomer must be meaningfully
more relevant, not merely newer, to displace what is on screen.

## One-call switching (Avery, 2026-12-21 15:25 PT)

Switching project/desktop is one MCP call or one Soil codemode/REPL
action, never SSH/tar. The wire shape is `attention::FocusCommand`:

```json
{"desktop_id": "fpl", "project_id": "kurt"}
{"desktop_id": "mycelium"}
{"pin_surface_id": "kurt-leads"}
{"clear": true}
```

`attention::focus_and_showcase` applies the command to `FocusState`
and returns the recomputed `Showcase` for the target screen in the
same call. Registration still to land in the live origin:

- MCP tool `hysteresis_focus` on the FPL MCP gateway, arguments
  `FocusCommand` + `screen` (profile id / screen anchor), result the
  `Showcase` JSON. One call changes focus and returns placements.
- Soil codemode/REPL `(hysteresis/focus :desktop "fpl" :project
  "kurt")` in the Hysteresis Loam image, same command/result shapes,
  so a live REPL edit and an MCP call cannot drift.

## Wiring into the solver

The spike solver (`hysteresis_layout.py` on
`canvas/mission-control-spike-20261221`) ranks candidates by hardcoded
context scores. The replacement feed is: contract score ->
`Candidate.base_score`, duplicate group -> `Candidate.duplicate_group`,
data presence -> `Candidate.has_data`, producer observations ->
signals, incumbents -> currently placed surface ids. `select` output
order/scores then drive `solve_column` heights exactly as the static
scores do today. The Rust module is canonical; the Python spike should
consume its JSON (via the origin) rather than reimplement scoring.

## Remaining deployment steps (need Avery's word / live seats)

1. Full workspace test/build through bob on boat.dev (sandbox lacks
   the sibling `soil/` checkout the workspace manifest requires):
   `cargo test -p canvas-core --lib` then the canvas workspace build.
2. Producer adapters in the Mu origin (hysteresis.myc) emitting
   signals from the table above; replace static solver scores.
3. Register `hysteresis_focus` MCP tool + Soil REPL action; verify
   one call flips TV + Studio + Neo showcases with a screenshot each.
4. Set `CANVAS_SCREEN_PROFILE=laptop` on Neo; Studio vertical display
   profile is still undesigned (orientation is not yet a profile axis).
