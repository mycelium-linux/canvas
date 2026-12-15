#!/usr/bin/env python3
"""Generate the Mu TUI BBS workspace fixture from the one shared dashboard model.

The same component ids, bindings and WidgetSpec data feed both the graphical
Canvas workspace document and the terminal Mu TUI backend.
"""
import json, sys
from pathlib import Path

repo = Path(__file__).resolve().parent.parent
dashboard = json.loads((repo / "config/mu/soil-dashboard.json").read_text())
studio = json.loads((repo / "crates/canvas/tests/fixtures/studio-headless-workspaces.json").read_text())
projects = {k: studio["projects"][k] for k in ("eval", "dock", "studio", "security") if k in studio["projects"]}

components = dashboard["components"]
surfaces = []
placements = []
tiles = {
    "fleet-status": (0.006, 0.02, 0.1213, 0.19),
    "throughput": (0.1313, 0.02, 0.1213, 0.19),
    "queue-table": (0.2566, 0.02, 0.1214, 0.19),
    "work-tree": (0.006, 0.215, 0.1213, 0.19),
    "optin-form": (0.1313, 0.215, 0.1213, 0.19),
    "events": (0.2566, 0.215, 0.1214, 0.19),
    "rich-media": (0.006, 0.41, 0.368, 0.19),
}
for index, component in enumerate(components):
    spec = component["widget"]
    title = spec.get("title") or spec.get("label") or component["id"]
    surfaces.append({
        "id": component["id"],
        "title": f"Mu · {title}",
        "content": {"kind": "widget", "spec": spec},
        "inputs": [],
        "presentation": "standard",
    })
    x, y, w, h = tiles[component["id"]]
    placements.append({"surface_id": component["id"], "bounds": {"x": x, "y": y, "width": w, "height": h}, "layer": index})

surfaces.append({
    "id": "mu-tui",
    "title": "Mu TUI · shared Soil dashboard (FIXTURE PTY)",
    "content": {"kind": "terminal", "resource_id": "theseus-repl"},
    "inputs": [],
    "presentation": "standard",
})
placements.append({"surface_id": "mu-tui", "bounds": {"x": 0.385, "y": 0.02, "width": 0.374, "height": 0.60}, "layer": 10})

surfaces.append({
    "id": "mu-rich-media",
    "title": "Mu rich media · Journals Kitty fixture (FIXTURE GPU)",
    "content": {"kind": "live_image", "source_id": "mu-soil-rich", "fit": "cover"},
    "inputs": [],
    "presentation": "standard",
})
placements.append({"surface_id": "mu-rich-media", "bounds": {"x": 0.766, "y": 0.02, "width": 0.228, "height": 0.555}, "layer": 11})

def node(id, content, x, y, sx=1.0, sy=1.0):
    factor = 1.0 if content.get("kind") == "text" else 8.0
    return {
        "id": id,
        "transform": {"translation": [-4 + 8 * x, 4 - 8 * y, 0.0], "rotation": [0, 0, 0, 1], "scale": [factor * sx, factor * sy, 1.0]},
        "content": content,
    }
surfaces.append({
    "id": "mu-coverage",
    "title": "Mu TUI coverage (FIXTURE)",
    "content": {"kind": "scene", "scene": {"nodes": [
        node("ground", {"kind": "rect", "ink": "background", "rgb": [10, 16, 26], "opacity": 1.0, "radius": 0.0}, 0, 0, 1, 1),
        node("accent", {"kind": "rect", "rgb": [61, 220, 151], "opacity": 1.0, "radius": 0.0}, 0, 0, 0.02, 1),
        node("kicker", {"kind": "text", "text": "MU TUI // SOIL", "ink": "primary"}, 0.06, 0.08, 1.6, 1.6),
        node("line1", {"kind": "text", "text": "Same 7 widget IDs · graphical + TUI", "ink": "text"}, 0.07, 0.22, 0.9, 0.9),
        node("line2", {"kind": "text", "text": "Braille charts · tree · form · logs · table", "ink": "muted"}, 0.07, 0.34, 0.8, 0.8),
        node("line3", {"kind": "text", "text": "Kitty stream via Journals kitten icat", "ink": "muted"}, 0.07, 0.46, 0.8, 0.8),
        node("line4", {"kind": "text", "text": "ANSI-only fallback · dirty cells · bounded caches", "ink": "muted"}, 0.07, 0.58, 0.8, 0.8),
        node("line5", {"kind": "text", "text": "FIXTURE · no live activation", "ink": "warning"}, 0.07, 0.74, 0.9, 0.9),
    ]}},
    "inputs": [],
    "presentation": "standard",
})
placements.append({"surface_id": "mu-coverage", "bounds": {"x": 0.766, "y": 0.595, "width": 0.228, "height": 0.36}, "layer": 12})

projects["mission-control"] = {
    "schema_version": 1,
    "id": "mu-bbs-profile-fixture-v1",
    "project_id": "mission-control",
    "revision": 1,
    "theme": {"source": "project"},
    "background": {"kind": "solid", "color": [8, 13, 20, 255]},
    "chrome": {"title": "always", "canvas_padding": 14, "surface_gap": 12},
    "surfaces": surfaces,
    "layout": {"kind": "canvas", "placements": placements},
    "pages": [],
    "active_page": 0,
    "bindings": [],
    "focused_surface_id": "mu-tui",
}
out = {"schema_version": 3, "definitions": {}, "projects": projects}
(repo / "crates/canvas/tests/fixtures/mu-bbs-workspaces.json").write_text(json.dumps(out, indent=2) + "\n")
print("wrote mu-bbs-workspaces.json", len(surfaces), "surfaces")
