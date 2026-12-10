# Hysteresis mobile canary — 2026-12-10

## Working URL

```
https://agora-one.tail5ba253.ts.net:8444/
```

Reachable from an authorized mobile device on the existing Tailscale tailnet.
No public listener, no Tailscale Funnel, no DNS mutation.

## Auth / exposure

- `tailscale serve status` reports `(tailnet only)` for port `8444`.
- `tailscale funnel status` has no Funnel route.
- `ss` shows `8444` only on `100.80.85.86%tailscale0` and its IPv6 tailnet
  address; there is no `0.0.0.0:8444` listener.
- TLS is a valid Let's Encrypt certificate:
  ```
  subject=CN=agora-one.tail5ba253.ts.net
  issuer=C=US, O=Let's Encrypt, CN=YE1
  notBefore=Oct 23 20:54:52 2026 GMT
  notAfter=Jan 21 20:54:51 2027 GMT
  ```
- The app sits behind the existing Frontdoor, not a second proxy:
  ```
  https://agora-one.tail5ba253.ts.net:8444
  |-- / proxy https+insecure://127.0.0.1:443
  ```
  Frontdoor route `canvas-mobile-canary` forwards to `http://127.0.0.1:8896`.
- No public data exposure. Tailnet identity is the auth boundary; the loopback
  app has no anonymous public listener.

## App

- `canvas-mobile-canary` serves the embedded Mu-style mobile shell from
  `crates/canvas-web/mobile/`.
- It reads the same generated `SharedViewDocument` files as the native Canvas:
  `~/.config/dock/canvas/views/hysteresis/{mission-control,desktop,project,resource}.json`.
- `390×844` viewport, device pixel ratio 3, iPhone mobile UA.
- Compact bottom navigation: Mission / Desktop / Project / Resource.
- Progressive disclosure: long status lists show 3 rows initially, event logs 4,
  with “Show N more”.
- Margin / Agent / Share is a real mobile sheet with tabs, opened from the
  header. Agent shows the observed route; Margin shows notes or explicit
  `No data`; Share shows inherited ACL/review-only/no-publish authority.
- No mockup data. Unavailable metrics remain `NoData`.
- Frontend console errors: `[]`.

## Health

```
$ curl -sS https://agora-one.tail5ba253.ts.net:8444/health
{"auth":"Frontdoor/Tailscale","missing":[],"ok":true,"views":4}
```

```
$ curl -sS https://agora-one.tail5ba253.ts.net:8444/api/views
missing []
widgets {'desktop': 4, 'mission_control': 4, 'project': 5, 'resource': 4}
```

## Screenshots

All are actual Chromium mobile-emulation captures of the external HTTPS URL,
390×844 @3x.

- `docs/screenshots/hysteresis-mobile-mission-control-20261210.png`
  sha256 `fdf494e38bbfdc1706db813ea40093fdc7cbbd86cf49bbfea5e234d37e5956e4`
- `docs/screenshots/hysteresis-mobile-desktop-20261210.png`
  sha256 `b6c3e87bdeb150485d7c863e3e4fc7ea05314ea30ef3904abf9bd4398862ceb4`
- `docs/screenshots/hysteresis-mobile-project-20261210.png`
  sha256 `dc4950a5fb808fff7b54e62bb9db30ee1106e209918ec2f15af639734d7bbafa`
- `docs/screenshots/hysteresis-mobile-resource-20261210.png`
  sha256 `8b1f9e60560dd4ff0d6bfa01f972359a6b088203776108ef62ec92e13a938959`
- `docs/screenshots/hysteresis-mobile-sheet-margin-20261210.png`
  sha256 `820b03cb379100ada8fcb740f8c666d34e8db45536ce23eac98354d80d4d31d0`
- `docs/screenshots/hysteresis-mobile-sheet-agent-20261210.png`
  sha256 `0df97017b00d7f5a4338682fc54d9637b17a37cb6762da41489b305f6633e6e5`
- `docs/screenshots/hysteresis-mobile-sheet-share-20261210.png`
  sha256 `f126304842ea2fb7844b761e1c6993f4aaf7923add8ec03e4597c2e81e0be3c3`

## Changes made for canary

- Frontdoor `~/.mycelium/frontdoor/routes.json` gained one route:
  `canvas-mobile-canary` with hosts
  `agora-one.tail5ba253.ts.net` and `agora-one.tail5ba253.ts.net:8444`,
  upstream `http://127.0.0.1:8896`.
  Backup: `routes.json.bak-canvas-mobile-<timestamp>` in the same directory.
- Existing Tailscale Serve 8444 was broken (`http://…:8443` → 502 against a TLS
  Frontdoor). It now points at `https+insecure://127.0.0.1:443`.
- No new DNS record, no new certificate request, no public route, no credential
  change.

## Rollback

1. Stop the loopback app:
   `kill <canvas-mobile-canary pid>`.
2. Restore the Frontdoor routes backup.
3. `sudo tailscale serve --https=8444 off` or restore the previous 8444 target.
