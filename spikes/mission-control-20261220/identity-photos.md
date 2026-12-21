# Identity photos — Canvas mission control (research only, 2026-12-20 ~23:25–23:35 PT)

Nothing published to TV from this lane. No photos generated or faked.
Sources checked live: (a) VFS via FPL MCP `vfs_search`/`vfs_list`/`vfs_read`
on desktops fpl/personal/mycelium, (b) Twenty CRM people + workspaceMembers
(names/roles/avatar presence only below; CRM detail stays local),
(c) agora-one filesystem over SSH, (d) local `~/workspace/profile-images/`.

## ⚠️ Correction first: the embedded "avery" photo is not Avery

`~/workspace/profile-images/user-profile-reference.jpg` (4,699 B, JPEG
150×150, sha256 `be9e4fc5…5557a0`) is the **Puget script logo on a black
circle**, verified visually — not Avery's face. The `IDENTITY_PHOTOS.avery`
data URI already embedded in this folder's `mu-widget.js` (96×96 JPEG,
2,992 B, sha256 `78b682de…b1f53b3`) is a thumbnail of that same Puget logo.
Replace it with the real Avery portrait below before it reaches the TV as
"Avery". (The embedded `IDENTITY_PHOTOS.muse`, 96×96 JPEG, 2,210 B,
sha256 `8f0687b2…0bfbe`, is correct: cyan HUD rings on black.)

## Table: identity → real photo source

