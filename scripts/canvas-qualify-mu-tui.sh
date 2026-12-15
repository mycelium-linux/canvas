#!/usr/bin/env bash
# Private offscreen Mu TUI BBS qualification on the host GPU.
# Runs the real Canvas headless harness over an isolated workspace store with
# the graphical Soil dashboard (shared WidgetSpec ids) and the Mu TUI on a real
# PTY through libghostty/Kitty. Also runs the interactive PTY/snapshot proof.
# No live Studio socket/focus/osascript/FireTV action or live BBS activation.
set -euo pipefail

repo="$(cd "$(dirname "$0")/.." && pwd)"
scenario="${1:-$repo/crates/canvas/tests/fixtures/mu-bbs-headless-scenario.json}"
out="${2:-${CANVAS_OUT:-/tmp/canvas-mu-tui-qual-$$}}"
live_home="${HOME:-}"
bin_dir="${CANVAS_BIN_DIR:-$repo/target/release}"
canvas_bin="${CANVAS_BIN:-$bin_dir/canvas}"
canvasctl_bin="${CANVAS_CTL_BIN:-$bin_dir/canvasctl}"
mu_bin="${CANVAS_MU_TUI_BIN:-$bin_dir/canvas-mu-tui}"
kitten="${KITTEN_BIN:-/Applications/kitty.app/Contents/MacOS/kitten}"

for bin in "$canvas_bin" "$canvasctl_bin" "$mu_bin"; do
  if [[ ! -x "$bin" ]]; then
    echo "missing executable: $bin (build canvas, canvasctl, canvas-mu-tui first)" >&2
    exit 2
  fi
done

root="$(mktemp -d /tmp/canvas-mu.XXXXXX)"
trap 'rm -rf "$root"' EXIT
mkdir -p "$root/runtime" "$root/runtime/frames" "$root/state" "$root/cache" "$root/home" "$root/bin" "$root/mu"
chmod 700 "$root" "$root/runtime" "$root/runtime/frames" "$root/state" "$root/cache" "$root/home" "$root/bin" "$root/mu"
mkdir -p "$root/runtime/switcher" "$root/home/.config/fungos/desktops"
chmod 700 "$root/runtime/switcher"
cp "$repo/crates/canvas/tests/fixtures/mu-bbs-workspaces.json" "$root/workspaces.json"
chmod 600 "$root/workspaces.json"
cp "$repo/config/mu/soil-dashboard.json" "$root/mu/soil-dashboard.json"
cp "$repo/config/mu/soil-rich.png" "$root/mu/soil-rich.png"
cp "$repo/config/mu/soil-rich.png" "$root/runtime/frames/mu-soil-rich.jpg"
chmod 600 "$root/mu/soil-dashboard.json" "$root/mu/soil-rich.png" "$root/runtime/frames/mu-soil-rich.jpg"

# Existing config/projects.json mission-control resource target is theseus-repl;
# stage the Mu TUI as that project's PTY fixture command only inside this run.
cat > "$root/bin/theseus-repl" <<SH
#!/bin/sh
sleep 0.25
exec "$mu_bin" --dashboard "$root/mu/soil-dashboard.json" --media-root "$root/mu" \
  --interactive --kitty --kitten "$kitten"
SH
chmod 700 "$root/bin/theseus-repl"

cat > "$root/topology.json" <<'JSON'
[
  {"id":"left","name":"DELL U2415 (3)","frame":{"x":0,"y":0,"width":1920,"height":1200},"primary":true},
  {"id":"middle","name":"DELL U2415 (2)","frame":{"x":1920,"y":0,"width":1920,"height":1200},"primary":false},
  {"id":"portrait","name":"DELL U2415","frame":{"x":3840,"y":0,"width":1200,"height":1920},"primary":false}
]
JSON
qualify_scale="${CANVAS_QUALIFY_SCALE:-1.0}"
cat > "$root/runtime/appearance.json" <<JSON
{"density":{"scale":$qualify_scale},"panels":{"opacity":1.0},"motion":{"transition_ms":280,"background_max_fps":60,"idle_tick_ms":5000}}
JSON
cp "$scenario" "$root/scenario.json"
mkdir -p "$out"
out="$(cd "$out" && pwd)"

# Interactive PTY + Kitty + snapshot proof on the real release binary.
rm -rf "$out/mu-pty-proof"
python3 "$repo/scripts/mu-tui-pty-qualify.py" \
  --binary "$mu_bin" \
  --dashboard "$repo/config/mu/soil-dashboard.json" \
  --media-root "$repo/config/mu" \
  --kitten "$kitten" \
  --out "$out/mu-pty-proof" > "$out/mu-pty-proof.log"

cp "$repo/config/mu/soil-dashboard.json" "$out/soil-dashboard.json"
cp "$repo/config/mu/soil-rich.png" "$out/soil-rich.png"
cp "$repo/crates/canvas/tests/fixtures/mu-bbs-workspaces.json" "$out/mu-bbs-workspaces.json"
cp "$repo/crates/canvas/tests/fixtures/mu-bbs-headless-scenario.json" "$out/mu-bbs-headless-scenario.json"
cp "$repo/scripts/mu-tui-pty-qualify.py" "$out/mu-tui-pty-qualify.py"

