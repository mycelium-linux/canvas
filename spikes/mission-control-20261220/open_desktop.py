#!/usr/bin/env python3
"""Open by voice (Avery Dec 21 02:06/02:14/02:18 PT): mission ->
FPL -> project. "open FPL" switches to the FPL desktop page (A3
feed + B3 lanes precursor); "open mission" switches back; "open
transmog|kurt" drills that project into A3 on the FPL page; other
desktops publish a drill card into A3. Feed loop restores A3 next
cycle. Never sends anything.
Usage: open_desktop.py fpl|mission|transmog|kurt|mycelium|ohm|puget|player [--publish]"""
import html, json, os, sys
HERE = os.path.dirname(os.path.abspath(__file__))
DESKTOPS = {
    "fpl": ("FPL", ["kurts-law"], "Transmog · Kurt",
            ["Mike reply — waiting 6d, send Mon 9am",
             "Brian reply — waiting 3d, send Mon 9am, meet Tue 3pm",
             "Investor update — Dec 26 vs 28 decision"]),
    "mycelium": ("Mycelium", None, "Canvas · Loam · MCP", []),
    "ohm": ("Ohm", ["ohm"], "ohmOS", []),
    "puget": ("Puget", ["puget"], "Synesthesia", []),
    "player": ("Player Aerospace", ["player"], "Player Aerospace", []),
    "wagar": ("Wagar Family", [], "Family", []),
    "avery": ("Personal", [], "Avery personal", []),
    "personal": ("Personal", [], "Avery personal", []),
    "transmog": ("Transmog", ["kurts-law"], "FPL · CAD conversion",
                 ["Package A pilot $2,500 · capacity 3",
                  "Outreach gates G1-G6: sends held"]),
    "kurt": ("Kurt's Law", ["kurts-law"], "FPL · leads",
             ["Ranked top list before enrichment spend",
              "Kurt link held · no outreach"]),
}
PAGES = {"fpl": "FPL desktop", "mission": "Mission control", "feed": "Feed",
         "mycelium": "Mycelium desktop", "deadwax": "Deadwax", "music": "Deadwax", "project": "Project", "bucket": "Project", "resource": "Project",
         "ohm": "Ohm desktop", "puget": "Puget desktop", "wagar": "Wagar Family"}
# Desktop-context People (Avery Dec 21 02:53 PT).
CONTEXTS = {"mission": "mission", "fpl": "fpl", "ohm": "ohm",
            "puget": "puget", "wagar": "wagar"}
PRELOAD = {"mission": ["people", "desktops", "needs", "calendar30", "clock"],
           "fpl": ["people", "fpl"], "project": ["people", "fpl", "project"], "bucket": ["people", "fpl", "project"], "resource": ["people", "fpl", "project"], "ohm": ["people", "desktops"],
           "puget": ["people", "desktops"], "wagar": ["people", "desktops"],
           "deadwax": ["clock", "desktops"], "music": ["clock", "desktops"],
           "feed": ["desktops"], "mycelium": ["mycelium"]}
def preload(name):
    # Smooth transitions (Avery Dec 21 03:04 PT): publish/cache the
    # target desktop specs BEFORE activating its page, so no
    # waiting-for-data placeholders; previous frame stays until ready.
    sys.path.insert(0, HERE)
    import tile_kick
    for t in PRELOAD.get(name, []):
        try:
            tile_kick.rebuild(t)
        except Exception as e:
            print("preload", t, "failed", e)
    if PRELOAD.get(name):
        tile_kick.publish()
def set_current(name):
    json.dump({"desktop": name}, open(os.path.join(HERE, "current-desktop.json"), "w"))
    try:
        import capacity_policy
        json.dump(capacity_policy.switcher_handle_spec(),
                  open(os.path.join(HERE, "spec-switcher-handle.json"), "w"), indent=1)
    except Exception:
        pass
def set_context(name):
    if name in CONTEXTS:
        json.dump({"context": CONTEXTS[name]},
                  open(os.path.join(HERE, "people-context.json"), "w"))
        sys.path.insert(0, HERE)
        import tile_kick
        tile_kick.rebuild("people"); tile_kick.publish()
