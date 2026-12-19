# FireTV native widget/projection deprecation — legacy fallback freeze

Date: 2026-12-18 (finalized 2026-12-19Z). Status: **native widget/projection
path is frozen legacy fallback only; the live path is a Mu page implementing
`canvas.mu_surface@1` over the verified overlay/anycast/mTLS route.**

## Policy and markers

- New presentation belongs in a Mu page or a `canvas.mu_surface@1` typed data-in
  surface; do not add native widget types, renderers or workspace projections.
- Existing native renderers are `@Deprecated` and carry a `LEGACY native
  fallback … Frozen: bugfix-only` marker (package policy in
  `crates/canvas-android/android/dev/fpl/canvas/package-info.java`).
- The native projection adapter is frozen with the same marker in
  `crates/canvas-workspace/src/hysteresis_projection.rs`.
- `TvActivity` labels materialized `mu_surface` workspaces as `· Mu` and shows
  `Mu surface · direct WebView fallback (Wry unavailable FireOS API28 armv7)`.
  Legacy workspaces show `Legacy native fallback · not Mu`; the native path is
  never presented as Mu.
- `MuSurfaceHost.java` is the current `canvas.mu_surface@1` host (direct Android
  WebView fallback, identical bridge contract); it is not legacy code.

## Native widget/renderer and projection inventory

Every native type in the FireTV shell that renders or projects presentation
content is listed with the Mu kind it duplicates. Where no Mu page kind exists
yet, the row is an explicit migration gap rather than a silent duplicate.

| Native type / projection | File path | Duplicates Mu kind / contract | Current disposition |
| --- | --- | --- | --- |
| `TvActivity.StatusListView` | `crates/canvas-android/android/dev/fpl/canvas/TvActivity.java` | `soil.mu.status_list.v1`; `soil.mu.event_log.v1`; `canvas.widget.v2` `status_list`/`event_log` | Legacy fallback; frozen. Mu page renders status lists live. |
| `TvActivity.TrendView` | `crates/canvas-android/android/dev/fpl/canvas/TvActivity.java` | `soil.mu.plot.v1` `line`/`function`; `canvas.widget.v2` `time_series` | Legacy fallback; frozen. Mu page renders SVG line plots live. |
| `RankedBarView` | `crates/canvas-android/android/dev/fpl/canvas/RankedBarView.java` | `soil.mu.plot.v1` `bars`/`scatter`; `canvas.widget.v2` `ranked_bar` | Legacy fallback; frozen. Mu page renders bar plots live. |
| `RichCardView` | `crates/canvas-android/android/dev/fpl/canvas/RichCardView.java` | `soil.mu.rich_card.v1`; `canvas.widget.v2` `rich_card` | Legacy fallback; frozen. Mu page renders rich cards live. |
| `TvActivity.AnalogClockView` | `crates/canvas-android/android/dev/fpl/canvas/TvActivity.java` | `canvas.widget.v2` `clock` (analog) | Legacy fallback; frozen; Mu clock page kind gap. |
| `TvActivity` digital `TextClock` branch | `crates/canvas-android/android/dev/fpl/canvas/TvActivity.java` | `canvas.widget.v2` `clock` (digital) | Legacy fallback; frozen; Mu clock page kind gap. |
| `TvActivity.PdfSurface`, `PdfPageView`, `PdfViewport` | `crates/canvas-android/android/dev/fpl/canvas/TvActivity.java`, `PdfPageView.java`, `PdfViewport.java` | `asset` / PDF content kind (`SurfaceContent::Asset`) | Legacy fallback; frozen; Mu asset/PDF page kind gap. |
| `ConwaysView` | `crates/canvas-android/android/dev/fpl/canvas/ConwaysView.java` | `conways` content kind | Legacy fallback; frozen; retained toy workspace; Mu gap. |
| `TvActivity.BoidsView` (`boids`/`aquarium`) | `crates/canvas-android/android/dev/fpl/canvas/TvActivity.java` | `boids`, `aquarium` widget kinds | Legacy fallback; frozen; non-Mu media toy; Mu gap. |
| `TvActivity.SignalView` | `crates/canvas-android/android/dev/fpl/canvas/TvActivity.java` | `canvas.widget.v2` `signal_view`; native gfx signal/map/deck projections | Legacy fallback; frozen; Mu data-in/signal page gap. |
| `MapRasterLayer`, `MapFramePump` | `crates/canvas-android/android/dev/fpl/canvas/MapRasterLayer.java`, `MapFramePump.java` | `signal_view` `geo_map` / `SignalFrame::GeoMap` | Legacy fallback; frozen; Mu map page gap. |
| `StreamTileView` and main `VideoView` stream branch | `crates/canvas-android/android/dev/fpl/canvas/StreamTileView.java`, `TvActivity.java` | `stream` content kind | Legacy fallback; frozen; Mu media/stream surface gap. |
| `MattedVideoView` | `crates/canvas-android/android/dev/fpl/canvas/MattedVideoView.java` | matted `stream` content kind (`matte`) | Legacy fallback; frozen; Mu media/stream surface gap. |
| `LibraryView` | `crates/canvas-android/android/dev/fpl/canvas/LibraryView.java` | retained library/records workspace (Mu gallery/media cards gap) | Legacy fallback; frozen. |
| `RecordTile`, `ReferenceControls`, `RecordSounds` | `crates/canvas-android/android/dev/fpl/canvas/RecordTile.java`, `ReferenceControls.java`, `RecordSounds.java` | retained library/records workspace (Mu `media_card`/transport gap) | Legacy fallback; frozen. |
| `TvActivity` `scene`/text and unsupported placeholder | `crates/canvas-android/android/dev/fpl/canvas/TvActivity.java` | `scene`, `text`, unsupported content kinds | Legacy fallback; frozen; Mu page scene/text gap. |
| `hysteresis_projection::project` / `translate_surface` | `crates/canvas-workspace/src/hysteresis_projection.rs` | `fpl.hysteresis.workspace@1` Mu bundle → native `Widget`/layout; duplicated by `canvas.mu_surface@1` + Mu page | Legacy projection adapter; frozen. |
| `clock.rs`, `boids.rs`, `signals.rs`, `map_raster.rs`, `map_motion.rs`, `music.rs`, `assets.rs` native data producers | `crates/canvas-android/src/` | Native helpers consumed by the legacy renderers above (`clock`, `boids`/`aquarium`, `signal_view`/`geo_map`, library/music, PDF asset) | Legacy fallback helpers; frozen; migrate with their renderer. |

