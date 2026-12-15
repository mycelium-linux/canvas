# Native UI scale and readable typography

Canvas keeps its type, spacing and radius tokens on one density factor. The
factor is the same contract the retired `canvas-winit` presenter exposed as
`--ui-scale`/`SOIL_UI_SCALE`, so a preference can move to the canonical Canvas
presenter without a second scale path.

## Preference

`SOIL_UI_SCALE` selects a finite factor in `0.5..=4.0`. The documented presets
are `1.0 / 1.25 / 1.5 / 2.0` = 100/125/150/200%. The explicit environment value
wins over `appearance.json` for this process; an absent or empty variable keeps
the configured density. A malformed or out-of-range value is reported rather
than silently replaced.

```sh
SOIL_UI_SCALE=1.5 canvas
```

This multiplier is composed with the display's own scale factor. It is not a
bitmap zoom: every widget still renders at the physical pixel resolution of the
window, so text grows by laying out larger rather than by resampling a smaller
frame.

## Source

Ported from soil `canvas-winit` commit
`3c56cd972883a3bd0525985f864bf9624821dc94`, recovered from the verified VFS
bundle `blake3:422b5d6e6231505bba411ca02d1a8b1f630afcefc01a3f3f569c0adf9595d3`.
The original presenter was removed from soil main in `19d1e35`; Canvas is the
canonical cross-platform owner, and `crates/canvas-core` already carries the
0.5..4.0 density clamp and the type-ramp tests this preference feeds.
