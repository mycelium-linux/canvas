# Shared Margin / Agent / Share chrome — Canvas typed context/actions

Date: 2026-12-15. Stacked on Canvas PR #40 (`canvas-hysteresis-presence-20261210`)
so it reuses `canvas-core::annotations` and `canvas-core::hysteresis` without a
second resource/annotation schema.

## What landed

`crates/canvas-core/src/margin.rs` adds the typed renderer-neutral chrome layer:

- `Tab` (`margin | agent | share`), `Mode` (`view | review | edit`),
  `SelectionRef`, `ShareState`, `Collaborator`, `TabIntent`
  (`fpl.margin.tab-intent@1`, `publish = explicit-only`).
- `MarginAction` + `allowed_actions(mode, can_edit, owner)`: review never gets
  write actions; an edit grant never gets deploy/rollback; only an owner edit
  grants deploy/rollback.
- `RevisionSummary`, `DeployApproval`, `DeployRecord` and
  `validate_deploy_approval`: approval must name the exact confirm token, site,
  revision and immutable content id, and the approving principal must match the
  authorizing principal.
- `ChromeContext` (`fpl.margin.chrome-context@1`): one resource scope shared by
  the tab intent and share state, bounded revis/deploy history, no grants
  created, no publish authority.
- `ShareState::validate` rejects escalation, an unauthorized edit mode, claimed
  grant creation and any non-`explicit-only` publish field.

No storage, transport, grant creation, production DNS or publish authority was
added. Records remains authoritative for annotations/ACL; VFS owns immutable
artifacts.

## Verification (Bob, non-Agora builder)

```text
fpl-bob remote --pool pris:10 --back "" -- cargo test -p canvas-core --lib margin
running 5 tests
test margin::tests::owner_edit_can_deploy_but_reviewer_cannot ... ok
test margin::tests::share_state_cannot_escalate_or_claim_new_grants ... ok
test margin::tests::deploy_approval_must_name_the_exact_artifact_and_principal ... ok
test margin::tests::context_has_margin_agent_share_and_no_publish_authority ... ok
test margin::tests::context_history_round_trips_with_bounded_schema ... ok
test result: ok. 5 passed; 0 failed
bob: phases prep=0ms sync=0ms build=11771ms fetch=0ms total=11771ms (one-shot)
bob: remote build exit=0
```

Full `canvas-core --lib` on the same builder: 192 passed, 4 pre-existing
video/camera path failures due to missing frame directories on the builder; none
touch this module.

## Coordination

- Canvas PR #40 owns `hysteresis`/`annotations` and the shared contract doc.
- Loam PR #274 owns the `soil:annotations@0.1.0` WIT and Records keys.
- Website Factory branch `feat/sites-margin-chrome-1215` implements the first
  FPL Sites vertical slice (DOM element select, comment, Theseus edit reuse,
  diff/mobile, explicit owner deploy/rollback) with the same contract.
- No foreground Studio, Neo/FireTV or game work was touched.


## Shared renderer and Sites integration (2026-12-15)

The renderer-neutral contract is now rendered by a canonical shared ESM renderer:
`crates/canvas-web/chrome/margin-chrome.mjs` (sha256
`6b4a5d0667341a34cbf80c2c6e37a6f2ec7a8286c13ac381dde86dad550de65c`).
It renders the Margin/Agent/Share panel shell, share state, revisions/deploy
history with `allowed_actions` gating plus explicit approval, docked-rail CSS
and the desktop/mobile preview shell from `fpl.margin.chrome-context@1`; it
creates no grants and no publish authority. Tests: `node --test
scripts/margin-chrome-renderer.test.mjs` (3/3 pass).

The FPL Sites worktree branch `feat/canvas-chrome-sites-integration-1215`
consumes the byte-identical renderer in `deploy/canvas-margin-chrome-renderer.mjs`.
Headless Chromium proof and real scoped Theseus canary proof are recorded in
`website-factory/docs/receipts/canvas-chrome-sites-1215/` and exported through
the authorized fpl desktop VFS with readback verification.
