#!/usr/bin/env python3
"""Ping an agent in org chart: org_ping.py [from] <to> [label]
Writes ping-events.json; refresh loop embeds it, renderer animates dot.
Feed event is feed worker's side (signal-events)."""
import json, os, sys, time
args = sys.argv[1:]
frm, to = (args[0], args[1]) if len(args) >= 2 else ("muse", args[0] if args else "hermes")
label = " ".join(args[2:]) if len(args) > 2 else f"ping {to}"
here = os.path.dirname(os.path.abspath(__file__))
json.dump({"from": frm, "to": to, "ts": time.time(), "label": label},
          open(os.path.join(here, "ping-events.json"), "w"))
print(f"ping {frm} -> {to}: {label}")
