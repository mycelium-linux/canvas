#!/usr/bin/env python3
"""Capacity allocation policy + collapsed switcher handle producer.

Avery 2026-12-21: heavy behind FPL, good amount behind Mycelium,
skeleton crews Ohm/Puget. Policy slots are intent; actual director
capacity is read from directors cache/receipt and never overstated.
Switcher: Mission strip visible; desktop pages get a minimal handle
(current desktop + urgent badges), voice/hover/focus opens fullscreen.
"""
import html, json, os, time
HERE = os.path.dirname(os.path.abspath(__file__))
POLICY = [
    {"desktop": "FPL", "label": "heavy", "slots": 6, "color": "#7cc7ff",
     "directors": {"kurts-law": 3}, "future": "BDR/Transmog/Agora lanes"},
    {"desktop": "Mycelium", "label": "good", "slots": 5, "color": "#7ee2b8",
     "directors": {"mycelium-program": 2, "asset-library": 1,
                   "s22-fungos": 1, "umie": 1}, "future": ""},
    {"desktop": "Ohm", "label": "skeleton", "slots": 1, "color": "#e8c98a",
     "directors": {}, "future": "director lane not provisioned"},
    {"desktop": "Puget", "label": "skeleton", "slots": 1, "color": "#ff9ecb",
     "directors": {}, "future": "director lane not provisioned"},
]
RULES = ("pull highest-priority ready backlog · typed completion "
         "{status, proof, summary} · blocked escalates, never silent-exit")

def esc(x):
    return html.escape(str(x or ""))

def directors():
    try:
        return json.loads(json.load(open(os.path.join(
            HERE, "directors_list.json")))["content"][0]["text"])["directors"]
    except Exception:
        return []

def actual_capacity():
    actual = {}
    for d in directors():
        if d.get("capacity") is not None:
            actual[d.get("lane")] = d.get("capacity")
    try:
        receipt = json.load(open(os.path.join(
            HERE, "capacity-tax-hysteresis-receipt.json")))
        for lane, rec in (receipt.get("director_capacity") or {}).items():
            if rec.get("readback_capacity") is not None:
                actual[lane] = rec["readback_capacity"]
            elif rec.get("result_capacity") is not None:
                actual[lane] = rec["result_capacity"]
    except Exception:
        pass
    return actual

def capacity_body(focus=None):
    actual = actual_capacity(); rows = []
    for p in POLICY:
        width = round(100 * p["slots"] / 6)
        known = [actual[l] for l in p["directors"] if l in actual]
        state = ("%d/%d slots set" % (sum(known), p["slots"])) if known else "slots unset"
        if p["future"]:
            state += " · " + p["future"]
        cls = " focus" if focus and p["desktop"].lower() == focus else ""
        rows.append(
            '<div class="cap%s"><span class="capn">%s</span>'
            '<span class="capbar"><i style="width:%d%%;background:%s"></i></span>'
            '<b>%d</b><span class="capl">%s · %s</span></div>'
            % (cls, esc(p["desktop"]), width, p["color"], p["slots"],
               esc(p["label"]), esc(state)))
    return "".join(rows) + '<div class="say">%s</div>' % esc(RULES)

CAP_CSS = (".cap{display:grid;grid-template-columns:78px 1fr 22px 150px;gap:7px;"
           "align-items:center;padding:5px 2px;border-bottom:1px solid rgba(139,152,165,.13)}"
           ".cap.focus{background:rgba(124,199,255,.08);border-radius:9px;padding-left:7px}"
           ".capn{font-weight:900;font-size:14px;white-space:nowrap}.capbar{height:11px;border-radius:99px;"
           "background:rgba(139,152,165,.18);overflow:hidden}.capbar i{display:block;height:100%}"
           ".cap b{font-size:17px;text-align:right}.capl{color:#9fb4c4;font-size:11px;line-height:1.2}"
           ".caps{grid-column:2/5;color:#71808f;font-size:11px;margin-top:-4px}")

def current_desktop():
    for f, key in (("current-desktop.json", "desktop"),
                   ("people-context.json", "context")):
        try:
            v = json.load(open(os.path.join(HERE, f))).get(key)
            if v:
                return {"fpl": "FPL", "mycelium": "Mycelium",
                        "mission": "Mission", "ohm": "Ohm",
                        "puget": "Puget", "wagar": "Wagar Family"}.get(
                            str(v).lower(), str(v))
        except Exception:
            pass
    return "Desktop"

def switcher_handle_spec():
    dirs = directors()
    blocked = sum(1 for d in dirs if (d.get("state") or {}).get("phase")
                  in ("blocked", "invalid-dispatch"))
    urgent = blocked + 3  # Mike/Brian/investor To Do, grounded human tasks
    badge = '<span class="hb">%d</span>' % urgent if urgent else ""
    body = ("<style>.handle{height:100%%;box-sizing:border-box;display:flex;"
            "align-items:center;justify-content:center;gap:10px;background:rgba(8,18,28,.92);"
            "border:1px solid rgba(126,226,184,.35);border-radius:99px;color:#e8f1f8;"
            "font:800 14px system-ui;box-shadow:0 8px 28px rgba(0,0,0,.45)}"
            ".handle .grid{color:#7ee2b8;font-size:17px}.handle .hint{color:#8b98a5;"
            "font-size:11px;font-weight:700;opacity:0;transition:opacity .18s}"
            ".handle:hover .hint,.handle:focus .hint,.handle:focus-within .hint{opacity:1}"
            ".hb{background:#ff3b30;color:white;border-radius:99px;min-width:20px;height:20px;"
            "display:inline-flex;align-items:center;justify-content:center;font-size:12px;"
            "padding:0 5px}</style>"
            '<section class="handle" tabindex="0" title="Say switch desktops, or name a desktop">'
            '<span class="grid">▦</span><span>%s</span>%s'
            '<span class="hint">switch desktops</span></section>'
            % (esc(current_desktop()), badge))
    return {"schema_version": 2, "id": "switcher-handle-card",
            "kind": "rich_card", "title": " ", "format": "markdown",
            "body": body,
            "data": {"state": "ready", "provenance": "live",
                     "source": "capacity_policy switcher handle",
                     "detail": "renderer:mu-ssr data:mixed switcher:collapsed"}}

if __name__ == "__main__":
    spec = switcher_handle_spec()
    json.dump(spec, open(os.path.join(HERE, "spec-switcher-handle.json"), "w"), indent=1)
    print("spec-switcher-handle.json", len(spec["body"]), current_desktop())
