# Canvas TV host layout — Watching page cleanup, 2026-12-20 23:26 PT

## Result: (b) Omi tile removed + (c) background-space layout EXECUTED and screenshot-verified; (a) "Shared infra" pill is a typed blocker (below). Page renamed "Watching · MRU" → "Mission control" (header now reads `MYCELIUM DESKTOP  PROJECT [Shared infra ▾]  Mission control · 5/9  Apps`).

Proof: `tv-host-layout-after.png` (23:26 PT, this dir; second frame 23:27 stable, owner_rev still 25384). Omi tile gone, Directors chart full column height (umie unclipped, legend visible), feed + chart inset with desktop background frame/gutter visible around both tiles.

## Mechanism (verified live via tvctl inspect on agora, read-only first)

- Host document (`data.document`): `id=shared-infra`, `project_id=shared-infra`, `revision=20261221062910`, 31 surfaces, 8 named pages + implicit overview = 9; `active_page=4` = Watching. `chrome={title:"hidden",canvas_padding:0,surface_gap:0}`, `background={kind:"theme"}`, `theme={source:"project"}`.
- Watching placements were: `watching-mru-list` {x.015,y.075,w.50,h.91}, `watching-agent-diagram` {x.53,y.075,w.455,h.47}, `watching-watch-note` {x.53,y.56,w.455,h.425}. Surface `watching-watch-note` content = mu_surface widget_id `watch-note` (rich_card, "Conversation · Omi").
- Why envelope removal failed: live snapshot already had only `[agent-diagram, mru-list]`, `removed:["watch-note"]` applied — but the document placement+surface remained, so host kept rendering the last watch-note payload in its tile. Tile existence/geometry is document-only; envelope controls widget payloads only.
- Geometry control = `workspace_import` of whole document (capabilities include `workspace_import`), CAS `expected_revision`=owner rev, `document.revision`=UTC timestamp, `activate:true`. Same path proven by `../direct-control/` (create/move/close) and `../app-switcher-20261220/tv_publish_apps.py` (merge-onto-live + preserved-check). Structural import reloads Mu WebViews (~seconds blank); content updates stay on `mu_surface_publish`.
- Envelope publishes do NOT move owner revision (loop published env_rev 7016→7028 at constant owner_rev 25383), so document CAS does not race the refresh loop.

## Executed change (single import, reversible)

Script: `tv_host_layout_apply.py` (this dir; copy at agora `~/tv_host_layout_apply.py`). It backs up live doc, preserved-checks every other page/surface/chrome/background/active_page, imports, re-inspects, screenshots.

- owner_rev 25383 → 25384, doc_rev 20261221062910 → 20261221072639, import ok, no error.
- Watching page → name "Mission control", placements only:
  - `watching-mru-list` {x:.035, y:.105, w:.455, h:.845}
  - `watching-agent-diagram` {x:.525, y:.105, w:.44, h:.845}
  - `watching-watch-note` placement dropped (surface kept in document for reversibility; envelope already excludes watch-note).
- Verify inspect: page/placements as above, envelope widgets `[agent-diagram, mru-list]` env_rev 7028 untouched, catalog selected still `shared-infra`.
- Backup: agora `~/tv-host-layout-backup.json` (sha256 prefix e3fc4000d2234952). Restore: `ssh agora 'python3 ~/tv_host_layout_apply.py --restore'` (re-imports backup, screenshots). Before/after shots on agora `~/tv-host-layout-{before,after,after2}.png`.
- Canvas app never force-stopped. No competing envelope published by this lane.

## (a) "PROJECT [Shared infra ▾]" pill — typed blocker

Header bar is TvActivity chrome, not document/envelope: pill = `catalog.selected_project=shared-infra` (catalog name "shared infra"; 26 projects incl. `mycelium`, `mycelium-program`, `jarvis` — no top-level/mission-control project exists). Document has no header-hide field; `chrome.title:"hidden"` already set and does not hide the bar. No known chrome key for it — did not guess-inject unknown fields into the live doc.

Ready-to-run options, in order of preference:
1. **APK chrome option (durable):** add e.g. `chrome.header:"hidden"|"desktop"` (or hide PROJECT pill when page is mission-control) in TvActivity, rebuild/sign/install. Needs APK lane; install wipes mu_surface_pages (republish envelope after, loop does this).
2. **Retarget project (coordinated, multi-writer):** import document with `id/project_id="mission-control"` (creates catalog entry; pill would read "Mission control"), rewrite all 31 surfaces' content `project_id/page_key` (`fpl/mission-control/project/<page>`), and retarget envelope producer (`tv_publish_envelope.py` + refresh loop page_key/project_id, watching-envelope-v2.json) in the same window, then republish envelope under new page_key. Risk: canonical shared-infra producer (rev6000 lane) may re-import shared-infra and flip selection back; needs that lane stood down first. Not safe to do unilaterally tonight.
3. **Switch to existing `mycelium` project document** (solver-wire/workspace-import-mycelium.json lineage): pill reads "mycelium", but that document lacks current Watching placements/envelope binding — same retarget work as (2) with a worse label. Not recommended.

## Warnings / state for parent

- **Refresh loop is dead**: no `refresh_loop.sh` process in sandbox; log last cycle 2026-12-21T07:24:36Z env_rev 7028. I did not kill it. Feed on TV is aging (3m+ at screenshot). Restart loop (it is compatible with new layout: publishes only agent-diagram+mru-list specs, removes watch-note) or accept stale feed.
- Agora `/tmp` over quota (disk quota exceeded on write) — scripts/shots kept in agora home.
- If any lane re-imports a canonical shared-infra document (merge_import / solver-wire / contact-2247 lineage), Watching placements revert to 3-tile layout. Durable fix: fold Mission-control placements into the canonical document builder.
- Inspect helpers left in this dir: `tv_inspect_layout.py`, `tv_inspect_catalog.py` (read-only; copies on agora `~/`).
