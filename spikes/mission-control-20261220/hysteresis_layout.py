#!/usr/bin/env python3
"""Mu widget sizing contracts + Hysteresis layout solver.

Mu widgets declare shape/sizing/content priorities; Hysteresis ranks
candidates by context/urgency and allocates rectangles without
guessing. Solver output is proof JSON plus placements consumed by
the TV layout applier. Duplicate groups (feed/todo/switcher) select
one winner per context; overflow is explicit Studio/drilldown.
"""
import json, os
HERE = os.path.dirname(os.path.abspath(__file__))

def C(wid, surface, title, min_w, min_h, pref_w, pref_h, max_w, max_h,
      aspect, priorities, overflow, group=None, drill=None):
    return {"widget": wid, "surface": surface, "title": title,
            "min": {"w": min_w, "h": min_h},
            "preferred": {"w": pref_w, "h": pref_h},
            "max": {"w": max_w, "h": max_h},
            "aspect_ratio": {"min": aspect[0], "preferred": aspect[1],
                             "max": aspect[2], "basis": "tile pixels, 16:9 canvas"},
            "density_breakpoints": [
                {"mode": "compact", "max_h": round(min_h + 0.08, 3),
                 "show": priorities[:2]},
                {"mode": "regular", "max_h": round(pref_h + 0.10, 3),
                 "show": priorities[:4]},
                {"mode": "roomy", "max_h": 1.0, "show": priorities}],
            "content_priorities": priorities,
            "overflow_behavior": overflow, "duplicate_group": group,
            "drill": drill}

