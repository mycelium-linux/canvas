# Canvas Hysteresis mobile canary

The mobile view is rendered by Soil Mu/UI, not a separate JavaScript dashboard.

- `mu_mobile.soil` consumes the same generated `SharedViewDocument` JSON as the
  native Canvas views. It uses `core/ui.soil` cards, badges, tables, empty
  states, a responsive 390px layout, `<details>` progressive disclosure and a
  CSS-only Margin / Agent / Share bottom sheet.
- `canvas-mobile-canary` is the Rust host. It owns only auth, ACL, argv and
  HTTP. It performs the FPL SSO authorization-code + PKCE flow, validates the
  principal through `https://sso.fpl.dev/userinfo`, enforces the configured
  scope ACL server-side, then invokes `soil-lang` with the authorized view JSON.
- No scripts are served. The page has `script-src 'none'` and works in WebKit.

## Run

```sh
cp docs/hysteresis-mobile-canary.example.json ~/.config/canvas-hysteresis/canary.json
chmod 600 ~/.config/canvas-hysteresis/canary.json
# put the real registered client_id/client_secret and normal-ingress redirect URI in the file

target/debug/canvas-mobile-canary \
  --bind 127.0.0.1:8898 \
  --config ~/.config/canvas-hysteresis/canary.json \
  --views ~/.config/dock/canvas/views/hysteresis \
  --soil-root /path/to/soil \
  --soil-lang /path/to/soil/target/release/soil-lang \
  --bundle-cmd /path/to/canvas/scripts/hysteresis-mobile-bundle.py
```

The optional `--bundle-cmd` adapter supplies live `desktop` and `project` views
from the proven Hysteresis projection. Without it the host retains the original
static view-file behavior. The adapter is read-only and is not a server.

The server refuses non-loopback binds. Ingress belongs to Frontdoor/Palisade.

## SSO client

The client must be registered at `https://sso.fpl.dev/register` with the exact
redirect URI served by the normal ingress. The canary supports PKCE and also
uses the registered client secret for the confidential token exchange. A real
mobile login requires an enrolled passkey or access to the owner's magic-link
mailbox; neither is fabricated by the canary.

## Server-side ACL

`canary.json` maps each view scope to allowed emails, companies, teams and an
optional resource id. The check is performed before the view JSON is assembled;
a denied scope never reaches Soil. A test-only `/test/session` endpoint exists
only with `--allow-test-session` and only from a loopback peer. It is for
qualification and is never enabled on the routed canary.

## Ingress status

The current qualified path is the existing tailnet Frontdoor behind Tailscale
Serve. The normal public ingress is blocked by the missing Geode Cloudflare
token and the unreachable Palisade route receiver; see the canary receipt.