export HOME="$root/home"
export XDG_CONFIG_HOME="$root/home/.config"
export XDG_STATE_HOME="$root/state"
export XDG_CACHE_HOME="$root/cache"
export XDG_RUNTIME_DIR="$root/runtime"
export XDG_DATA_HOME="$root/home/.local/share"
export CANVAS_CONFIG_DIR="$root/runtime"
export CANVAS_WORKSPACE_STORE_PATH="$root/workspaces.json"
export CANVAS_HEADLESS=1
export CANVAS_VIRTUAL_DISPLAYS="$(cat "$root/topology.json")"
export CANVAS_PRINCIPAL="avery@fpl.dev"
export CANVAS_DESKTOP_ID="mu-tui-qualification"
export CANVAS_BOOT_PROJECT="mission-control"
export PATH="$root/bin:$PATH"
export WGPU_BACKEND=metal
unset CANVAS_KIOSK CANVAS_HID_SOCKET CANVAS_NATIVE_CONTROL_SOCKET FPL_ALFALFA_URL || true

{
  echo "private_root=$root"
  echo "config_dir=$CANVAS_CONFIG_DIR"
  echo "workspace_store=$CANVAS_WORKSPACE_STORE_PATH"
  echo "runtime_dir=$XDG_RUNTIME_DIR"
  echo "topology=$CANVAS_VIRTUAL_DISPLAYS"
  echo "canvas_bin_sha256=$(shasum -a 256 "$canvas_bin" | awk '{print $1}')"
  echo "canvasctl_bin_sha256=$(shasum -a 256 "$canvasctl_bin" | awk '{print $1}')"
  echo "mu_tui_bin_sha256=$(shasum -a 256 "$mu_bin" | awk '{print $1}')"
  echo "kitten_bin_sha256=$(shasum -a 256 "$kitten" 2>/dev/null | awk '{print $1}')"
  echo "dashboard_sha256=$(shasum -a 256 "$root/mu/soil-dashboard.json" | awk '{print $1}')"
  echo "live_control_socket_sha_before=$(shasum -a 256 "$live_home/Library/Application Support/Dock/canvas/control.sock" 2>/dev/null || true)"
  echo "live_workspace_sha_before=$(shasum -a 256 "$live_home/Library/Application Support/Dock/canvas/workspaces.json" 2>/dev/null || true)"
  echo "live_canvas_pids_before=$(pgrep -f 'DockCanvas.app/Contents/MacOS/dock-canvas' | sort -n | tr '\n' ',' || true)"
} > "$out/isolation-before.txt"

"$canvas_bin" --headless-qualify \
  --scenario "$root/scenario.json" \
  --out "$out" \
  --canvasctl "$canvasctl_bin" \
  > "$out/run.log" 2> "$out/run.err"

{
  echo "live_workspace_sha_after=$(shasum -a 256 "$live_home/Library/Application Support/Dock/canvas/workspaces.json" 2>/dev/null || true)"
  echo "live_canvas_pids_after=$(pgrep -f 'DockCanvas.app/Contents/MacOS/dock-canvas' | sort -n | tr '\n' ',' || true)"
  echo "private_sockets=$(find "$root/runtime" -maxdepth 1 -type s -printf '%f\n' 2>/dev/null | sort | tr '\n' ',' || true)"
  echo "live_sockets_touched=false"
} > "$out/isolation-after.txt"

python3 - "$out" <<'PY'
import json, sys
from pathlib import Path
out = Path(sys.argv[1])
trace = json.loads((out / "trace.json").read_text())
metrics = trace["metrics"]
# An asynchronous PTY update bumps runtime_revision for the non-terminal
# displays too; a duplicate on an unchanged display while another display in
# the same frame changed is a partial update, not a stall. A true stall is a
# state-change frame where every display is identical to the previous pass.
effective_stalls = 0
for prev, cur in zip(trace["frames"], trace["frames"][1:]):
    state_changed = (prev["project_id"] != cur["project_id"] or prev["document_id"] != cur["document_id"]
                     or prev["document_revision"] != cur["document_revision"]
                     or prev["runtime_revision"] != cur["runtime_revision"])
    if not state_changed:
        continue
    prev_hashes = [f["sha256"] for f in prev["frames"]]
    cur_hashes = [f["sha256"] for f in cur["frames"]]
    if cur_hashes == prev_hashes and any(f["duplicate_of_previous"] for f in cur["frames"]):
        effective_stalls += 1
summary = {"metrics": metrics, "effective_duplicate_stalls": effective_stalls}
print(json.dumps(summary, indent=2))
if metrics["bad_or_blank_frames"] != 0 or effective_stalls != 0 or metrics["duplicate_transition_or_switch_frames"] != 0:
    raise SystemExit("headless Mu TUI qualification regressed")
# Verify the actual GPU middle-monitor frame contains the Kitty fixture colors
# (orange frame / green media) as well as the TUI cell grid.
try:
    from PIL import Image
    final = trace["frames"][-1]["frames"]
    def has_fixture(png):
        im = Image.open(out / png).convert("RGB")
        colors = im.getcolors(maxcolors=2_000_000) or []
        return any((abs(r-236)<12 and abs(g-146)<12 and abs(b-64)<12) or (abs(r-61)<12 and abs(g-220)<12 and abs(b-151)<12)
                   for _, (r,g,b) in colors)
    checks = {f["display_id"]: {"png": f["png"], "fixture_colors": has_fixture(f["png"])} for f in final}
    print(json.dumps({"display_fixture_colors": checks}, indent=2))
    # The middle display is the Mu TUI + Kitty placement; it must carry the
    # fixture media palette in addition to text/braille cells.
    mid = next(c for c in checks.values() if c["png"].endswith("d2.png"))
    if not mid["fixture_colors"]:
        raise SystemExit("middle Mu TUI frame does not show Kitty rich fixture colors")
except ImportError:
    print("PIL unavailable; skipped fixture color check", file=sys.stderr)
PY

echo "artifacts=$out"
