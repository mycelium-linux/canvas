#!/usr/bin/env python3
"""Idempotent Documentation/DevX lanes for Mycelium desktop (2026-12-21)."""
import json, os, subprocess, sys
CLIENT = os.path.expanduser("~/workspace/custom-connectors/custom.fpl-mcp/bin/client.py")
HERE = os.path.dirname(os.path.abspath(__file__))
PARENT = "mycelium-component-health-20261221"

def call(name, args):
    p = "/tmp/marbles-mycelium-projects-args.json"
    json.dump(args, open(p, "w"))
    r = subprocess.run([sys.executable, CLIENT, "call-tool", "--name", name,
                        "--arguments-file", p], capture_output=True, text=True, timeout=90)
    if r.returncode:
        raise RuntimeError("%s %s: %s" % (name, args, r.stderr[:1200]))
    return json.loads(json.loads(r.stdout)["content"][0]["text"])

def exists(tid):
    try:
        return call("tasks_get", {"id": tid}).get("task")
    except Exception:
        return None

def ensure(tid, title, desc, component):
    cur = exists(tid)
    action = "existing"
    if not cur:
        call("tasks_create", {
            "id": tid, "project": "mycelium", "title": title,
            "description": desc, "parent": PARENT, "priority": 2,
            "issue_type": "task",
            "metadata": {"kind": "project_lane", "component": component,
                         "desktop": "mycelium", "source": "avery-2026-12-21"}})
        action = "created"
    got = call("tasks_get", {"id": tid})["task"]
    return {"id": tid, "action": action, "status": got.get("status"),
            "priority": got.get("priority"), "parent": got.get("parent"),
            "project": got.get("project"), "title": got.get("title"),
            "assignee": got.get("assignee")}

def main():
    out = [
        ensure("component-documentation-health-20261221",
               "Project · Documentation",
               "Documentation lane assigned into Mycelium desktop. Acceptance: "
               "canonical docs inventory for Umie/Loam/Soil/Mycelium/VFS, stale-doc "
               "detection, generated references from live schemas, docs status "
               "widget/drill on Mycelium desktop with provenance and next action.",
               "Documentation"),
        ensure("component-devx-health-20261221",
               "Project · DevX",
               "Developer-experience lane assigned into Mycelium desktop. Acceptance: "
               "one-command REPL/MCP/spore edit loop, typed receipts, screenshot proof, "
               "Git merge/deploy path, error envelopes developers can act on, DevX "
               "status widget/drill on Mycelium desktop.",
               "DevX"),
        ensure("component-mu-health-20261221",
               "Project · Mu",
               "Mu library lane, distinct from Hysteresis. Acceptance: Soil Mu "
               "component library, SSR tiles, widget sizes/contracts, shared headers, "
               "live REPL edit reloads one tile, Mu status/drill on Mycelium desktop.",
               "Mu"),
        ensure("component-ingress-health-20261221",
               "Project · Ingress",
               "Ingress lane assigned into Mycelium. Acceptance: anycast/overlay "
               "routes, public vs mesh ingress, SSO/entitlement, health/replica "
               "status, no unauthenticated agent exposure, Ingress status/drill.",
               "Ingress"),
        ensure("hysteresis-reactive-layout-20261221",
               "Hysteresis reactive layout from live information",
               "Hysteresis consumes Unibus/Marbles/directors/agents, ranks candidate "
               "widgets with scores/reasons, selects TV tiles, overflows to Studio/"
               "drilldown, republishes incrementally without whole-screen refresh. "
               "Acceptance: fresh event changes feed/tile within one cycle, screenshot "
               "proof, no mega-widget dump.",
               "Hysteresis"),
        ensure("agent-turns-unibus-20261221",
               "Agent turns to Unibus: Theseus REPL/agents, managed pi, ACP",
               "Typed agent.turn events from Theseus REPL/agents, managed pi sessions "
               "and ACP session/turn lifecycle publish to Unibus with actor/project/"
               "task/status/provenance; Hysteresis feed consumes them; junk/non-events "
               "filtered. Acceptance: real turn event visible in feed screenshot.",
               "Theseus"),
    ]
    # Director assignment: associate lanes with director:mycelium-program queue.
    # Never claim success without directors_list readback showing the ids.
    assigns = []
    for rec in out:
        try:
            res = call("directors_assign", {
                "director_id": "director:mycelium-program",
                "task_id": rec["id"]})
            assigns.append({"id": rec["id"], "result": str(res)[:300]})
        except Exception as e:
            assigns.append({"id": rec["id"], "error": str(e)[:500]})
    dirs = call("directors_list", {}).get("directors", [])
    mine = next((d for d in dirs if d.get("lane") == "mycelium"), {})
    queue = (mine.get("backlog") or {}).get("queue") or []
    receipt = {"tasks": out, "assign_attempts": assigns,
               "director": "director:mycelium-program",
               "director_phase": (mine.get("state") or {}).get("phase"),
               "backlog_count": (mine.get("backlog") or {}).get("count"),
               "queue_contains": {r["id"]: r["id"] in queue for r in out}}
    print(json.dumps(receipt, indent=1))
    json.dump(receipt, open(os.path.join(
        HERE, "marbles-mycelium-projects-receipt.json"), "w"), indent=1)

if __name__ == "__main__":
    main()
