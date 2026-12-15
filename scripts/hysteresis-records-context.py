#!/usr/bin/env python3
"""Build a real Hysteresis dashboard context from Theseus records.

This is an owner-side adapter, not a second registry. It reads canonical
`theseus.director.sprint.v1`, `theseus.agent.v1`, `theseus.turn.v1`,
`theseus.completion.v1` and `theseus.director.transition.v1` records, maps only
fields the records carry, and prints the JSON the `canvas-hysteresis` renderer
consumes.

Missing values stay missing. The script does not invent a project, a resource,
a worker, a KPI, a presence observation, or a note.

Attention scopes:
  mission-control  strategic exceptions + decisions
  desktop          executive outcomes + real KPIs
  project          milestones + dependencies
  resource         logs + diffs + notes
"""

from __future__ import annotations

import argparse
import json
import os
import sqlite3
import subprocess
import time
from pathlib import Path


def rows(db: sqlite3.Connection, schema: str) -> list[dict]:
    cursor = db.execute(
        "SELECT entity_id, fields, updated_hlc FROM records "
        "WHERE book_id='soil' AND schema_id=? AND deleted=0 "
        "ORDER BY updated_hlc DESC",
        (schema,),
    )
    out = []
    for entity_id, fields, updated_hlc in cursor:
        try:
            value = json.loads(fields)
        except json.JSONDecodeError:
            continue
        out.append({"entity_id": entity_id, "value": value, "updated_hlc": updated_hlc})
    return out


def observed(value, source: str, at_ms: int) -> dict:
    return {
        "state": "observed",
        "source": source,
        "observed_at_ms": at_ms,
        "value": value,
    }


def unavailable(reason: str) -> dict:
    return {"state": "unavailable", "reason": reason}


def agent_wire(worker: dict) -> dict:
    keys = ("id", "scope", "role", "session", "capabilities", "observed_at_ms", "availability")
    return {key: worker[key] for key in keys if key in worker}


def event_level(status: str) -> str:
    status = status.lower()
    if status in {"failed", "rejected", "blocked", "critical"}:
        return "critical"
    if status in {"warning", "stale", "waiting"}:
        return "warning"
    if status in {"accepted", "done", "completed", "good"}:
        return "good"
    return "neutral"


