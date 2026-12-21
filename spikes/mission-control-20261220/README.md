# Org chart v2 + Mission control live feed — deployed to TV 2026-12-20 23:13–23:21 PT

## Live on TV (screenshot tv-mission7.png, 23:21 PT)
- Mission control live feed (mru-list): signal only — @Avery + @Muse LIVE
  voice call (now), dispatches (org v2, GOAT, Geode, boat, session
  transform), commit c77c504, working agents, blocked director. Relative
  time (now/5m ago), color-coded short identity codes (TMH-ac, MU-org),
  compact Linear/Notion rows, entry animation. Noise (failed/idle
  heartbeats) filtered out.
- Directors org chart (agent-diagram): Avery·Muse root top-center, all
  5 directors visible (asset-library, kurts-law, mycelium, s22-fungos,
  umie), host color accent + legend, FLIP movement animation keyed by
  node id. Directors-only in tile; active agents are in the feed.
  Zoom-out spec spec-orgchart-v2-all-desktops.json groups directors by
  desktop (live desktops: FPL, Mycelium, Personal; only Mycelium
  assignable from identity.context, rest "desktop not recorded" —
  directors have no desktop/description field live, checked
  directors_list/get/inspect; description from identity context/sprint).
- Refresh loop RUNNING in Muse sandbox (refresh_loop.sh, pid 70397 at
  23:18 PT): parallel MCP agents/directors/desktops fetch, build specs,
  CAS publish to TV. Cycle 36s + 20s sleep ≈ 56s. Log refresh-loop.log
  (env_rev 7013→7016→7019→7023). Signal entries in signal-events.json
  are curated dispatch/commit/presence records; agent/director entries
  are live MCP data each cycle.

## Deploy path (what actually worked)
- Renderer: patch-orgchart-v2.py onto exact live mu-widget.js/.html
  assets (from canary 8898), installed as hysteresis spore generation on
  agora (soil-spore lock/check + loam install, digest changes each cut);
  TV fetches spore 8899. Canary binary NOT rebuilt (bob shim still owed
  to restore spore==canary invariant; caption commit 8e71e0e not in
  origin). Batty/pris spore copies not yet re-synced.
- Spec validator is strict typed: kind must be network_topology, unknown
  fields rejected (host_colors/layout), node detail ≤128 bytes. Org data
  encoded in detail as org|parent|kind|description|project|host;
  renderer decodes. Publish must use exact live snapshot envelope
  (tv_publish_envelope.py), CAS expected_revision, other widgets verbatim.
- Force-stopping Canvas app emptied mu_surface_pages in inspect; full
  envelope republish from contact-2247 watching.json restored it.
  Do not force-stop again.

## Identity icons
- Deterministic profile-photos project NOT found: GitHub
  FuturePresentLabs/{profile-photos,avatars,fpl-auth,mycelium} all
  "Repository not found" via SSH (no access or wrong name — Avery to
  add Muse / name the repo; never create). No identicon/deterministic
  avatar code in agora ~/src; FPL Auth (~/src/fpl-auth) has no
  avatar/profile-picture surface (grep: only OID registry constants).
- Interim: deterministic short code + hash color per identity
  (build_events.short, renderer actorColor), consistent in feed + chart.
- Resolution order to implement when sources exist: Avery contact-picture
  override (VFS/contacts) > FPL Auth profile icon > deterministic
  generated icon. Stable id -> icon CID/asset + short code + color,
  shared Canvas/ACP/T3. Team presence: only Avery+Muse backed tonight;
  James/others omitted (no presence data), not invented.

## Known gaps / blockers
- Header still "PROJECT Shared infra" and Conversation·Omi tile still
  present: host document layout/chrome, not envelope-controlled;
  removing watch-note from envelope was ignored by host. Needs document
  layout change (workspace_import / TvActivity chrome), coordinated
  single-writer.
- Umie card bottom slightly clipped in tile; full director list visible.
- Agent→director edges: parent null for all 50 agents; only
  workspace==director-worktree link existed (torrent→mycelium), now
  directors-only chart. Data gap named, no invented hierarchy.
- Loop lives in Muse sandbox, not fleet-supervised; Unibus push is the
  durable path. Signal-events curation is manual until dispatch/commit
  producers emit to Unibus.
- Proof renders: proof-orgchart-v2.png, proof-orgchart-v2-all-desktops.png
  (labeled proof, live data). TV screenshots tv-live1/2/3, tv-mission*.png.
