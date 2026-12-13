# Fire TV Canvas control via canvasctl — 2026-12-13

Status: **host-side control extension proven against the installed 0.1.71 APK;
no APK install, restart or focus change.**

This supersedes the on-device Soil/Spore loader assumption for the Hysteresis
dashboard lane. Hysteresis remains a Soil policy owner in fleet Loam and drives
Canvas through the existing authenticated `canvasctl` / `canvas-tvctl` control
contract.

## Installed capability probe

Read-only `canvas-tvctl inspect` against `192.168.2.97:5555` (`AFTTIFF43`,
Android 9 / API 28, `armeabi-v7a`, `dev.fpl.canvas.tv` `0.1.71-layout`) showed:

- endpoint revision `18548`, selected project `arcade`, document revision `5`
- `workspace_read`, `workspace_import`, `ambient`, `session_launch`,
  `session_attach`, `session_detach`, `session_inspect`
- `ApplyPatch` already accepts `UpsertSurface`, `RemoveSurface`, `SetLayout`,
  `SetFocus`, `SetChrome`, `UpsertBinding` and `RemoveBinding`
- `SurfaceNavigate` already accepts normalized widget actions for the supported
  task-deck/map views
- `SurfaceSnapshot` already carries typed widget frames/data into the active
  workspace
- `WorkspaceImport`, `WorkspaceSwitch`, `WorkspacePages`, `WorkspacePage`,
  session attach/detach and ambient commands are present

Therefore lifecycle, layout and focus need no new APK. The missing piece was
host tooling: `canvasctl --android` could only forward raw presentation JSON.

## Host extension

`canvas-tvctl` text mode now translates these Hysteresis-friendly commands into
the existing revision-bound endpoint commands:

| Command | Existing endpoint operation |
| --- | --- |
| `patch PATH` | `apply_patch` from a `WorkspacePatch` JSON file |
| `layout PATH` | `apply_patch` with `SetLayout` from a `Layout` JSON file |
| `focus SURFACE_ID` / `focus none` | `apply_patch` with `SetFocus` |
| `nav SURFACE_ID ACTION` / `input SURFACE_ID ACTION` | `surface_navigate` |

`canvasctl --android ADB_SERIAL` already delegates its stdin to
`canvas-tvctl`, so the same commands are available through the canonical
canvasctl front door. The translation reads the current TV revision/document
first, then sends exactly one revision-bound control request. It does not add a
socket, protocol, registry or shell command per rendered frame.

## Live non-disruptive proof on the installed APK

Using the new host binary against the untouched installed APK:

```text
inspect                    -> ok, endpoint revision 18548, document revision 5
focus none                 -> ok, endpoint revision 18549, document revision 6
layout /tmp/tv-layout-noop.json
                           -> ok, endpoint revision 18550, document revision 7
inspect                    -> selected arcade, focus null,
                              layout {"kind":"surface","surface_id":"arcade-0"}
```

The focus and layout were already the active values, so the visible workspace
did not change. No install, restart, workspace switch, input injection or
foreground/focus change was performed.

## Rendering / input data path

Control and data remain separate:

- **Control:** revision-bound JSON over the app-private
  `127.0.0.1:27841` endpoint, reached through the existing token-gated ADB
  forward.
- **Rendering data:** existing `canvas-tvctl signal-stream` /
  `widget-watch` / `SurfaceSnapshot` paths. They retain one authenticated
  connection/forward and coalesce latest values instead of spawning a shell per
  frame.
- **Input:** existing `SurfaceNavigate` for supported task-deck/map widgets.

Generic pointer/key forwarding from arbitrary Hysteresis surfaces back to
remote Loam is **not** in the installed endpoint. Do not add a parallel input
protocol; if Hysteresis needs that later, add one typed endpoint command and
qualify the minimal APK update before install.

## Hysteresis integration

Hysteresis (Soil/Loam) should:

1. keep policy, layout/focus decisions and data queries in Soil;
2. render/update content through the existing typed snapshot/import path;
3. call `canvasctl --android SERIAL` with `patch`, `layout`, `focus` or
   `nav` only when its policy changes the UI;
4. never run a per-frame shell or implement Canvas policy in native/Pi code.

## Non-claims

- No new APK was installed.
- No Hysteresis policy was moved into Canvas or Pi native code.
- No live screenshot was captured; the foreground app was not changed.
- Generic remote input backchannel is a reported gap, not implemented here.
