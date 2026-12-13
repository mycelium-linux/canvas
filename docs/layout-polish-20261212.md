# FireTV Canvas layout polish

## Viewport
Physical 3840x2160 @ 320 dpi (2.0); FireTV override 1920x1080 -> 960x540 dp.
No overscan crop. Canvas adds a 3% safe inset. The game stream is a separate
Moonlight Game activity; Cemu is 16:9 and is not stretched by Canvas.

## Changes
- Shared `fpl-gfx` TaskDeck (`c40a801`): count-aware 1/2-column grid, 16:9 cards,
  safe area, title-first type hierarchy, stronger focus ring, dynamic navigation.
- Rebuilt native lib and Java APK `0.1.71-layout` (versionCode 72).
- Restored the missing shared `voice_popup` module so the Android lib builds.
- Restored the single Cemu game workspace after the 3-card grid test.

## Verified
- 720p, 1080p, 4K, and 16:10 Studio-like viewports.
- Three-card legal catalog grid and D-pad focus movement.
- Before/after screenshots and APK SHA-256 in
  `docs/receipts/layout-polish-20261212/`.
