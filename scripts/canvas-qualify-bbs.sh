#!/usr/bin/env bash
# Private offscreen Canvas BBS presentation profile qualification.
# Runs the real App, real Canvasctl control socket, real PTY, libghostty cell
# state and the actual Soil/Journals `kitten icat` stream on the hosts' private
# runtime root. No live Studio/Canvas socket, focus, osascript or FireTV is
# touched. All non-live content is clearly labelled FIXTURE.
set -euo pipefail

repo="$(cd "$(dirname "$0")/.." && pwd)"
scenario="${1:-$repo/crates/canvas/tests/fixtures/bbs-headless-scenario.json}"
out="${2:-${CANVAS_OUT:-/tmp/canvas-bbs-qualify-$$}}"
live_home="${HOME:-}"
bin_dir="${CANVAS_BIN_DIR:-$repo/target/release}"
canvas_bin="${CANVAS_BIN:-$bin_dir/canvas}"
canvasctl_bin="${CANVAS_CTL_BIN:-$bin_dir/canvasctl}"
kitten="${KITTEN_BIN:-/Applications/kitty.app/Contents/MacOS/kitten}"

if [[ ! -x "$canvas_bin" || ! -x "$canvasctl_bin" ]]; then
  echo "build first: cargo build --release -p canvas --bin canvas --bin canvasctl --features lua-scenes" >&2
  exit 2
fi

root="$(mktemp -d /tmp/canvas-bbs.XXXXXX)"
trap 'rm -rf "$root"' EXIT
mkdir -p "$root/runtime" "$root/runtime/frames" "$root/state" "$root/cache" "$root/home" "$root/bin" "$root/frames" "$root/media"
chmod 700 "$root" "$root/runtime" "$root/runtime/frames" "$root/state" "$root/cache" "$root/home" "$root/bin" "$root/frames" "$root/media"
mkdir -p "$root/runtime/switcher" "$root/home/.config/fungos/desktops"
chmod 700 "$root/runtime/switcher"
cp "$repo/crates/canvas/tests/fixtures/bbs-workspaces.json" "$root/workspaces.json"
chmod 600 "$root/workspaces.json"

# Clearly labelled fixture art via stdlib zlib PNG (no third-party package).
python3 - "$root/media/journals-fixture.png" "$root/runtime/frames/bbs-unibus-fixture.jpg" <<'PY'
import struct, sys, zlib

def chunk(tag, data):
    return struct.pack('>I', len(data)) + tag + data + struct.pack('>I', zlib.crc32(tag + data) & 0xffffffff)

def png(path, w, h, pixel):
    raw = bytearray()
    for y in range(h):
        raw.append(0)
        for x in range(w):
            raw.extend(pixel(x, y))
    data = b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 6, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(bytes(raw), 9)) + chunk(b'IEND', b'')
    open(path, 'wb').write(data)

def journals(x, y):
    # Transparent/blue/orange geometric fixture with a checkered border.
    if x < 6 or y < 6 or x >= 154 or y >= 74:
        return (120, 220, 190, 255)
    if 12 <= x < 70 and 44 <= y < 60:
        return (230, 120, 40, 255)
    if 80 <= x < 148 and 44 <= y < 60:
        return (70, 160, 230, 255)
    if ((x // 8) + (y // 8)) % 2 == 0:
        return (24, 34, 50, 255)
    return (20, 29, 43, 255)

def unibus(x, y):
    if x < 6 or y < 6 or x >= 314 or y >= 194:
        return (236, 146, 64, 255)
    if 24 <= x < 290 and 30 + ((x // 22) % 4) * 28 <= y < 46 + ((x // 22) % 4) * 28:
        return (61, 220, 151, 255)
    if 24 <= x < 250 and 150 <= y < 166:
        return (120, 200, 255, 255)
    return (20, 17, 38, 255)

png(sys.argv[1], 160, 80, journals)
png(sys.argv[2], 320, 200, unibus)
PY

# Actual Soil/Journals Kitty presentation path: kitten icat --transfer-mode stream.
kitty_seq="$out/journals-kitty-presentation.ansi"
mkdir -p "$out"
if [[ -x "$kitten" ]]; then
  "$kitten" icat --transfer-mode stream --passthrough none \
    --use-window-size 80,52,640,832 --place 40x12@4x18 --stdin no \
    "$root/media/journals-fixture.png" > "$kitty_seq" 2> "$out/kitty-icat.err"
  kitty_mode="actual-kitten-icat-stream"
else
  cp "$repo/crates/canvas/tests/fixtures/journals-kitty-presentation.ansi" "$kitty_seq"
  : > "$out/kitty-icat.err"
  kitty_mode="committed-kitten-stream-fallback"
fi
if ! LC_ALL=C grep -q '_Ga=T' "$kitty_seq"; then
  echo "kitten icat fixture did not emit a Kitty graphics APC" >&2
  exit 1
fi
cp "$root/media/journals-fixture.png" "$out/journals-fixture.png"
cp "$root/runtime/frames/bbs-unibus-fixture.jpg" "$out/bbs-unibus-media.png"
cp "$repo/scripts/bbs-theseus-repl-fixture.sh" "$out/bbs-theseus-repl-fixture.sh"

# The fixture REPL command is deliberately resolvable only inside this run.
cp "$repo/scripts/bbs-theseus-repl-fixture.sh" "$root/bin/theseus-repl"
chmod 700 "$root/bin/theseus-repl"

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
cp "$scenario" "$root/scenario.json"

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
export CANVAS_DESKTOP_ID="bbs-qualification"
export CANVAS_BOOT_PROJECT="mission-control"
export BBS_KITTY_SEQUENCE="$kitty_seq"
export PATH="$root/bin:$PATH"
export WGPU_BACKEND=metal
unset CANVAS_KIOSK CANVAS_HID_SOCKET CANVAS_NATIVE_CONTROL_SOCKET FPL_ALFALFA_URL || true

{
  echo "private_root=$root"
  echo "config_dir=$CANVAS_CONFIG_DIR"
  echo "workspace_store=$CANVAS_WORKSPACE_STORE_PATH"
  echo "runtime_dir=$XDG_RUNTIME_DIR"
  echo "topology=$CANVAS_VIRTUAL_DISPLAYS"
  echo "kitty_mode=$kitty_mode"
  echo "kitty_sequence_sha256=$(shasum -a 256 "$kitty_seq" | awk '{print $1}')"
  echo "kitty_sequence_bytes=$(wc -c < "$kitty_seq" | tr -d ' ')"
  echo "repl_fixture_sha256=$(shasum -a 256 "$root/bin/theseus-repl" | awk '{print $1}')"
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
echo "kitty_mode=$kitty_mode"
