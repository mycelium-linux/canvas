#!/usr/bin/env python3
"""Idempotent Marbles lanes: capacity, Tax Day, Hysteresis/Mu proof,
Shop Floor, project recursion, switcher handle. Readback every ID.
Director capacity writes use idempotency keys; autonomy is claimed
only if a director later pulls/starts work with receipt (not here).
Tax deadline verified IRS Publication 509 (2027): Apr 15, 2027.
No filing/payment. Private financial details stay off shared tiles.
"""
import json, os, subprocess, sys
CLIENT = os.path.expanduser("~/workspace/custom-connectors/custom.fpl-mcp/bin/client.py")
HERE = os.path.dirname(os.path.abspath(__file__))

def call(name, args, timeout=90):
    p = "/tmp/marbles-capacity-args.json"
    json.dump(args, open(p, "w"))
    r = subprocess.run([sys.executable, CLIENT, "call-tool", "--name", name,
                        "--arguments-file", p], capture_output=True, text=True,
                       timeout=timeout)
    if r.returncode:
        raise RuntimeError("%s %s: %s" % (name, args, (r.stderr or r.stdout)[:1200]))
    return json.loads(json.loads(r.stdout)["content"][0]["text"])

def exists(tid):
    try:
        return call("tasks_get", {"id": tid}).get("task")
    except Exception:
        return None

def ensure(tid, project, title, desc, parent=None, priority=1, metadata=None):
    cur = exists(tid); action = "existing"
    if not cur:
        args = {"id": tid, "project": project, "title": title,
                "description": desc, "priority": priority,
                "issue_type": "epic" if parent is None else "task",
                "metadata": metadata or {}}
        if parent:
            args["parent"] = parent
        call("tasks_create", args); action = "created"
    got = call("tasks_get", {"id": tid})["task"]
    return {"id": tid, "action": action, "project": got.get("project"),
            "status": got.get("status"), "priority": got.get("priority"),
            "parent": got.get("parent"), "title": got.get("title")}

