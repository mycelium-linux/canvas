#!/usr/bin/env python3
"""Canvas edit/annotation mode toggle (Avery Dec 21 01:00 PT):
annotate_mode.py on|off|toggle|status. Index badges (A1/A3/B1/B2 corner,
A2 in NEEDS AVERY title line) are annotation for verbal reference while
editing; off = clean canvas. State in debug-mode.json {annotate: bool},
injected as detail token annotate:on|off by producers each refresh cycle;
fast path patches local spec details + envelope publish in seconds.
F2 on TV toggles in-tile instantly (per-tile override)."""
import json, os, re, sys
HERE = os.path.dirname(os.path.abspath(__file__))
p = os.path.join(HERE, "debug-mode.json")
d = {}
try:
    d = json.load(open(p))
except Exception:
    pass
cur = d.get("annotate", True)
a = sys.argv[1] if len(sys.argv) > 1 else "status"
new = {"on": True, "off": False, "toggle": not cur}.get(a, cur)
d["annotate"] = new
json.dump(d, open(p, "w"))
print("annotate", new)
if a in ("on", "off", "toggle"):
    # patch cached specs so fast publish carries the token; A2 in-title
    # index strip/restore needs needs rebuild (tile_kick A2).
    for f in ["spec-status.json", "spec-todos.json", "spec-events.json",
              "spec-orgchart-v2.json", "spec-desktops.json"]:
        fp = os.path.join(HERE, f)
        try:
            spec = json.load(open(fp))
            det = re.sub(r"\s*annotate:(on|off)", "",
                         str(spec.get("data", {}).get("detail", "")))
            spec.setdefault("data", {})["detail"] = (
                det + " annotate:" + ("on" if new else "off")).strip()
            json.dump(spec, open(fp, "w"), indent=1)
        except Exception as e:
            print("patch", f, "failed:", e)
    sys.path.insert(0, HERE)
    import tile_kick
    tile_kick.rebuild("needs")  # strip/restore in-title A2 per mode
    tile_kick.publish()
