#!/usr/bin/env python3
"""Presence producer: in-call only while conversation activity is
fresh (<20m since last coalesced conversation timestamp). Call end
clears meeting/glow/elapsed; never a static live-call fixture.
Avery unknown when no fresh signal; JARVIS online while refresh runs."""
import datetime, json, os
HERE = os.path.dirname(os.path.abspath(__file__))
def main():
    now = datetime.datetime.now(datetime.timezone.utc)
    in_call = False; last = None
    try:
        for e in json.load(open(os.path.join(HERE, "conversation-events.json"))):
            if "Muse" not in e.get("action", ""): continue
            last = datetime.datetime.strptime(e["timestamp"], "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=datetime.timezone.utc)
            in_call = (now - last).total_seconds() <= 1200
            break
    except Exception:
        pass
    doc = {
        "avery": {"state": "online" if in_call else "unknown",
                  "source": "live-call" if in_call else "conversation-stale",
                  "meeting": "live-call" if in_call else "",
                  "updated_at": now.strftime("%Y-%m-%dT%H:%M:%SZ")},
        "muse": {"state": "online",
                 "source": "live-call" if in_call else "refresh-loop",
                 "meeting": "live-call" if in_call else "",
                 "updated_at": now.strftime("%Y-%m-%dT%H:%M:%SZ")},
    }
    json.dump(doc, open(os.path.join(HERE, "presence.json"), "w"), indent=1)
    print("presence in_call=%s last=%s" % (in_call, last))
if __name__ == "__main__":
    main()
