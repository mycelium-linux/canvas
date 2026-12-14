#!/usr/bin/env python3
"""Refresh approved public traffic-camera stills into Canvas `live_image` frames.

The source catalog is Panopticon's reviewed WSDOT registry. Only exact HTTPS
image URLs on the reviewed host are accepted; no discovery, no redirects to a
new host, no credentials, no historical archive. Each refresh atomically
replaces one latest frame, matching the published `rights.retention:
latest_frame_only` record.
"""
from __future__ import annotations

import argparse
import os
import tempfile
import sys
import time
import urllib.parse
import urllib.request
from pathlib import Path

# Reviewed registry entries (Panopticon camera-source-registry.md).
CAMERAS = {
    "wsdot-1003": (
        "I-5 at MP 3.2: Main St",
        "https://images.wsdot.wa.gov/sw/005vc00320.jpg",
    ),
    "wsdot-1004": (
        "I-5 at MP 127.5: SB/SR 512 Interchange",
        "https://images.wsdot.wa.gov/ORFlow/005vc12750.jpg",
    ),
}
ALLOWED_HOST = "images.wsdot.wa.gov"
MAX_BYTES = 2 * 1024 * 1024


def frame_root() -> Path:
    # `live_image` resolves under Canvas's durable runtime root, unlike the
    # volatile `live_video` frame plane. Honor the same override Canvas uses.
    if configured := os.environ.get("CANVAS_CONFIG_DIR"):
        return Path(configured) / "frames"
    home = Path.home()
    if sys.platform == "darwin":
        return home / "Library/Application Support/Dock/canvas/frames"
    state = Path(os.environ.get("XDG_STATE_HOME") or home / ".local/state")
    return state / "dock/canvas/frames"


def fetch(url: str) -> bytes:
    parsed = urllib.parse.urlsplit(url)
    if parsed.scheme != "https" or parsed.hostname != ALLOWED_HOST:
        raise ValueError(f"refusing unreviewed camera host: {parsed.hostname}")
    request = urllib.request.Request(url, headers={"User-Agent": "canvas-public-camera/1"})
    with urllib.request.urlopen(request, timeout=15) as response:
        if response.status != 200:
            raise ValueError(f"camera returned HTTP {response.status}")
        body = response.read(MAX_BYTES + 1)
    if len(body) > MAX_BYTES or not body.startswith(b"\xff\xd8"):
        raise ValueError("camera response is not a bounded JPEG")
    return body


def publish(root: Path, source_id: str, body: bytes) -> None:
    root.mkdir(parents=True, exist_ok=True)
    target = root / f"{source_id}.jpg"
    temporary = root / f".{source_id}.{os.getpid()}.tmp"
    with open(temporary, "wb", buffering=0) as output:
        output.write(body)
    os.replace(temporary, target)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--once", action="store_true")
    parser.add_argument("--refresh-secs", type=int, default=300)
    args = parser.parse_args()
    if not 60 <= args.refresh_secs <= 3600:
        parser.error("--refresh-secs must be within 60..3600")
    root = frame_root()
    while True:
        for source_id, (_, url) in CAMERAS.items():
            try:
                publish(root, source_id, fetch(url))
                print(f"canvas-public-camera: {source_id} refreshed", flush=True)
            except Exception as error:  # keep the other feed alive
                print(f"canvas-public-camera: {source_id}: {error}", flush=True)
        if args.once:
            return 0
        time.sleep(args.refresh_secs)


if __name__ == "__main__":
    raise SystemExit(main())
