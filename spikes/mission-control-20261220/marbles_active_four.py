#!/usr/bin/env python3
"""Idempotent Marbles backlog for Avery's active four (2026-12-21).

Creates/updates parseable Mycelium backlog records and reads every one
back. Existing canonical tasks are referenced, not duplicated:
tvOS canvas-tvos-thin-target-1213, REPL patch mycelium-program-ykpn,
Git/worktree mcp-3993dd35e97420d8, merge/deploy mcp-b3b76a2445b7fbf7.
Director assignment is never claimed here.
"""
import json, os, subprocess, sys

CLIENT = os.path.expanduser(
    "~/workspace/custom-connectors/custom.fpl-mcp/bin/client.py")
EPIC = "mycelium-active-four-20261221"
COMP_EPIC = "mycelium-component-health-20261221"


def call(name, args):
    path = "/tmp/marbles-active-four-args.json"
    json.dump(args, open(path, "w"))
    r = subprocess.run([sys.executable, CLIENT, "call-tool", "--name", name,
                        "--arguments-file", path],
                       capture_output=True, text=True, timeout=90)
    if r.returncode:
        raise RuntimeError("%s %s: %s" % (name, args.get("id"), r.stderr[:1200]))
    return json.loads(json.loads(r.stdout)["content"][0]["text"])


def exists(tid):
    try:
        return call("tasks_get", {"id": tid}).get("task")
    except Exception:
        return None


def ensure(tid, title, desc, parent=EPIC, priority=1, issue_type="task",
           status=None, component=None):
    cur = exists(tid)
    if not cur:
        call("tasks_create", {
            "id": tid, "project": "mycelium", "title": title,
            "description": desc, "parent": parent, "priority": priority,
            "issue_type": issue_type,
            "metadata": {"kind": "active_four", "source": "avery-2026-12-21",
                         "component": component or "", "desktop": "mycelium"}})
        action = "created"
    else:
        action = "existing"
    if status and cur and cur.get("status") != status:
        call("tasks_update", {"id": tid, "status": status,
                              "append_notes": "Avery 2026-12-21 active-four sequencing."})
        action += "+status"
    elif status and not cur:
        call("tasks_update", {"id": tid, "status": status})
        action += "+status"
    got = call("tasks_get", {"id": tid})["task"]
    return {"id": tid, "action": action, "status": got.get("status"),
            "priority": got.get("priority"), "parent": got.get("parent"),
            "title": got.get("title")}