CONTRACTS = {c["widget"]: c for c in [
    C("status-card", "watching-status-card", "Avery / JARVIS", .20, .14, .243, .225, .34, .34,
      (.7, 1.9, 3.2), ["presence", "elapsed", "next-up faces", "next-up time"],
      "faces collapse to count; drill A1"),
    C("clock-card", "watching-clock-card", "Clock / Deadwax", .20, .14, .245, .225, .40, .42,
      (.7, 1.9, 3.0), ["album art or clock", "song", "artist", "remaining"],
      "facts drop first; open Deadwax", drill="deadwax"),
    C("todos-card", "watching-todos-card", "To Do", .30, .16, .492, .235, .62, .36,
      (1.4, 3.7, 6.5), ["Mike", "Brian", "Investor update", "waiting age"],
      "top three only; drill needs", group="todo"),
    C("fpl-todos-card", "watching-fpl-todos-card", "FPL To Do", .34, .18, .495, .27, .62, .38,
      (1.5, 3.3, 6.0), ["Mike", "Brian", "Investor update", "send/meet times"],
      "top three only; drill needs", group="todo"),
    C("calendar30-card", "watching-calendar30-card", "Calendar", .34, .28, .492, .401, .62, .55,
      (1.0, 2.2, 3.8), ["today", "next week", "next 30 days", "weather fallback"],
      "rotate inside tile; pin view"),
    C("agent-diagram", "watching-agent-diagram", "People", .34, .34, .498, .62, .66, .90,
      (.65, 1.4, 2.6), ["faces", "first names", "badges", "presence"],
      "fringe people shrink/demote by context"),
    C("desktops-card", "watching-desktops-card", "Desktop strip", .70, .08, .994, .112, 1.0, .16,
      (7, 15.8, 24), ["logos", "names", "urgent badges"],
      "Mission only; desktops use handle", group="switcher"),
    C("switcher-handle-card", "watching-switcher-handle", "Switcher handle",
      .18, .032, .30, .045, .42, .07, (6, 11.9, 22),
      ["current desktop", "urgent badges", "open hint"],
      "voice/hover/focus opens fullscreen switcher", group="switcher",
      drill="switch desktops"),
    C("myc-active-card", "watching-mycelium-card", "Active Epics", .28, .30, .326, .42, .42, .52,
      (.8, 1.38, 2.2), ["all active four", "status", "proof/next", "overflow count"],
      "never crop row four; shrink proof text first"),
    C("myc-projects-card", "watching-myc-projects-card", "Mycelium Projects",
      .28, .48, .326, .72, .46, .84, (.45, .91, 1.5),
      ["project icon/name", "status", "backlog/open", "next action"],
      "two-column cards; drill project"),
    C("myc-directors-card", "watching-myc-directors-card", "Directors",
      .28, .20, .326, .27, .44, .38, (1.0, 2.15, 3.4),
      ["lane icon/name", "phase", "backlog", "current/next"],
      "current task truncates at word; drill lane"),
    C("myc-marbles-card", "watching-myc-marbles-card", "Marbles",
      .28, .20, .326, .30, .44, .42, (.9, 1.93, 3.2),
      ["status counts", "burndown bar", "project open counts"],
      "latest rows overflow to drill"),
    C("myc-feed-card", "watching-myc-feed-card", "Mycelium Feed",
      .26, .34, .328, .64, .48, .86, (.45, .91, 1.6),
      ["actor", "human action", "age", "working agents"],
      "one feed only; older events drill", group="feed"),
    C("myc-lanes-card", "watching-myc-lanes-card", "Agent Lanes",
      .28, .18, .326, .24, .44, .34, (.9, 1.93, 3.2),
      ["tracked lane count", "MCP sessions", "working agents", "last seen"],
      "extra lanes overflow Studio"),
    C("myc-capacity-card", "watching-myc-capacity-card", "Capacity",
      .28, .20, .328, .30, .50, .42, (.9, 1.94, 3.4),
      ["FPL heavy", "Mycelium good", "Ohm/Puget skeleton", "director slots"],
      "policy bars; drill capacity epic"),
    C("projects-card", "watching-projects-card", "FPL Projects",
      .38, .36, .492, .66, .66, .80, (.8, 1.51, 2.6),
      ["project icon/name", "status/blocker", "director/capacity/backlog", "next"],
      "ranked cards; overflow drilldown"),
    C("fpl-feed-card", "watching-fpl-feed-card", "FPL Feed",
      .34, .22, .492, .30, .62, .48, (1.0, 2.38, 4.2),
      ["FPL actor/project", "human action", "age", "blocker"],
      "FPL-filtered only; older events drill", group="feed"),
    C("fpl-capacity-card", "watching-fpl-capacity-card", "FPL Capacity",
      .34, .18, .495, .267, .62, .38, (1.4, 3.3, 6.0),
      ["heavy FPL slots", "director state", "queue pull rule", "blocked escalation"],
      "policy bars; drill capacity epic"),
    C("breadcrumb-card", "watching-breadcrumb-card", "Breadcrumb", .50, .05, .994, .07, 1.0, .10,
      (8, 25.3, 36), ["desktop", "bucket", "project", "resource"],
      "collapse middle crumbs; back/up always visible"),
    C("bucket-card", "watching-bucket-card", "Buckets / Project / Resource",
      .42, .42, .62, .86, .78, .92, (.7, 1.28, 2.4),
      ["breadcrumb context", "bucket/project/resource cards", "rollup status", "capacity/badges", "preview"],
      "ranked cards; overflow drilldown; resource preview expands"),
    C("project-view-card", "watching-project-view-card", "Project view",
      .42, .42, .62, .86, .78, .92, (.7, 1.28, 2.4),
      ["project status", "subprojects", "resources", "next/blocker"],
      "resources rank by recency/importance"),
    C("resource-card", "watching-resource-card", "Resource view",
      .42, .42, .62, .86, .78, .92, (.7, 1.28, 2.4),
      ["preview", "provenance", "type", "open/download"],
      "3D/CAD preview when real asset exists; honest empty slot otherwise"),
    C("mru-list", "watching-mru-list", "Feed / drill", .30, .30, .492, .64, .70, .95,
      (.55, 1.37, 2.8), ["actor", "action", "age"],
      "legacy feed/drill; duplicate group prevents second feed", group="feed"),
]}

