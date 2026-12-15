# Hysteresis pages and independently addressable Mu surfaces — 2026-12-15

Extends the existing FPL SSO / Soil Mu mobile canary without replacing the app
or adding a second dashboard backend.

## What changed

- `crates/canvas-web/mobile/mu_mobile.soil` renders a shared Polybar (canonical
  desktop / space / project breadcrumb + page tabs), the existing bottom Dock
  and Margin/Agent/Share sheet, and only the active page's surfaces.
  Each surface is wrapped in a stable `surface-<id>` element; the page wrapper
  carries `data-page` and the canonical
  `data-page-key` computed by `lib/hysteresis.soil` (`hysteresis/page-key`).
- `scripts/hysteresis-mobile-bundle.py` adds two pages per live scope:
  `overview` and `activity`, plus a real `agents` surface read read-only from
  `theseus.agent.v1` (`soil:records/scan`, book `soil`), with explicit
  unavailable states.
- `canvas-mobile-canary` passes `page` query selection to Soil and loads the
  shared Soil Hysteresis policy module when present in `--soil-root`.
- `live.js` swaps the Polybar with the live region and continues to pause the
  15s refresh while the page is hidden. Hidden pages are not rendered and have
  no surface nodes in the DOM (visible-first lazy page selection).
- Existing auth/ACL/SSO/session persistence is unchanged. No live Studio,
  osascript, focus change, or TV action is performed by this slice.

## Canonical hysteresis.myc delivery (2026-12-15)

- The canary is served at `https://hysteresis.myc/` through the existing
  Mycelium frontdoor/TLS route. Anonymous requests redirect to FPL SSO; `/api/*`
  requires the session. The dedicated OAuth client callback is
  `https://hysteresis.myc/auth/callback` (registered via the issuer's DCR
  endpoint). Founder passkey/magic-link completion remains owner-gated.
- Surfaces now carry both `data-surface="<id>"` and the canonical Soil
  `data-surface-key` (`hysteresis/surface-key`), alongside `data-page` and
  `data-page-key` (`hysteresis/page-key`). Native Canvas and web therefore share
  the same desktop/project/space/page/surface identity tuple.
- The bundle resolves `hysteresis_kernel.py` from `HYSTERESIS_KERNEL_PATH`, or
  from `SOIL_ROOT`/`HYSTERESIS_SOIL_ROOT` `integrations/jupyter`, so deployment
  uses the reconciled Soil release branch (`a94245fe`, PR #93) rather than a
  pinned worktree path.
- Fixed a one-argument `field` call in `mu/polybar` that broke views without
  `pages` (e.g. `mission_control`).