def git_diff_stat(worktree: str) -> str | None:
    """Read-only actual diff stat for a task worktree, if it is a git checkout."""
    if not worktree or not os.path.isdir(worktree):
        return None
    try:
        out = subprocess.run(
            ["git", "-C", worktree, "diff", "--stat", "--no-ext-diff"],
            capture_output=True,
            text=True,
            timeout=5,
            check=False,
        )
    except (OSError, subprocess.SubprocessError):
        return None
    text = out.stdout.strip()
    if not text:
        return None
    return text.splitlines()[-1][:240]


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--records",
        default=str(Path.home() / ".local/share/theseus/records/records.sqlite3"),
    )
    parser.add_argument("--project", default="mycelium-program")
    parser.add_argument("--desktop", default="agora-one")
    parser.add_argument(
        "--attention",
        default="project",
        choices=["mission-control", "desktop", "project", "resource"],
    )
    parser.add_argument("--channel", default="chat", choices=["chat", "voice"])
    parser.add_argument(
        "--explicit",
        default="director",
        choices=["none", "director", "worker"],
        help="explicit target for the routing card; no presence is fabricated",
    )
    parser.add_argument("--resource-task", default=None)
    parser.add_argument("--limit", type=int, default=8)
    args = parser.parse_args()

    db = sqlite3.connect(f"file:{args.records}?mode=ro", uri=True)
    db.row_factory = sqlite3.Row
    now_ms = int(time.time() * 1000)

    sprints = rows(db, "theseus.director.sprint.v1")
    sprint = next(
        (row["value"] for row in sprints if row["value"].get("sprint") == args.project),
        None,
    )
    if sprint is None:
        raise SystemExit(f"no theseus.director.sprint.v1 record for {args.project}")

    director_id = str(sprint.get("parent") or f"director:{args.project}")
    director_updated = int(sprint.get("updated") or now_ms)
    director_available = not bool(sprint.get("paused")) and str(
        sprint.get("status", "")
    ) in {"active", "dispatched", "running", "worker", "ready"}
    director = {
        "id": director_id,
        "scope": {"desktop_id": args.desktop, "project_id": args.project},
        "role": "project",
        "session": sprint.get("worker"),
        "capabilities": ["chat", "voice"],
        "observed_at_ms": director_updated,
        "availability": {"state": "available"}
        if director_available
        else {
            "state": "unavailable",
            "reason": f"sprint status {sprint.get('status')} paused={bool(sprint.get('paused'))}",
        },
    }

    workers = []
    for row in rows(db, "theseus.agent.v1"):
        value = row["value"]
        if value.get("parent") != director_id:
            continue
        task = str(value.get("task") or "")
        if not task:
            continue
        status = str(value.get("status") or "unknown")
        workers.append(
            {
                "id": str(value.get("name") or row["entity_id"]),
                "scope": {
                    "desktop_id": args.desktop,
                    "project_id": args.project,
                    "resource_id": task,
                },
                "role": "resource",
                "session": value.get("conversation"),
                "capabilities": ["chat"],
                "observed_at_ms": int(value.get("updated") or row["updated_hlc"] or 0),
                "availability": {"state": "available"}
                if status == "running"
                else {"state": "unavailable", "reason": f"worker status {status}"},
                "task": task,
                "conversation": value.get("conversation"),
                "status": status,
                "worktree": None,
            }
        )
        if len(workers) >= args.limit:
            break

    worktrees = {}
    for pair in sprint.get("task_worktrees") or []:
        if isinstance(pair, list) and len(pair) >= 2:
            worktrees[str(pair[0])] = str(pair[1])
    for worker in workers:
        worker["worktree"] = worktrees.get(worker["task"])

    # Resources are exact Marbles task ids from the sprint queue/current task/
    # worktree table. No title is invented from a task id's words.
    tasks: list[str] = []
    for field in ("current_task",):
        if sprint.get(field):
            tasks.append(str(sprint[field]))
    for task in sprint.get("queue") or []:
        tasks.append(str(task))
    for task in worktrees:
        tasks.append(task)
    seen = set()
    resources = []
    for task in tasks:
        if task in seen:
            continue
        seen.add(task)
        resources.append(
            {
                "id": task,
                "title": task,
                "resource_kind": "marbles_task",
                "revision": director_updated,
            }
        )
        if len(resources) >= args.limit:
            break

    transitions = [
        row
        for row in rows(db, "theseus.director.transition.v1")
        if str(row["value"].get("sprint") or "") == args.project
    ]
    completions = rows(db, "theseus.completion.v1")
    blocked_tasks = [str(task) for task in sprint.get("blocked_tasks") or []]
    queue = [str(task) for task in sprint.get("queue") or []]
    active_workers = [
        worker for worker in workers if worker["availability"]["state"] == "available"
    ]
    accepted = [row for row in completions if row["value"].get("accepted")]
    failed = [
        row
        for row in transitions
        if str(row["value"].get("status") or "").lower()
        in {"failed", "rejected", "blocked"}
    ]

    activity = []
    for row in transitions[: args.limit]:
        value = row["value"]
        status = str(value.get("status") or "unknown")
        payload = value.get("payload") or {}
        action = str(payload.get("action") or value.get("kind") or "tick")
        message = f"{action} {status}"
        if value.get("last_error"):
            message += f": {value['last_error']}"
        elif payload.get("dispatches") is not None:
            message += (
                f": accepted={payload.get('accepted')} "
                f"dispatches={payload.get('dispatches')}"
            )
        activity.append(
            {
                "at_ms": int(value.get("updated_at") or row["updated_hlc"] or 0),
                "message": message[:512],
                "level": event_level(status),
            }
        )

    # Scope-specific content. Only the scope's own sections are populated; the
    # others stay unavailable so a narrow view cannot leak a wider detail.
    content = {}
    selected = None
    selected_task = ""
    collapsed = len(queue) + len(workers) + len(transitions) + len(completions)
    if args.attention == "mission-control":
        # Strategic attention is one row per distinct failure, not one row per
        # scheduler tick. Counts are real observations from the transition log.
        groups: dict[tuple[str, str, str], dict] = {}
        for row in failed:
            value = row["value"]
            payload = value.get("payload") or {}
            action = str(payload.get("action") or value.get("kind") or "director")
            status = str(value.get("status") or "")
            error = str(value.get("last_error") or payload.get("error") or "")
            key = (action, status, error)
            entry = groups.setdefault(
                key,
                {
                    "first": row,
                    "count": 0,
                    "latest_at": 0,
                },
            )
            entry["count"] += 1
            entry["latest_at"] = max(
                entry["latest_at"],
                int(value.get("updated_at") or row["updated_hlc"] or 0),
            )
        exceptions = []
        for (action, status, error), entry in list(groups.items())[: args.limit]:
            row = entry["first"]
            exceptions.append(
                {
                    "id": f"exception:{action}:{status}",
                    "title": f"{action} {status} · {entry['count']} occurrence(s)",
                    "detail": (error[:400] + (f" · latest {entry['latest_at']}" if error else "")) or None,
                    "level": event_level(status),
                    "source": "theseus:director.transition",
                    "observed_at_ms": entry["latest_at"],
                }
            )
        content["exceptions"] = observed(
            exceptions, "theseus:director.transition", director_updated
        )
        disclosure = {
            "summary": "Project milestones, dependencies, resource logs and diffs are hidden at Mission Control.",
            "collapsed": collapsed,
        }
    elif args.attention == "desktop":
        outcomes = []
        for row in accepted[: args.limit]:
            value = row["value"]
            outcomes.append(
                {
                    "id": str(value.get("task_id") or row["entity_id"]),
                    "title": f"{value.get('task_id')} {value.get('status') or 'accepted'}",
                    "detail": (value.get("artifact") or value.get("evidence") or "")[:512]
                    or None,
                    "level": event_level(str(value.get("status") or "accepted")),
                    "source": "theseus:completion",
                    "observed_at_ms": int(value.get("at") or row["updated_hlc"] or 0),
                }
            )
        content["outcomes"] = observed(outcomes, "theseus:completion", now_ms)
        kpis = [
            {
                "label": "Active workers",
                "value": float(len(active_workers)),
                "unit": " workers",
                "state": "observed",
                "source": "theseus:agent",
                "observed_at_ms": director_updated,
            },
            {
                "label": "Accepted tasks",
                "value": float(len(accepted)),
                "unit": " tasks",
                "state": "observed",
                "source": "theseus:completion",
                "observed_at_ms": now_ms,
            },
            {
                "label": "Blocked tasks",
                "value": float(len(blocked_tasks)),
                "unit": " tasks",
                "state": "observed",
                "source": "theseus:director.sprint",
                "observed_at_ms": director_updated,
            },
            {
                "label": "Queued tasks",
                "value": float(len(queue)),
                "unit": " tasks",
                "state": "observed",
                "source": "theseus:director.sprint",
                "observed_at_ms": director_updated,
            },
        ]
        content["kpis"] = observed(kpis, "theseus:records", now_ms)
        disclosure = {
            "summary": "Project milestones, dependencies, resource logs and diffs are hidden at Desktop.",
            "collapsed": collapsed,
        }
    elif args.attention == "project":
        milestones = []
        current = sprint.get("current_task")
        if current:
            milestones.append(
                {
                    "id": str(current),
                    "title": f"Current: {current}",
                    "state": "active",
                    "at_ms": director_updated,
                    "detail": f"sprint {sprint.get('status') or 'unknown'}",
                }
            )
        for task in accepted[: max(1, args.limit // 2)]:
            value = task["value"]
            milestones.append(
                {
                    "id": str(value.get("task_id") or task["entity_id"]),
                    "title": f"Done: {value.get('task_id')}",
                    "state": "done",
                    "at_ms": int(value.get("at") or task["updated_hlc"] or 0),
                    "detail": (value.get("artifact") or "")[:256] or None,
                }
            )
        for task in blocked_tasks[: max(1, args.limit // 2)]:
            milestones.append(
                {
                    "id": task,
                    "title": f"Blocked: {task}",
                    "state": "blocked",
                    "at_ms": director_updated,
                    "detail": "listed in the sprint blocked_tasks set",
                }
            )
        for task in queue[: max(1, args.limit // 2)]:
            if task not in {m["id"] for m in milestones}:
                milestones.append(
                    {
                        "id": task,
                        "title": f"Queued: {task}",
                        "state": "pending",
                        "at_ms": director_updated,
                        "detail": f"queue position {queue.index(task) + 1}",
                    }
                )
        content["milestones"] = observed(
            milestones[: args.limit], "theseus:director.sprint", director_updated
        )

        dependencies = []
        for task in blocked_tasks[: args.limit]:
            dependencies.append(
                {
                    "id": task,
                    "title": f"Blocked: {task}",
                    "kind": "marbles_task",
                    "state": "blocked",
                    "detail": "sprint blocked_tasks",
                }
            )
        for task, worktree in list(worktrees.items())[: args.limit]:
            dependencies.append(
                {
                    "id": task,
                    "title": f"Worktree: {task}",
                    "kind": "worktree",
                    "state": "satisfied",
                    "detail": worktree,
                }
            )
        content["dependencies"] = observed(
            dependencies[: args.limit], "theseus:director.sprint", director_updated
        )
        disclosure = {
            "summary": "Resource logs, diffs and notes are hidden at Project.",
            "collapsed": collapsed,
        }
    else:
        # Resource scope: pick the requested task, else the first running
        # worker, else the current task.
        if args.resource_task:
            selected = next(
                (worker for worker in workers if worker["task"] == args.resource_task), None
            )
        if selected is None:
            selected = active_workers[0] if active_workers else (workers[0] if workers else None)
        selected_task = selected["task"] if selected else (sprint.get("current_task") or "")
        selected_conversation = selected.get("conversation") if selected else None
        selected_worktree = selected.get("worktree") if selected else worktrees.get(selected_task)

        logs = []
        for row in rows(db, "theseus.turn.v1"):
            value = row["value"]
            if selected_conversation and value.get("conversation") != selected_conversation:
                continue
            if not selected_conversation and value.get("task") not in {selected_task, None}:
                continue
            text = str(value.get("content") or value.get("error") or value.get("status") or "")
            if not text.strip():
                continue
            status = str(value.get("status") or "")
            lines = [
                line.strip().lstrip("#").lstrip("-").lstrip("*").replace("**", "").replace("`", "").strip()
                for line in text.splitlines()
                if line.strip()
            ]
            for index, line in enumerate(lines[:4]):
                logs.append(
                    {
                        "id": f"{value.get('turn-id') or row['entity_id']}:{index}",
                        "at_ms": int(value.get("at") or row["updated_hlc"] or 0),
                        "level": event_level(status),
                        "message": line[:240],
                    }
                )
                if len(logs) >= args.limit:
                    break
            if len(logs) >= args.limit:
                break
        content["logs"] = observed(logs, "theseus:turn", now_ms)

        diffs = []
        for row in completions:
            value = row["value"]
            if selected_task and str(value.get("task_id") or "") != selected_task:
                continue
            artifact = str(value.get("artifact") or "").strip()
            evidence = str(value.get("evidence") or "").strip()
            if not artifact and not evidence:
                continue
            diffs.append(
                {
                    "id": artifact or str(value.get("task_id") or row["entity_id"]),
                    "title": artifact.rsplit("/", 1)[-1] if artifact else "completion evidence",
                    "revision": 1,
                    "content_id": None,
                    "summary": evidence[:512] or None,
                }
            )
        stat = git_diff_stat(selected_worktree) if selected_worktree else None
        if stat:
            diffs.insert(
                0,
                {
                    "id": f"worktree:{selected_task}",
                    "title": f"Worktree diff · {selected_task}",
                    "revision": 1,
                    "content_id": None,
                    "summary": stat,
                },
            )
        if diffs:
            content["diffs"] = observed(diffs[: args.limit], "vfs:evidence", now_ms)

        # No canonical note store is deployed; the panel must say so rather
        # than showing an empty notebook.
        content["notes"] = unavailable("No canonical note source observed")
        disclosure = {
            "summary": f"Detailed resource scope for {selected_task}.",
            "collapsed": 0,
        }

    explicit = None
    if args.attention not in {"mission-control", "desktop"}:
        if args.explicit == "director":
            explicit = {"kind": "mention", "agent": director_id}
        elif args.explicit == "worker":
            if args.attention == "resource" and selected:
                explicit = {"kind": "mention", "agent": selected["id"]}
            elif active_workers:
                explicit = {"kind": "mention", "agent": active_workers[0]["id"]}

    if args.attention == "resource":
        scope = {
            "desktop_id": args.desktop,
            "project_id": args.project,
            "resource_kind": "marbles_task",
            "resource_id": selected_task,
        }
        agents = ([agent_wire(selected)] if selected else []) + [director]
        resources = [
            {
                "id": selected_task,
                "title": selected_task,
                "resource_kind": "marbles_task",
                "revision": director_updated,
            }
        ] if selected_task else []
    elif args.attention == "desktop":
        scope = {"desktop_id": args.desktop}
        agents = [director, *[agent_wire(worker) for worker in workers]]
    else:
        scope = {"desktop_id": args.desktop, "project_id": args.project}
        agents = [director, *[agent_wire(worker) for worker in workers]]

    context = {
        "scope": scope,
        "attention_scope": args.attention.replace("-", "_"),
        "now_ms": now_ms,
        "channel": args.channel,
        "explicit": explicit,
        "presence": None,
        "resources": resources,
        "resources_source": "theseus:director-sprint",
        "resources_observed_at_ms": director_updated,
        "activity": activity,
        "activity_source": "theseus:director.transition",
        "activity_observed_at_ms": now_ms,
        "content": content,
        "disclosure": disclosure,
        "agents": agents,
    }
    print(json.dumps(context, indent=2))


if __name__ == "__main__":
    main()
