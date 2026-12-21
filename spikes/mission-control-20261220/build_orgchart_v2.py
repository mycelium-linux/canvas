#!/usr/bin/env python3
"""Org chart v2: classic central tree, host = color, directors described,
semantic zoom (all-desktops directors / one-desktop full chart).

Live fields only. Directors have NO description/desktop field live
(checked directors_list/get/inspect 2026-12-20): description is built
from identity.context/sprint/worktree; desktop grouping uses
identity.context (mycelium-program -> Mycelium) else "desktop not
recorded". Agents: parent/desktop null for all 50; agent->director
edge only when agent workspace ==/under director worktree.
"""
import base64, collections, datetime, json, os, sys
import identity
SPORES = os.path.expanduser("~/workspace/land-1220/spores/spores")
ICON = {"root":"unibus","director":"pulse","agent":"terminal","aggregate":"gallery","desktop":"store","project":"gallery"}
HOST_COLORS = {"agora-one":"#68e2c7","studio":"#f5c542","pris":"#7cc7ff",
               "batty":"#c792ea","boat":"#ff9e64","titan":"#ff7c7c","fleet":"#8a94a6"}
def icon(kind):
    p=os.path.join(SPORES,ICON.get(kind,"terminal"),"assets/icon.svg")
    return "data:image/svg+xml;base64,"+base64.b64encode(open(p,"rb").read()).decode() if os.path.exists(p) else ""
def load(path):
    d=json.load(open(path)); return json.loads(d["content"][0]["text"]) if "content" in d else d
def project_of(a):
    ws=(a.get("workspace") or "").rstrip("/"); base=os.path.basename(ws)
    return base if base and base not in ("ajmwagar","src","tmp") else (a.get("title") or "fleet").split("·")[0].strip()
def describe(d):
    i=d.get("identity") or {}
    bits=[i.get("context"), ("sprint "+i["sprint"]) if i.get("sprint") else None,
          os.path.basename((i.get("worktree") or "").rstrip("/")) or None]
    return " · ".join(b for b in bits if b)
def desktop_of(d, desktops):
    ctx=((d.get("identity") or {}).get("context") or "")
    for ds in desktops:
        if ds["id"] in ctx: return ds["id"]
    return None
def director_node(d, parent):
    lane=d.get("lane") or d["director_id"]; cur=d.get("current") or {}
    backlog=(d.get("backlog") or {}).get("count",0)
    blocked=d.get("blocked_reason") or ""
    task=cur.get("task") or (d.get("backlog") or {}).get("next_task") or "idle"
    return {"id":f"dir:{lane}","parent":parent,"label":lane,"kind":"director",
      "icon":icon("director"),"description":describe(d),
      "project":f"backlog {backlog}","host":blocked[:24] if blocked else "active"+(" · blocked" if blocked else ""),
      "state":"critical" if blocked else "warning" if backlog else "good",
      "detail":blocked}
