#!/usr/bin/env python3
"""Collapsed org (Avery Dec 20 23:34-23:50): Avery center, Muse agent
Chief of Staff below, flat team flanking, Hermes under James Wagar, worlds
logo-cards beneath with real director counts/status from directors_list.json.
Ping: ping-events.json {from,to,ts} <180s embeds detail field 6 on sender;
renderer animates dot sender->target once per ts. Detail <=128 bytes."""
import json, os, time
from identity import load as load_registry

def _debug_inject(spec):
    try:
        import json as _j, os as _o
        _d=_j.load(open(_o.path.join(_o.path.dirname(_o.path.abspath(__file__)),"debug-mode.json")))
        _on=_d.get("debug",True); _ann=_d.get("annotate",True)
        _tok=""
        try:
            _m=_j.load(open(_o.path.join(_o.path.dirname(_o.path.abspath(__file__)),"debug-metrics.json")))
            if _m.get("tokens_per_sec") is not None: _tok=" tok:"+str(_m["tokens_per_sec"])
        except Exception: pass
        import re as _re
        _fleet=""
        try:
            def _lst(fn,key):
                _r=_j.load(open(_o.path.join(_o.path.dirname(_o.path.abspath(__file__)),fn)))
                return _j.loads(_r["content"][0]["text"])[key]
            _ag=_lst("agents_list.json","agents"); _di=_lst("directors_list.json","directors"); _de=_lst("desktops_list.json","desktops")
            _comp=len({a.get("device") for a in _ag if a.get("device")})
            _blk=sum(1 for d in _di if (d.get("state") or {}).get("phase") in ("blocked","invalid-dispatch") or d.get("blocked_reason"))
            _back=sum((d.get("backlog") or {}).get("count",0) for d in _di)
            _fleet=" fleet:%d agents:%d dir:%d desk:%d blk:%d backlog:%d"%(_comp,len(_ag),len(_di),len(_de),_blk,_back)
        except Exception: pass
        _base=_re.sub(r"\s*(debug:(on|off)|annotate:(on|off)|tok:[0-9.]+|(fleet|agents|dir|desk|blk|backlog):[0-9]+)","",str(spec.get("data",{}).get("detail","")))
        if "data:" not in _base: _base=(_base+" data:mixed").strip()
        spec.setdefault("data",{})["detail"]=(_base+" debug:"+("on" if _on else "off")+" annotate:"+("on" if _ann else "off")+_tok+_fleet).strip()
    except Exception: pass
    return spec
reg = load_registry()
HERE = os.path.dirname(os.path.abspath(__file__))
def node(id, parent, label, kind, desc, proj, host, state="good", ping=""):
    detail = f"org|{parent or ''}|{kind}|{desc}|{proj}|{host}|{ping}"
    assert len(detail.encode()) <= 128, (id, detail)
    return {"id": id, "label": label, "kind": "gateway", "state": state,
            "detail": detail, "segments": ["live"], "sites": [host]}
def directors():
    try:
        raw = json.load(open(os.path.join(HERE, "directors_list.json")))
        return json.loads(raw["content"][0]["text"])["directors"]
    except Exception:
        return []
LANE_WORLD = {"mycelium": "mycelium", "asset-library": "mycelium",
              "s22-fungos": "mycelium", "umie": "mycelium", "kurts-law": "fpl"}
stats = {}
for d in directors():
    w = LANE_WORLD.get(d.get("lane"))
    if not w: continue
    s = stats.setdefault(w, {"n": 0, "blocked": 0, "backlog": 0})
    s["n"] += 1
    s["backlog"] += (d.get("backlog") or {}).get("count", 0)
    if (d.get("state") or {}).get("phase") in ("blocked", "invalid-dispatch") or d.get("blocked_reason"):
        s["blocked"] += 1
def world_desc(wid):
    s = stats.get(wid)
    if not s or not s["n"]: return ""
    parts = [f"\u25c6{s['n']}"]
    if s["blocked"]: parts.append(f"\u26a0{s['blocked']}")
    if s["backlog"]: parts.append(f"\u25a4{s['backlog']}")
    return " · ".join(parts)
ping, ping_from = "", None
try:
    p = json.load(open(os.path.join(HERE, "ping-events.json")))
    if time.time() - float(p["ts"]) < 180:
        ping = f"{p['to']}@{int(float(p['ts']))}"; ping_from = p.get("from", "muse")
except Exception:
    pass
try:
    presence = json.load(open(os.path.join(HERE, "presence.json")))
except Exception:
    presence = {}
def pmeet(pid):
    return (presence.get(pid) or {}).get("meeting", "")
def pstate(pid):
    st = (presence.get(pid) or {}).get("state", "unknown")
    return {"online": "good", "away": "warning"}.get(st, "neutral")
