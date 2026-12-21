#!/usr/bin/env python3
"""On-deck next call: wagar.cc agenda (call-like, attendees) else memory entry.
fpl.dev calendar 401 since Nov 5: Duncan Te Ara Hou Mon Dec 21 5:30-6:30pm PT
from Duncan's updated invitation Dec 19 (memory), RSVP unconfirmed."""
import datetime, json, os, subprocess, time
_CACHE=os.path.join(os.path.dirname(os.path.abspath(__file__)),"agenda-cache.json")
def _agenda(days):
    try:
        c=json.load(open(_CACHE))
        if time.time()-c["ts"]<900 and c["days"]>=days: return c["events"]
    except Exception: pass
    try:
        evs=_agenda(days)
        json.dump({"ts":time.time(),"days":days,"events":evs},open(_CACHE,"w"))
        return evs
    except Exception:
        try: return json.load(open(_CACHE))["events"]
        except Exception: return []
def next_call():
    try:
        evs=_agenda(2)
        now=datetime.datetime.now(datetime.timezone.utc)
        for e in evs:
            if not e.get("attendees"): continue
            try: start=datetime.datetime.fromisoformat(e["start"])
            except Exception: continue
            if start>now:
                who=", ".join(a.get("displayName") or a.get("email","") for a in e["attendees"][:3])
                return {"start":e["start"],"who":who,"title":e.get("summary","call"),"source":"wagar.cc"}
    except Exception:
        pass
    fb = {"start":"2026-12-21T17:30:00-08:00","who":"Duncan Ledwith + James Wagar","title":"Te Ara Hou catchup","source":"memory (fpl.dev cal 401)"}
    if datetime.datetime.fromisoformat(fb["start"]) > datetime.datetime.now(datetime.timezone.utc) - datetime.timedelta(hours=2):
        return fb
    return {"start":"2026-12-22T15:00:00-08:00","who":"Brian Leslie","title":"call","source":"draft/memory"}
def queue():
    """On-deck queue: next call + following. Brian Tue Dec 22 3pm PT per
    draft/memory (Avery said 2pm Dec 20 23:59, discrepancy flagged);
    Ben Dec 27 per Avery Dec 20, not in wagar.cc agenda/memory."""
    items = [next_call(),
      {"start":"2026-12-22T15:00:00-08:00","who":"Brian Leslie","title":"call","source":"draft/memory"},
      {"start":"2026-12-23T17:30:00-08:00","who":"Wagar Family","title":"Weekly Family Dinner","source":"Avery-Main calendar verified Dec 21"},
      {"start":"2026-12-25T19:00:00-08:00","who":"Hugo","title":"arrives Christmas night","time_tbc":True,"source":"Avery Dec 21"},
      {"start":"2026-12-27T12:00:00-08:00","who":"Ben","title":"meeting","source":"Avery Dec 20"}]
    # Drop past events (2h grace for in-progress) so A1/B2 never
    # count down to a meeting that already started/ended.
    now = datetime.datetime.now(datetime.timezone.utc)
    out = []
    for it in items:
        try:
            st = datetime.datetime.fromisoformat(it["start"])
        except Exception:
            continue
        if it.get("time_tbc") or st > now - datetime.timedelta(hours=2):
            out.append(it)
    return out or items[-1:]
if __name__=="__main__":
    print(json.dumps(next_call()))

def family_events(days=7):
    """Wagar Family Commitments from wagar.cc agenda (producer, cached
    by caller cycle). Excludes holiday all-day markers."""
    try:
        evs=_agenda(days)
        now=datetime.datetime.now(datetime.timezone.utc)
        res=[]
        for e in evs:
            if e.get("calendar")!="Wagar Family Commitments" and "Family Dinner" not in e.get("summary",""): continue
            if "Christmas" in e.get("summary","") and "T" not in e.get("start",""): continue
            try: start=datetime.datetime.fromisoformat(e["start"])
            except Exception: continue
            if start>now:
                res.append({"start":e["start"],"who":"","title":e.get("summary",""),"source":"Wagar Family Commitments"})
        return res
    except Exception:
        return []

def rel_label(start_iso):
    try:
        start=datetime.datetime.fromisoformat(start_iso)
        now=datetime.datetime.now(start.tzinfo)
        sec=(start-now).total_seconds()
        if sec<0: return "now"
        if sec<3600: return "%dm"%max(0,int(sec//60))
        if sec<24*3600: return "%dh"%round(sec/3600)
        return "%dd"%round(sec/86400)
    except Exception:
        return ""
