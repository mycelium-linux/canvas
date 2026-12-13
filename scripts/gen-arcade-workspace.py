#!/usr/bin/env python3
"""Generate the existing Canvas FireTV 'arcade' workspace from the
backend-independent game catalog. Reuses the shared task_deck surface; no new
shell is introduced. The TV document contains no host path or backend name."""
import json, pathlib, sys

root = pathlib.Path(__file__).resolve().parent.parent
games_path = root / "config/deploy/firetv/arcade-games.json"
out_path = root / "config/deploy/firetv/arcade.json"

catalog = json.loads(games_path.read_text())
items = []
for game in catalog["games"]:
    hint = game.get("controller", "gamepad")
    items.append({
        "id": game["id"],
        # Canonical content domain, not a platform/emulator tab. Platform and
        # runtime remain detail metadata in the catalog.
        "project": "Games",
        "title": game["title"],
        "meta": f"{game['license']} · {hint}",
        "state": "active",
    })

doc = {
    "schema_version": 1,
    "id": "tv-arcade",
    "project_id": "arcade",
    "revision": 3,
    "theme": {"source": "project"},
    "chrome": {"title": "focused", "canvas_padding": 24, "surface_gap": 12},
    "surfaces": [
        {
            "id": "arcade-0",
            "title": "Games",
            "content": {
                "kind": "widget",
                "spec": {
                    "schema_version": 2,
                    "id": "arcade-0",
                    "kind": "signal_view",
                    "title": "Games",
                    "refresh_ms": 2000,
                    "frame": {"view": "task_deck", "panel": {"items": items, "fresh": True}},
                    "data": {
                        "state": "ready",
                        "source": catalog["source"],
                        "observed_at": None,
                        "window": None,
                        "detail": None,
                        "provenance": "host-catalog",
                    },
                },
            },
            "inputs": [],
        }
    ],
}
out_path.write_text(json.dumps(doc, indent=2, ensure_ascii=False) + "\n")
print(f"wrote {out_path.relative_to(root)} with {len(items)} games")