# Desktop-scoped People identity: never reuse one slot across desktops.
for _ctx in ("mission", "fpl", "mycelium", "puget", "ohm", "wagar"):
    _c = dict(CONTRACTS["agent-diagram"])
    _c["widget"] = "people-" + _ctx
    _c["surface"] = "watching-people-" + _ctx
    _c["title"] = "People · " + _ctx
    _c["duplicate_group"] = "people"
    CONTRACTS[_c["widget"]] = _c
for _ctx in ("fpl", "puget", "ohm", "wagar"):
    _c = dict(CONTRACTS["bucket-card"])
    _c["widget"] = "bucket-" + _ctx
    _c["surface"] = "watching-bucket-" + _ctx
    _c["title"] = "Buckets · " + _ctx
    CONTRACTS[_c["widget"]] = _c

# Context columns are Hysteresis' canvas grammar; heights come from
# Mu contracts + scores, not hand-tuned per-tile guesses.
CONTEXTS = {
    "mission": {"page": "Mission control", "switcher": "strip", "columns": [
        {"x": .003, "w": .492, "widgets": [
            ("status-card", 96, "Avery/JARVIS presence"),
            ("todos-card", 94, "important + urgent"),
            ("calendar30-card", 82, "today/week/30 rotation")]},
        {"x": .499, "w": .498, "widgets": [
            ("people-mission", 90, "Mission people orbit")]},
    ], "footer": ("desktops-card", 88, "Mission strip visible")},
    "mycelium": {"page": "Mycelium desktop", "switcher": "handle", "columns": [
        {"x": .003, "w": .326, "widgets": [
            ("myc-active-card", 95, "active four, no crop"),
            ("myc-directors-card", 95, "blocked/invalid lanes"),
            ("myc-marbles-card", 70, "burndown glance")]},
        {"x": .336, "w": .326, "widgets": [
            ("myc-projects-card", 100, "project statuses + blockers"),
            ("myc-lanes-card", 72, "tracked agents scaling")]},
        {"x": .669, "w": .328, "widgets": [
            ("myc-feed-card", 88, "fresh Mycelium events"),
            ("myc-capacity-card", 84, "autonomy capacity policy"),
            ("mru-list", 40, "legacy duplicate feed candidate")]},
    ]},
    "fpl": {"page": "FPL desktop", "switcher": "handle", "columns": [
        {"x": .003, "w": .492, "widgets": [
            ("projects-card", 100, "FPL project inventory"),
            ("fpl-feed-card", 86, "FPL-filtered latest"),
            ("myc-feed-card", 45, "wrong-context duplicate candidate")]},
        {"x": .502, "w": .495, "widgets": [
            ("people-fpl", 88, "FPL people, James M./W."),
            ("fpl-todos-card", 94, "Mike/Brian/investor fully visible"),
            ("fpl-capacity-card", 90, "heavy FPL capacity")]},
    ]},
    "project": {"page": "Project", "switcher": "handle", "columns": [
        {"x": .003, "w": .62, "widgets": [
            ("bucket-card", 100, "desktop -> bucket -> project -> resource")]},
        {"x": .630, "w": .367, "widgets": [
            ("people-fpl", 82, "people in FPL context"),
            ("fpl-capacity-card", 88, "bucket/project capacity rollup")]},
    ], "header": ("breadcrumb-card", 96, "navigation path")},
    "puget": {"page": "Puget desktop", "switcher": "handle", "columns": [
        {"x": .003, "w": .62, "widgets": [("bucket-puget", 96, "Puget projects")]},
        {"x": .630, "w": .367, "widgets": [("people-puget", 90, "Puget people")]}]},
    "ohm": {"page": "Ohm desktop", "switcher": "handle", "columns": [
        {"x": .003, "w": .62, "widgets": [("bucket-ohm", 96, "Ohm projects")]},
        {"x": .630, "w": .367, "widgets": [("people-ohm", 90, "Ohm people")]}]},
    "wagar": {"page": "Wagar Family", "switcher": "handle", "columns": [
        {"x": .003, "w": .62, "widgets": [("bucket-wagar", 96, "Wagar family")]},
        {"x": .630, "w": .367, "widgets": [("people-wagar", 90, "Wagar people")]}]},
}

