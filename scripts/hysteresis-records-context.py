#!/usr/bin/env python3
"""Build a real Hysteresis dashboard context from Theseus records.

This is an owner-side adapter, not a second registry. It reads the canonical
`theseus.director.sprint.v1`, `theseus.agent.v1` and `theseus.completion.v1`
records, maps only fields the records actually carry, and prints the JSON the
`canvas-hysteresis` renderer consumes.

Missing values stay missing. The script does not invent a project, a resource,
a worker, a presence observation, or a note.
"""

from __future__ import annotations

import argparse
import json
import sqlite3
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


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--records",
        default=str(Path.home() / ".local/share/theseus/records/records.sqlite3"),
    )
    parser.add_argument("--project", default="mycelium-program")
    parser.add_argument("--desktop", default="agora-one")
    parser.add_argument("--scope", default="project", choices=["desktop", "project"])
    parser.add_argument("--channel", default="chat", choices=["chat", "voice"])
    parser.add_argument(
        "--explicit",
        default="director",
        choices=["none", "director", "worker"],
        help="explicit target for the routing card; no presence is fabricated",
    )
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
        "scope": {
            "desktop_id": args.desktop,
            "project_id": args.project,
        },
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
        available = status == "running"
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
                if available
                else {"state": "unavailable", "reason": f"worker status {status}"},
            }
        )
        if len(workers) >= args.limit:
            break

    # Resources are the exact Marbles task ids in the sprint queue / current
    # task / worktree table. No title is invented from a task id's words.
    tasks: list[str] = []
    for field in ("current_task",):
        if sprint.get(field):
            tasks.append(str(sprint[field]))
    for task in sprint.get("queue") or []:
        tasks.append(str(task))
    for pair in sprint.get("task_worktrees") or []:
        if isinstance(pair, list) and pair:
            tasks.append(str(pair[0]))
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

    task_ids = {resource["id"] for resource in resources}
    activity = []
    for row in rows(db, "theseus.director.transition.v1"):
        value = row["value"]
        if str(value.get("sprint") or "") != args.project:
            continue
        status = str(value.get("status") or "unknown")
        payload = value.get("payload") or {}
        action = str(payload.get("action") or value.get("kind") or "tick")
        message = f"{action} {status}"
        if value.get("last_error"):
            message += f": {value['last_error']}"
        elif payload.get("dispatches") is not None:
            message += f": accepted={payload.get('accepted')} dispatches={payload.get('dispatches')}"
        activity.append(
            {
                "at_ms": int(value.get("updated_at") or row["updated_hlc"] or 0),
                "message": message[:512],
                "level": "warning"
                if status in {"failed", "rejected", "blocked"}
                else "good",
            }
        )
        if len(activity) >= args.limit:
            break
    for row in rows(db, "theseus.completion.v1"):
        if len(activity) >= args.limit:
            break
        value = row["value"]
        task = str(value.get("task_id") or "")
        if task not in task_ids:
            continue
        accepted = bool(value.get("accepted"))
        activity.append(
            {
                "at_ms": int(value.get("at") or row["updated_hlc"] or 0),
                "message": f"{task} {str(value.get('status') or '')}: {str(value.get('artifact') or value.get('evidence') or '')}",
                "level": "good" if accepted else "warning",
            }
        )
        if len(activity) >= args.limit:
            break

    explicit = None
    if args.scope == "desktop":
        explicit = None
    elif args.explicit == "director":
        explicit = {"kind": "mention", "agent": director_id}
    elif args.explicit == "worker":
        running = [w for w in workers if w["availability"]["state"] == "available"]
        if running:
            explicit = {"kind": "mention", "agent": running[0]["id"]}

    context = {
        "scope": (
            {"desktop_id": args.desktop}
            if args.scope == "desktop"
            else {"desktop_id": args.desktop, "project_id": args.project}
        ),
        "now_ms": now_ms,
        "channel": args.channel,
        "explicit": explicit,
        "presence": None,
        "resources": resources,
        "resources_source": "theseus:director-sprint",
        "resources_observed_at_ms": director_updated,
        "notes": None,
        "notes_source": None,
        "notes_observed_at_ms": None,
        "activity": activity,
        "activity_source": "theseus:completion",
        "activity_observed_at_ms": now_ms,
        "agents": [director, *workers],
    }
    print(json.dumps(context, indent=2))


if __name__ == "__main__":
    main()
