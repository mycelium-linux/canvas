#!/usr/bin/env python3
"""Build the per-widget Mu compositor workspace and data-in envelopes for FireTV.

No new registry or project identity: the workspace is the existing canonical
`mycelium` project; preserved native surfaces reuse existing retained widget /
asset specs from the TV's preserved workspaces. Output is deterministic except
for the receipt read timestamp.
"""
import argparse
import copy
import json
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def contract_for(spec):
    schema = spec.get("schema")
    if schema in ("soil.mu.plot.v1", "soil.mu.status_list.v1"):
        return schema
    return "canvas.widget.v2"


def widget_title(spec, wid):
    return spec.get("title") or spec.get("name") or wid


def make_doc(gallery, layout_name=None):
    layout_name = layout_name or gallery.get("default_layout", "grid-2x2")
    definitions = gallery.get("layouts", {})
    if layout_name not in definitions:
        raise SystemExit(f"unknown shared layout {layout_name!r}; define it in mu-gallery.json layouts")
    slots = [tuple(slot) for slot in definitions[layout_name]["slots"]]
    pages = []
    for page in gallery["pages"]:
        if len(page["widgets"]) > len(slots):
            raise SystemExit(f"layout {layout_name} has {len(slots)} slots, page {page['id']} needs {len(page['widgets'])}")
        pages.append({
            "id": page["id"],
            "name": page["title"],
            "widgets": page["widgets"],
            "tiles": [
                {"kind": "mu_widget", "widget_id": wid, "bounds": slots[i]}
                for i, wid in enumerate(page["widgets"])
            ],
        })
    # Preserved native widgets from the TV's retained workspaces alongside Mu.
    pages.append({
        "id": "preserved",
        "name": "Preserved · clock · reader · Mu",
        "widgets": ["fleet-status"],
        "tiles": [
            {"kind": "native_clock", "surface_id": "preserved-clock",
             "bounds": (0.03, 0.09, 0.20, 0.36)},
            {"kind": "native_text", "surface_id": "preserved-notes",
             "bounds": (0.03, 0.51, 0.20, 0.40)},
            {"kind": "mu_widget", "widget_id": "fleet-status",
             "bounds": (0.255, 0.09, 0.29, 0.82)},
            {"kind": "native_pdf", "surface_id": "preserved-pdf",
             "bounds": (0.575, 0.09, 0.395, 0.82)},
        ],
    })
    pages.append({
        "id": "native",
        "name": "Preserved · native toys + Mu",
        "widgets": ["fleet-status"],
        "tiles": [
            {"kind": "native_boids", "surface_id": "native-boids",
             "bounds": (0.03, 0.09, 0.29, 0.82)},
            {"kind": "native_aquarium", "surface_id": "native-aquarium",
             "bounds": (0.35, 0.09, 0.29, 0.82)},
            {"kind": "native_conways", "surface_id": "native-conways",
             "bounds": (0.67, 0.09, 0.30, 0.37)},
            {"kind": "mu_widget", "widget_id": "fleet-status",
             "bounds": (0.67, 0.50, 0.30, 0.41)},
        ],
    })
    surfaces = []
    layouts = []
    for page in pages:
        placements = []
        for tile in page["tiles"]:
            x, y, w, h = tile["bounds"]
            bounds = {"x": x, "y": y, "width": w, "height": h}
            kind = tile["kind"]
            if kind != "mu_widget":
                sid = tile["surface_id"]
            if kind == "mu_widget":
                wid = tile["widget_id"]
                spec = gallery["widgets"][wid]["spec"]
                sid = f"{page['id']}-{wid}"[:64]
                surfaces.append({
                    "id": sid,
                    "title": widget_title(spec, wid),
                    "content": {
                        "kind": "mu_surface",
                        "origin": "https://hysteresis.myc",
                        "project_id": "mycelium",
                        "page_id": page["id"],
                        "page_key": f"fpl/mycelium/project/{page['id']}",
                        "widget_id": wid,
                        "widget_kind": spec.get("kind", "widget"),
                        "contract": contract_for(spec),
                        "title": widget_title(spec, wid),
                    },
                    "inputs": [],
                })
            elif kind == "native_clock":
                sid = tile["surface_id"]
                surfaces.append({
                    "id": sid,
                    "title": "Local time · preserved analog clock",
                    "content": {"kind": "widget", "spec": {
                        "schema_version": 2, "id": "preserved-clock", "kind": "clock",
                        "mode": "analog", "format": "%H:%M:%S",
                        "chrome": "auto",
                        "data": {"state": "ready", "provenance": "live",
                                 "source": "preserved workspace workspace-canvas-sync + tv-clock",
                                 "detail": "retained local clock widget"},
                    }},
                    "inputs": [],
                })
            elif kind == "native_text":
                sid = tile["surface_id"]
                surfaces.append({
                    "id": sid,
                    "title": "Shared Canvas workspace · preserved reader",
                    "content": {"kind": "widget", "spec": {
                        "schema_version": 2, "id": "preserved-notes", "kind": "text",
                        "text": "Preserved workspace reader\n\nOne workspace, multiple screens. This text reader is retained from the preserved workspace-canvas-sync and now shares the compositor with isolated Mu widget tiles.\n\nThe analog clock renders locally on each display. Workspace definitions sync explicitly; live inputs and media remain separate. Each import checks the destination revision, preserves unrelated workspaces, and verifies the retained scene.\n\nPreserved workspaces remain selectable in the menu; this page adds no duplicate project identity.",
                        "chrome": "auto",
                        "data": {"state": "ready", "provenance": "snapshot",
                                 "source": "preserved workspace workspace-canvas-sync/sync-notes",
                                 "detail": "retained text/file reader"},
                    }},
                    "inputs": [],
                })
            elif kind == "native_pdf":
                sid = tile["surface_id"]
                surfaces.append({
                    "id": sid,
                    "title": "Attention Is All You Need · preserved file reader",
                    "content": {"kind": "asset", "asset": {
                        "sha256": "bdfaa68d8984f0dc02beaca527b76f207d99b666d31d1da728ee0728182df697",
                        "media_type": "application/pdf",
                        "byte_length": 2215244,
                    }},
                    "inputs": [],
                })
            elif kind == "native_boids":
                surfaces.append({
                    "id": tile["surface_id"], "title": "Boids · preserved native",
                    "content": {"kind": "widget", "spec": {
                        "schema_version": 2, "id": "native-boids", "kind": "boids",
                        "chrome": "auto", "data": {"state": "ready", "provenance": "live",
                                                   "source": "preserved workspace tv-cat-toy-boids"},
                    }}, "inputs": [],
                })
            elif kind == "native_aquarium":
                surfaces.append({
                    "id": tile["surface_id"], "title": "Aquarium · preserved native",
                    "content": {"kind": "widget", "spec": {
                        "schema_version": 2, "id": "native-aquarium", "kind": "aquarium",
                        "chrome": "auto", "data": {"state": "ready", "provenance": "live",
                                                   "source": "preserved workspace tv-cat-toy-aquarium"},
                    }}, "inputs": [],
                })
            elif kind == "native_conways":
                surfaces.append({
                    "id": tile["surface_id"], "title": "Conway's Game of Life · preserved native",
                    "content": {"kind": "conways"}, "inputs": [],
                })
            else:
                raise ValueError(kind)
            placements.append({"surface_id": sid, "bounds": bounds, "layer": 0})
        layouts.append({"name": page["name"], "layout": {"kind": "canvas", "placements": placements}})
    revision = int(datetime.now(timezone.utc).strftime("%Y%m%d%H%M"))
    document = {
        "schema_version": 1, "id": "mycelium", "project_id": "mycelium",
        "revision": max(2, revision),
        "theme": {"source": "project"},
        "background": {"kind": "shader", "shader_id": "aurora-drift", "speed": 0.45},
        "chrome": {"title": "hidden", "canvas_padding": 0, "surface_gap": 0},
        "surfaces": surfaces,
        "layout": layouts[0]["layout"],
        "pages": layouts[1:],
        "active_page": 0,
        "bindings": [],
        "focused_surface_id": None,
    }
    return document, pages