GAP = .007
TOP = .003
BOTTOM = .997

def density(contract, w, h):
    for bp in contract["density_breakpoints"]:
        if h <= bp["max_h"]:
            return bp["mode"], bp["show"]
    return "roomy", contract["content_priorities"]

def solve_column(col, seen_groups):
    items, overflow = [], []
    for wid, score, reason in col["widgets"]:
        c = CONTRACTS[wid]
        group = c.get("duplicate_group")
        if group and group in seen_groups:
            overflow.append({"widget": wid, "score": score,
                             "reason": "duplicate %s; winner %s" % (group, seen_groups[group])})
            continue
        if group:
            seen_groups[group] = wid
        items.append({"widget": wid, "score": score, "reason": reason,
                      "contract": c, "h": c["preferred"]["h"]})
    avail = BOTTOM - TOP - GAP * max(0, len(items) - 1)
    # Overflow lowest score if even minimums cannot fit.
    while items and sum(i["contract"]["min"]["h"] for i in items) > avail:
        drop = min(items, key=lambda i: i["score"])
        items.remove(drop)
        overflow.append({"widget": drop["widget"], "score": drop["score"],
                         "reason": "minimum heights exceed column; Studio/drilldown"})
    total = sum(i["h"] for i in items)
    if total > avail:  # shrink lowest score toward min first
        excess = total - avail
        for i in sorted(items, key=lambda x: x["score"]):
            cut = min(excess, i["h"] - i["contract"]["min"]["h"])
            i["h"] -= cut; excess -= cut
            if excess <= 0:
                break
    elif total < avail:  # expand highest score toward max, then roomy
        extra = avail - total
        for i in sorted(items, key=lambda x: -x["score"]):
            add = min(extra, max(0, i["contract"]["max"]["h"] - i["h"]))
            i["h"] += add; extra -= add
            if extra <= 0:
                break
        if extra > 0 and items:
            max(items, key=lambda x: x["score"])["h"] += extra
    y = TOP; placed = []
    for i in items:
        c = i["contract"]; h = round(i["h"], 4)
        mode, show = density(c, col["w"], h)
        aspect = round((col["w"] * 16) / (h * 9), 3)
        placed.append({
            "widget": i["widget"], "surface": c["surface"], "title": c["title"],
            "score": i["score"], "reason": i["reason"],
            "bounds": {"x": col["x"], "y": round(y, 4), "width": col["w"], "height": h},
            "density": mode, "content_shown": show,
            "aspect_ratio": aspect,
            "aspect_ok": c["aspect_ratio"]["min"] <= aspect <= c["aspect_ratio"]["max"],
            "min_ok": col["w"] >= c["min"]["w"] and h >= c["min"]["h"] - .001,
            "contract": {"min": c["min"], "preferred": c["preferred"],
                         "max": c["max"], "aspect_ratio": c["aspect_ratio"],
                         "overflow_behavior": c["overflow_behavior"]}})
        y += h + GAP
    return placed, overflow

