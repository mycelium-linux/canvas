# Canvas mobile live Hysteresis dashboards — 2026-12-11

Working tailnet canary: **https://agora-one.tail5ba253.ts.net:8444/**

Deep links:

- Desktop: `https://agora-one.tail5ba253.ts.net:8444/?scope=desktop`
- Project: `https://agora-one.tail5ba253.ts.net:8444/?scope=project&project=verk-social-1`

## Route / owner verification

- Tailscale Serve: `agora-one.tail5ba253.ts.net:8444` → `https://127.0.0.1:443` (tailnet only).
- Existing inbound boundary: `mycelium-frontdoor` PID `3985733`, listening on `127.0.0.1:8443`.
- Mycelium route `canvas-mobile-canary` → `http://127.0.0.1:8898`.
- Live process: `/home/ajmwagar/.local/bin/canvas-mobile-canary` (sha256
  `68a19e153feae5ad4b91eb5f62be0a6637f35ba904a994fc47ec52502767da76`), PID in
  `/tmp/hysteresis-mobile-canary.pid`.
- `GET /health` through the canary URL: `200 {"auth":"FPL SSO","issuer":"https://sso.fpl.dev","ok":true}`.
- Anonymous `/` returns the FPL SSO sign-in page; anonymous `/api/views` returns `401`.
- No new public route, DNS, certificate, credential or ACL was added.
- Normal public FPL ingress is still the previously documented blocker
  (Cloudflare tunnel secret absent from Geode / Palisade receiver unreachable).
  This is **not** an SSO cutover claim.

## Existing app integration

No replacement app or second dashboard server was added. The existing
`canvas-mobile-canary` Rust host and `mu_mobile.soil` renderer were extended:

- `scripts/hysteresis-mobile-bundle.py` is a read-only adapter invoked by the
  existing canary only for `desktop` and `project`. It imports the proven
  `HysteresisLive` projection from
  `journals-first-cut-1211/integrations/jupyter/hysteresis_kernel.py`, which uses
  the existing paged `soil:records/scan` path against `fpl/avery/marbles`.
- `canvas-mobile-canary --bundle-cmd ...` replaces only the dynamic
  desktop/project view JSON with that live bundle. Mission/Resource static
  fixtures remain untouched for this slice.
- `mu_mobile.soil` now renders canonical `soil.mu.plot.v1` bars/line specs as
  mobile bar charts and typed tables, with the existing card/chrome system.
- The project selector is generated from the 29 canonical Marbles project IDs
  plus the exact child `verk-social-1`, with `fixture` labelled on non-live
  project metadata. Tapping a project navigates to the exact deep link.
- Project view has an explicit `← Desktop` back link; bottom navigation remains
  the existing Mission/Desktop/Project/Resource nav.
- Authenticated views send `Refresh: 15; url=...` and show `15s refresh` in the
  header. This is a bounded foreground page refresh; the scriptless canary does
  not claim a hidden-page pause/resume implementation. There is no WebSocket /
  realtime source in this host.

## Live data shown

Read at request time from the proven Hysteresis source:

- 29 canonical Marbles project IDs; 30 selector entries including the child.
- Desktop tree: FPL → Verk (27 issues) → Social-1 / `verk-social-1` (6 exact
  linked tasks).
- Parent Verk: 24 open, 3 blocked.
- Child `verk-social-1`: 6/6 declared Marbles IDs found; all 6 open.
- Child project metadata is **fixture-only / `live:false`** from the existing
  Mycelium model-project preset. The source line is available under
  “Source and freshness”; no freshness/count is copied into a static file.
- Child-specific status is not parent rollup; no keyword ownership is used.

## Mobile evidence

Chromium iPhone profile: 390×844 CSS px, DPR 3, touch enabled. Authenticated
screenshots use the canary's loopback-only `/test/session` ACL principal
(`avery@fpl.dev`, FPL, mycelium-program); real SSO completion remains
owner-gated. The actual canary URL above was separately verified for health,
anonymous login and 401 API denial.

| Screenshot | Evidence |
|---|---|
| `docs/screenshots/hysteresis-mobile-live-login-20261211.png` | actual tailnet URL, FPL SSO sign-in |
| `docs/screenshots/hysteresis-mobile-live-desktop-20261211.png` | live Desktop dashboard |
| `docs/screenshots/hysteresis-mobile-live-selector-20261211.png` | canonical project selector |
| `docs/screenshots/hysteresis-mobile-live-project-20261211.png` | Verk→Social-1 child dashboard |
| `docs/screenshots/hysteresis-mobile-live-project-table-20261211.png` | child dashboard typed table |

Browser assertions:

- Desktop: 3 cards, 42 live bar rows, selector contains Social-1.
- Project: 2 cards, 8 live bar rows, `← Desktop`, fixture labels and `6/6 found`.
- Tap selector → project deep link changed to
  `?scope=project&project=verk-social-1`.
