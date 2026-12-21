#!/usr/bin/env python3
"""Show-me drilldown (Avery Dec 21 00:59 PT): "show me Brian/Mike/investor"
publishes a detail card into A3 (feed tile) with latest thread + draft;
Avery saying "yes" approves the drafted action through the normal
approval/send path -- this script never sends anything itself.
Usage: show_me.py brian|mike|investor [--publish]
Dry-run (default) writes spec-showme-<name>.json and prints it.
--publish swaps it into spec-events.json and envelope-publishes via
tile_kick publish path; feed loop restores A3 on its next cycle."""
import html, json, os, sys
HERE = os.path.dirname(os.path.abspath(__file__))
WS = os.path.expanduser("~/workspace")

def draft(path, limit=900):
    try:
        t = open(path).read()
    except Exception:
        return "(draft not found: %s)" % path
    # strip send-path instructions after --- in Brian draft
    t = t.split("\n---\n")[0].strip()
    return t[:limit]

CARDS = {
    "brian": {
        "title": "Brian Leslie — thread + draft",
        "latest": "Latest: Brian replied Dec 18 offering Tue Dec 22 slots "
                  "(10am-1pm / 3-4pm, Teams or in person). Draft picks "
                  "Tue 3pm Pacific, Teams easiest.",
        "draft": lambda: draft(os.path.join(
            WS, "proactivity/brian-clean-reply-2026-12-20/draft.md")),
        "yes": "Say yes to approve sending this reply.",
    },
    "mike": {
        "title": "Mike Yeung — thread + draft",
        "latest": "Latest: Mike sent detailed deck feedback Dec 15, copied "
                  "Nicholas (lab visit before January school return) and Evan.",
        "draft": lambda: draft(os.path.join(
            WS, "proactivity/mike-yeung-2026-12-17/reply-thanks.md")),
        "yes": "Say yes to approve sending this reply.",
    },
    "investor": {
        "title": "Investor update — doc",
        "latest": "Decision pending: send Boxing Day (Dec 26) or Mon Dec 28. "
                  "Template: fpl-templates/templates/investor-brief.html, "
                  "sample data fpl-templates/samples/investor-brief.json. "
                  "No finished December update doc found yet.",
        "draft": lambda: "(no draft yet — say which date and Muse drafts it)",
        "yes": "Say Dec 26 or Dec 28 to approve the send date.",
    },
}

def spec(name):
    c = CARDS[name]
    body = (
        "<style>.sm{font:500 13px system-ui;color:#d7e3ee;background:#0a141f;"
        "height:100%%;padding:14px 18px;border-radius:14px}.sm h1{font-size:16px;"
        "margin:0 0 6px}.sm .latest{color:#9fb4c6;margin-bottom:10px}"
        ".sm pre{white-space:pre-wrap;font:12.5px system-ui;background:#0e1c2b;"
        "padding:10px 12px;border-radius:10px;margin:0}.sm .yes{margin-top:10px;"
        "color:#e8c98a;font-weight:700}</style>"
        '<section class="sm"><h1>%s</h1><div class="latest">%s</div>'
        "<pre>%s</pre><div class=\"yes\">%s</div></section>"
        % (html.escape(c["title"]), html.escape(c["latest"]),
           html.escape(c["draft"]()), html.escape(c["yes"])))
    return {"schema_version": 2, "id": "mru-list", "kind": "rich_card",
            "title": " ", "format": "markdown", "body": body,
            "data": {"state": "ready", "provenance": "live",
                     "source": "show_me.py drilldown " + name,
                     "detail": "renderer:mu-ssr debug:off"}}

# Intent inference (Avery Dec 21 01:00): he says what he wants shown in
# his own words; Muse infers the card. Aliases cover names, topics, and
# the action ("reply to...", "let's do that" needs context -> caller).
ALIASES = {
    "brian": ["brian", "leslie", "switchpoint", "camber"],
    "mike": ["mike", "yeung", "nicholas", "deck feedback"],
    "investor": ["investor", "update doc", "boxing day", "monthly update"],
}
def infer(phrase):
    t = " " + str(phrase).lower() + " "
    hits = [k for k, ws in ALIASES.items() if any(w in t for w in ws)]
    return hits[0] if len(hits) == 1 else None

if __name__ == "__main__":
    name = infer(" ".join(a for a in sys.argv[1:] if not a.startswith("--")))
    if not name:
        print("ambiguous/no match; cards:", ", ".join(CARDS)); sys.exit(2)
    print("inferred:", name)
    s = spec(name)
    out = os.path.join(HERE, "spec-showme-%s.json" % name)
    json.dump(s, open(out, "w"), indent=1)
    print(out, len(s["body"]))
    if "--publish" in sys.argv:
        json.dump(s, open(os.path.join(HERE, "spec-events.json"), "w"), indent=1)
        sys.path.insert(0, HERE)
        import tile_kick
        tile_kick.publish()
