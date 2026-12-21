#!/usr/bin/env python3
"""Next up producer (Avery Dec 21 01:15 PT): hysteresis-side parse+rank.
Important+urgent only, cap 7, show 3. Mu/Soil display only, no manual rows.
Input: human-tasks.json (live Marbles human tasks, refreshed by
marbles_human.py every 5th refresh cycle). Ranking is automatic:
urgency = due proximity + reply-waiting + this-week; importance =
avery_decides gate + FPL/shared desktop + person promise. Lab/personal
demoted (Avery Dec 21). Replies get next weekday 09:00 send window."""
import datetime, json, os, re
HERE = os.path.dirname(os.path.abspath(__file__))
# Grounded reply-waiting starts (mail): Brian replied Dec 18, Mike
# feedback Dec 15, 2026. Marbles metadata waiting_since overrides.
WAITING_SINCE = {"Brian": "2026-12-18", "Mike": "2026-12-15"}
MEETING_TIME = {"Brian": "3pm"}  # Tue Dec 22 meeting; reply sends Mon 9am

def _waiting_days(t, today):
    if t.get("waiting_days"): return t["waiting_days"]
    since = t.get("waiting_since")
    if not since:
        m = re.search(r"(Brian|Mike)", t.get("title", ""))
        since = WAITING_SINCE.get(m.group(1)) if m else None
    if since:
        try:
            return max(0, (today - datetime.date.fromisoformat(since)).days)
        except Exception:
            return None
    return None

def _due_days(due, today):
    m = re.match(r"(\d{4})-(\d{2})-(\d{2})", due or "")
    if m:
        return (datetime.date(*map(int, m.groups())) - today).days
    if due == "this-week": return 4
    if due == "winter": return 60
    return None

def rank(tasks=None, today=None):
    today = today or datetime.date.today()
    if tasks is None:
        # Coalesce Marbles human + Kaneo human-plane (Avery Dec 21 01:16).
        tasks = json.load(open(os.path.join(HERE, "human-tasks.json")))
        try:
            kt = json.load(open(os.path.join(HERE, "kaneo-tasks.json")))
            seen = set()
            for t in tasks:
                m = re.search(r"(Brian|Mike|Nick|James|John)", t["title"])
                if m: seen.add(m.group(1))
            for t in kt:
                m = re.search(r"(Brian|Mike|Nick|James|John)", t["title"])
                if m and m.group(1) in seen: continue  # same human ask, one row
                tasks.append(t)
        except Exception:
            pass
    scored = []
    for t in tasks:
        if "epic" in t.get("id", ""): continue
        title, desktop = t.get("title", ""), t.get("desktop", "")
        reply = title.lower().startswith("respond to")
        dd = _due_days(t.get("due", ""), today)
        urgent = 0.0
        if dd is not None: urgent += max(0.0, 30 - dd * 3)
        if reply: urgent += 18
        wd = _waiting_days(t, today)
        if wd: urgent += min(36, wd * 5)  # longer-waiting reply outranks nearer meeting
        if t.get("source") == "kaneo":
            if t.get("status") == "in-review": urgent += 6  # Avery review gate
            elif t.get("status") == "in-progress": urgent += 4
            if re.match(r"(?i)(book|call|follow up|send|respond|demo)", title): urgent += 10
        important = 0.0
        if t.get("approval_gate") == "avery_decides": important += 10
        if desktop == "fpl": important += 14
        if t.get("person"): important += 6
        if t.get("priority") == "high": important += 6
        if t.get("priority") == "medium": important += 6
        if desktop in ("lab", "personal"): important -= 12
        if urgent <= 0 or important <= 0: continue  # important+urgent only
        scored.append((urgent + important, urgent, important, t))
    scored.sort(key=lambda x: -x[0])
    return scored[:7]  # cap 7

def _who(t):
    m = re.match(r"(?i)respond to ([A-Z][a-z]+)", t["title"])
    if m: return "↩ " + m.group(1)
    if t.get("person"): return t["person"].split()[0]
    return re.sub(r"^(Send|Respond to) ", "", t["title"]).capitalize()

def _meta(t, today):
    parts = []
    dd = _due_days(t.get("due", ""), today)
    m = re.match(r"(\d{4})-(\d{2})-(\d{2})(?:-or-(\d{2}))?", t.get("due", "") or "")
    if m:
        d = datetime.date(int(m.group(1)), int(m.group(2)), int(m.group(3)))
        if m.group(4): label = d.strftime("%b %-d") + "/" + m.group(4)
        else: label = d.strftime("%a") if dd is not None and dd <= 7 else d.strftime("%b %-d")
        _mt = next((v for k, v in MEETING_TIME.items() if k in t["title"]), "")
        parts.append(label + (" " + _mt if _mt else ""))
    elif t.get("due") == "this-week":
        pass  # send window carries it; no vague due label
    wd = _waiting_days(t, today)
    if wd: parts.insert(0, '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" style="width:15px;height:15px;min-height:0;display:inline-block;vertical-align:-2px"><circle cx="12" cy="12" r="9"/><path d="M12 7v5l3.5 2"/></svg>' + " %dd" % wd)
    if t["title"].lower().startswith("respond to"):
        pt = datetime.datetime.now(datetime.timezone(datetime.timedelta(hours=-8)))
        # Send window is today 09:00 PT on weekdays; once past, it is
        # overdue (never silently rolls to tomorrow — Dec 21 14:27 PT
        # stale-label fix). Weekend replies send Monday 09:00.
        icon = '<svg width="15" height="15" viewBox="0 0 24 24" fill="currentColor" style="width:15px;height:15px;min-height:0;display:inline-block;vertical-align:-2px"><path d="M3 11.5 21 3l-6.5 18-2.7-7.3L3 11.5z"/></svg>'
        if today.weekday() < 5 and pt.hour >= 9:
            parts.append(icon + " overdue %s 9am" % today.strftime("%a"))
        else:
            d = today
            while d.weekday() >= 5: d += datetime.timedelta(days=1)
            parts.append(icon + " %s 9am" % d.strftime("%a"))
    return " · ".join(parts)

def fill(body, today=None):
    """Fill NEXT*_WHO/META/QUEUE placeholders in Mu SSR body."""
    today = today or datetime.date.today()
    top = rank(today=today)
    for i in range(3):
        if i < len(top):
            t = top[i][3]
            body = body.replace("NEXT%d_WHO" % (i+1), _who(t))
            body = body.replace("NEXT%d_META" % (i+1), _meta(t, today))
            wd = _waiting_days(t, today) or 0
            body = body.replace("NEXT%d_CLS" % (i+1),
                                "mu-hot" if wd >= 6 else "mu-warm" if wd >= 3 else "")
        else:
            body = body.replace("NEXT%d_WHO" % (i+1), "")
            body = body.replace("NEXT%d_META" % (i+1), "")
            body = body.replace("NEXT%d_CLS" % (i+1), "")
    q = max(0, len(top) - 3)
    body = body.replace("NEXT_QUEUE", "")  # queue count is metadata, not shown
    return body, [(round(s), t["title"]) for s, u, im, t in top]

if __name__ == "__main__":
    body, top = fill("NEXT1_WHO NEXT1_META | NEXT2_WHO NEXT2_META | NEXT3_WHO NEXT3_META | NEXT_QUEUE")
    print(body); print(top)
