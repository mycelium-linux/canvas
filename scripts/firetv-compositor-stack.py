#!/usr/bin/env python3
"""Build per-project Mu compositor workspaces and data-in envelopes for FireTV.

Input galleries are generated from canonical records by
`build-firetv-live-gallery.py`. Output is deterministic except for the receipt
read timestamp. No new project identity is invented: each workspace uses the
canonical Marbles project id, and existing retained workspaces are untouched.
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
    definitions = gallery.get("layouts", {})
    default_layout = layout_name or gallery.get("default_layout", "grid-2x2")
    project = gallery.get("selected_project", "mycelium")
    desktop = gallery.get("desktop", "Studio Desktop")
    pages = []
    for page in gallery["pages"]:
        page_layout = layout_name or page.get("layout") or default_layout
        if page_layout not in definitions:
            raise SystemExit(f"unknown shared layout {page_layout!r}; define it in gallery layouts")
        slots = [tuple(slot) for slot in definitions[page_layout]["slots"]]
        if len(page["widgets"]) > len(slots):
            raise SystemExit(f"layout {page_layout} has {len(slots)} slots, page {page['id']} needs {len(page['widgets'])}")
        pages.append({
            "id": page["id"],
            "name": page["title"],
            "widgets": page["widgets"],
            "tiles": [
                {"kind": "mu_widget", "widget_id": wid, "bounds": slots[i]}
                for i, wid in enumerate(page["widgets"])
            ],
        })
    # Retained reader page: actual selected project document + preserved clock/PDF.
    reader = gallery.get("preserved_reader") or {}
    pages.append({
        "id": "preserved",
        "name": "Reader · file · clock",
        "widgets": ["fleet-status"],
        "tiles": [
            {"kind": "native_clock", "surface_id": "preserved-clock",
             "bounds": (0.015, 0.075, 0.16, 0.22)},
            {"kind": "native_text", "surface_id": "preserved-notes",
             "bounds": (0.015, 0.315, 0.56, 0.67)},
            {"kind": "native_pdf", "surface_id": "preserved-pdf",
             "bounds": (0.595, 0.075, 0.39, 0.91)},
            {"kind": "mu_widget", "widget_id": "fleet-status",
             "bounds": (0.195, 0.075, 0.38, 0.20)},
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
                        "project_id": project,
                        "page_id": page["id"],
                        "page_key": f"fpl/{project}/project/{page['id']}",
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
                    "id": sid, "title": "Local time · clock",
                    "content": {"kind": "widget", "spec": {
                        "schema_version": 2, "id": "preserved-clock", "kind": "clock",
                        "mode": "analog", "format": "%H:%M:%S", "chrome": "auto",
                        "data": {"state": "ready", "provenance": "live",
                                 "source": "local TV clock", "detail": "local time"}}},
                    "inputs": [],
                })
            elif kind == "native_text":
                sid = tile["surface_id"]
                body = reader.get("body") or "# Reader\n\nNo project document linked."
                title = reader.get("title") or ("Reader · " + project)
                surfaces.append({
                    "id": sid, "title": title,
                    "content": {"kind": "widget", "spec": {
                        "schema_version": 2, "id": "preserved-notes", "kind": "text",
                        "text": body, "chrome": "auto",
                        "data": {"state": "ready", "provenance": "snapshot",
                                 "source": reader.get("source") or f"VFS selected project document · {project}",
                                 "detail": title,
                                 "observed_at": reader.get("observed_at")}}},
                    "inputs": [],
                })
            elif kind == "native_pdf":
                sid = tile["surface_id"]
                surfaces.append({
                    "id": sid, "title": "Attention · file reader",
                    "content": {"kind": "asset", "asset": {
                        "sha256": "bdfaa68d8984f0dc02beaca527b76f207d99b666d31d1da728ee0728182df697",
                        "media_type": "application/pdf", "byte_length": 2215244}},
                    "inputs": [],
                })
            else:
                raise ValueError(kind)
            placements.append({"surface_id": sid, "bounds": bounds, "layer": 0})
        layouts.append({"name": page["name"], "layout": {"kind": "canvas", "placements": placements}})
    revision = int(datetime.now(timezone.utc).strftime("%Y%m%d%H%M%S"))
    document = {
        "schema_version": 1, "id": project, "project_id": project,
        "revision": max(2, revision),
        "theme": {"source": "project"},
        "background": {"kind": "theme"},
        "chrome": {"title": "hidden", "canvas_padding": 0, "surface_gap": 0},
        "surfaces": surfaces,
        "layout": layouts[0]["layout"],
        "pages": layouts[1:],
        "active_page": 0,
        "bindings": [], "focused_surface_id": None,
    }
    return document, pages


def make_envelope(gallery, page, revision, freshness, delivery="snapshot", base=None):
    project = gallery.get("selected_project", "mycelium")
    widgets = []
    for wid in page["widgets"]:
        spec = copy.deepcopy(gallery["widgets"][wid]["spec"])
        widgets.append({
            "id": wid,
            "key": f"fpl/{project}/project/{page['id']}/{wid}",
            "contract": contract_for(spec),
            "spec": spec,
        })
    env = {
        "schema": "canvas.mu_surface@1", "contract_version": 1,
        "delivery": delivery,
        "project_id": project, "page_id": page["id"],
        "page_key": f"fpl/{project}/project/{page['id']}",
        "revision": revision, "source": "hysteresis.myc",
        "freshness": freshness, "widgets": widgets, "removed": [],
    }
    if base is not None:
        env["base_revision"] = base
    return env


def emit_gallery(gallery, out, layout=None, revision_base=70, multi=False):
    out.mkdir(parents=True, exist_ok=True)
    document, pages = make_doc(gallery, layout)
    project = gallery.get("selected_project", "mycelium")
    imp_name = f"workspace-import-{project}.json" if multi else "workspace-import.json"
    (out / imp_name).write_text(json.dumps({
        "schema_version": 1, "request_id": f"compositor-workspace-import-{project}",
        "expected_revision": None,
        "command": {"command": "workspace_import", "document": document, "activate": False},
    }, separators=(",", ":")))
    read_at = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    freshness = {
        "state": "live", "observed_at": read_at, "read_at": read_at, "stale": False,
        "reason": "canonical project data generated live for the per-widget compositor stack",
    }
    allowed = ["page.overview", "project.open", "widget.focus"]
    base_rev = revision_base
    emitted = []
    for page in pages:
        env = make_envelope(gallery, page, base_rev, freshness)
        prefix = f"mu-{project}-page-{page['id']}-r{base_rev}.json" if multi else f"mu-page-{page['id']}-r{base_rev}.json"
        (out / prefix).write_text(json.dumps({"envelope": env, "allowed_actions": allowed}, separators=(",", ":")))
        emitted.append(prefix)
    return {"project": project, "pages": [p["id"] for p in pages],
            "surfaces": len(document["surfaces"]), "revision": document["revision"],
            "workspace_import": imp_name, "envelopes": emitted}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True)
    ap.add_argument("--gallery", default=str(ROOT / "config/deploy/firetv/mu-gallery.json"))
    ap.add_argument("--galleries-dir", default=None)
    ap.add_argument("--layout", default=None,
                    help="shared layout variant override from gallery layouts")
    ap.add_argument("--revision", type=int, default=70, help="Mu envelope revision")
    args = ap.parse_args()
    out = Path(args.out)
    if args.galleries_dir:
        results = []
        for gf in sorted(Path(args.galleries_dir).glob("*.json")):
            gallery = json.loads(gf.read_text())
            results.append(emit_gallery(gallery, out, args.layout, args.revision, multi=True))
        print(json.dumps({"out": str(out), "projects": results}, indent=2))
        return
    gallery = json.loads(Path(args.gallery).read_text())
    result = emit_gallery(gallery, out, args.layout, args.revision, multi=False)
    print(json.dumps({"out": str(out), **result, "widgets": len(gallery["widgets"])}, indent=2))


if __name__ == "__main__":
    main()
