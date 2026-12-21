#!/usr/bin/env python3
"""Desktop -> bucket/department -> project -> resource navigation.

Real FPL inventory only. Buckets Avery named (investor relations,
physical manufacturing, consulting) plus product/platform/finance
groupings of verified projects. Resource preview uses real local
assets; no CAD/3D file was found in checked workspace paths, so the
3D slot is honest-empty until a VFS asset is linked.
Usage: project_recursion.py bucket|project|resource [--publish]
"""
import base64, hashlib, html, json, os, sys
HERE = os.path.dirname(os.path.abspath(__file__))
CSS = ("<style>.t{height:100%;background:#0a141f;border-radius:14px;padding:13px 16px;"
       "font:600 14px system-ui;color:#e8f1f8;box-sizing:border-box;overflow:hidden;"
       "display:flex;flex-direction:column;gap:10px}"
       ".crumb{height:100%;background:rgba(8,18,28,.94);border:1px solid rgba(124,199,255,.3);"
       "border-radius:14px;padding:0 18px;display:flex;align-items:center;gap:12px;"
       "font:800 17px system-ui;color:#e8f1f8;box-sizing:border-box}"
       ".crumb .sep{color:#5f7484}.crumb .here{color:#7cc7ff}.crumb .back{color:#8b98a5;font-size:13px;margin-left:auto}"
       ".h{display:flex;justify-content:space-between;color:#8b98a5;font-size:11px;"
       "font-weight:850;letter-spacing:.1em}.h b{color:#7cc7ff;font-size:14px}"
       ".grid{display:grid;grid-template-columns:1fr 1fr;grid-auto-rows:1fr;gap:11px;flex:1;min-height:0}"
       ".card{border:1px solid rgba(124,199,255,.28);border-radius:15px;padding:13px 15px;"
       "background:linear-gradient(160deg,rgba(20,50,110,.48),rgba(10,26,38,.95));"
       "display:flex;flex-direction:column;justify-content:center;gap:4px;min-width:0}"
       ".ico{font-size:28px;color:#7cc7ff;line-height:1}.name{font-size:22px;font-weight:900}"
       ".meta{color:#b9c9d6;font-size:13.5px;line-height:1.35}.status{color:#e8c98a;font-weight:850;font-size:13px}"
       ".badge{display:inline-flex;background:#ff3b30;color:#fff;border-radius:99px;min-width:21px;height:21px;"
       "align-items:center;justify-content:center;font-size:12px;padding:0 6px;margin-left:8px}"
       ".res{display:grid;grid-template-columns:1.15fr .85fr;gap:14px;flex:1;min-height:0}"
       ".preview{border:1px solid rgba(124,199,255,.3);border-radius:16px;background:#07111c;"
       "display:flex;align-items:center;justify-content:center;overflow:hidden;padding:18px}"
       ".preview svg{width:72%;height:auto}.preview img{max-width:100%;max-height:100%;border-radius:10px}"
       ".facts{display:flex;flex-direction:column;gap:9px;justify-content:center}"
       ".fact{border-bottom:1px solid rgba(139,152,165,.14);padding:8px 2px}.fact b{display:block;font-size:16px}"
       ".fact span{color:#9fb4c4;font-size:12.5px}.say{color:#5f7484;font-size:11.5px}</style>")

def esc(x):
    return html.escape(str(x or ""))

def load(name, default):
    try:
        return json.load(open(os.path.join(HERE, name)))
    except Exception:
        return default

def spec(wid, body, source):
    try:
        import hysteresis_layout
        contract = hysteresis_layout.CONTRACTS.get(wid)
    except Exception:
        contract = None
    return {"schema_version": 2, "id": wid, "kind": "rich_card", "title": " ",
            "format": "markdown", "body": CSS + body,
            "data": {"state": "ready", "provenance": "live", "source": source,
                     "detail": "renderer:mu-ssr data:mixed tile:" + wid,}}

def breadcrumb(parts):
    out = []
    for i, part in enumerate(parts):
        if i:
            out.append('<span class="sep">›</span>')
        out.append('<span class="%s">%s</span>' %
                   ("here" if i == len(parts) - 1 else "", esc(part)))
    return spec("breadcrumb-card",
                '<section class="crumb">%s<span class="back">open FPL · switch desktops</span></section>'
                % "".join(out), "project recursion navigation")

