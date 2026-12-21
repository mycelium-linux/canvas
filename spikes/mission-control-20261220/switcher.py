#!/usr/bin/env python3
"""Fullscreen desktop switcher (Avery Dec 21 02:28-02:30 PT).

"switch desktops" -> open: Switcher page, every desktop as a big
card, slide-up animation. "open FPL" (open_desktop.py) jumps
straight there. close: back to Mission control strip (max six,
notification badges left). No private/shared scope labels — Avery
killed them as confusing clutter; old scope words alias to open.
Usage: switcher.py open|close [--publish]"""
import json, os, sys
HERE = os.path.dirname(os.path.abspath(__file__))
cmd = sys.argv[1] if len(sys.argv) > 1 else "open"
if cmd in ("private", "shared", "incognito", "switcher"):
    cmd = "open"  # scope labels removed Dec 21 02:30 PT
assert cmd in ("open", "close"), cmd
mode = "fullscreen" if cmd == "open" else "strip"
_state = {}
try:
    _state = json.load(open(os.path.join(HERE, "switcher-state.json")))
except Exception:
    pass
if cmd == "open":
    try:
        _state["previous_desktop"] = json.load(open(os.path.join(
            HERE, "current-desktop.json"))).get("desktop", "mission")
    except Exception:
        _state["previous_desktop"] = "mission"
_state["mode"] = mode
json.dump(_state, open(os.path.join(HERE, "switcher-state.json"), "w"), indent=1)
print("switcher", cmd, mode)
if "--publish" in sys.argv:
    sys.path.insert(0, HERE)
    import open_desktop, tile_kick
    # Activate page first so the slide-up plays on the visible page,
    # then publish the fullscreen spec into it.
    open_desktop.activate("Switcher" if cmd == "open" else open_desktop.PAGES.get(_state.get("previous_desktop", "mission"), "Mission control"))
    tile_kick.rebuild("desktops")
    tile_kick.publish()
