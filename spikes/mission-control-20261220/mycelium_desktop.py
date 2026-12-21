#!/usr/bin/env python3
"""Mycelium desktop as ranked tiles, not one mega-widget.

Hysteresis composition step: candidate widgets carry score+reason;
selected tiles fill TV slots, overflow goes to Studio/drilldown.
Live sources: Marbles tasks/tracked lanes, directors/agents/desktops
refresh-loop caches, Unibus consumer events. Cache age shown honestly.
Tiles: active epics, projects, directors, Marbles, feed/latest, lanes.
"""
import collections, concurrent.futures, datetime, html, json, os, subprocess, sys, time
import capacity_policy
HERE=os.path.dirname(os.path.abspath(__file__))
CLIENT=os.path.expanduser("~/workspace/custom-connectors/custom.fpl-mcp/bin/client.py")
CACHE=os.path.join(HERE,"mycelium-tasks.json")
PROJECTS=["mycelium","mycelium-program","soil","marbles","vfs"]
LABELS={"mycelium":"Mycelium","mycelium-program":"Program","soil":"Soil / Loam","marbles":"Marbles","vfs":"VFS"}
ALIASES={"soil":"soil","loam":"soil","mu":"soil","marbles":"marbles","program":"mycelium-program","canvas":"mycelium","theseus":"mycelium-program","hysteresis":"mycelium","mycelium":"mycelium","widgets":"marbles","directors":"mycelium-program","vfs":"vfs","active":"mycelium","umie":"mycelium","documentation":"mycelium","docs":"mycelium","devx":"mycelium","ingress":"mycelium"}
LANES=["mycelium","asset-library","s22-fungos","umie"]
ACTIVE=[("1","Studio parity","studio-canvas-firetv-parity-20261221","same widgets · codes · producers"),("2","tvOS → iOS","canvas-tvos-thin-target-1213","deferred · iOS after"),("3","Theseus REPL + MCP","theseus-live-repl-mcp-spore-20261221","edit spore live · receipt + shot"),("4","Git delivery","git-merge-deploy-worktree-hygiene-20261221","no stale trees · merge/deploy receipt")]
IOS_ID="canvas-ios-after-tvos-20261221"; WIDGETS_ID="marbles-spore-widgets-20261221"
# Project lanes: label, tracked id, director lane, drill alias, next action
PROJECT_LANES=[
 ("Umie","component-umie-health-20261221","umie","umie","valid dispatch + typed completion"),
 ("Loam","component-loam-health-20261221","mycelium","loam","live image sync receipt"),
 ("Soil","component-soil-health-20261221","mycelium","soil","Mu SSR live-edit receipt"),
 ("Mycelium","component-mycelium-health-20261221","mycelium","mycelium","unblock director, typed completion"),
 ("VFS","component-vfs-health-20261221","asset-library","vfs","canonical namespace + widgets"),
 ("Mu","component-mu-health-20261221","mycelium","mu","widget contracts, distinct from Hysteresis"),
 ("Ingress","component-ingress-health-20261221","mycelium","ingress","route/health/entitlement status"),
 ("Documentation","component-documentation-health-20261221","mycelium","docs","docs inventory + stale detection"),
 ("DevX","component-devx-health-20261221","mycelium","devx","REPL/MCP edit loop receipt"),
 ("Hysteresis","component-hysteresis-health-20261221","mycelium","hysteresis","reactive ranking, incremental publish"),
]
COMPONENTS=["umie","mycelium","fungos","soil","loam","vfs","mu","ingress","documentation","devx","theseus","marbles","directors","hysteresis"]
TRACKED_IDS=([a[2] for a in ACTIVE]+[IOS_ID,WIDGETS_ID,"mycelium-active-four-20261221","mycelium-component-health-20261221","hysteresis-reactive-layout-20261221","agent-turns-unibus-20261221"]+["component-%s-health-20261221"%c for c in COMPONENTS])
JUNK={"--help","-h","help","--version","version",""}
ICONS={"Umie":"⬢","Loam":"⬣","Soil":"◈","Mycelium":"✿","VFS":"▦","Mu":"▣","Ingress":"⇥","Documentation":"▤","DevX":"⌘","Hysteresis":"◐"}
DIR_ICONS={"asset-library":"▦","mycelium":"✿","s22-fungos":"▣","umie":"⬢"}
def esc(x): return html.escape(str(x or ""))
def _call(name,args,tag):
    p="/tmp/myc-args-%s.json"%tag; json.dump(args,open(p,"w"))
    raw=subprocess.check_output([sys.executable,CLIENT,"call-tool","--name",name,"--arguments-file",p],timeout=60)
    return json.loads(json.loads(raw)["content"][0]["text"])