def solve(context):
    spec = CONTEXTS[context]; seen = {}; placed = []; overflow = []
    footer_h = 0; header_h = 0
    if spec.get("header"):
        header_h = CONTRACTS[spec["header"][0]]["preferred"]["h"] + GAP
    if spec.get("footer"):
        wid, score, reason = spec["footer"]; c = CONTRACTS[wid]
        footer_h = c["preferred"]["h"] + GAP
        seen[c["duplicate_group"]] = wid
    # Temporarily shrink usable bottom for footer contexts.
    global BOTTOM, TOP
    old_bottom, old_top = BOTTOM, TOP
    if footer_h:
        BOTTOM = old_bottom - footer_h
    if header_h:
        TOP = old_top + header_h
    try:
        for col in spec["columns"]:
            p, o = solve_column(col, seen); placed += p; overflow += o
    finally:
        BOTTOM, TOP = old_bottom, old_top
    if spec.get("header"):
        wid, score, reason = spec["header"]; c = CONTRACTS[wid]
        h = c["preferred"]["h"]; mode, show = density(c, .994, h)
        placed.insert(0, {"widget": wid, "surface": c["surface"], "title": c["title"],
                       "score": score, "reason": reason,
                       "bounds": {"x": .003, "y": .003, "width": .994, "height": h},
                       "density": mode, "content_shown": show,
                       "aspect_ratio": round((.994 * 16) / (h * 9), 3),
                       "aspect_ok": True, "min_ok": True,
                       "contract": {"min": c["min"], "preferred": c["preferred"],
                                    "max": c["max"], "aspect_ratio": c["aspect_ratio"],
                                    "overflow_behavior": c["overflow_behavior"]}})
    if spec.get("footer"):
        wid, score, reason = spec["footer"]; c = CONTRACTS[wid]
        h = c["preferred"]["h"]; mode, show = density(c, .994, h)
        placed.append({"widget": wid, "surface": c["surface"], "title": c["title"],
                       "score": score, "reason": reason,
                       "bounds": {"x": .003, "y": round(BOTTOM - h, 4),
                                  "width": .994, "height": h},
                       "density": mode, "content_shown": show,
                       "aspect_ratio": round((.994 * 16) / (h * 9), 3),
                       "aspect_ok": True, "min_ok": True,
                       "contract": {"min": c["min"], "preferred": c["preferred"],
                                    "max": c["max"], "aspect_ratio": c["aspect_ratio"],
                                    "overflow_behavior": c["overflow_behavior"]}})
    if spec.get("switcher") == "handle":
        c = CONTRACTS["switcher-handle-card"]
        placed.append({"widget": c["widget"], "surface": c["surface"],
                       "title": c["title"], "score": 60,
                       "reason": "desktop switcher collapsed; voice/hover/focus opens",
                       "bounds": {"x": .35, "y": .952, "width": .30, "height": .045},
                       "layer": 2, "density": "compact",
                       "content_shown": c["content_priorities"],
                       "aspect_ratio": round((.30 * 16) / (.045 * 9), 3),
                       "aspect_ok": True, "min_ok": True,
                       "contract": {"min": c["min"], "preferred": c["preferred"],
                                    "max": c["max"], "aspect_ratio": c["aspect_ratio"],
                                    "overflow_behavior": c["overflow_behavior"]}})
    # Validation: bounds, overlap (handle is overlay layer 2), dup groups.
    errors = []
    base = [p for p in placed if p.get("layer", 0) == 0]
    for p in base:
        b = p["bounds"]
        if b["x"] < 0 or b["y"] < 0 or b["x"] + b["width"] > 1.001 or b["y"] + b["height"] > 1.001:
            errors.append(p["widget"] + " out of bounds")
        if not p["min_ok"]:
            errors.append(p["widget"] + " below Mu minimum")
    for i, a in enumerate(base):
        for b in base[i + 1:]:
            A, B = a["bounds"], b["bounds"]
            if (A["x"] < B["x"] + B["width"] and B["x"] < A["x"] + A["width"] and
                    A["y"] < B["y"] + B["height"] and B["y"] < A["y"] + A["height"]):
                errors.append("overlap %s/%s" % (a["widget"], b["widget"]))
    groups = {}
    for p in placed:
        g = CONTRACTS[p["widget"]].get("duplicate_group")
        if g and g in groups:
            errors.append("duplicate group %s: %s/%s" % (g, groups[g], p["widget"]))
        if g:
            groups[g] = p["widget"]
    return {"context": context, "page": spec["page"], "switcher": spec["switcher"],
            "placements": placed, "overflow_studio_drilldown": overflow,
            "validation": {"ok": not errors, "errors": errors,
                           "placed": len(placed), "overflow": len(overflow)}}

