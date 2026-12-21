#!/usr/bin/env python3
"""Live Marbles human tasks -> human-tasks.json + person-open-counts.json.
Query projects personal/lab/fpl-comms etc via FPL MCP tasks_list (project
filter works; text filter ignored live Dec 20). Filter actor_kind=human,
exclude epics from todo list, count open promises per person from
metadata.person / id human-promise-<person>-*. Fallback: keep existing
human-tasks.json on failure (never empty the NEEDS AVERY card)."""
import json, os, subprocess, sys
HERE=os.path.dirname(os.path.abspath(__file__))
CLIENT=os.path.expanduser("~/workspace/custom-connectors/custom.fpl-mcp/bin/client.py")
PROJECTS=["personal","lab","fpl","comms","people"]
def query(project):
    open("/tmp/mh-args.json","w").write(json.dumps({"project":project,"limit":50}))
    out=subprocess.check_output([sys.executable,CLIENT,"call-tool","--name","tasks_list","--arguments-file","/tmp/mh-args.json"],timeout=60)
    return json.loads(json.loads(out)["content"][0]["text"]).get("tasks",[])
def main():
    tasks={}
    for p in PROJECTS:
        try:
            for t in query(p):
                if t.get("actor_kind")=="human" and t.get("status") not in ("closed","done"):
                    tasks[t["id"]]=t
        except Exception as e:
            print("marbles query fail",p,e)
    if not tasks:
        print("marbles: no human tasks live, keeping seeded file"); return
    todos=[]; counts={}
    for t in tasks.values():
        md=t.get("metadata") or {}
        person=md.get("person") or md.get("person_id")
        if not person and t["id"].startswith("human-promise-"):
            person="-".join(t["id"].split("-")[2:4])
        if person: counts[person]=counts.get(person,0)+1
        if "epic" in t["id"]: continue
        todos.append({"title":t["title"],"desktop":md.get("desktop") or t.get("project") or "",
          "due":md.get("due",""),"badge":md.get("badge",""),
          "actor_kind":"human","approval_gate":"avery_decides","id":t["id"],"person":person or ""})
    todos.sort(key=lambda x:(x["desktop"],x["title"]))
    json.dump(todos,open(os.path.join(HERE,"human-tasks.json"),"w"),indent=1)
    json.dump(counts,open(os.path.join(HERE,"person-open-counts.json"),"w"),indent=1)
    print("marbles human todos",len(todos),"person counts",counts)
if __name__=="__main__": main()