def build(agents, directors, desktops, zoom="desktop", now=None):
    now=now or datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    nodes=[{"id":"avery","parent":None,"label":"Avery","kind":"root",
      "icon":icon("root"),"description":"Founder","project":"Future Present Labs",
      "host":"fleet","state":"good","detail":"root"},
     {"id":"muse","parent":"avery","label":"Muse","kind":"director",
      "icon":icon("director"),"description":"Chief of Staff","project":"agent hierarchy",
      "host":"fleet","state":"good","detail":""}]
    if zoom=="all":
        for ds in desktops:
            nodes.append({"id":f"desktop:{ds['id']}","parent":"muse","label":ds["name"],
              "kind":"desktop","icon":icon("desktop"),
              "description":ds.get("book") or "no Marbles book",
              "project":", ".join(os.path.basename(p) for p in ds.get("projects") or []) or "—",
              "host":"desktop","state":"good","detail":""})
        nodes.append({"id":"desktop:unrecorded","parent":"muse","label":"Desktop not recorded",
          "kind":"desktop","icon":icon("desktop"),"description":"no desktop field on director record",
          "project":"data gap","host":"desktop","state":"warning","detail":""})
        for d in directors:
            ds=desktop_of(d,desktops)
            nodes.append(director_node(d, f"desktop:{ds}" if ds else "desktop:unrecorded"))
        # prune empty desktops except keep honest empty? omit nodes w/o backing data:
        used={n["parent"] for n in nodes}
        nodes=[n for n in nodes if n["kind"]!="desktop" or n["id"] in used]
    else:
        reg=identity.load()
        # meatspace: team people (Twenty/contacts identity; presence only
        # where backed — Avery+Muse live, others role only, no fake status)
        nodes.append({"id":"people","parent":"avery","label":"Team","kind":"desktop",
          "icon":icon("desktop"),"description":"meatspace","project":"team",
          "host":"fleet","state":"good","detail":""})
        for pid in ("james-wagar","james-merrill","nick","duncan"):
            p=reg["people"][pid]
            nodes.append({"id":f"person:{pid}","parent":"people","label":p["name"],
              "kind":"person","icon":"","description":p.get("role",""),
              "project":p.get("team",""),"host":"fleet","state":"good","detail":""})
        dept_by_team={}
        for d in directors:
            node=director_node(d,"muse")
            node["label"]=identity.department(d.get("lane"),reg)
            nodes.append(node); dept_by_team[node["label"]]=node["id"]
        # cyberspace: active agents, character names, under their department
        seen=set()
        for a in agents:
            if a.get("phase") not in ("working","thinking"): continue
            name,team=identity.agent_name(a.get("title") or a.get("id"),reg=reg)
            if name in seen: continue
            seen.add(name)
            parent=dept_by_team.get(team,"muse")
            nodes.append({"id":f"agent:{name}","parent":parent,"label":name,
              "kind":"agent","icon":icon("agent"),"description":a.get("phase",""),
              "project":team or project_of(a),"host":a.get("device") or "fleet",
              "state":"good","detail":""})
        identity.save(reg)
    for n in nodes:
        desc=(n.get("description") or "").split(" · ")[0]
        n["detail"]="org|"+"|".join([str(n.get("parent") or ""),str(n.get("kind") or ""),desc[:36],str(n.get("project") or "")[:40],str(n.get("host") or "")])[:128]
        n["kind"]="gateway" if n["kind"]=="root" else "host"
        for k in ("parent","icon","description","project","host"): n.pop(k,None)
        n.setdefault("segments",["live"]); n.setdefault("sites",["fleet"])
    links=[{"from":n["detail"].split("|")[1],"to":n["id"],"kind":"access","label":"reports","state":n["state"]}
           for n in nodes if n["detail"].split("|")[1]]
    return {"schema_version":2,"id":"agent-diagram","kind":"network_topology",
      "segments":[{"id":"live","kind":"lan","label":"Live","site":"fleet"}],
      "links":links,"conflicts":0,
      "title":"Org" if zoom!="all" else "Org · all desktops",
      "nodes":nodes,
      "data":{"state":"ready","provenance":"live",
        "source":"agents_list + directors_list + desktops_list (mcp.fpl.dev)",
        "detail":f"{sum(1 for a in agents if a.get('phase') in ('working','thinking'))} active · {len(directors)} directors · {len(desktops)} desktops · {len(agents)} observed",
        "observed_at":now}}
if __name__=="__main__":
    agents=load(sys.argv[1]).get("agents",[]); directors=load(sys.argv[2]).get("directors",[])
    desktops=load(sys.argv[3]).get("desktops",[]) if len(sys.argv)>3 else []
    for zoom,out in (("desktop","spec-orgchart-v2.json"),("all","spec-orgchart-v2-all-desktops.json")):
        spec=build(agents,directors,desktops,zoom)
        json.dump(spec,open(out,"w"),indent=1); print(out,len(spec["nodes"]),"nodes",spec["data"]["detail"])