def make_envelope(gallery, page, revision, freshness, delivery="snapshot", base=None):
    widgets = []
    for wid in page["widgets"]:
        spec = copy.deepcopy(gallery["widgets"][wid]["spec"])
        widgets.append({
            "id": wid,
            "key": f"fpl/mycelium/project/{page['id']}/{wid}",
            "contract": contract_for(spec),
            "spec": spec,
        })
    env = {
        "schema": "canvas.mu_surface@1", "contract_version": 1,
        "delivery": delivery,
        "project_id": "mycelium", "page_id": page["id"],
        "page_key": f"fpl/mycelium/project/{page['id']}",
        "revision": revision, "source": "hysteresis.myc",
        "freshness": freshness, "widgets": widgets, "removed": [],
    }
    if base is not None:
        env["base_revision"] = base
    return env


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True)
    ap.add_argument("--gallery", default=str(ROOT / "config/deploy/firetv/mu-gallery.json"))
    ap.add_argument("--layout", default=None, help="shared layout variant from mu-gallery.json layouts")
    args = ap.parse_args()
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    gallery = json.loads(Path(args.gallery).read_text())
    document, pages = make_doc(gallery, args.layout)
    (out / "workspace-import.json").write_text(json.dumps({
        "schema_version": 1, "request_id": "compositor-workspace-import",
        "expected_revision": None,
        "command": {"command": "workspace_import", "document": document, "activate": True},
    }, separators=(",", ":")))
    read_at = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    freshness = {
        "state": "stale",
        "observed_at": gallery["freshness"]["read_at"],
        "read_at": read_at,
        "stale": True,
        "reason": "authorized canonical project snapshot read 2026-12-18T19:28:13+00:00; per-widget compositor stack initialized",
    }
    allowed = ["page.overview", "project.open", "widget.focus"]
    base_rev = 20
    for page in pages:
        env = make_envelope(gallery, page, base_rev, freshness)
        (out / f"mu-page-{page['id']}-r{base_rev}.json").write_text(
            json.dumps({"envelope": env, "allowed_actions": allowed}, separators=(",", ":")))
    # Targeted delta r21 on overview: only project-summary + deployment-note change.
    overview = next(p for p in pages if p["id"] == "overview")
    updated = []
    for wid in ("project-summary", "deployment-note"):
        spec = copy.deepcopy(gallery["widgets"][wid]["spec"])
        title = spec.get("title", wid)
        spec["title"] = title + " · r21"
        data = spec.setdefault("data", {})
        data["detail"] = "per-widget delta r21 applied in place; this tile advanced independently · " + str(data.get("detail", ""))
        updated.append({
            "id": wid, "key": f"fpl/mycelium/project/overview/{wid}",
            "contract": contract_for(spec), "spec": spec,
        })
    delta_env = {
        "schema": "canvas.mu_surface@1", "contract_version": 1,
        "delivery": "delta", "base_revision": base_rev,
        "project_id": "mycelium", "page_id": "overview",
        "page_key": "fpl/mycelium/project/overview",
        "revision": base_rev + 1, "source": "hysteresis.myc",
        "freshness": {
            "state": "stale", "observed_at": freshness["observed_at"],
            "read_at": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
            "stale": True,
            "reason": "canonical project snapshot read 2026-12-18T19:28:13+00:00; per-widget delta r21 updates only project-summary + deployment-note",
        },
        "widgets": updated, "removed": [],
    }
    (out / "mu-delta-overview-r21.json").write_text(
        json.dumps({"envelope": delta_env, "allowed_actions": allowed}, separators=(",", ":")))
    # Additive delta r21 on timeline-map: only kpi-board advances (other tiles stay r20).
    chart = next(p for p in pages if p["id"] == "timeline-map")
    spec = copy.deepcopy(gallery["widgets"]["kpi-board"]["spec"])
    spec["title"] = spec["title"] + " · r21"
    data = spec.setdefault("data", {})
    data["detail"] = "per-widget delta r21 applied in place; roadmap tiles retain their own r20 · " + str(data.get("detail", ""))
    delta2 = {
        "schema": "canvas.mu_surface@1", "contract_version": 1,
        "delivery": "delta", "base_revision": base_rev,
        "project_id": "mycelium", "page_id": "timeline-map",
        "page_key": "fpl/mycelium/project/timeline-map",
        "revision": base_rev + 1, "source": "hysteresis.myc",
        "freshness": {
            "state": "stale", "observed_at": freshness["observed_at"],
            "read_at": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
            "stale": True,
            "reason": "canonical project snapshot read 2026-12-18T19:28:13+00:00; per-widget delta r21 updates only kpi-board",
        },
        "widgets": [{
            "id": "kpi-board", "key": "fpl/mycelium/project/timeline-map/kpi-board",
            "contract": contract_for(spec), "spec": spec,
        }],
        "removed": [],
    }
    (out / "mu-delta-timeline-map-r21.json").write_text(
        json.dumps({"envelope": delta2, "allowed_actions": allowed}, separators=(",", ":")))
    # Isolated r22 delta for timeline-map: only kpi-board advances; the other
    # three tiles keep their own r21 revision (proves per-widget channels).
    spec22 = copy.deepcopy(gallery["widgets"]["kpi-board"]["spec"])
    spec22["title"] = spec22["title"] + " · r22"
    spec22.setdefault("data", {})["detail"] = "per-widget delta r22 isolated to kpi-board · " + str(spec22["data"].get("detail", ""))
    delta22 = {
        "schema": "canvas.mu_surface@1", "contract_version": 1,
        "delivery": "delta", "base_revision": base_rev + 1,
        "project_id": "mycelium", "page_id": "timeline-map",
        "page_key": "fpl/mycelium/project/timeline-map",
        "revision": base_rev + 2, "source": "hysteresis.myc",
        "freshness": {
            "state": "stale", "observed_at": freshness["observed_at"],
            "read_at": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
            "stale": True,
            "reason": "canonical project snapshot read 2026-12-18T19:28:13+00:00; per-widget delta r22 updates only kpi-board",
        },
        "widgets": [{
            "id": "kpi-board", "key": "fpl/mycelium/project/timeline-map/kpi-board",
            "contract": contract_for(spec22), "spec": spec22,
        }],
        "removed": [],
    }
    (out / "mu-delta-timeline-map-r22.json").write_text(
        json.dumps({"envelope": delta22, "allowed_actions": allowed}, separators=(",", ":")))
    print(json.dumps({
        "out": str(out), "pages": [p["id"] for p in pages],
        "surfaces": len(document["surfaces"]), "widgets": len(gallery["widgets"]),
        "workspace_revision": document["revision"],
        "layout": args.layout or gallery.get("default_layout", "grid-2x2"),
    }, indent=2))


if __name__ == "__main__":
    main()
