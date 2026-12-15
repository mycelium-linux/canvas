#!/usr/bin/env python3
"""Live contract smoke for the Canvas mobile Hysteresis bundle adapter."""
from __future__ import annotations

import json
import subprocess
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
BUNDLE = HERE / "hysteresis-mobile-bundle.py"


def run(scope: str, project: str | None = None):
    args = [str(BUNDLE), "--scope", scope]
    if project:
        args += ["--project", project]
    result = subprocess.run(args, capture_output=True, text=True, timeout=60)
    if result.returncode != 0:
        raise AssertionError(result.stderr or result.stdout)
    return json.loads(result.stdout)


class HysteresisMobileBundleTest(unittest.TestCase):
    def test_desktop_live_projection(self):
        view = run("desktop")
        self.assertEqual(view["id"], "hysteresis-desktop-live")
        self.assertEqual(set(view["widgets"]), {"tree", "projects", "activity", "agents"})
        self.assertEqual([page["id"] for page in view["pages"]], ["overview", "activity"])
        self.assertEqual(view["pages"][1]["widgets"], ["activity", "agents"])
        self.assertTrue(any(item["id"] == "verk-social-1" for item in view["selector"]))
        tree = view["widgets"]["tree"]["spec"]
        self.assertEqual(tree["title"], "FPL → Verk → Social-1")
        rows = {row["label"].strip(): row for row in tree["table"]}
        self.assertEqual(rows["Verk"]["x"], 27)
        self.assertEqual(rows["Social-1"]["x"], 6)
        self.assertEqual(view["refresh_ms"], 15000)

    def test_project_exact_child_and_fixture_status(self):
        view = run("project", "verk-social-1")
        self.assertEqual(view["selected_project"], "verk-social-1")
        self.assertEqual([page["id"] for page in view["pages"]], ["overview", "activity"])
        self.assertEqual(view["pages"][0]["widgets"], ["tree", "child"])
        child = view["widgets"]["child"]["spec"]
        self.assertIn("selected child dashboard", child["title"])
        rows = {row["label"]: row for row in child["table"]}
        self.assertEqual(rows["Social-1 → verk-social-1"]["x"], "available")
        self.assertEqual(rows["verk-social-1"]["x"], "fixture-only")
        self.assertEqual(rows["verk"]["x"], 27)
        self.assertIn("no keyword ownership", child["source"])
        self.assertTrue(any(item["id"] == "verk-social-1" and item["live"] is False for item in view["selector"]))

    def test_alias_resolves_to_exact_child(self):
        view = run("project", "Social-1")
        self.assertEqual(view["selected_project"], "verk-social-1")


if __name__ == "__main__":
    unittest.main()