def main():
    out = []
    out.append(ensure(
        EPIC, "Active four: Studio parity, Apple apps, live REPL/MCP, Git delivery",
        "Avery 2026-12-21 active priorities.", parent=None,
        issue_type="epic"))
    out.append(ensure(
        "studio-canvas-firetv-parity-20261221",
        "1 · Studio Canvas parity with Fire TV",
        "Acceptance: Studio DockCanvas/.canvas and Fire TV use same producers, "
        "Mu/Soil widgets, tile codes and live data; webview tiles pulled from "
        "Loam like Fire TV; screenshot both surfaces same state; no raw Mu HTML, "
        "no fixture/stale filler. Existing: canvas-studio-workspace-chrome-mu, "
        "mycelium-7kvn, hysteresis-reactive-desktops-epic.",
        component="Hysteresis/Canvas"))
    # Existing canonical tvOS task: defer + sequence, do not duplicate.
    tv = exists("canvas-tvos-thin-target-1213")
    if tv and tv.get("status") != "deferred":
        call("tasks_update", {
            "id": "canvas-tvos-thin-target-1213", "status": "deferred",
            "append_notes": "Avery 2026-12-21: tvOS is priority 2 but explicitly "
                            "deferred; iOS follows tvOS. Active-four epic "
                            + EPIC + "."})
    got = call("tasks_get", {"id": "canvas-tvos-thin-target-1213"})["task"]
    out.append({"id": got["id"], "action": "existing+deferred",
                "status": got.get("status"), "priority": got.get("priority"),
                "parent": got.get("parent"), "title": got.get("title")})
    out.append(ensure(
        "canvas-ios-after-tvos-20261221",
        "2b · iOS Canvas app after tvOS",
        "Sequenced after deferred tvOS thin target "
        "canvas-tvos-thin-target-1213. Acceptance: same Desktop/principal "
        "projection, Mu widgets and live producers as Fire TV/Studio; SSO, "
        "screenshot on device, no separate fixture data path.",
        priority=2, status="deferred", component="Hysteresis/Canvas"))
    out.append(ensure(
        "theseus-live-repl-mcp-spore-20261221",
        "3 · Theseus live REPL editing + live MCP tool expansion from a spore",
        "Acceptance: Theseus agent edits a live Soil/Mu spore through REPL/MCP, "
        "tile reloads without whole-screen refresh, receipt + screenshot prove "
        "it; editing the spore live adds/expands an MCP tool and tools/list + "
        "call prove it; patch persists to Git with rollback. Existing: "
        "mycelium-program-ykpn, mcp-dbec2f0074b7f2ff, mycelium-fc87.",
        component="Theseus"))
    out.append(ensure(
        "git-merge-deploy-worktree-hygiene-20261221",
        "4 · Git delivery: no stale worktrees, automated merge/update/deploy",
        "Acceptance: every agent worktree inventoried with owner/base/dirty "
        "state; stale worktrees cleaned only after preservation; PRs merge, "
        "update and deploy through automated health-gated workflows with one "
        "receipt; Git/VFS canonical, no work collected in forgotten trees. "
        "Existing: mcp-3993dd35e97420d8, mcp-b3b76a2445b7fbf7, mycelium-3j6c.",
        component="VFS"))
    out.append(ensure(
        "marbles-spore-widgets-20261221",
        "Marbles spore widgets: burndown, updates, Kanban, epics, directors, VFS",
        "Like Deadwax: Marbles declares built-in Mu widgets/views and sizes; "
        "Hysteresis ranks/composes by desktop context and urgency. Acceptance: "
        "burndown, task updates, Kanban, epics, directors and VFS widgets read "
        "real producer data with age/provenance, drill to project/task, no "
        "dense truncated 50+ cards. Existing: marbles-reopen-transition, "
        "hysteresis-reactive-desktops-epic.",
        component="Marbles"))
    out.append(ensure(
        COMP_EPIC, "Component health lanes: Umie to Hysteresis",
        "One parseable lane per component Avery named 2026-12-21.",
        issue_type="epic", priority=2))
    lanes = [
        ("umie", "Umie", "Director umie invalid-dispatch/recovery, backlog 4. "
         "Acceptance: valid dispatch or honest blocked receipt, typed completion."),
        ("mycelium", "Mycelium", "Director mycelium-program blocked, backlog 47. "
         "Acceptance: silent-exit root cause fixed, typed completion wakes director."),
        ("fungos", "fungOS", "Acceptance: spore lifecycle install/update/remove "
         "with health, rollback and signed generations proven live."),
        ("soil", "Soil", "Acceptance: Mu/Soil SSR tiles edit-live in REPL, "
         "self-hosted compiler path and tests green, receipts in Git."),
        ("loam", "Loam", "Acceptance: live images/spores sync across replicas, "
         "MCP/REPL edit receipt, no stale generation serving."),
        ("vfs", "VFS", "Acceptance: canonical ~/myc namespace, repo/worktree "
         "projection, default VFS widgets, sync/conflict status honest."),
        ("theseus", "Theseus", "Acceptance: agents drive live Canvas/Marbles "
         "work, typed completion, feed/org proof, bob builds only."),
        ("marbles", "Marbles", "Acceptance: backlog parseable by epic/priority, "
         "burndown/Kanban/widgets live, dedup and status transitions audited."),
        ("directors", "Directors", "Acceptance: every lane dispatches, completes "
         "typed, wakes on completion; blocked/invalid states surface with reason."),
        ("hysteresis", "Hysteresis/Canvas", "Acceptance: Hysteresis ranks and "
         "composes spore widgets by context/urgency across Fire TV, Studio, "
         "then tvOS/iOS; screenshots prove parity."),
    ]
    for slug, name, desc in lanes:
        out.append(ensure(
            "component-%s-health-20261221" % slug,
            "Component · %s" % name, desc, parent=COMP_EPIC, priority=2,
            component=name))
    print(json.dumps(out, indent=1))
    json.dump(out, open(os.path.join(
        os.path.dirname(os.path.abspath(__file__)),
        "marbles-active-four-receipt.json"), "w"), indent=1)


if __name__ == "__main__":
    main()