| Identity | Photo source (exact) | Size / format | TV renderer load path |
|---|---|---|---|
| **Avery Wagar** (CEO, per Twenty workspaceMember jobTitle) | agora `~/work/avery-blog-sites-1209/public-e31bb4b/img/Avery.jpg` (identical copies in `public-e31bb4b-rebuild/img/` and `~/work/avery-soil-blog-1209/dist/img/`; sha256 `cc61e1b1c5f1dfaff4018cbef55c0530a2b04bffbe156078aeae0f491f2f5b56`, visually verified portrait). NOT in VFS (`Avery.jpg`/`avery.jpg`/`wagar` searches: 0). Also Twenty workspaceMember `avatarUrl` present: `https://twenty.fpl.dev/file/core-picture/2ed98ea6-1394-4a9b-a5d8-af62e36064c0?token=<redacted>` (signed; size/format not fetched, token must not be embedded in TV/envelope). Twenty *people* records for Avery Wagar: `avatarUrl=""`, `avatarFile=null`. | 71,434 B, JPEG 507×634 | Data-URI thumb in widget `IDENTITY_PHOTOS.avery` (resize/crop only, ~96×96 JPEG ≈3 KB, like current muse thumb). Full file as data URI ≈95 KB base64 — too fat to repeat; thumb it. Or upload thumb to VFS + extend `/vfs/` allowlist (see route note). Do NOT use the Twenty signed URL or the Puget-logo reference file. |
| **Muse** (agent identity, no photo — avatar art) | Local `~/workspace/proactivity/avatar-black-bg-2026-12-15/cyan-hud-black.png` (chosen avatar per IDENTITY.md, sha256 `ab48a86a…10bb`); alternate `mycelium-orb-black.png` same folder. Not in VFS (`muse`/`cyan-hud`/`hud` image searches: 0), not in Twenty (0 people). | 894,066 B, PNG 1024×1024 | Already correct as embedded 96×96 JPEG data-URI thumb (2,210 B) in `IDENTITY_PHOTOS.muse`. Keep thumb; never embed the 894 KB PNG (≈1.2 MB base64). |
| **James Wagar** (FPL BD; Twenty workspaceMember, jobTitle blank) | **No photo found.** Twenty people (many duplicate James Wagar records): all `avatarUrl=""`, `avatarFile=null`; workspaceMember `avatarUrl=""`. VFS `wagar`/`james`: 0 images. Agora filename search (`*james-wagar*`, `jw*.jpg`, `*wagar*.jpg/png`): none. Trap avoided: `img/ariadne/james.png` on agora is James Island scenery, not a person. | — | Monogram fallback (`org-mono` initials) until a real photo is supplied/uploaded. Then `IDENTITY_PHOTOS["james-wagar"]` data-URI thumb. |
| **James Merrill** (FPL Ops/Sales; Twenty workspaceMember, jobTitle blank) | **No photo found.** Twenty people: no Merrill record at all (0); workspaceMember `avatarUrl=""`. VFS `merrill`: 0. Agora `*merrill*`/`jm*.jpg`: none. | — | Monogram fallback; `IDENTITY_PHOTOS["james-merrill"]` once supplied. |
| **Sami Sadfa** (FPL engineer) | **No photo found.** Twenty people: one record ("Sami Sadfa2"), `avatarUrl=""`, `avatarFile=null`; not a workspaceMember. VFS `sami`/`sadfa`: 0. Agora `*sami*`/`*sadfa*`: none. | — | Monogram fallback; `IDENTITY_PHOTOS["sami-sadfa"]` once supplied. |
| **Kurt Stender** (Stender Law / Kurt's Law) | VFS `vfs://fpl/projects/kurts-law/site/assets/kurt.jpg`, content_id `blake3:24792b04c9ca337bc3a6a685ffa8c0948dcfc1ac5f24d4c9cd0ecd93fcc7d793` (same CID at `.../site/dist/assets/kurt.jpg`; chunked copies `site/assets-chunks/kurt.jpg.part00/.part01`). Agora identical file `~/src/stender/site/assets/kurt.jpg` (= `~/src/kurts-law/site/assets/kurt.jpg`, sha256 `11b4fd6e6ca4e5c1e92b65e1ab717f4b9210860bc32af072520c46824e6387c2`; site source alt text is literally "Kurt Stender", visually verified suit portrait). Twenty people: 2 Kurt Stender records, both `avatarUrl=""`, `avatarFile=null`. | 96,425 B, JPEG 800×1000, `image/jpeg` in VFS | Data-URI thumb in `IDENTITY_PHOTOS["kurt-stender"]` (crop/resize real photo to ~96×96). Full file ≈129 KB base64 — thumb it. `/vfs/` route will NOT serve it today (allowlist, below). |
| FPL brand (bonus, not a person) | VFS `vfs://fpl/brand/fpl.png` 23,837 B PNG, CID `blake3:1b6e06dc27f2baaf4f577b1fdd8424a457c6e73a90c164e06a6851c864e6d8a2`; `vfs://fpl/brand/fpl.svg` 2,437 B SVG, CID `blake3:728366fd394921ccfb757ac96aa5c3be4ff746d7c81c8cb893ef8d67c5a7a7f7` | PNG / SVG | SVG data URI fits existing non-person `icon` path (`data:image/svg+xml` accepted in `orgIcon`). `/vfs/fpl/brand/fpl.png` returns **404** live — not route-served. |

## Identities with NO photo found (explicit)

- **James Wagar** — no photo in VFS, Twenty (people or workspaceMember), or agora filesystem.
- **James Merrill** — no photo anywhere checked; no Twenty people record, workspaceMember avatar empty.
- **Sami Sadfa** — no photo anywhere checked; Twenty avatar empty.
- **Muse** — no *photo* (by nature); real chosen avatar art exists locally and is already thumb-embedded correctly.
- (Also: Twenty's 4th workspaceMember, Nick Kust, `avatarUrl=""` — not requested, noted for completeness. Only Avery of 4 workspaceMembers has an avatar.)

Use the existing deterministic monogram/color fallback for these three
people. Do not generate faces for them.

## How the TV renderer can load photos (verified in current mu-widget.js)

- `safeImgSrc()` accepts exactly: `https://hysteresis.myc/…`, `/vfs/…`,
  and `data:image/…`. Everything else is blanked — so Twenty signed URLs,
  `vfs://` refs, and agora filesystem paths will **not** load as-is.
- Org chart: `orgIcon()` uses the in-widget `IDENTITY_PHOTOS[pid]` map for
  `person:<slug>` nodes (pid = slug, e.g. `kurt-stender`), with monogram
  fallback when absent. Feed rows special-case Avery/Muse only.
- Node `detail` is capped ≤128 bytes (per README validator note), so a
  data URI cannot ride in the spec/envelope per node. **Embed ~96×96 JPEG
  thumbs (≈2–4 KB each) in the widget JS `IDENTITY_PHOTOS` map** — this is
  the proven path tonight; total for Avery+Muse+Kurt ≈9 KB.
- `/vfs/` route on hysteresis: **exists but allowlist-only.** Verified live
  on agora canary `127.0.0.1:8898` 2026-12-20 ~23:30 PT:
  `GET /vfs/fpl/canvas/backgrounds/fpl.png` → 200, 58,853 B, image/png;
  `.../puget-mixing-desk.png` → 200, 2,918,442 B;
  `GET /vfs/fpl/brand/fpl.png` → **404**. Port 8899 (loamd) → 404 for the
  same backgrounds path. So identity photos under any VFS path (incl.
  Kurt's existing `projects/kurts-law/site/assets/kurt.jpg`) are **not**
  TV-loadable until the route allowlist/resolver is extended, e.g.
  `canvas/identities/<slug>.jpg` uploaded to VFS + allowlisted, then
  `https://hysteresis.myc/vfs/fpl/canvas/identities/<slug>.jpg`.
  That is the durable path; data-URI thumbs are the tonight path.

## Search coverage / negative evidence

- VFS `vfs_search` (limit 200) on fpl/personal/mycelium for: avatar,
  profile, headshot, portrait, identity, avery, muse, wagar, merrill,
  sadfa, stender, kurt, sami, james, brand, people, team, photo, icon,
  logo, canvas/backgrounds, kurt.jpg, Avery.jpg, cyan-hud, hud, orb,
  brand/fpl. Personal and mycelium: **zero** matches for every term
  (mycelium desktop total = 0 entries; personal total = 76; fpl total =
  5,997). `vfs_list` with a `prefix` argument errors
  (`-32004 VFS list returned invalid JSON`) — search was used instead.
- VFS image hits that are **not** people: mattermost bot avatars
  (`docs/mattermost-bot-avatars/{ia,business}-readback.png`,
  contact-sheet; assignment.json shows bots "ia"/"business", explicitly
  `human_profile_changes:false`), Kurt's Law dashboard screenshots/charts,
  brand/backgrounds. Backgrounds in VFS search: `canvas/backgrounds/{fpl,
  mycelium,puget}.png` only; agora `~/.local/share/canvas-backgrounds/`
  has {fpl,mycelium,ohm,puget}.png (1920×1080); route also serves
  puget-mixing-desk.png. No identity photos among them.
- Twenty: people totalCount is now **8,230** (not 674). Filtered by
  lastName ilike Wagar (69 records), Merrill (0), Sadfa (1), Stender (5);
  every named record `avatarUrl=""`, `avatarFile=null`, jobTitle blank.
  workspaceMembers (4): only Avery has avatarUrl (above) + jobTitle CEO.
- Agora: filename find over `~/src`, `~/work`, `~/.local/share`
  (maxdepth 6–7, node_modules/.git/target/worktrees pruned) for
  avatar/headshot/portrait/profile-photo and each surname. Hits: Avery.jpg
  and kurt.jpg (above), rakazo-beeper avatar code/assets (agent shapes,
  secrets not read), holodeck avatar lua. FPL Auth (`~/src/fpl-auth`) has
  no avatar/profile-picture surface (assets are css/js/font only),
  consistent with the orgchart README note.

## Recommended next step (parent lane, not done here)

1. Replace `IDENTITY_PHOTOS.avery` thumb with a 96×96 crop of agora
   `Avery.jpg`; add `IDENTITY_PHOTOS["kurt-stender"]` thumb from VFS/agora
   `kurt.jpg`; keep muse thumb. Ship in widget JS, not envelope.
2. Ask James Wagar, James Merrill, Sami Sadfa for a headshot (or point to
   one); monograms until then.
3. Durable: upload identity thumbs to `vfs://fpl/canvas/identities/` and
   extend the hysteresis `/vfs/` allowlist, then reference
   `https://hysteresis.myc/vfs/fpl/canvas/identities/<slug>.jpg`.
