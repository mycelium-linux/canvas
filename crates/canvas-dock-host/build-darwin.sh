#!/bin/sh
# U59a host darwin cross-build (bob boat.dev ONLY — never cargo on
# Studio/fleet). Proven 2026-12-28 on bx_grsnebn9: Mach-O arm64
# 6,317,792 bytes, sha256 e4897de70a42d88c6c66066b1cf909e9f373d4f72df232ba477c7ceb48b7a9c4
set -eu
cd "$(dirname "$0")"
# 1. zig 0.14.1 (stubs wrapper expects this exact path)
if [ ! -x /tmp/zig-x86_64-linux-0.14.1/zig ]; then
  (cd /tmp && curl -sSL -o zig.tar.xz \
    https://ziglang.org/download/0.14.1/zig-x86_64-linux-0.14.1.tar.xz \
    && tar xf zig.tar.xz)
fi
# 2. Framework stubs (Metal/QuartzCore/IOSurface/WebKit/... 32 fw)
#    from ~/workspace/selector-engine-20261225/host/make_stubs.py
python3 "${MAKE_STUBS:-$HOME/u59a/make_stubs.py}"
# 3. Linker = stub cc wrapper (filters cc-rs flags zig rejects)
mkdir -p .cargo
printf '[target.aarch64-apple-darwin]\nlinker = "%s/selector-host/stubs/cc"\n' \
  "$HOME" > .cargo/config.toml
rustup target add aarch64-apple-darwin 2>/dev/null || true
CC_aarch64_apple_darwin="$HOME/selector-host/stubs/cc" \
  cargo build --release --target aarch64-apple-darwin
file target/aarch64-apple-darwin/release/canvas-mu-host
sha256sum target/aarch64-apple-darwin/release/canvas-mu-host
