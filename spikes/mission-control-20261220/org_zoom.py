#!/usr/bin/env python3
"""Avery-facing org zoom switch: org_zoom.py icons|names|toggle.
Writes org-zoom.json; builder encodes zoom:<mode> in root detail each
refresh cycle (~40s), renderer hides names/shows big icons in icons mode."""
import json, os, sys
HERE=os.path.dirname(os.path.abspath(__file__)); P=os.path.join(HERE,"org-zoom.json")
cur="names"
try: cur=json.load(open(P)).get("mode","names")
except Exception: pass
arg=(sys.argv[1] if len(sys.argv)>1 else "toggle").lower()
mode={"icons":"icons","names":"names","toggle":"icons" if cur=="names" else "names"}.get(arg)
if not mode: sys.exit("usage: org_zoom.py icons|names|toggle")
json.dump({"mode":mode},open(P,"w")); print(mode)
