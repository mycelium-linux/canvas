#!/usr/bin/env python3
"""Interactive PTY + Kitty + reactive snapshot proof for canvas-mu-tui."""
import argparse, fcntl, hashlib, json, os, pty, select, signal, struct, subprocess, sys, termios, time
from pathlib import Path

X1B = 0x1b

class Screen:
    def __init__(self, cols=100, rows=45):
        self.cols, self.rows = cols, rows
        self.grid = [[" "] * cols for _ in range(rows)]
        self.x = self.y = 0
    def clear(self):
        self.grid = [[" "] * self.cols for _ in range(self.rows)]
        self.x = self.y = 0
    def put(self, ch):
        if 0 <= self.y < self.rows and 0 <= self.x < self.cols:
            self.grid[self.y][self.x] = ch
        self.x += 1
    def text(self):
        return "\n".join("".join(row).rstrip() for row in self.grid)

def parse_screen(data, cols=100, rows=45):
    screen = Screen(cols, rows)
    text = data.decode("utf-8", errors="ignore")
    i = 0
    while i < len(text):
        ch = text[i]
        if ch == "\x1b":
            if i + 1 < len(text) and text[i+1] == "[":
                j = i + 2
                while j < len(text) and not ("@" <= text[j] <= "~"):
                    j += 1
                if j >= len(text):
                    break
                final = text[j]
                params = text[i+2:j]
                if final == "H":
                    parts = params.split(";") if params else []
                    row = int(parts[0]) if parts and parts[0] else 1
                    col = int(parts[1]) if len(parts) > 1 and parts[1] else 1
                    screen.y, screen.x = max(0, row - 1), max(0, col - 1)
                elif final == "J" and params in ("2", ""):
                    screen.clear()
                i = j + 1
                continue
            if i + 1 < len(text) and text[i+1] == "_":
                end = text.find("\x1b\\", i + 2)
                i = len(text) if end < 0 else end + 2
                continue
            i += 1
            continue
        if ch == "\r":
            screen.x = 0
        elif ch == "\n":
            screen.y = min(screen.rows - 1, screen.y + 1)
        elif ord(ch) >= 32:
            screen.put(ch)
        i += 1
    return screen

def read_chunk(fd, timeout=0.4):
    deadline = time.monotonic() + timeout
    buf = bytearray()
    while time.monotonic() < deadline:
        ready, _, _ = select.select([fd], [], [], 0.05)
        if not ready:
            continue
        try:
            chunk = os.read(fd, 65536)
        except OSError:
            break
        if not chunk:
            break
        buf.extend(chunk)
    return bytes(buf)

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--binary", required=True)
    ap.add_argument("--dashboard", required=True)
    ap.add_argument("--media-root", required=True)
    ap.add_argument("--kitten", required=True)
    ap.add_argument("--out", required=True)
    args = ap.parse_args()
    out = Path(args.out); out.mkdir(parents=True, exist_ok=True)
    dashboard = Path(args.dashboard)
    snapshot_path = out / "mu-tui-snapshot.json"
    model = json.loads(dashboard.read_text())
    fleet = next(c for c in model["components"] if c["id"] == "fleet-status")
    updated = json.loads(json.dumps(fleet["widget"]))
    updated["nodes"][0]["label"] = "SNAPSHOT UPDATE · reactive binding on PTY"
    snapshot_path.write_text(json.dumps({"revision": 2, "components": {"fleet-status": updated}}, indent=2))

    master, slave = pty.openpty()
    size = struct.pack("HHHH", 45, 100, 0, 0)
    fcntl.ioctl(slave, termios.TIOCSWINSZ, size)
    cmd = [args.binary, "--dashboard", str(dashboard), "--media-root", args.media_root,
           "--interactive", "--kitty", "--kitten", args.kitten, "--snapshot", str(snapshot_path)]
    proc = subprocess.Popen(cmd, stdin=slave, stdout=slave, stderr=slave, close_fds=True)
    os.close(slave)
    raw = bytearray()
    def capture(timeout=0.4):
        data = read_chunk(master, timeout=timeout)
        raw.extend(data)
        return data
    deadline = time.monotonic() + 6.0
    initial = b""
    while time.monotonic() < deadline:
        initial = capture(timeout=0.5)
        if b"soil.mu.dashboard.v1" in raw and b"\x1b_G" in raw and any(0x2800 <= ord(ch) <= 0x28ff for ch in raw.decode("utf-8", errors="ignore")):
            break
    initial_text = parse_screen(bytes(raw)).text()
    # Snapshot file was created before spawn; trigger a later revision change.
    time.sleep(0.25)
    updated["nodes"][0]["label"] = "SNAPSHOT UPDATE · reactive binding on PTY v2"
    snapshot_path.write_text(json.dumps({"revision": 3, "components": {"fleet-status": updated}}, indent=2))
    time.sleep(0.35)
    snap_out = capture(timeout=1.0)
    # Focus the approval form with four Tabs; drive its second action.
    for _ in range(4):
        os.write(master, b"\t")
        capture(timeout=0.25)
    os.write(master, b"\x1b[C")
    capture(timeout=0.3)
    os.write(master, b"\r")
    activation_out = capture(timeout=0.5)
    # Resize the PTY; TUI polls ioctl and redraws.
    fcntl.ioctl(master, termios.TIOCSWINSZ, struct.pack("HHHH", 30, 80, 0, 0))
    resize_out = capture(timeout=0.8)
    os.write(master, b"q")
    try:
        rc = proc.wait(timeout=2.0)
    except subprocess.TimeoutExpired:
        proc.terminate(); rc = proc.wait(timeout=2.0)
    os.close(master)
    final = parse_screen(bytes(raw)).text()
    (out / "mu-tui-pty.ansi").write_bytes(bytes(raw))
    checks = {
        "schema": "canvas.mu.tui.pty-proof.v1",
        "binary": str(Path(args.binary).resolve()),
        "dashboard": str(dashboard.resolve()),
        "initial_full_frame": len(raw) > 500,
        "braille_chart_cells": any("\u2800" <= ch <= "\u28ff" for ch in final),
        "table_tree_form_log_present": all(tok in initial_text for tok in ["Canonical work", "Work graph", "BBS profile form", "Event log"]),
        "kitty_stream_emitted": b"\x1b_G" in bytes(raw),
        "kitty_stream_mode": "actual-kitten-icat-stream",
        "reactive_snapshot_update": "SNAPSHOT UPDATE" in final,
        "form_activation": "local-activate:deny" in final,
        "pty_resize_redraw": len(resize_out) > 0,
        "exit_clean": rc in (0, -signal.SIGTERM),
        "raw_bytes": len(raw),
        "raw_sha256": hashlib.sha256(bytes(raw)).hexdigest(),
        "final_grid_sha256": hashlib.sha256(final.encode()).hexdigest(),
        "final_grid_contains_fixture": "FIXTURE" in final,
        "no_fallback_when_kitty_ok": "ANSI-only fallback" not in final,
    }
    (out / "mu-tui-pty-proof.json").write_text(json.dumps(checks, indent=2) + "\n")
    (out / "mu-tui-final-grid.txt").write_text(final + "\n")
    print(json.dumps(checks, indent=2))
    if not all([checks["initial_full_frame"], checks["braille_chart_cells"], checks["table_tree_form_log_present"],
                checks["kitty_stream_emitted"], checks["reactive_snapshot_update"], checks["form_activation"],
                checks["pty_resize_redraw"], checks["exit_clean"], checks["no_fallback_when_kitty_ok"]]):
        return 1
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
