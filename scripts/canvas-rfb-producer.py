#!/usr/bin/env python3
"""Publish a read-only RFB framebuffer into Canvas's native video frame plane.

This is deliberately a *producer*, not a viewer window: it speaks the same
`video_frame_file` contract as canvas-media-edge (raw RGBA plus a "<w>x<h>"
sidecar, atomically replaced), so Canvas owns placement, chrome, focus and the
final Metal/wgpu upload. No RFB input is ever sent.

Only Raw encoding and the None security type are implemented. That is the
smallest honest client for a local, authenticated loopback tunnel: if the
server demands a password, this exits instead of guessing or storing one.
"""
from __future__ import annotations

import argparse
import os
import socket
import struct
import sys
import tempfile
import time
from pathlib import Path

RAW_ENCODING = 0
DESKTOP_SIZE = -223


def _recv_exact(sock: socket.socket, size: int) -> bytes:
    chunks: list[bytes] = []
    remaining = size
    while remaining:
        chunk = sock.recv(remaining)
        if not chunk:
            raise ConnectionError("RFB peer closed the connection")
        chunks.append(chunk)
        remaining -= len(chunk)
    return b"".join(chunks)


def _recv_u32(sock: socket.socket) -> int:
    return struct.unpack(">I", _recv_exact(sock, 4))[0]


def _send(sock: socket.socket, payload: bytes) -> None:
    sock.sendall(payload)


def negotiate(sock: socket.socket) -> tuple[int, int]:
    greeting = _recv_exact(sock, 12)
    if not greeting.startswith(b"RFB "):
        raise ConnectionError(f"not an RFB server: {greeting!r}")
    # Reply 3.8 regardless of the server's offer unless it is older.
    version = b"RFB 003.008\n" if greeting >= b"RFB 003.008\n" else greeting
    _send(sock, version)

    security_count = _recv_exact(sock, 1)[0]
    if security_count == 0:
        reason_len = _recv_u32(sock)
        reason = _recv_exact(sock, reason_len)
        raise ConnectionError(f"RFB server refused: {reason.decode(errors='replace')}")
    types = _recv_exact(sock, security_count)
    if 1 not in types:
        raise ConnectionError(
            "RFB server requires authentication; this producer only supports "
            "the None security type on an already-authorized loopback tunnel"
        )
    _send(sock, b"\x01")  # None

    if _recv_u32(sock) != 0:
        reason_len = _recv_u32(sock)
        reason = _recv_exact(sock, reason_len)
        raise ConnectionError(f"RFB security handshake failed: {reason.decode(errors='replace')}")

    _send(sock, b"\x01")  # ClientInit: shared, never disconnect another viewer
    width, height = struct.unpack(">HH", _recv_exact(sock, 4))
    _recv_exact(sock, 16)  # server pixel format
    name_len = _recv_u32(sock)
    _recv_exact(sock, name_len)
    if width == 0 or height == 0:
        raise ConnectionError("RFB server reported an empty framebuffer")
    return width, height


def configure(sock: socket.socket) -> None:
    # 32bpp true colour, little-endian. Byte order in the wire buffer is
    # B,G,R,unused; converting below is one pass over the row.
    pixel_format = struct.pack(
        ">BBBBHHHBBBxxx",
        32,  # bits per pixel
        24,  # depth
        0,  # little-endian
        1,  # true colour
        255,
        255,
        255,
        16,
        8,
        0,
    )
    _send(sock, b"\x00\x00\x00\x00" + pixel_format)
    _send(
        sock,
        struct.pack(">BxH", 2, 2)
        + struct.pack(">i", RAW_ENCODING)
        + struct.pack(">i", DESKTOP_SIZE),
    )


def request_update(sock: socket.socket, incremental: bool, width: int, height: int) -> None:
    _send(sock, struct.pack(">BBHHHH", 3, 1 if incremental else 0, 0, 0, width, height))