## Migration matrix

| Legacy path | Mu target | Current state | Removal gate |
| --- | --- | --- | --- |
| `hysteresis_projection.rs` + `StatusListView`/`TrendView`/`RankedBarView`/`RichCardView` | Live Mu page over `canvas.mu_surface@1` (`soil.mu.status_list.v1`, `soil.mu.plot.v1`, `soil.mu.rich_card.v1`, `canvas.widget.v2`) | **Proven on physical TV** (direct WebView fallback host; typed snapshot/delta + D-pad intents). Native path remains legacy fallback. | Remove legacy widgets after Mu pages cover retained workspaces and rollback target no longer depends on them. |
| `clock` analog/digital native views | Mu `canvas.widget.v2` `clock` page kind | Gap; retained legacy fallback | Remove after Mu clock page kind and TV proof. |
| PDF/asset native viewer (`PdfSurface` + helpers) | Mu asset/PDF page/viewer content | Gap; retained legacy fallback | Remove after Mu asset viewer parity on TV. |
| `conways`, `boids`/`aquarium`, `signal_view`/`geo_map`, `stream`/matted stream, library/records | Mu page kinds for toys, signal/map, media/stream, library/media cards | Gap; retained legacy fallback | Remove only after equivalent Mu page kinds are proven; no new native widgets in the interim. |
| `scene`/text/unsupported fallback | Mu page scene/text renderer | Gap; retained legacy fallback | Remove with native widget removal gate. |

## Verified vs not

- Verified: native renderers carry `@Deprecated`/frozen markers; projection
  adapter frozen; menu/badge labels never present native fallback as Mu; live
  Mu Gallery uses `MuSurfaceHost.java` + `canvas.mu_surface@1` on the physical
  FireTV.
- Not claimed: all retained legacy workspaces have been migrated; several rows
  above remain explicit Mu gaps scheduled for follow-up work, and the native
  gate itself is not deleted in this slice.
