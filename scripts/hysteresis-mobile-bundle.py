#!/home/ajmwagar/swiss-watch/jupyter-preview/venv/bin/python
"""Read-only live bundle for the existing Canvas mobile canary.

This adapter reuses the proven HysteresisLive Soil/records projection. It is not
a server and owns no registry: the existing `canvas-mobile-canary` invokes it for
the desktop/project scopes, then renders the returned canonical Mu plot specs
through `mu_mobile.soil`.
"""
from __future__ import annotations

import argparse
import json
import os
import sys
from pathlib import Path

def kernel_path() -> Path:
    explicit = os.environ.get("HYSTERESIS_KERNEL_PATH")
    if explicit:
        return Path(explicit)
    soil_root = os.environ.get("SOIL_ROOT") or os.environ.get("HYSTERESIS_SOIL_ROOT")
    if soil_root:
        candidate = Path(soil_root) / "integrations" / "jupyter"
        if (candidate / "hysteresis_kernel.py").is_file():
            return candidate
    return Path("/home/ajmwagar/work/journals-first-cut-1211/integrations/jupyter")


KERNEL_PATH = kernel_path()
sys.path.insert(0, str(KERNEL_PATH))
import hysteresis_kernel as h  # noqa: E402


def selector(snap, selected):
    catalog = (snap.get("project_catalog") or {}).get("projects") or {}
    rows = []
    for pid in snap.get("project_ids") or []:
        rows.append({"id": pid, "label": pid, "parent": h.PROJECT_PARENTS.get(pid), "live": True})
    for pid, record in sorted(catalog.items()):
        if pid in {row["id"] for row in rows}:
            continue
        rows.append({
            "id": pid,
            "label": ("↳ Social-1 · " + pid) if pid == "verk-social-1" else (record.get("name") or pid),
            "parent": record.get("parent"),
            "live": bool(record.get("live")),
        })
    return [{"id": row["id"], "label": row["label"], "parent": row.get("parent"), "live": row.get("live", False),
             "selected": row["id"] == selected} for row in sorted(rows, key=lambda row: (row.get("parent") or "", row["id"]))]


def view(scope, project):
    snap = h.snapshot()
    agents = {"spec": h.agent_spec()} if hasattr(h, "agent_spec") else {
        "spec": {"schema": "soil.mu.status_list.v1", "kind": "status_list",
                 "title": "FPL · Directors and workers",
                 "source": "soil:records agent observation",
                 "nodes": [],
                 "data": {"state": "no_data", "detail": "agent source unavailable"}}}
    if scope == "desktop":
        widgets = {
            "tree": {"spec": h.tree_spec(snap)},
            "projects": {"spec": h.desktop_spec(snap)},
            "activity": {"spec": h.activity_spec(snap, 14)},
            "agents": agents,
        }
        pages = [
            {"id": "overview", "title": "Desktop overview", "widgets": ["tree", "projects"]},
            {"id": "activity", "title": "Activity", "widgets": ["activity", "agents"]},
        ]
        selected = None
    else:
        detail = h.project_detail_spec(snap, project or "verk-social-1")
        selected = h.resolve_project(snap, project or "verk-social-1")["id"]
        widgets = {
            "tree": {"spec": h.tree_spec(snap)},
            "child": {"spec": detail},
            "activity": {"spec": h.activity_spec(snap, 14)},
            "agents": agents,
        }
        pages = [
            {"id": "overview", "title": "Project overview", "widgets": ["tree", "child"]},
            {"id": "activity", "title": "Activity", "widgets": ["activity", "agents"]},
        ]
    return {
        "schema_version": 1,
        "schema": "fpl.hysteresis.workspace@1",
        "id": "hysteresis-%s-live" % scope,
        "scope": scope,
        "desktop": "fpl",
        "space": "project" if scope == "project" else "desktop",
        "revision": snap.get("revision"),
        "selected_project": selected,
        "selector": selector(snap, selected),
        "freshness": snap.get("freshness"),
        "refresh_ms": 15000,
        "refresh_label": "15s refresh",
        "pages": pages,
        "widgets": widgets,
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--scope", choices=("desktop", "project"), required=True)
    parser.add_argument("--project", default=None)
    args = parser.parse_args()
    print(json.dumps(view(args.scope, args.project), sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
