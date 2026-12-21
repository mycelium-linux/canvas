#!/usr/bin/env python3
"""Kaneo human-plane tasks -> kaneo-tasks.json (Avery Dec 21 01:16 PT:
A2 Marbles/Kaneo coalesce). Read-only. Only Avery-assigned or unassigned
open tasks (standing order Dec 15). Cache fallback on failure."""
import json, os, subprocess, sys
HERE = os.path.dirname(os.path.abspath(__file__))
KANEO = os.path.expanduser("~/workspace/custom-connectors/custom.kaneo/bin/kaneo.py")
WS = "e4lZY6jobzrxqHbopQeoEXvgfUTyEb30"; AVERY = "g1nruknag4jpzj3b0nymm64b"
def run(*a):
    return json.loads(subprocess.check_output([sys.executable, KANEO] + list(a), timeout=60))
def main():
    try:
        projects = run("projects", "--workspace", WS)
        out = []
        for p in projects:
            d = run("tasks", "--project", p["id"], "--limit", "100")["data"]
            cols = d.get("columns", []) + [{"slug": "planned", "tasks": d.get("plannedTasks", [])}]
            for c in cols:
                if c.get("isFinal") or c["slug"] in ("done",): continue
                for t in c.get("tasks", []):
                    if t.get("assigneeId") not in (None, AVERY): continue
                    out.append({"title": t["title"], "desktop": "fpl",
                        "due": (t.get("dueDate") or "")[:10], "badge": "",
                        "actor_kind": "human", "approval_gate": "avery_decides",
                        "id": "kaneo-%s-%s" % (p["slug"], t.get("number")),
                        "person": "", "priority": t.get("priority", ""),
                        "status": t.get("status", c["slug"]), "source": "kaneo"})
        json.dump(out, open(os.path.join(HERE, "kaneo-tasks.json"), "w"), indent=1)
        print("kaneo human tasks", len(out))
        for t in out: print(" ", t["id"], t["priority"], t["due"], t["title"][:60])
    except Exception as e:
        print("kaneo fetch failed, keeping cache:", e)
if __name__ == "__main__": main()
