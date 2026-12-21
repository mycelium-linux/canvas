#!/usr/bin/env python3
"""Live decision fire-stream producer (Avery Dec 21 00:41 PT): decisions
from the live call land in signal-events.json immediately; refresh loop
publishes ~36s later, so feed shows seconds/minutes-old decisions, not
30m-stale. Usage: signal_append.py "decided X" [actor]"""
import datetime, json, os, sys
HERE = os.path.dirname(os.path.abspath(__file__))
PATH = os.path.join(HERE, "signal-events.json")
def main():
    action = sys.argv[1]; actor = sys.argv[2] if len(sys.argv) > 2 else "Avery"
    now = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    rows = json.load(open(PATH)) if os.path.exists(PATH) else []
    rows = [{"timestamp": now, "message": f"{actor}|◆ {action}",
             "level": "neutral", "kind": "decision"}] + \
           [r for r in rows if action not in r.get("message", "")][:20]
    json.dump(rows, open(PATH, "w"), indent=1)
    print(now, actor, action)
if __name__ == "__main__":
    main()
