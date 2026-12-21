#!/usr/bin/env python3
"""Inventory real FPL projects + tax/capacity records from Marbles.

Read-only. Writes fpl-inventory.json with matched task ids/titles/status
so Canvas producers render verified projects, not invented cards.
"""
import concurrent.futures, json, os, subprocess, sys
HERE = os.path.dirname(os.path.abspath(__file__))
CLIENT = os.path.expanduser("~/workspace/custom-connectors/custom.fpl-mcp/bin/client.py")

def call(name, args, tag):
    p = "/tmp/inventory-%s.json" % tag
    json.dump(args, open(p, "w"))
    r = subprocess.run([sys.executable, CLIENT, "call-tool", "--name", name,
                        "--arguments-file", p], capture_output=True, text=True,
                       timeout=90)
    if r.returncode:
        raise RuntimeError("%s %s" % (name, (r.stderr or r.stdout)[:800]))
    return json.loads(json.loads(r.stdout)["content"][0]["text"])

QUERIES = {
    "transmog": "Transmog", "kurts-law": "Kurt's Law",
    "felicity-bdr": "Felicity BDR", "bdr-theseus": "BDR Theseus",
    "agora-one": "Agora One", "shop-floor": "Shop Floor",
    "tax": "tax", "bookkeeping": "bookkeeping", "books-close": "close books",
    "capacity": "capacity allocation", "investor": "investor update",
    "hysteresis-proof": "Hysteresis proof", "mu-widget-sizing": "Mu widget sizing",
}
PROJECTS = ["transmog", "kurts-law", "kurt", "felicity", "bdr", "agora",
            "agora-one", "shared-infra", "shop-floor", "tax", "taxes",
            "finance", "bookkeeping", "fpl", "ohm", "puget"]

def slim(t):
    return {"id": t.get("id"), "project": t.get("project"),
            "status": t.get("status"), "priority": t.get("priority"),
            "title": t.get("title"), "updated_at": t.get("updated_at"),
            "parent": t.get("parent")}

def main():
    out = {"queries": {}, "projects": {}}
    def do_query(item):
        key, q = item
        d = call("tasks_list", {"query": q, "limit": 20}, "q-" + key)
        return key, {"query": q, "total_matched": d.get("total_matched"),
                     "tasks": [slim(t) for t in d.get("tasks", [])]}
    def do_project(p):
        d = call("tasks_list", {"project": p, "limit": 50}, "p-" + p)
        tasks = [slim(t) for t in d.get("tasks", [])
                 if t.get("status") not in ("closed", "done")]
        return p, {"open_returned": len(tasks),
                   "total_matched": d.get("total_matched"), "tasks": tasks[:12]}
    with concurrent.futures.ThreadPoolExecutor(max_workers=4) as ex:
        futs = {ex.submit(do_query, item): ("queries", item[0]) for item in QUERIES.items()}
        futs.update({ex.submit(do_project, p): ("projects", p) for p in PROJECTS})
        for fut in concurrent.futures.as_completed(futs):
            section, key = futs[fut]
            try:
                k, v = fut.result(); out[section][k] = v
                print(section, k, v.get("total_matched"))
            except Exception as e:
                out[section][key] = {"error": str(e)[:500]}
                print(section, key, "ERROR", str(e)[:200])
    json.dump(out, open(os.path.join(HERE, "fpl-inventory.json"), "w"), indent=1)
    print("wrote fpl-inventory.json")

if __name__ == "__main__":
    main()
