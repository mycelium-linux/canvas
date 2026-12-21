#!/usr/bin/env python3
"""FPL desktop tiles: verified projects, FPL-filtered feed, To Do,
heavy capacity. Inventory from fpl-inventory.json (Marbles search),
directors cache, human tasks. No private financial details on tile.
"""
import datetime, html, json, os, re, time
import capacity_policy
HERE = os.path.dirname(os.path.abspath(__file__))
CSS = ("<style>.t{height:100%;background:#0a141f;border-radius:14px;padding:11px 14px;"
       "font:600 14px system-ui;color:#e8f1f8;box-sizing:border-box;overflow:hidden;"
       "display:flex;flex-direction:column;gap:8px}"
       ".h{display:flex;justify-content:space-between;align-items:baseline;color:#8b98a5;"
       "font-size:11px;font-weight:850;letter-spacing:.1em}.h b{color:#7cc7ff;font-size:14px}"
       ".grid{display:grid;grid-template-columns:repeat(3,1fr);grid-auto-rows:1fr;gap:7px;flex:1;min-height:0}"
       ".pc{border:1px solid rgba(124,199,255,.28);border-radius:14px;padding:7px 9px;overflow:hidden;"
       "background:linear-gradient(160deg,rgba(20,50,110,.50),rgba(10,26,38,.95));min-width:0;"
       "display:flex;flex-direction:column;justify-content:center;gap:3px}"
       ".pc.warn{border-color:rgba(232,201,138,.55)}.pc.bad{border-color:rgba(255,138,138,.55)}"
       ".ico{font-size:20px;color:#7cc7ff;line-height:1}.pn{font-size:17px;font-weight:900;white-space:nowrap}"
       ".pm{color:#b9c9d6;font-size:11px;line-height:1.2}.ps{color:#e8c98a;font-weight:850;font-size:11px;line-height:1.2}"
       ".lat{display:flex;gap:10px;align-items:center;padding:8px 2px;border-bottom:1px solid rgba(139,152,165,.13)}"
       ".av{width:32px;height:32px;border-radius:50%;background:rgba(124,199,255,.18);color:#7cc7ff;"
       "display:flex;align-items:center;justify-content:center;font-weight:900;flex:0 0 auto}"
       ".lat .x{flex:1;font-size:15px}.lat time{color:#71808f;font-size:12px;white-space:nowrap}"
       ".todo{display:grid;grid-template-columns:1fr 1fr 1fr;gap:10px;flex:1;min-height:0}"
       ".td{border-left:4px solid #e8a33d;border-radius:12px;background:rgba(232,163,61,.08);"
       "padding:9px 11px;display:flex;flex-direction:column;justify-content:center;gap:4px;min-width:0}"
       ".td b{font-size:19px}.td span{color:#e8a33d;font-weight:850;font-size:13px}"
       ".td small{color:#9fb4c4;font-size:12.5px}.say{color:#5f7484;font-size:11.5px;margin-top:auto}"
       + capacity_policy.CAP_CSS + "</style>")

def send_label():
    """Reply send window: weekday 09:00 PT; overdue once past."""
    pt = datetime.datetime.now(datetime.timezone(datetime.timedelta(hours=-8)))
    if pt.weekday() < 5 and pt.hour >= 9:
        return "overdue %s 9am" % pt.strftime("%a")
    d = pt.date()
    while d.weekday() >= 5: d += datetime.timedelta(days=1)
    return "%s 9am" % d.strftime("%a")
def wait_days(since):
    pt = datetime.datetime.now(datetime.timezone(datetime.timedelta(hours=-8)))
    return max(0, (pt.date() - datetime.date.fromisoformat(since)).days)

def esc(x):
    return html.escape(str(x or ""))

def load(name, default):
    try:
        return json.load(open(os.path.join(HERE, name)))
    except Exception:
        return default

def directors():
    try:
        return json.loads(json.load(open(os.path.join(
            HERE, "directors_list.json")))["content"][0]["text"])["directors"]
    except Exception:
        return []