def read_update(sock: socket.socket, width: int, height: int, framebuffer: bytearray) -> tuple[bool, int, int]:
    """Read one FramebufferUpdate into `framebuffer`; return (resized, w, h)."""
    while True:
        message = _recv_exact(sock, 1)[0]
        if message == 0:  # FramebufferUpdate
            break
        if message == 1:  # SetColourMapEntries
            _recv_exact(sock, 3)
            count = struct.unpack(">H", _recv_exact(sock, 2))[0]
            _recv_exact(sock, count * 6)
            continue
        if message == 2:  # Bell
            continue
        if message == 3:  # ServerCutText
            _recv_exact(sock, 3)
            length = _recv_u32(sock)
            _recv_exact(sock, length)
            continue
        raise ConnectionError(f"unsupported RFB server message {message}")

    _recv_exact(sock, 1)  # padding
    rect_count = struct.unpack(">H", _recv_exact(sock, 2))[0]
    resized = False
    for _ in range(rect_count):
        x, y, w, h, encoding = struct.unpack(">HHHHi", _recv_exact(sock, 12))
        if encoding == DESKTOP_SIZE:
            width, height = w, h
            framebuffer[:] = bytearray(width * height * 4)
            resized = True
            continue
        if encoding != RAW_ENCODING:
            raise ConnectionError(f"server sent unsupported RFB encoding {encoding}")
        if x + w > width or y + h > height:
            raise ConnectionError("RFB rectangle exceeds the framebuffer")
        raw = _recv_exact(sock, w * h * 4)
        # BGRX (little-endian) -> RGBA. Canvas wants tightly packed RGBA8.
        for row in range(h):
            source = row * w * 4
            dest = ((y + row) * width + x) * 4
            for column in range(w):
                s = source + column * 4
                d = dest + column * 4
                framebuffer[d] = raw[s + 2]
                framebuffer[d + 1] = raw[s + 1]
                framebuffer[d + 2] = raw[s]
                framebuffer[d + 3] = 255
    return resized, width, height


def frame_root() -> Path:
    runtime = Path(os.environ.get("XDG_RUNTIME_DIR") or tempfile.gettempdir())
    return runtime / "dock" / "canvas" / "video-frames"


def publish(root: Path, source_id: str, width: int, height: int, framebuffer: bytearray) -> None:
    root.mkdir(parents=True, exist_ok=True)
    frame = root / f"{source_id}.rgba"
    size = root / f"{source_id}.size"
    temporary = root / f".{source_id}.{os.getpid()}.tmp"
    with open(temporary, "wb", buffering=0) as output:
        output.write(framebuffer)
    os.replace(temporary, frame)
    size_tmp = root / f".{source_id}.{os.getpid()}.size"
    size_tmp.write_text(f"{width}x{height}", encoding="ascii")
    os.replace(size_tmp, size)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=15901)
    parser.add_argument("--source-id", default="agora-stellaris")
    parser.add_argument("--fps", type=float, default=8.0)
    parser.add_argument("--once", action="store_true")
    args = parser.parse_args()
    if not (0.5 <= args.fps <= 30.0):
        parser.error("--fps must be within 0.5..30")

    interval = 1.0 / args.fps
    while True:
        try:
            with socket.create_connection((args.host, args.port), timeout=8) as sock:
                sock.settimeout(15)
                width, height = negotiate(sock)
                configure(sock)
                framebuffer = bytearray(width * height * 4)
                request_update(sock, False, width, height)
                last_publish = 0.0
                while True:
                    resized, width, height = read_update(sock, width, height, framebuffer)
                    now = time.monotonic()
                    if resized or now - last_publish >= interval:
                        publish(frame_root(), args.source_id, width, height, framebuffer)
                        last_publish = now
                        if args.once:
                            return 0
                    request_update(sock, True, width, height)
        except (ConnectionError, OSError, socket.timeout) as error:
            print(f"canvas-rfb-producer: {error}; reconnecting", file=sys.stderr)
            time.sleep(1.0)


if __name__ == "__main__":
    raise SystemExit(main())