def main():
    tasks = []
    # Verify earlier Mycelium lanes (assignment outcome was unknown).
    for tid in ("component-documentation-health-20261221",
                "component-devx-health-20261221",
                "component-mu-health-20261221",
                "component-ingress-health-20261221",
                "hysteresis-reactive-layout-20261221",
                "agent-turns-unibus-20261221"):
        t = exists(tid)
        tasks.append({"id": tid, "action": "verified-existing" if t else "missing",
                      "project": (t or {}).get("project"),
                      "status": (t or {}).get("status"),
                      "title": (t or {}).get("title")})
    # Capacity policy + per-desktop allocation.
    tasks.append(ensure(
        "capacity-policy-autonomy-20261221", "mycelium",
        "Capacity allocation: FPL heavy, Mycelium good, Ohm/Puget skeleton",
        "Directors/Marbles backlogs get allocated capacity so work starts "
        "autonomously. Policy slots: FPL 6 heavy, Mycelium 5 good, Ohm 1 "
        "skeleton, Puget 1 skeleton. Pull highest-priority ready backlog; "
        "typed completion {status, proof refs, summary}; blocked escalates "
        "with reason, never silent-exit; scale up/down by urgency/backlog. "
        "Existing capacity work: mcp-4d367121df6a1874. Autonomy claimed only "
        "when a director pulls/starts work with receipt.",
        priority=1, metadata={"kind": "capacity_policy",
                              "desktops": ["fpl", "mycelium", "ohm", "puget"],
                              "source": "avery-2026-12-21"}))
    for tid, title, desc in [
        ("capacity-fpl-heavy-20261221", "Capacity · FPL heavy (6 slots)",
         "Kurt director capacity 3 now; BDR/Transmog/Agora lanes take remaining heavy slots when provisioned. Queue: Transmog/Kurt/BDR/Agora/Shop/Tax/investor."),
        ("capacity-mycelium-good-20261221", "Capacity · Mycelium good (5 slots)",
         "mycelium-program 2, asset-library 1, s22-fungos 1, umie 1. Blocked/invalid lanes escalate before consuming slots."),
        ("capacity-ohm-skeleton-20261221", "Capacity · Ohm skeleton (1 slot)",
         "Skeleton crew only. Director lane/worktree not yet provisioned; do not invent path."),
        ("capacity-puget-skeleton-20261221", "Capacity · Puget skeleton (1 slot)",
         "Skeleton crew only. Director lane/worktree not yet provisioned; do not invent path."),
    ]:
        tasks.append(ensure(tid, "mycelium", title, desc,
                            parent="capacity-policy-autonomy-20261221",
                            priority=1, metadata={"kind": "capacity_allocation"}))
    # Tax Day / books close (FPL project, private details off shared tile).
    tasks.append(ensure(
        "tax-day-books-close-20270415", "fpl",
        "Tax Day · close books by Thu Apr 15, 2027",
        "Agents plan everything needed to close books by Tax Day. Federal "
        "individual deadline verified IRS Publication 509 (2027): April 15, "
        "2027. Scope: gather records/receipts, bookkeeping close, entity/"
        "personal separation, CPA handoff checklist, deadline verification. "
        "No tax filing or payment without Avery. Private financial details "
        "stay off shared desktops; tile shows only Tax Day/books status.",
        priority=1, metadata={"kind": "tax_day", "desktop": "fpl",
                              "privacy": "private-details-off-shared-tile",
                              "deadline": "2027-04-15",
                              "deadline_source": "IRS Publication 509 (2027)"}))
    for tid, title, desc in [
        ("tax-records-receipts-20270415", "Tax · gather records and receipts",
         "Inventory accounts, statements, receipts, invoices, payroll/contractor records; provenance and missing-item list."),
        ("tax-bookkeeping-close-20270415", "Tax · bookkeeping close",
         "Reconcile books, categorize, close periods, unresolved transactions queue for Avery/CPA."),
        ("tax-entity-personal-separation-20270415", "Tax · entity/personal separation",
         "Separate FPL/entity vs personal items; flag commingled items with evidence, no silent reclassification."),
        ("tax-cpa-handoff-20270415", "Tax · CPA handoff checklist",
         "CPA package checklist, open questions, extension/payment decision points for Avery; no filing/payment by agents."),
    ]:
        tasks.append(ensure(tid, "fpl", title, desc,
                            parent="tax-day-books-close-20270415", priority=1,
                            metadata={"kind": "tax_day_child", "privacy": "private"}))
    # Hysteresis/Mu proof.
    tasks.append(ensure(
        "mu-widget-sizing-contract-20261221", "mycelium",
        "Mu widget sizing contract: min/preferred/max, aspect, density, overflow",
        "Mu widgets declare min/preferred/max size, aspect ratios, density "
        "breakpoints, content priorities, overflow/drill behavior and suggest "
        "sizing up to Hysteresis. Implemented in hysteresis_layout.py "
        "CONTRACTS; specs carry layout_contract metadata.",
        parent="component-mu-health-20261221", priority=1,
        metadata={"kind": "mu_contract"}))
    tasks.append(ensure(
        "hysteresis-proof-dynamic-layout-20261221", "mycelium",
        "Hysteresis proof: solver placements across Mission/Mycelium/FPL/Project",
        "Hysteresis consumes Mu size suggestions plus urgency/context, ranks "
        "candidates, dedupes feed/todo/switcher groups, allocates rectangles, "
        "overflows explicitly to Studio/drilldown. Proof harness "
        "hysteresis_layout.py writes hysteresis-layout-proof.json; screenshots "
        "Mission/Mycelium/FPL/Project verify no crop/duplicate/density blowup.",
        parent="hysteresis-reactive-layout-20261221", priority=1,
        metadata={"kind": "hysteresis_proof"}))
    tasks.append(ensure(
        "project-recursion-navigation-20261221", "fpl",
        "Project recursion: Desktop -> bucket -> project -> resource",
        "FPL buckets/departments (investor relations, physical manufacturing, "
        "consulting, products, platform, finance) roll up status/capacity/"
        "badges; project view follows folders down; resource view previews "
        "paper/email/photo/album/3D/document/CAD with provenance. Mu contracts "
        "+ Hysteresis ranking. Real inventory only; CAD/3D preview when a real "
        "VFS asset is linked.",
        priority=1, metadata={"kind": "project_recursion", "desktop": "fpl"}))
    tasks.append(ensure(
        "fpl-project-shop-floor-20261221", "fpl",
        "Project · Shop Floor",
        "Shop Floor MRP/ERP: jobs/inventory/machine state as Records on spatial "
        "layout. No Marbles project existed in inventory search 2026-12-21; "
        "this lane tracks spec and first records/widget slice.",
        priority=2, metadata={"kind": "project_lane", "desktop": "fpl",
                              "bucket": "physical-manufacturing"}))
    tasks.append(ensure(
        "switcher-collapsed-handle-20261221", "mycelium",
        "Switcher collapsed on desktops, strip on Mission",
        "Mission strip visible; desktop pages switcher collapsed to minimal "
        "handle/peek with current desktop + urgent badges; expands on voice "
        "switch desktops, remote focus/hover, explicit open; naming desktop "
        "jumps directly. Reclaim vertical space for tiles.",
        parent="hysteresis-reactive-layout-20261221", priority=2,
        metadata={"kind": "switcher"}))
    # Director capacity writes (bounded 0-3), idempotent.
    capacity = {}
    for lane, value in (("kurts-law", 3), ("mycelium-program", 2),
                        ("asset-library", 1), ("s22-fungos", 1), ("umie", 1)):
        director_id = "director:" + ("mycelium-program" if lane == "mycelium-program" else lane)
        try:
            res = call("directors_capacity", {
                "director_id": director_id, "value": value,
                "idempotency_key": "capacity-20261221-%s-%d" % (lane, value)},
                timeout=60)
            rec = {"requested": value, "result": str(res)[:600]}
            # Extract capacity if result carries it.
            def find_cap(x):
                if isinstance(x, dict):
                    if isinstance(x.get("capacity"), int):
                        return x["capacity"]
                    for v in x.values():
                        c = find_cap(v)
                        if c is not None:
                            return c
                if isinstance(x, list):
                    for v in x:
                        c = find_cap(v)
                        if c is not None:
                            return c
                return None
            rec["result_capacity"] = find_cap(res)
        except Exception as e:
            rec = {"requested": value, "error": str(e)[:800]}
        # Readback one lane at a time; timeout is a blocker, not success.
        try:
            got = call("directors_get", {"director_id": director_id}, timeout=45)
            def find_cap2(x):
                if isinstance(x, dict):
                    if isinstance(x.get("capacity"), int):
                        return x["capacity"]
                    for v in x.values():
                        c = find_cap2(v)
                        if c is not None:
                            return c
                if isinstance(x, list):
                    for v in x:
                        c = find_cap2(v)
                        if c is not None:
                            return c
                return None
            rec["readback_capacity"] = find_cap2(got)
            rec["readback"] = str(got)[:600]
        except Exception as e:
            rec["readback_error"] = str(e)[:800]
        capacity[lane] = rec
        print("capacity", lane, rec.get("result_capacity"),
              rec.get("readback_capacity"), rec.get("error", "")[:120])
    receipt = {"tasks": tasks, "director_capacity": capacity,
               "autonomy_claimed": False,
               "autonomy_note": "No director pull/start receipt in this run."}
    json.dump(receipt, open(os.path.join(
        HERE, "capacity-tax-hysteresis-receipt.json"), "w"), indent=1)
    print(json.dumps(receipt, indent=1)[:12000])

if __name__ == "__main__":
    main()