- Tap `← Desktop` → `?scope=desktop`.
- `documentElement.scrollWidth <= clientWidth` at 390×844.
- No browser console errors.

## Tests

```sh
/home/ajmwagar/swiss-watch/jupyter-preview/venv/bin/python \
  scripts/test-hysteresis-mobile-bundle.py -v
# 3 passed
```

Compiled the existing canary source with `rustc` against cached crates (no full
workspace Cargo build):

```sh
rustc --edition 2024 -O crates/canvas/src/bin/canvas-mobile-canary.rs \
  -o /tmp/canvas-mobile-canary-new -L dependency=... --extern serde=... \
  --extern serde_json=... --extern base64=... --extern sha2=...
```

Route/API checks:

```text
GET https://agora-one.tail5ba253.ts.net:8444/health       200
GET https://agora-one.tail5ba253.ts.net:8444/            200 FPL SSO sign-in
GET https://agora-one.tail5ba253.ts.net:8444/api/views   401 unauthorized
```

The loopback test canary on `127.0.0.1:8897` was used only for authenticated
capture and is stopped after qualification; the routed canary on `8898` runs
without `--allow-test-session`.

## Preserved / not claimed

- Existing mobile routes and auth/ACL are preserved.
- No notebook iframe, raw HTML mockup, copied counts, or new dashboard registry.
- No fixture is presented as a live project; `verk-social-1` remains fixture-only.
- Normal public Canvas/Frontdoor SSO cutover is not claimed; the tailnet canary
  is the working URL.

## Performance before/after (measured)

| Measurement | Before | After |
|---|---:|---:|
| Warm desktop TTFB | 5.95 s | 0.126–0.168 s |
| Warm project TTFB | 5.96 s | 0.062–0.063 s |
| Browser desktop TTFB | — | 231.6 ms |
| Browser load complete | — | 303.5 ms |
| Desktop response bytes | 30,607 | 28,282 |
| Helper scan per request | 5.04 s desktop / 2.94 s project | not on warm requests |
| Soil desktop render | 0.28 s | 0.13 s warm process |
| Refresh behavior | full page `Refresh: 15` | one fragment fetch, scroll/details preserved |
| Cold empty cache | 8.33 s | 8.33 s gap |
| Cold with persisted cache | — | 0.406 s |

The cache is keyed by principal email + scope + project, single-flights misses,
serves stale-while-revalidate with explicit timestamps, caps at 64 entries and
persists mode 0600. Hidden pages pause requests; visibility resume refreshes once.
A true empty-cache cold request still performs the authorized records scan; that
remaining gap is reported rather than hidden.

Machine-readable evidence:
`docs/evidence/mobile-hysteresis-performance-20261211.json`.

After screenshots:

- `docs/screenshots/hysteresis-mobile-after-desktop-390-dark-20261211.png`
- `docs/screenshots/hysteresis-mobile-after-desktop-390-light-20261211.png`
- `docs/screenshots/hysteresis-mobile-after-project-390-dark-20261211.png`
- `docs/screenshots/hysteresis-mobile-after-project-360-light-20261211.png`
- `docs/screenshots/hysteresis-mobile-after-selector-390-20261211.png`
- `docs/screenshots/hysteresis-mobile-after-project-table-390-20261211.png`

Before: `docs/screenshots/hysteresis-mobile-before-desktop-390-20261211.png`.

## Session persistence fix (2026-12-12)

Root cause: the canary kept sessions only in process memory, so a restart/deploy
invalidated every app session. The unauthenticated root also rendered a manual
sign-in page, so even a valid IdP session still required a click. The callback
returned HTML instead of redirecting back to the app.

Fix: sessions now persist by random session id in
`~/.cache/canvas-hysteresis/sessions.json` mode 0600, with only email/subject/
claims/expiry. Expired sessions are pruned at startup and lookup. The cookie
remains host-only (no `Domain`), `Path=/`, `HttpOnly`, `Secure`,
`SameSite=Lax`, `Max-Age=3600`. The unauthenticated root now redirects to the
existing issuer through `/auth/login` without `prompt=login` or `max_age`, so an
existing IdP session can be reused; the callback redirects back to the requested
scope. Access/refresh tokens are not stored, logged, put in URLs, or placed in
localStorage.

Verified with the loopback ACL test principal (not a founder login):

- session before restart: 200
- session after process restart: 200
- logout: 200; old cookie redirects to login
- expired session: redirects to login
- other tenant: 403 page and API
- anonymous API: 401
- invalid callback: 400
- cookie attributes: host-only, Path=/, HttpOnly, Secure, SameSite=Lax, Max-Age=3600

Evidence: `docs/evidence/mobile-hysteresis-session-20261212.json`. Actual
founder SSO completion and Safari/PWA storage isolation remain unclaimed and
owner-gated.