MISSION_EXISTING = [
    ("status-card", .003, .003, .243, .225), ("clock-card", .250, .003, .245, .225),
    ("todos-card", .003, .235, .492, .235), ("calendar30-card", .003, .477, .492, .401),
    ("people-mission", .499, .003, .498, .875), ("desktops-card", .003, .885, .994, .112)]
# Call-ended rearrangement: A1 presence/next-up compacts, Deadwax
# stays glanceable, To Do + calendar absorb the freed height.
MISSION_IDLE = [
    ("status-card", .003, .003, .243, .155), ("clock-card", .250, .003, .245, .155),
    ("todos-card", .003, .165, .492, .255), ("calendar30-card", .003, .427, .492, .451),
    ("people-mission", .499, .003, .498, .875), ("desktops-card", .003, .885, .994, .112)]
def mission_layout(in_call):
    rows = MISSION_EXISTING if in_call else MISSION_IDLE
    out = validate_existing(rows)
    out["context"] = "mission-call" if in_call else "mission-idle"
    out["mode"] = "call" if in_call else "idle"
    return out

def validate_existing(rows):
    placed=[]; errors=[]
    for wid,x,y,w,h in rows:
        c=CONTRACTS[wid]; mode,show=density(c,w,h); aspect=round((w*16)/(h*9),3)
        min_ok=w>=c["min"]["w"] and h>=c["min"]["h"]-.001
        if not min_ok: errors.append(wid+" below Mu minimum")
        placed.append({"widget":wid,"surface":c["surface"],"title":c["title"],
                       "bounds":{"x":x,"y":y,"width":w,"height":h},
                       "density":mode,"content_shown":show,"aspect_ratio":aspect,
                       "aspect_ok":c["aspect_ratio"]["min"]<=aspect<=c["aspect_ratio"]["max"],
                       "min_ok":min_ok})
    for i,a in enumerate(placed):
        for b in placed[i+1:]:
            A,B=a["bounds"],b["bounds"]
            if A["x"]<B["x"]+B["width"] and B["x"]<A["x"]+A["width"] and A["y"]<B["y"]+B["height"] and B["y"]<A["y"]+A["height"]:
                errors.append("overlap %s/%s"%(a["widget"],b["widget"]))
    return {"context":"mission-existing","page":"Mission control","switcher":"strip",
            "placements":placed,"overflow_studio_drilldown":[],
            "validation":{"ok":not errors,"errors":errors,"placed":len(placed),"overflow":0}}

def proof():
    contexts = {name: solve(name) for name in CONTEXTS}
    contexts["mission-existing"] = validate_existing(MISSION_EXISTING)
    contexts["mission-idle"] = mission_layout(False)
    contexts["mission-call"] = mission_layout(True)
    return {"generated_by": "hysteresis_layout.py",
            "contract_fields": ["min", "preferred", "max", "aspect_ratio",
                                "density_breakpoints", "content_priorities",
                                "overflow_behavior", "duplicate_group", "drill"],
            "contracts": CONTRACTS, "contexts": contexts,
            "same_widget_reflow": {
                "people": {k: next((p["bounds"] for p in v["placements"]
                                    if p["widget"].startswith("people-")), None)
                           for k, v in contexts.items()},
                "feed": {k: [p["widget"] for p in v["placements"]
                             if CONTRACTS[p["widget"]].get("duplicate_group") == "feed"]
                         for k, v in contexts.items()},
                "todo": {k: [p["widget"] for p in v["placements"]
                             if CONTRACTS[p["widget"]].get("duplicate_group") == "todo"]
                         for k, v in contexts.items()}}}

if __name__ == "__main__":
    out = proof()
    json.dump(out, open(os.path.join(HERE, "hysteresis-layout-proof.json"), "w"), indent=1)
    for name, ctx in out["contexts"].items():
        print(name, ctx["validation"],
              [(p["widget"], p["bounds"]["height"], p["density"]) for p in ctx["placements"]],
              "overflow", [o["widget"] for o in ctx["overflow_studio_drilldown"]])
