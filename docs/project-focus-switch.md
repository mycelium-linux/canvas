# Project focus switch (prototype)

`canvas-workspace::focus` is the renderer-neutral switch model. It does not
open windows or start streams; it produces one bounded plan the host can apply.

```text
ProjectFocus::request(session, actor, project_id)
  -> stable ProjectRef
  -> restored active page + focused surface
  -> project folder projection
  -> visible surfaces to hydrate
  -> surfaces to park
  -> monotonic token for stale-result rejection
```

Rules:

- Project identity is the catalog id. The display name is presentation only.
- The active layout is the restored layout. A stack hydrates only its active
  surface; parked surfaces remain in the document with their frames/bindings.
- A failed switch leaves the current project and token unchanged.
- A hydration result is accepted only when both its token and project match.
- Folder state is ephemeral per project and restored across switches.
- `reset` drops owner-specific folder state and never reuses a token.

The existing Canvas keyboard bindings remain the UI: Ctrl-P project picker,
Ctrl-Shift-Up/Down workspace cycle, and the existing page keys. This slice does
not add a new modality taxonomy, frontend, or renderer.

Manual benchmark:

```sh
cargo test -p canvas-workspace --lib \
  focus::tests::focus_switch_benchmark -- --ignored --nocapture
```