# Mycelium projects (Avery Dec 21 02:39 PT): "open soil|marbles|..."
# drills that project's latest Marbles into the feed surface and
# switches to the Mycelium desktop page.
MYC_PROJECTS = {"soil", "loam", "mu", "marbles", "program", "canvas",
                "theseus", "hysteresis", "umie", "vfs", "docs",
                "documentation", "devx", "ingress"}
PEOPLE = {"dad": "James Wagar", "james-wagar": "James Wagar",
          "john": "John Calloway", "ben": "Ben Jacqmotte",
          "mike": "Mike Yeung", "brian": "Brian Leslie",
          "duncan": "Duncan Ledwith", "nick": "Nick Kust",
          # Dedupe aliases (Avery Dec 21 02:50 PT): one person each.
          "mom": "Mom", "janna": "Mom",
          "hayden": "Hayden Wagar", "brother": "Hayden Wagar",
          "ella": "Ella Wagar", "sister": "Ella Wagar"}
def person_spec(alias):
    full = PEOPLE[alias]; first = full.split()[0]
    rows, convs = [], []
    try:
        for t in json.load(open(os.path.join(HERE, "human-tasks.json"))):
            if full.lower() in (t.get("title") or "").lower() or (alias == "dad" and "dad" in (t.get("title") or "").lower()):
                rows.append(t["title"])
    except Exception:
        pass
    try:
        counts = json.load(open(os.path.join(HERE, "person-open-counts.json")))
        if counts.get(full):
            rows.append("%d open promise(s)" % counts[full])
    except Exception:
        pass
    for f in ("conversation-events.json", "conversation-outcomes.json"):
        try:
            for e in json.load(open(os.path.join(HERE, f))):
                txt = e.get("action") or ""
                if full.lower() in txt.lower():
                    convs.append("%s · %s" % ((e.get("timestamp") or "")[:10], txt))
        except Exception:
            pass
    if not convs:
        convs = ["no recent conversations captured yet"]
    body = ("<style>.od{font:500 13px system-ui;color:#d7e3ee;background:#0a141f;"
            "height:100%%;padding:14px 18px;border-radius:14px}.od h1{font-size:17px;"
            "margin:0 0 4px}.od .apps{color:#8b98a5;margin-bottom:10px}"
            ".od .r{padding:6px 2px;border-bottom:1px solid rgba(139,152,165,.14)}"
            ".od .h{color:#e8c98a;font-weight:700;margin-top:10px}</style>"
            '<section class="od"><h1>%s</h1><div class="apps">contact · recent conversations</div>%s%s</section>'
            % (html.escape(full),
               "".join('<div class="r">%s</div>' % html.escape(r) for r in rows[:4]),
               "".join('<div class="r h">%s</div>' % html.escape(c) for c in convs[:5])))
    return {"schema_version": 2, "id": "mru-list", "kind": "rich_card",
            "title": " ", "format": "markdown", "body": body,
            "data": {"state": "ready", "provenance": "live",
                     "source": "open_desktop.py person " + alias,
                     "detail": "renderer:mu-ssr debug:off"}}
PROJECTS = ("transmog", "kurt")
def activate(page):
    import subprocess
    env = dict(os.environ)
    if ":3128" in env.get("https_proxy", ""):
        env["https_proxy"] = env["https_proxy"].replace(":3128", ":3130")
    tar = subprocess.Popen(["tar", "czf", "-", "tv_mission_fpl_layout.py"],
                           cwd=HERE, stdout=subprocess.PIPE)
    ssh = subprocess.run(
        ["ssh", "-o", "ConnectTimeout=10",
         "-o", "UserKnownHostsFile=/home/hatch/.ssh/known_hosts",
         "-o", "StrictHostKeyChecking=accept-new",
         "-F", "/home/hatch/.ssh/config", "-i", "/home/hatch/.ssh/id_ed25519",
         "-o", "ProxyCommand=/home/hatch/workspace/tools/ssh-proxy-connect.sh %h %p",
         "ajmwagar@agora-one.tail5ba253.ts.net",
         "tar xzf - -C ~ && python3 ~/tv_mission_fpl_layout.py --activate '%s'" % page],
        stdin=tar.stdout, capture_output=True, text=True, env=env)
    tar.wait()
    print(ssh.stdout.strip() or ssh.stderr.strip()[:300])