def card(icon, name, meta, status, badge=0):
    b = '<span class="badge">%d</span>' % badge if badge else ""
    return ('<div class="card"><span class="ico">%s</span>'
            '<span class="name">%s%s</span><span class="meta">%s</span>'
            '<span class="status">%s</span></div>'
            % (esc(icon), esc(name), b, esc(meta), esc(status)))

def bucket_view():
    inv = load("fpl-inventory.json", {}).get("projects", {})
    transmog = (inv.get("transmog") or {}).get("total_matched", "—")
    cards = [
        card("◈", "Products", "Transmog %s open · Kurt's Law backlog 10" % transmog,
             "gates held · ranked list next", 2),
        card("↗", "Investor relations", "Mike · Brian · investor update",
             "Mon 9am sends · Dec 26/28 decision", 3),
        card("✉", "Growth / BDR", "Felicity BDR · Theseus mode",
             "no-send hold · Unibus handoff", 1),
        card("▦", "Physical manufacturing", "Shop Floor · MRP/ERP spatial Records",
             "spec next", 0),
        card("◎", "Platform / infra", "Agora One · Mycelium shared infra",
             "converge + drift checks", 0),
        card("▤", "Finance & books", "Tax Day · Thu Apr 15, 2027",
             "records inventory next", 1),
        card("⬢", "Consulting", "private/self-hosted AI infra lane",
             "no Marbles project captured yet", 0),
        card("⬣", "Capacity", "FPL heavy · 6 slots policy",
             "directors pull ready backlog", 0),
    ]
    body = ('<section class="t"><div class="h"><span><b>FPL BUCKETS</b></span>'
            '<span>desktop → bucket → project → resource</span></div>'
            '<div class="grid">%s</div></section>' % "".join(cards))
    return breadcrumb(["FPL", "Buckets"]), spec("bucket-card", body,
                                               "FPL inventory buckets")

def project_view():
    cards = [
        card("◈", "Transmog", "CAD conversion · Package A $2,500 · capacity 3",
             "gates held · pilot receipt next", 1),
        card("▣", "Web/API + DFM", "Track 1 · Ops + DFM frontend",
             "pilot-first", 0),
        card("⬢", "SDK / MTK shim", "Track 2 · defense angle",
             "waves on shim milestones", 0),
        card("▤", "Resources", "paper · email · photo · CAD/3D · document",
             "ranked by recency/importance", 0),
        card("◎", "Latest proof", "FPL desktop screenshot · inventory JSON",
             "open resource", 0),
        card("⬣", "Capacity", "heavy FPL · director lane not provisioned",
             "queue pull rule in policy", 1),
    ]
    body = ('<section class="t"><div class="h"><span><b>TRANSMOG</b></span>'
            '<span>project view</span></div><div class="grid">%s</div></section>'
            % "".join(cards))
    return breadcrumb(["FPL", "Products", "Transmog"]), spec(
        "bucket-card", body, "Transmog project recursion")

def resource_view():
    logo_path = os.path.expanduser("~/workspace/fpl-templates/assets/fpl-logo.svg")
    try:
        svg = open(logo_path).read()
        import re
        svg = re.sub(r"<\?xml[^>]*>|<!--.*?-->", "", svg, flags=re.S).strip()
        sha = hashlib.sha256(open(logo_path, "rb").read()).hexdigest()[:16]
    except Exception:
        svg, sha = "<span class='name'>FPL</span>", "unavailable"
    shot = os.path.join(HERE, "tv-fpl0314.png")
    shot_sha = ""
    try:
        shot_sha = hashlib.sha256(open(shot, "rb").read()).hexdigest()[:16]
    except Exception:
        pass
    body = ('<section class="t"><div class="h"><span><b>RESOURCE</b></span>'
            '<span>preview + provenance</span></div><div class="res">'
            '<div class="preview">%s</div><div class="facts">'
            '<div class="fact"><b>FPL logo.svg</b><span>real asset · sha256 %s</span></div>'
            '<div class="fact"><b>fpl-inventory.json</b><span>Marbles search inventory · project source</span></div>'
            '<div class="fact"><b>tv-fpl0314.png</b><span>Canvas screenshot · sha256 %s</span></div>'
            '<div class="fact"><b>CAD / 3D slot</b><span>no STEP/STL/GLB found in checked workspace paths; link VFS asset to preview</span></div>'
            '<div class="say">paper/email/photo/album/model/document/CAD use this resource contract</div>'
            '</div></div></section>' % (svg, esc(sha), esc(shot_sha or "unavailable")))
    return breadcrumb(["FPL", "Products", "Transmog", "Resource"]), spec(
        "bucket-card", body, "real local resource assets")

