# Redux DAG → Gantt Mu fixture (2026-12-18)

Hysteresis/Canvas remains the shared rendering component; no new dashboard
runtime or task store was added.

- Source SPI: `soil-schedule` (Soil repository) consumes a canonical Marbles
  ID map/tree and emits `schedule.json`, `gantt.json` (`span_timeline`, gantt),
  `dag.json` (`dag_graph`) and `unscheduled.json` (`status_list`).
- Fixture workspace: `crates/canvas/tests/fixtures/redux-headless-workspaces.json`
  and `redux-headless-scenario.json`.
- Sample widgets: `config/widgets/redux-{gantt,dag}-fixture.json`.
- Live one-project widgets: `config/widgets/redux-{dag,unscheduled,gantt-empty}-live.json`
  from the authorized FPL Desktop book `fpl/avery/marbles`, project `vfs`
  (13 nodes, 18 prerequisite edges; zero canonical estimates so every row stays
  visibly unscheduled/partial instead of showing invented dates).
- The fixture project references the canonical Marbles tracker
  `fpl/avery/marbles`, the existing Loam/Theseus image, registered repos and
  installed spores through the existing Hysteresis/Canvas project model; this
  PR adds no resource catalog.
- Compatibility: `spore_present.rs` maps the current Soil scene Mesh/Camera/
  Light variants to the existing Group fallback, matching the surrounding
  forward-compatible fallback arm so the shared renderer builds against the
  canonical Soil checkout.
