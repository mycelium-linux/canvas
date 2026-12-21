# Page switching + live editing — proof, 2026-12-21 00:20–00:27 PT

## Proven live on TV

Sequence (screenshots `tv-pageswitch2-{before,away,back,back2}.png`,
data `page-switch-import-proof.json`, script `page_switch_import_proof.py`):

- Before: owner_rev 25401, active_page 4 = Mission control, env_rev 7118,
  widgets [agent-diagram, desktops-card, mru-list, status-card, todos-card].
- Switch away (page-only workspace_import, preserved-check: only
  active_page+revision changed): owner_rev 25402, active_page 5 =
  Delivery & timeline, env_rev 7118, same widgets.
- Held away 55s (>1 refresh cycle): content-only publish landed unfocused,
  env_rev 7118→7119, owner_rev unchanged by publish. Refresh loop log:
  `publish True 25402 env_rev 7119 cycle 36s` at 08:25:46Z.
- Switch back: owner_rev 25403, active_page 4 Mission control, env_rev 7119,
  same widgets, screenshot renders mission control (not blank/error).
- After return +45s: env_rev 7120, then 7121 at 08:27:11Z. Loop never
  stopped, no publish failures, agents/editing unaffected.

Conclusion: switching pages does not blow up agents, tiles, or the envelope.
Producers keep publishing content-only (`mu_surface_publish`) to the watching
page_key regardless of active page; returning shows current state.

## Honest gaps

1. **No page-switch verb exists.** DPAD_RIGHT×6, PAGE_DOWN, CHANNEL_UP,
   BUTTON_R1, MEDIA_NEXT via adb keyevent: active_page never moved
   (`page_key_probe.py`). tvctl capabilities: workspace_read/import,
   session_*, arcade_resolve — no page command. Only switch path today is
   page-only `workspace_import`, which is structural: it moves owner_rev
   (+1 per switch) and per direct-control notes can dispose/reload Mu
   WebViews. In this proof tiles rendered fine 4s after each switch, but
   a dedicated APK/tvctl `page.set` verb (no document import, no WebView
   disposal) is the durable fix. Until then: page switches are coordinated
   single-writer imports, content publishes stay envelope-only.
2. **Producer per page_key: only `watching` exists.** Inspect shows
   `mu_surface_pages = ['watching']` only; other 8 pages have document
   placements but no live envelope producer, so they show static/stale
   content. `tv_publish_envelope.py` hardcodes watching. Durable shape:
   one fleet-supervised producer per page_key (watching, delivery,
   coverage, apps, …), each CAS-publishing only its envelope, layout
   imports rare/coordinated, renderer updates via spore generation.
3. Refresh loop is still a sandbox nohup (~36s cycles), not fleet-supervised.

## Rules going forward

- Content edits: envelope publish only, never workspace_import.
- Page switch / layout: single-writer import with preserved-check + backup
  (`tv-pageswitch-backup.json` on agora), screenshot after.
- Agents keep editing unfocused; active page is presentation, not a lock.