def fetch():
    out,tracked={},{}; jobs=[]
    with concurrent.futures.ThreadPoolExecutor(max_workers=8) as ex:
        for p in PROJECTS: jobs.append(("project",p,ex.submit(_call,"tasks_list",{"project":p,"limit":50},p)))
        for tid in TRACKED_IDS: jobs.append(("tracked",tid,ex.submit(_call,"tasks_get",{"id":tid},tid)))
        for kind,key,fut in jobs:
            try: v=fut.result()
            except Exception as e: print("fetch fail",kind,key,e); continue
            if kind=="project": out[key]=[t for t in v.get("tasks",[]) if t.get("status") not in ("closed","done")]
            elif v.get("task"): tracked[key]=v["task"]
    if out or tracked: json.dump({"fetched_at":time.time(),"projects":out,"tracked":tracked},open(CACHE,"w"),indent=1)
    return out
def load():
    try:
        d=json.load(open(CACHE)); return d.get("projects",{}),d.get("fetched_at",0),d.get("tracked",{})
    except Exception: return {},0,{}
def _content(f):
    try: return json.loads(json.load(open(os.path.join(HERE,f)))["content"][0]["text"])
    except Exception: return {}
def directors(): return [x for x in _content("directors_list.json").get("directors",[]) if x.get("lane") in LANES]
def agents(): return _content("agents_list.json").get("agents",[])
def age_label(ts):
    if not ts: return "no fetch yet"
    s=int(time.time()-ts)
    return "live · %ds ago"%s if s<90 else "live · %dm ago"%(s//60) if s<5400 else "stale · %dh ago"%(s//3600)
def rel(ts):
    try:
        if isinstance(ts,(int,float)): sec=time.time()-(ts/1000 if ts>1e12 else ts)
        else: sec=(datetime.datetime.now(datetime.timezone.utc)-datetime.datetime.fromisoformat(str(ts).replace("Z","+00:00"))).total_seconds()
    except Exception: return ""
    sec=max(0,int(sec)); return "%ds"%sec if sec<60 else "%dm"%(sec//60) if sec<3600 else "%dh"%(sec//3600) if sec<86400 else "%dd"%(sec//86400)
def chip(st):
    cls={"open":"open","in_progress":"work","review":"review","blocked":"bad","deferred":"defer","closed":"done"}.get(st,"")
    return '<span class="chip %s">%s</span>'%(cls,esc(st or "unknown"))
CSS=("<style>.t{height:100%;background:#0a141f;border-radius:14px;padding:11px 13px;font:600 14px system-ui;color:#e8f1f8;box-sizing:border-box;overflow:hidden;display:flex;flex-direction:column;gap:7px}"
".h{display:flex;justify-content:space-between;align-items:baseline;color:#8b98a5;font-size:11px;font-weight:850;letter-spacing:.1em}.h b{color:#7ee2b8;font-size:14px}.age{letter-spacing:0;text-transform:none}"
".chip{font-size:10.5px;font-weight:850;padding:2px 8px;border-radius:99px;background:rgba(139,152,165,.18);color:#c7d6e2;white-space:nowrap}.chip.open{color:#e8c98a}.chip.defer{color:#8b98a5}.chip.bad{color:#ff8a8a}.chip.work,.chip.done{color:#7ee2b8}.chip.review{color:#7cc7ff}"
".row{display:flex;align-items:center;gap:9px;padding:6px 10px;overflow:hidden;border:1px solid rgba(126,226,184,.22);border-radius:13px;background:linear-gradient(160deg,rgba(16,60,44,.45),rgba(10,26,38,.95));flex:1;min-height:0}"
".num{font-size:21px;font-weight:900;color:#7ee2b8;width:34px;height:34px;border:1px solid rgba(126,226,184,.4);border-radius:50%;display:flex;align-items:center;justify-content:center;flex:0 0 auto}.ttl{font-size:15.5px;font-weight:900;line-height:1.15;white-space:nowrap}.proof{color:#9fb4c4;font-size:10.5px;max-width:96px;margin-left:auto;text-align:right;line-height:1.25}.dim{color:#8b98a5;font-size:11.5px}.bad{color:#ff8a8a}.ok{color:#7ee2b8}"
".proj{display:grid;grid-template-columns:1fr 1fr;grid-auto-rows:minmax(0,1fr);gap:6px;flex:1;min-height:0}.pc{border:1px solid rgba(139,152,165,.22);border-radius:11px;padding:4px 8px;overflow:hidden;min-width:0;min-height:0;display:flex;flex-direction:column;justify-content:center;gap:2px;background:rgba(16,34,48,.55)}.pc.bad{border-color:rgba(255,138,138,.55)}.pc.ok{border-color:rgba(126,226,184,.45)}"
".pc .pn{font-weight:900;font-size:14px;display:flex;align-items:center;gap:8px}.pc .ico{font-size:18px;color:#7ee2b8}.pc .pm{color:#9fb4c4;font-size:10.5px;line-height:1.2;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.pc .nx{color:#d7e3ee;font-size:11px;line-height:1.2;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}"
".dir{display:flex;gap:8px;align-items:center;padding:6px 4px;overflow:hidden;border-bottom:1px solid rgba(139,152,165,.14);flex:1;min-height:0}.dir .ico{font-size:20px;color:#7ee2b8}.dir b{font-size:15px;white-space:nowrap}.dir .cur{color:#9fb4c4;font-size:11.5px;flex:1;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.backlog{background:rgba(139,152,165,.18);border-radius:99px;padding:2px 8px;font-size:12px;font-weight:850}"
".kb{display:flex;gap:16px;flex-wrap:wrap}.kb span{color:#9fb4c4;font-size:12.5px}.kb b{color:#e8f1f8;font-size:24px}.bar{display:flex;height:13px;border-radius:99px;overflow:hidden;background:rgba(139,152,165,.18)}.bar i{display:block}"
".lat{display:flex;gap:10px;align-items:center;padding:8px 2px;border-bottom:1px solid rgba(139,152,165,.1);font-size:14px;flex:1;min-height:0}.av{width:32px;height:32px;border-radius:50%;background:rgba(126,226,184,.16);color:#7ee2b8;display:flex;align-items:center;justify-content:center;font-weight:900;flex:0 0 auto}.lat .a{color:#7cc7ff;font-weight:850;white-space:nowrap}.lat .x{flex:1;line-height:1.3}.lat time{color:#71808f;font-size:12px;white-space:nowrap}"
".say{color:#5f7484;font-size:11.5px;margin-top:auto}.score{color:#5f7484;font-size:10px}"+capacity_policy.CAP_CSS+"</style>")
def tile(wid,title,age,body,source):
    return {"schema_version":2,"id":wid,"kind":"rich_card","title":" ","format":"markdown",
      "body":CSS+'<section class="t"><div class="h"><span><b>%s</b></span><span class="age">%s</span></div>%s</section>'%(esc(title),esc(age),body),
      "data":{"state":"ready","provenance":"live","source":source,"detail":"renderer:mu-ssr data:mixed tile:"+wid,
              "detail":"renderer:mu-ssr data:mixed tile:"+wid+" contract:"+wid}}
def feed_events():
    rows=[]
    try: rows=json.load(open(os.path.join(HERE,"unibus-events.json")))
    except Exception: pass
    return [r for r in rows if str(r.get("action","")).strip().lower() not in JUNK]
def compose(projects,fetched,tracked,dirs,ags):
    """Hysteresis solver: Mu contracts + urgency/context -> placements."""
    import hysteresis_layout
    solved=hysteresis_layout.solve("mycelium")
    working=[a for a in ags if a.get("phase")=="working"]
    ev=feed_events(); fresh=rel(ev[0].get("timestamp")) if ev else "none"
    comp={"generated_at":datetime.datetime.now(datetime.timezone.utc).isoformat(),
          "context":"mycelium-desktop","solver":"hysteresis_layout.solve",
          "placements":solved["placements"],
          "selected_tv":[p["widget"] for p in solved["placements"]],
          "overflow_studio_drilldown":solved["overflow_studio_drilldown"],
          "validation":solved["validation"],
          "inputs":{"marbles_age":age_label(fetched),"directors":len(dirs),
                    "agents_working":len(working),"latest_event_age":fresh}}
    json.dump(comp,open(os.path.join(HERE,"hysteresis-composition.json"),"w"),indent=1)
    return comp
def specs():
    projects,fetched,tracked=load(); dirs=directors(); ags=agents()
    working=[a for a in ags if a.get("phase")=="working"]
    dir_by={d.get("lane"):d for d in dirs}; age=age_label(fetched)
    comp=compose(projects,fetched,tracked,dirs,ags)
    # Active epics tile
    rows=[]
    for num,label,tid,proof in ACTIVE:
        t=tracked.get(tid,{}); extra=""
        if num=="2": extra=' <span class="dim">iOS %s</span>'%esc(tracked.get(IOS_ID,{}).get("status") or "untracked")
        rows.append('<div class="row"><span class="num">%s</span><span class="ttl">%s</span>%s%s<span class="proof">%s</span></div>'%(num,esc(label),chip(t.get("status")),extra,esc(proof)))
    active=tile("myc-active-card","ACTIVE EPICS",age,"".join(rows)+'<div class="say">Mu contract · Hysteresis placed · overflow → Studio</div>',"Marbles active-four records")
    # Project tiles/cards
    cards=[]
    for label,tid,lane,alias,nxt in PROJECT_LANES:
        t=tracked.get(tid,{}); d=dir_by.get(lane,{}); phase=(d.get("state") or {}).get("phase") or ""
        backlog=(d.get("backlog") or {}).get("count")
        proj_key={"Soil":"soil","Mycelium":"mycelium","VFS":"vfs","Loam":"soil"}.get(label)
        open_n=len(projects.get(proj_key,[])) if proj_key else None
        cls="bad" if phase in ("blocked","invalid-dispatch") else "ok" if phase in ("worker","active") else ""
        meta=" · ".join(x for x in [phase,("backlog %s"%backlog if backlog is not None else ""),("%s%s open"%(open_n,"+" if open_n and open_n>=50 else "") if open_n is not None else "")] if x)
        cards.append('<div class="pc %s" title="open %s"><div class="pn"><span class="ico">%s</span><span>%s</span>%s</div><div class="pm">%s</div><div class="nx">%s</div></div>'%(cls,esc(alias),esc(ICONS.get(label,"⬢")),esc(label),chip(t.get("status")),esc(meta),esc(nxt)))
    projects_tile=tile("myc-projects-card","PROJECTS",age,'<div class="proj">%s</div>'%"".join(cards),"Marbles project lanes + directors")
    # Directors tile
    drows=[]
    for d in dirs:
        phase=(d.get("state") or {}).get("phase") or "unknown"
        cur=(d.get("current") or {}).get("task") or (d.get("backlog") or {}).get("next_task") or ""
        cls="bad" if phase in ("blocked","invalid-dispatch") else "ok" if phase in ("worker","active") else ""
        drows.append('<div class="dir"><span class="ico">%s</span><b>%s</b><span class="%s">%s</span><span class="backlog">%s</span><span class="cur">%s</span></div>'%(esc(DIR_ICONS.get(d.get("lane"),"⬢")),esc(d.get("lane")),cls,esc(phase),esc((d.get("backlog") or {}).get("count",0)),esc(cur.replace("-"," ")[:54])))
    directors_tile=tile("myc-directors-card","DIRECTORS",age,"".join(drows)+'<div class="say">blocked lanes rank up · capacity in policy tile</div>',"directors_list cache")
    # Marbles burndown/Kanban/epics
    counts=collections.Counter(t.get("status") or "unknown" for t in tracked.values())
    total=max(1,sum(counts.values())); colors={"open":"#e8c98a","in_progress":"#7ee2b8","review":"#7cc7ff","blocked":"#ff8a8a","deferred":"#8b98a5"}
    bar="".join('<i style="width:%.1f%%;background:%s"></i>'%(100*counts.get(k,0)/total,colors[k]) for k in colors if counts.get(k))
    kb="".join('<span><b>%d</b> %s</span>'%(counts.get(k,0),k) for k in ("open","in_progress","review","blocked","deferred"))
    proj_counts=" · ".join("%s %s"%(LABELS[p],("%d+"%len(projects.get(p,[]))) if len(projects.get(p,[]))>=50 else len(projects.get(p,[]))) for p in PROJECTS)
    latest=sorted(tracked.values(),key=lambda t:t.get("updated_at") or 0,reverse=True)[:3]
    lrows="".join('<div class="lat">%s<span class="x">%s</span><time>%s</time></div>'%(chip(t.get("status")),esc(t.get("title") or t.get("id")),esc(rel(t.get("updated_at")))) for t in latest)
    marbles=tile("myc-marbles-card","MARBLES",age,'<div class="kb">%s</div><div class="bar">%s</div><div class="dim">%s</div><div class="say">burndown / Kanban · latest in feed</div>'%(kb,bar,esc(proj_counts)),"Marbles tracked records")
    # Feed/latest tile: Unibus events + working agents + director blockers
    ev=feed_events()[:4]
    def human(a):
        a=str(a or "").replace("tasks create","created").replace("tasks update","updated").replace("-20261221","").replace("-"," ")
        return a[:72]
    erows="".join('<div class="lat"><span class="av">%s</span><span class="x"><span class="a">%s</span> %s</span><time>%s</time></div>'%(esc((e.get("actor") or "A")[:1]),esc(e.get("actor") or "agent"),esc(human(e.get("action"))),esc(rel(e.get("timestamp")))) for e in ev)
    _evtxt=" ".join(e.get("action","") for e in ev)
    arows="".join('<div class="lat"><span class="av">▶</span><span class="x"><span class="a">%s</span> working · %s</span><time>%s</time></div>'%(esc(a.get("device") or "agent"),esc(human(a.get("title") or a.get("id"))),esc(rel(a.get("last_progress_at")))) for a in working[:3] if (a.get("title") or "") not in _evtxt)
    feed=tile("myc-feed-card","FEED","event %s ago"%(rel(ev[0].get("timestamp")) if ev else "none"),erows+arows+'<div class="say">typed agent turns → Unibus → Hysteresis</div>',"Unibus consumer + agents_list")
    # Lanes readable: agents working + director queues, no finance overlap
    _lanes=[]
    try: _lanes=json.load(open(os.path.join(HERE,"agent-lanes.json"))).get("active_lanes",[])
    except Exception: pass
    lanes_body='<div class="kb"><span><b>%d</b> tracked lanes</span><span><b>%d/%d</b> agents working</span></div>'%(len(_lanes),len(working),len(ags))
    for _l in _lanes[:4]:
        if _l.get("kind")=="mcp-session":
            lanes_body+='<div class="lat"><span class="av">M</span><span class="x"><span class="a">MCP</span> %s calls · %s</span><time>%s</time></div>'%(esc(_l.get("calls")),esc(", ".join(_l.get("projects",[])) or "session"),esc(rel(_l.get("last_seen"))))
        else:
            lanes_body+='<div class="lat"><span class="av">▶</span><span class="x"><span class="a">%s</span> %s</span><time>%s</time></div>'%(esc(_l.get("device")),esc(str(_l.get("title") or "").replace("-"," ")[:58]),esc(rel(_l.get("last_seen"))))
    lanes_body+='<div class="say">active set scales from MCP tap + working agents</div>'
    lanes=tile("myc-lanes-card","LANES",age,lanes_body,"directors/agents caches")
    capacity=tile("myc-capacity-card","CAPACITY","policy",capacity_policy.capacity_body("mycelium"),"capacity policy + directors cache/receipt")
    return {"spec-mycelium.json":active,"spec-myc-active.json":active,"spec-myc-projects.json":projects_tile,
            "spec-myc-directors.json":directors_tile,"spec-myc-marbles.json":marbles,
            "spec-myc-feed.json":feed,"spec-myc-lanes.json":lanes,
            "spec-myc-capacity.json":capacity,
            "spec-switcher-handle.json":capacity_policy.switcher_handle_spec()}
def spec(): return specs()["spec-mycelium.json"]
def drill(alias):
    p=ALIASES.get(alias,alias); projects,fetched,tracked=load(); tasks=projects.get(p,[])
    lane=next((x for x in PROJECT_LANES if x[3]==alias),None)
    head=""
    if lane:
        t=tracked.get(lane[1],{}); head='<div class="apps">%s · %s · next: %s</div>'%(esc(lane[0]),esc(t.get("status") or "untracked"),esc(lane[4]))
    rows="".join('<div class="r"><span class="st %s">%s</span>%s<span class="id">%s</span></div>'%(esc(t.get("status")),esc(t.get("status")),esc(t.get("title") or t.get("id")),esc(t.get("id"))) for t in tasks[:14])
    body=("<style>.od{font:500 13px system-ui;color:#d7e3ee;background:#0a141f;height:100%%;padding:12px 18px;border-radius:14px}.od h1{font-size:17px;margin:0 0 4px}.od .apps{color:#8b98a5;margin-bottom:10px}.od .r{padding:6px 2px;border-bottom:1px solid rgba(139,152,165,.14);white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.od .st{color:#e8c98a;font-weight:800;margin-right:8px}.od .id{color:#5f7484;margin-left:8px;font-size:11px}</style>"
      '<section class="od"><h1>%s</h1>%s<div class="apps">Mycelium desktop · %d open Marbles · %s</div>%s</section>'%(esc(lane[0] if lane else LABELS.get(p,p)),head,len(tasks),esc(age_label(fetched)),rows or '<div class="r">no open project tasks captured; lane record above is the status</div>'))
    return {"schema_version":2,"id":"mru-list","kind":"rich_card","title":" ","format":"markdown","body":body,"data":{"state":"ready","provenance":"live","source":"mycelium_desktop.py open "+alias,"detail":"renderer:mu-ssr data:mixed debug:off"}}
if __name__=="__main__":
    if len(sys.argv)>2 and sys.argv[1]=="open":
        s=drill(sys.argv[2]); json.dump(s,open(os.path.join(HERE,"spec-open-%s.json"%sys.argv[2]),"w"),indent=1); print("open",sys.argv[2],len(s["body"]))
    else:
        if "--cached" not in sys.argv:
            got=fetch(); print("fetched",{k:len(v) for k,v in got.items()})
        for fn,s in specs().items(): json.dump(s,open(os.path.join(HERE,fn),"w"),indent=1); print(fn,len(s["body"]))