def scoped_bucket(desktop):
    views = {
        "puget": ("PUGET PROJECTS", [
            card("♪", "Synesthesia", "Puget Audio production", "PedalKernel host", 0),
            card("⬢", "PedalKernel", "realtime circuit-to-audio host", "not a DAW", 0),
            card("◐", "Cowbell / libre-tr8s", "firmware/DSP vs editor/library", "provenance blocker", 1),
            card("▦", "Builders", "Luke · Josh · Eric · Fuzzy · Whitman", "people scoped to Puget", 0),
            card("▤", "Inventory", "DigiKey / Mouser / Sheets reconciliation", "sheets.myc next", 1),
            card("⬣", "Books", "Puget close books", "with Tax Day lane", 0)]),
        "ohm": ("OHM PROJECTS", [
            card("Ω", "Ohm", "hardware + open-source software", "OEM signed bundles", 0),
            card("⬢", "ohmOS", "FPL sells software/access/data on Ohm OSes", "not yet legally separate", 0),
            card("◎", "People", "Jack · Tay · James W.", "people scoped to Ohm", 0),
            card("⬣", "Capacity", "skeleton crew · 1 slot", "director lane not provisioned", 0)]),
        "wagar": ("WAGAR FAMILY", [
            card("⌂", "Family", "Dad · Mom · Granddad · Hayden · Ella", "people scoped to Wagar", 0),
            card("▤", "Dinner", "Wednesdays 5:30pm", "weekly family dinner", 0),
            card("✈", "Hugo", "arrives Christmas night", "track arrival", 1),
            card("⬣", "Capacity", "family context", "no work queue", 0)]),
    }
    title, cards = views[desktop]
    body = ('<section class="t"><div class="h"><span><b>%s</b></span>'
            '<span>desktop-scoped</span></div><div class="grid">%s</div></section>'
            % (esc(title), "".join(cards)))
    return spec("bucket-" + desktop, body, desktop + " scoped bucket")

VIEWS = {"bucket": bucket_view, "project": project_view, "resource": resource_view}

def write(view):
    crumb, main = VIEWS[view]()
    json.dump(crumb, open(os.path.join(HERE, "spec-breadcrumb.json"), "w"), indent=1)
    json.dump(main, open(os.path.join(HERE, "spec-bucket.json"), "w"), indent=1)
    # Same contract family, explicit ids for drill/resource consumers.
    for fn, wid in (("spec-project-view.json", "project-view-card"),
                    ("spec-resource.json", "resource-card")):
        alias = dict(main); alias["id"] = wid
        json.dump(alias, open(os.path.join(HERE, fn), "w"), indent=1)
    for desktop in ("puget", "ohm", "wagar"):
        json.dump(scoped_bucket(desktop), open(os.path.join(
            HERE, "spec-bucket-%s.json" % desktop), "w"), indent=1)
    alias = dict(main); alias["id"] = "bucket-fpl"
    json.dump(alias, open(os.path.join(HERE, "spec-bucket-fpl.json"), "w"), indent=1)
    json.dump({"view": view}, open(os.path.join(HERE, "project-nav-state.json"), "w"))
    print("project recursion", view, len(main["body"]))
    return crumb, main

if __name__ == "__main__":
    view = sys.argv[1] if len(sys.argv) > 1 else "bucket"
    write(view)
    if "--publish" in sys.argv:
        sys.path.insert(0, HERE)
        import open_desktop, tile_kick
        tile_kick.publish()
        open_desktop.activate("Project")