try:
    zoom = json.load(open(os.path.join(HERE, "org-zoom.json"))).get("mode", "names")
except Exception:
    zoom = "names"
nodes = [node("avery", None, "Avery", "root", "zoom:" + zoom, "", pmeet("avery"), pstate("avery")),
         node("muse", "avery", "Muse", "director", "agent · Chief of Staff", "", pmeet("muse"),
              pstate("muse"), ping=ping if ping_from == "muse" else "")]
try:
    badges = json.load(open(os.path.join(HERE, "person-badges.json")))
except Exception:
    badges = {}
try:  # live Marbles open counts (feed producer), keyed by full name
    counts = json.load(open(os.path.join(HERE, "person-open-counts.json")))
except Exception:
    counts = {}
for pid, p in reg["people"].items():  # roster auto-sync: registry org=true, order = flank order
    if not p.get("org"): continue
    label = p["name"].split()[0]  # first names only (Avery Dec 21)
    n = counts.get(p["name"]) or (1 if badges.get(pid) else 0)
    desc = str(n) if n else ""
    nodes.append(node(pid, "avery", label, "person", desc, "", pmeet(pid), pstate(pid)))
for wid, label in [("mycelium", "Mycelium"), ("fpl", "FPL"), ("ohm", "Ohm"), ("puget", "Puget"), ("player", "Player")]:
    s = stats.get(wid, {})
    nodes.append(node("world-" + wid, "muse", label, "desktop", world_desc(wid),
                      str(s.get("blocked") or ""), "", "warning" if s.get("blocked") else "good"))
nodes.append(node("hermes", "james-wagar", "Hermes", "agent",
                  "agent · Chief of Staff", "", "", pstate("hermes"),
                  ping=ping if ping_from == "hermes" else ""))
nodes.append(node("instinct", "duncan", "Instinct", "agent",
                  "agent · Duncan's go-to", "", "", pstate("instinct")))
# Theseus directors + agents visible live (Avery Dec 21 01:19 PT)
for d in directors():
    phase = (d.get("state") or {}).get("phase", "")
    nodes.append(node("director-" + d["lane"], "muse", d["lane"], "director",
                      "%s · ▤%s" % (phase, (d.get("backlog") or {}).get("count", 0)),
                      "", "", "warning" if phase in ("blocked", "invalid-dispatch") else "good"))
try:
    _ag = json.loads(json.load(open(os.path.join(HERE, "agents_list.json")))["content"][0]["text"])["agents"]
    _recent = sorted(_ag, key=lambda a: -a.get("last_progress_at", 0))[:4]
    for a in _recent:
        nodes.append(node("agent-" + a["id"].split(":")[-1][:8], "muse",
                          "pi@" + (a.get("device") or "?"), "agent",
                          a.get("model") or "", "", "", "good"))
    nodes.append(node("agents-total", "muse", "%d agents" % len(_ag), "agent", "live", "", "", "good"))
except Exception:
    pass
for d in directors():
    if (d.get("state") or {}).get("phase") in ("blocked", "invalid-dispatch"):
        nodes.append(node("blocker-" + d["lane"], "muse", d["lane"], "blocker",
                          f"\u25a4{(d.get('backlog') or {}).get('count', 0)}",
                          "", "", "warning"))
spec = {"schema_version": 2, "id": "agent-diagram", "kind": "network_topology", "title": " ",
        "segments": [{"id": "live", "kind": "lan", "label": "Live", "site": "fleet"}],
        "links": [], "conflicts": 0, "nodes": nodes, "data": {}}
json.dump(_debug_inject(spec), open(os.path.join(HERE, "spec-orgchart-v2.json"), "w"), indent=1)
# Separate host tiles (Avery Dec 21 00:19): orbit tile = people only,
# desktops tile = world cards + blockers only. Same nodes, split specs.
orbit = dict(spec); orbit["nodes"] = [n for n in nodes if not n["id"].startswith(("world-", "blocker-", "director-", "agent-")) and n["id"]!="agents-total"]  # B1 people principals only; Theseus flow is B2
json.dump(_debug_inject(orbit), open(os.path.join(HERE, "spec-orgchart-v2.json"), "w"), indent=1)
desk = dict(spec); desk["id"] = "desktops-diagram"
desk["nodes"] = [n for n in nodes if n["id"].startswith(("world-", "blocker-", "director-", "agent-")) or n["id"]=="agents-total"]  # B2 agents/desktops context flow
# B2 desktops spec is Mu/Soil producer-owned (mu_ssr_spec.desktops_spec
# via tile_kick); loop must not overwrite it headless (Avery Dec 21
# 02:35 PT flip/regression). desk spec kept for reference only.
# json.dump(_debug_inject(desk), open(os.path.join(HERE, "spec-desktops.json"), "w"), indent=1)
print("collapsed", len(nodes), "nodes", stats, "ping", ping or "-")