def spec(name):
    label, lanes, apps, human = DESKTOPS[name]
    try:
        dirs = json.loads(json.load(open(os.path.join(
            HERE, "directors_list.json")))["content"][0]["text"])["directors"]
    except Exception:
        dirs = []
    if lanes is None:
        mine = [d for d in dirs if d.get("lane") != "kurts-law"]
    else:
        mine = [d for d in dirs if any(k in (d.get("lane") or "") for k in lanes)]
    rows = []
    for d in mine:
        phase = (d.get("state") or {}).get("phase") or "unknown"
        work = (d.get("current") or {}).get("task") or \
            (d.get("backlog") or {}).get("next_task") or ""
        rows.append("%s · %s · backlog %s%s" % (
            d.get("lane"), phase, (d.get("backlog") or {}).get("count", 0),
            (" · " + work) if work and not work.startswith("mcp-") else ""))
    if not rows:
        rows = ["no directors on this desktop yet"]
    body = ("<style>.od{font:500 13px system-ui;color:#d7e3ee;background:#0a141f;"
            "height:100%%;padding:14px 18px;border-radius:14px}.od h1{font-size:17px;"
            "margin:0 0 4px}.od .apps{color:#8b98a5;margin-bottom:10px}"
            ".od .r{padding:6px 2px;border-bottom:1px solid rgba(139,152,165,.14)}"
            ".od .h{color:#e8c98a;font-weight:700;margin-top:10px}</style>"
            '<section class="od"><h1>%s</h1><div class="apps">%s</div>%s%s</section>'
            % (html.escape(label), html.escape(apps),
               "".join('<div class="r">%s</div>' % html.escape(r) for r in rows),
               "".join('<div class="r h">%s</div>' % html.escape(h) for h in human)))
    return {"schema_version": 2, "id": "mru-list", "kind": "rich_card",
            "title": " ", "format": "markdown", "body": body,
            "data": {"state": "ready", "provenance": "live",
                     "source": "open_desktop.py " + name,
                     "detail": "renderer:mu-ssr debug:off"}}
if __name__ == "__main__":
    if "calendar" in sys.argv[1:]:
        view = next((a for a in sys.argv[1:] if a in ("today", "week", "30", "rotate")), "rotate")
        json.dump({"view": None if view == "rotate" else view},
                  open(os.path.join(HERE, "calendar-pin.json"), "w"))
        print("calendar pin", view)
        if "--publish" in sys.argv:
            sys.path.insert(0, HERE)
            import tile_kick
            tile_kick.rebuild("calendar30"); tile_kick.publish()
        sys.exit(0)
    if "switcher" in sys.argv[1:]:
        import switcher  # noqa: F401  (runs open; --publish passes through)
        sys.exit(0)
    name = next((a for a in sys.argv[1:] if a in DESKTOPS or a in PAGES or a in PEOPLE or a in MYC_PROJECTS), None)
    if not name:
        print("usage: open_desktop.py", "|".join(DESKTOPS)); sys.exit(2)
    if name in PAGES and name not in DESKTOPS:
        print("open", name, "page", PAGES[name])
        if "--publish" in sys.argv:
            import desktop_transition
            desktop_transition.transition(name)
        sys.exit(0)
    if name in MYC_PROJECTS:
        sys.path.insert(0, HERE)
        import mycelium_desktop
        s = mycelium_desktop.drill(name)
    else:
        s = person_spec(name) if name in PEOPLE else spec(name)
    json.dump(s, open(os.path.join(HERE, "spec-open-%s.json" % name), "w"), indent=1)
    print("open", name, len(s["body"]))
    if "--publish" in sys.argv:
        if name == "mycelium":
            sys.path.insert(0, HERE)
            import tile_kick
            tile_kick.rebuild("mycelium")
            tile_kick.publish()
            activate(PAGES["mycelium"])
        elif name in PAGES:
            preload(name)
            set_context(name)
            activate(PAGES[name])
        else:
            json.dump(s, open(os.path.join(HERE, "spec-events.json"), "w"), indent=1)
            sys.path.insert(0, HERE)
            import tile_kick
            tile_kick.publish()
            if name in PROJECTS:
                activate(PAGES["fpl"])
            if name in MYC_PROJECTS:
                activate(PAGES["mycelium"])
            if name in PEOPLE:
                activate("Person")
