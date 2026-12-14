#!/usr/bin/env bash
# Private offscreen Canvas qualification on the host GPU.
# No AppKit window, live control socket, live workspace store, focus or display
# server is touched. Set CANVAS_OUT to choose the artifact directory.
set -euo pipefail

repo="$(cd "$(dirname "$0")/.." && pwd)"
scenario="${1:-$repo/crates/canvas/tests/fixtures/studio-headless-scenario.json}"
out="${2:-${CANVAS_OUT:-/tmp/canvas-headless-qualify-$$}}"
live_home="${HOME:-}"
bin_dir="${CANVAS_BIN_DIR:-$repo/target/release}"
canvas_bin="${CANVAS_BIN:-$bin_dir/canvas}"
canvasctl_bin="${CANVAS_CTL_BIN:-$bin_dir/canvasctl}"
undergrowth="${CANVAS_UNDERGROWTH:-$repo/config/appearance/undergrowth.png}"

if [[ ! -x "$canvas_bin" || ! -x "$canvasctl_bin" ]]; then
  echo "build first: cargo build -p canvas --bin canvas --bin canvasctl --features lua-scenes" >&2
  exit 2
fi

root="$(mktemp -d "${TMPDIR:-/tmp}/canvas-qualify.XXXXXX")"
trap 'rm -rf "$root"' EXIT
mkdir -p "$root/runtime" "$root/state" "$root/cache" "$root/home" "$root/frames"
chmod 700 "$root" "$root/runtime" "$root/state" "$root/cache" "$root/home" "$root/frames"
mkdir -p "$root/runtime/switcher" "$root/home/.config/fungos/desktops"
chmod 700 "$root/runtime/switcher"
cp "$repo/crates/canvas/tests/fixtures/studio-headless-workspaces.json" "$root/workspaces.json"
chmod 600 "$root/workspaces.json"

# Exact Studio wall: 1920x1200 @0,0 + 1920x1200 @1920,0 + 1200x1920 @3840,0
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
# Deterministic full-res wallpaper fixture for the image-workspace arm.
cp "$undergrowth" "$root/undergrowth.png"
chmod 600 "$root/undergrowth.png"

# Resolve the token in the scenario to the private file path.
sed "s#UNDERGROWTH#$root/undergrowth.png#g" "$scenario" > "$root/scenario.json"

mkdir -p "$out"
out="$(cd "$out" && pwd)"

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
export CANVAS_DESKTOP_ID="studio-qualification"
export CANVAS_BOOT_PROJECT="eval"
export CANVAS_QUALIFY_PRELOAD_UNDERGROWTH="$root/undergrowth.png"
export WGPU_BACKEND=metal
unset CANVAS_KIOSK CANVAS_HID_SOCKET CANVAS_NATIVE_CONTROL_SOCKET FPL_ALFALFA_URL || true

# Isolation receipt before the run.
{
  echo "private_root=$root"
  echo "config_dir=$CANVAS_CONFIG_DIR"
  echo "workspace_store=$CANVAS_WORKSPACE_STORE_PATH"
  echo "runtime_dir=$XDG_RUNTIME_DIR"
  echo "topology=$CANVAS_VIRTUAL_DISPLAYS"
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

echo "artifacts=$out"
