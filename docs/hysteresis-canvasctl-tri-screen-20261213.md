# Hysteresis control over local `canvasctl` — 2026-12-13

Status: **host-side translation qualified against the running tri-screen Canvas;
no Canvas restart, no APK install, no Hysteresis policy in native code.**

Fire TV host proof `d8352a0` added `patch`, `layout`, `focus` and
`nav|input` translation to `canvas-tvctl`, reached through
`canvasctl --android SERIAL`. The same translation now exists in local
`canvasctl` so a Studio/Loam Hysteresis owner can drive the actual tri-screen
Canvas through one canonical front door.

## Commands

```sh
echo 'focus SURFACE_ID|none' | canvasctl
echo 'layout /tmp/layout.json' | canvasctl
echo 'patch /tmp/patch.json' | canvasctl
echo 'nav SURFACE_ID next' | canvasctl
echo 'input SURFACE_ID next' | canvasctl
```

All of them use the existing owner-local `control.sock` and revision-bound
`ApplyPatch` / `SurfaceNavigate` operations. The host reads the active document
once, replaces the file's workspace id and revision with the observed values,
and sends exactly one control request. There is no new socket, protocol,
registry or per-frame shell.

## Tri-screen qualification

Against `eval-active` on the running Canvas, with frame `3840x1200` and three
displays:

- real `soil-scene` producer `hyst-qual` connected over the existing
  `<runtime>/ui.sock` `hello` / `present` protocol from Canvas `pi/soil-scene`;
- `canvasctl surfaces` reported `hyst-qual` scene at `936x507`;
- `focus hyst-qual` -> `OK rev=73 document=eval-active`;
- `layout /tmp/hyst-layout.json` -> `OK rev=77 document=eval-active`;
- after layout: `repo-status` `1733x910 at 106,145`, `hyst-qual`
  `1809x910 at 1926,145 [focused]`;
- Canvas `screenshot` returned an actual PNG receipt with path, sha256 and
  dimensions.

Artifacts and receipts were published to VFS under:

```text
fpl/artifacts/canvas/hysteresis-tri-screen-20261213/
```

## Blockers found

- **Screenshot scope.** `canvasctl screenshot` captures one display window, not
  the logical tri-screen composition. The returned PNG was background-only for
  the captured window; surfaces were not in that capture. OS `screencapture`
  captured the user's unrelated physical desktop. This is a Canvas capture
  limitation, not a control failure.
- **Display 3 placement.** `place_surface` with ordinal 3 aborted Canvas with
  `Canvas bounds must be a positive, reachable rectangle in normalized
  workspace space`. No source fix was deployed because it needs a safe Canvas
  activation plan.
- **Focused producer close.** A producer `close` while focused still aborts
  Canvas with `Unknown focused surface`. Use `canvasctl close SURFACE` first,
  then close the producer (the Loam bridge already does this).
- **Build pin drift.** The checked-in `fpl-gfx` pin lacks the `Ease`/`quantum`
  motion fields this tree uses. Qualification built `canvasctl` against the
  existing `0d7c35b` gfx worktree; the pin itself was left unchanged.

No Hysteresis policy, Mu rendering, workspace navigation or dashboards were
moved into native/Pi code.
