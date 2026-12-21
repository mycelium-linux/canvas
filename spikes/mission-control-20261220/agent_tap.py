#!/usr/bin/env python3
"""Continuous agent tracking tap -> human feed rows + active lanes.

Sources (metadata only): mcp-tap.jsonl (FPL MCP client tap, keyed by
session/ppid/tool/project), agents_list/directors_list caches,
mycelium-tasks tracked Marbles diff. Normalizes, dedupes, rolls up.
Active set scales automatically: working agents + recent MCP sessions.
No secrets, no transcript dumping.
"""
import collections, datetime, json, os, time
HERE=os.path.dirname(os.path.abspath(__file__))
STATE=os.path.join(HERE,"agent-tap-state.json")
JUNK={"--help","-h","help",""}
def load(p,default):
    try: return json.load(open(os.path.join(HERE,p)))
    except Exception: return default
def content(p):
    try: return json.loads(json.load(open(os.path.join(HERE,p)))["content"][0]["text"])
    except Exception: return {}
def now_iso(): return datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
def main():
    state=load("agent-tap-state.json",{"agents":{},"tracked":{},"seen":[]})
    seen=set(state.get("seen",[])); events=[]
    def norm_project(v):
        v=str(v or "").strip()
        return {"fpl":"FPL","mycelium":"Mycelium","mycelium-program":"Mycelium"}.get(v.lower(), v or "Unknown")
    def emit(key,actor,action,kind="dispatch",project=None,session=None,timestamp=None):
        if key in seen or action.strip().lower() in JUNK: return
        seen.add(key); events.append({"timestamp":timestamp or now_iso(),"actor":actor,"action":action,
            "kind":kind,"level":"good","source":"agent-tap","project":norm_project(project),
            "session":session or None,
            "identity_source":"mcp-session" if session else "synthetic-rollup",
            "tap_key":key})
    # MCP tap rollup: sessions active in last 15 min, grouped by ppid/session
    tap=[]
    try:
        for line in open(os.path.join(HERE,"mcp-tap.jsonl")):
            try: tap.append(json.loads(line))
            except Exception: pass
    except Exception: pass
    cutoff=time.time()-900; sessions={}
    for r in tap:
        try: ts=datetime.datetime.fromisoformat(r["timestamp"].replace("Z","+00:00")).timestamp()
        except Exception: continue
        if ts<cutoff: continue
        # ppid is per client invocation, not an agent identity. Without a
        # real session id, roll up by project/tool family so active lanes
        # scale with work, not process churn. Session id wins when present.
        _proj=(r.get("args") or {}).get("project") or ""
        _tool=str(r.get("tool") or "")
        _family=_tool.split("_")[0] if _tool else "mcp"
        key=r.get("session") or ("mcp:%s:%s"%(_proj or _family,_family))
        s=sessions.setdefault(key,{"session":key,"tools":collections.Counter(),"projects":set(),
                                   "ppids":set(),
                                   "first":r["timestamp"],"last":r["timestamp"],"calls":0,"errors":0})
        s["ppids"].add(r.get("ppid"))
        s["tools"][r.get("tool","?")]+=1; s["calls"]+=1; s["last"]=r["timestamp"]
        if r.get("outcome")=="error": s["errors"]+=1
        if (r.get("args") or {}).get("project"): s["projects"].add(r["args"]["project"])
        if r.get("tool") in ("tasks_create","tasks_update","directors_assign"):
            a=r.get("args") or {}
            emit("mcp:%s:%s:%s"%(r["timestamp"],r["tool"],a.get("id") or a.get("task_id") or ""),
                 "JARVIS","%s %s"%(r["tool"].replace("_"," "),a.get("id") or a.get("task_id") or a.get("project") or ""),
                 project=a.get("project") or a.get("desktop"),session=r.get("session") or None,
                 timestamp=r["timestamp"])
    lanes=[]
    # Sustained MCP work only: one-off probes are feed metadata, not lanes.
    _sustained=[s for s in sessions.values() if s["calls"]>=2]
    for s in sorted(_sustained,key=lambda x:(x["calls"],x["last"]),reverse=True)[:8]:
        lanes.append({"kind":"mcp-session","id":s["session"],"calls":s["calls"],
                      "tools":dict(s["tools"].most_common(4)),"projects":sorted(s["projects"]),
                      "first_seen":s["first"],"last_seen":s["last"],"errors":s["errors"],
                      "ppids":len(s.get("ppids",[]))})
    # Working agents (Theseus/pi) start/completion tracking
    ags=content("agents_list.json").get("agents",[])
    cur={}
    for a in ags:
        if a.get("phase")=="working":
            cur[a["id"]]={"title":a.get("title"),"device":a.get("device"),
                          "last_progress_at":a.get("last_progress_at")}
            lanes.append({"kind":"agent","id":a["id"],"title":a.get("title"),
                          "device":a.get("device"),"phase":"working",
                          "last_seen":a.get("last_progress_at")})
            if a["id"] not in state.get("agents",{}):
                emit("agent-start:%s:%s"%(a["id"],a.get("title")),a.get("device") or "agent",
                     "working · %s"%(a.get("title") or a["id"]),project="Mycelium")
    for aid,old in state.get("agents",{}).items():
        if aid not in cur:
            emit("agent-done:%s:%s"%(aid,old.get("title")),old.get("device") or "agent",
                 "finished · %s"%(old.get("title") or aid),"done",project="Mycelium")
    # Marbles tracked changes
    tracked=load("mycelium-tasks.json",{}).get("tracked",{})
    for tid,t in tracked.items():
        old=state.get("tracked",{}).get(tid)
        sig="%s:%s"%(t.get("status"),t.get("updated_at"))
        if old and old!=sig:
            emit("marbles:%s:%s"%(tid,sig),"Marbles",
                 "%s · %s"%(t.get("status"),t.get("title") or tid),project="Mycelium")
        state.setdefault("tracked",{})[tid]=sig
    state["agents"]=cur; state["seen"]=sorted(seen)[-500:]
    json.dump(state,open(STATE,"w"),indent=1)
    out={"generated_at":now_iso(),"active_lanes":lanes,
         "active_count":len(lanes),"mcp_sessions":len(_sustained),"mcp_rollups":len(sessions),
         "working_agents":len(cur),"new_events":events}
    json.dump(out,open(os.path.join(HERE,"agent-lanes.json"),"w"),indent=1)
    if events:
        rows=[r for r in load("unibus-events.json",[]) if str(r.get("action","")).strip().lower() not in JUNK]
        keys={r.get("tap_key") for r in rows}
        rows=[e for e in events if e["tap_key"] not in keys]+rows
        json.dump(rows[:40],open(os.path.join(HERE,"unibus-events.json"),"w"),indent=1)
    print(json.dumps({k:out[k] for k in ("active_count","mcp_sessions","working_agents")}))
    print("new_events",len(events))
    for l in lanes[:10]: print(l)
if __name__=="__main__": main()