def rel(ts):
    try:
        if isinstance(ts, (int, float)):
            sec = time.time() - (ts / 1000 if ts > 1e12 else ts)
        else:
            sec = (datetime.datetime.now(datetime.timezone.utc) -
                   datetime.datetime.fromisoformat(
                       str(ts).replace("Z", "+00:00"))).total_seconds()
    except Exception:
        return ""
    sec = max(0, int(sec))
    return ("%ds" % sec if sec < 60 else "%dm" % (sec // 60) if sec < 3600
            else "%dh" % (sec // 3600) if sec < 86400 else "%dd" % (sec // 86400))

def tile(wid, title, age, body, source):
    try:
        import hysteresis_layout
        contract = hysteresis_layout.CONTRACTS.get(wid)
    except Exception:
        contract = None
    return {"schema_version": 2, "id": wid, "kind": "rich_card", "title": " ",
            "format": "markdown",
            "body": CSS + '<section class="t"><div class="h"><span><b>%s</b></span>'
                    '<span>%s</span></div>%s</section>' % (esc(title), esc(age), body),
            "data": {"state": "ready", "provenance": "live", "source": source,
                     "detail": "renderer:mu-ssr data:mixed tile:" + wid,}}

def projects_spec():
    inv = load("fpl-inventory.json", {})
    projects = inv.get("projects", {})
    dirs = {d.get("lane"): d for d in directors()}
    kurt = dirs.get("kurts-law", {})
    kurt_backlog = (kurt.get("backlog") or {}).get("count", "—")
    transmog_open = (projects.get("transmog") or {}).get("total_matched", "—")
    agora_total = (projects.get("shared-infra") or {}).get("total_matched", "—")
    cards = [
        ("◈", "Transmog", "%s open · Package A $2,500" % transmog_open,
         "gates held · pilot next", "warn"),
        ("⚖", "Kurt's Law", "director active · backlog %s · cap 3" % kurt_backlog,
         "ranked list before enrichment", ""),
        ("✉", "Felicity BDR", "Theseus mode · Unibus wake/handoff",
         "no-send hold", "warn"),
        ("◎", "Agora One", "shared-infra %s matched · dev region" % agora_total,
         "converge + drift checks", ""),
        ("▦", "Shop Floor", "MRP/ERP · spatial Records",
         "spec next", ""),
        ("▤", "Tax Day", "books close · Thu Apr 15, 2027",
         "records inventory next", "warn"),
        ("↗", "Investor / comms", "Mike · Brian · investor update",
         "%s sends" % send_label(), "warn"),
        ("⬢", "Capacity", "FPL heavy · 6 slots policy",
         "directors pull ready backlog", ""),
        ("⬣", "Mycelium", "shared infra · good capacity",
         "open mycelium", ""),
    ]
    body = '<div class="grid">%s</div>' % "".join(
        '<div class="pc %s"><span class="ico">%s</span><span class="pn">%s</span>'
        '<span class="pm">%s</span><span class="ps">%s</span></div>'
        % (cls, esc(ico), esc(name), esc(meta), esc(status))
        for ico, name, meta, status, cls in cards)
    return tile("projects-card", "FPL PROJECTS", "Marbles inventory", body,
                "fpl-inventory.json + directors cache")

FPL_KEYS = ("transmog", "kurt", "felicity", "bdr", "agora", "shop floor",
            "tax", "investor", "mike", "brian", "comms", "fpl")

def feed_spec():
    rows = []
    for e in load("unibus-events.json", []):
        text = ("%s %s %s" % (e.get("actor"), e.get("action"),
                              e.get("project"))).lower()
        if any(k in text for k in FPL_KEYS) and "mycelium" not in text:
            rows.append((e.get("actor") or "FPL", e.get("action"),
                         rel(e.get("timestamp"))))
    # Grounded FPL state rows fill only when fresh FPL events are sparse;
    # ages are honest labels, never presented as just-happened events.
    dirs = {d.get("lane"): d for d in directors()}
    kurt = dirs.get("kurts-law", {})
    grounded = [
        ("Kurt", "director %s · backlog %s" % (
            (kurt.get("state") or {}).get("phase", "unknown"),
            (kurt.get("backlog") or {}).get("count", "—")), "cache"),
        ("Mike", "reply waiting · send %s" % send_label(), "%dd" % wait_days("2026-12-15")),
        ("Brian", "reply waiting · send %s · meet Tue 3pm" % send_label(), "%dd" % wait_days("2026-12-18")),
        ("Investor", "update date decision · Dec 26 vs 28", "open"),
        ("Transmog", "outreach gates held · Package A pilot", "held"),
    ]
    for r in grounded:
        if len(rows) >= 6:
            break
        if r[1] not in [x[1] for x in rows]:
            rows.append(r)
    body = "".join(
        '<div class="lat"><span class="av">%s</span><span class="x"><b>%s</b> · %s</span>'
        '<time>%s</time></div>' % (esc(actor[:1]), esc(actor), esc(action), esc(age))
        for actor, action, age in rows[:6])
    body += '<div class="say">FPL-filtered · Mycelium events stay on Mycelium</div>'
    return tile("fpl-feed-card", "FPL FEED", "filtered", body,
                "Unibus events FPL filter + directors/human tasks")

def todos_spec():
    cards = [
        ("Mike", "◷ %dd · %s" % (wait_days("2026-12-15"), send_label()), "thanks for patience · Nicholas lab visit"),
        ("Brian", "◷ %dd · %s" % (wait_days("2026-12-18"), send_label()), "meet Tue 3pm · reply send first"),
        ("Investor update", "Dec 26 vs 28", "date decision · draft next"),
    ]
    body = '<div class="todo">%s</div>' % "".join(
        '<div class="td"><b>%s</b><span>%s</span><small>%s</small></div>'
        % (esc(a), esc(b), esc(c)) for a, b, c in cards)
    return tile("fpl-todos-card", "TO DO · FPL", "3 open", body,
                "human FPL Marbles tasks")

def capacity_spec():
    return tile("fpl-capacity-card", "CAPACITY · heavy FPL", "policy",
                capacity_policy.capacity_body("fpl"),
                "capacity policy + directors cache/receipt")

def specs():
    return {"spec-projects.json": projects_spec(),
            "spec-fpl-feed.json": feed_spec(),
            "spec-fpl-todos.json": todos_spec(),
            "spec-fpl-capacity.json": capacity_spec(),
            "spec-switcher-handle.json": capacity_policy.switcher_handle_spec()}

if __name__ == "__main__":
    for fn, spec in specs().items():
        json.dump(spec, open(os.path.join(HERE, fn), "w"), indent=1)
        print(fn, spec["id"], len(spec["body"]))
