#!/usr/bin/env python3
"""Feed pipeline: producers -> identity normalize -> rerank hook -> spec.

Avery Dec 20 23:23 PT: just "Feed", part of desktop UI, widest aperture
at top level; future System-1 model reranks/filters by open
desktop/project. Today: deterministic signal scoring behind the same
hook the model will occupy. Every cycle appends training signal to
feed-training.jsonl: each candidate item, shown or filtered, score,
features, and context (desktop/project/aperture) — labels for later
training (shown=weak positive, filtered=weak negative; Avery dwell/
corrections can relabel).

Item: {timestamp, actor(raw), action, kind, level, source, project}
Kinds/glyphs (symbolic, Nerd-Font-inspired unicode; renderer maps):
live ●, dispatch ➤, commit ◆, pr ⑂, notification 🔔->◔, watch 👁->◉,
working ◉, done ✓, blocked ⚠, director ⚙, git ⎇
"""
import datetime, hashlib, json, os
import identity

HERE = os.path.dirname(os.path.abspath(__file__))
TRAIN = os.path.join(HERE, "feed-training.jsonl")
GLYPH = {"live":"●","dispatch":"➤","commit":"◆","pr":"⑂","notification":"◔",
 "watch":"◉","working":"◉","thinking":"◐","done":"✓","blocked":"⚠",
 "director":"⚙","git":"⎇","event":"·","decision":"◆","meeting":"◐",
 "conversation-irl":"◍","conversation-online":"✆","commitment":"✓","task":"✓","followup":"➤"}

# Signal weights: top-level aperture = widest; project aperture boosts
# matching project, dampens unrelated. System-1 model replaces score().
BASE = {"live":100,"decision":95,"meeting":92,"commitment":91,"task":90,"followup":86,"conversation-online":97,"conversation-irl":94,"blocked":90,"pr":80,"dispatch":89,"commit":70,
 "notification":65,"done":87,"director":55,"watch":50,"git":50,
 "working":40,"thinking":35,"event":30}

def score(item, context):
    s = BASE.get(item.get("kind","event"), 30)
    age_h = 0
    try:
        t = datetime.datetime.fromisoformat(item["timestamp"].replace("Z","+00:00"))
        age_h = max(0,(datetime.datetime.now(datetime.timezone.utc)-t).total_seconds()/3600)
    except Exception:
        pass
    s -= min(40, age_h*4)                      # recency decay
    proj = (context or {}).get("project")
    if proj:                                   # narrowed aperture
        s += 25 if item.get("project")==proj else -20
    if item.get("level")=="critical": s += 15
    return round(s,1)

def rerank(items, context=None, limit=14):
    """Hook: deterministic today, System-1 model later. Returns
    (shown, filtered) both scored; captures training signal."""
    context = context or {"desktop":"top","project":None,"aperture":"widest"}
    # Scoping (Avery Dec 20): people activity shows only when FPL-work
    # tagged (project in FPL teams/repos or source in fpl set); personal
    # activity default-hidden. Agents/directors/GitHub-org = FPL by source.
    SHARED={"FPL","Mycelium","Ohm","Legal","Umie","Asset Library","Devices"}  # shared-work scopes; context desktop narrows (fpl->FPL only)
    def in_scope(it):
        if it.get("source") in ("agents","directors","signal","conversation","conversation-outcome"): return True
        if it.get("source") in ("unibus","agent-tap"):
            ctx=(context or {}).get("desktop")
            if not ctx or ctx=="top": return True
            proj=str(it.get("project") or it.get("desktop") or "").lower()
            return proj.startswith(ctx.lower()) or proj in ("shared",)
        if it.get("source")=="github":
            return str(it.get("project","")).split("/")[0] in ("mycelium-linux","FuturePresentLabs","ajmwagar")
        ctx=(context or {}).get("desktop"); proj=it.get("project"); return (proj in SHARED and (not ctx or ctx=="top" or proj.lower().startswith(ctx.lower()))) or it.get("scope") in ("fpl","shared")
    # Contact->desktop affinity (Beeper/DM): messages surface only when
    # affinity(contact, context desktop) passes threshold; top level
    # threshold higher (delicate SNR). Affinity updates from training log.
    import json as _json, os as _os
    _aff={}
    try: _aff=_json.load(open(_os.path.join(_os.path.dirname(__file__),"contact-affinity.json"))).get("contacts",{})
    except Exception: pass
    def msg_ok(it):
        if it.get("source")!="messages": return True
        ctx=(context or {}).get("desktop") or "top"
        score=_aff.get(it.get("actor",""),{}).get(ctx,0)
        return score>=(0.85 if ctx=="top" else 0.5) or it.get("scope") in ("fpl","puget","shared")
    items=[it for it in items if in_scope(it) and msg_ok(it)]
    scored = []
    for it in items:
        it = dict(it)
        if it.get("source")=="github" and str(it.get("actor","")).lower()=="ajmwagar":
            it["actor_name"]="Muse"; it["actor_id"]="muse"; it["actor_kind"]="agent"
            it["attribution"]="github-account-agent-work-not-avery"
        else:
            who = identity.resolve(it.get("actor",""))
            it["actor_name"] = who["name"] if who else it.get("actor","")
            it["actor_id"] = who["id"] if who else ""
            it["actor_kind"] = who["kind"] if who else "person"
        it["score"] = score(it, context) + (8 if it["actor_name"]=="Muse" else 0)
        scored.append(it)
    scored.sort(key=lambda x:(x["score"],x["timestamp"]), reverse=True)
    # dedupe same actor+action, keep best
    seen=set(); dedup=[]
    for it in scored:
        k=(it["actor_name"],it["action"])
        if k in seen: continue
        seen.add(k); dedup.append(it)
    caps={"signal":8,"github":2,"unibus":6,"messages":4,"conversation":3,"conversation-outcome":5}  # feed=decisions; detail drill-down
    shown=[]; counts={}; actor_counts={}
    for it in dedup:
        src=it.get("source","event")
        if len(shown)>=limit: break
        if counts.get(src,0)>=caps.get(src,limit): continue
        # Avery Dec 21 00:39: one actor must not crowd out recent Muse work
        if actor_counts.get(it["actor_name"],0)>=7: continue
        shown.append(it); counts[src]=counts.get(src,0)+1
        actor_counts[it["actor_name"]]=actor_counts.get(it["actor_name"],0)+1
    # no backfill past caps: empty space beats PR noise (Avery 23:50)
    filtered=[it for it in dedup if it not in shown]
    capture(shown, filtered, context)
    # display order: recency within shown (feed reads newest-first)
    shown.sort(key=lambda x:x["timestamp"], reverse=True)
    # pinned subtle status: live/presence first, then blocked
    shown.sort(key=lambda x:0 if x.get("kind")=="live" else 1 if x.get("kind")=="blocked" else 2)
    return shown, filtered

def capture(shown, filtered, context):
    now = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    with open(TRAIN,"a") as f:
        for label, group in (("shown",shown),("filtered",filtered)):
            for it in group:
                f.write(json.dumps({"ts":now,"label":label,"context":context,
                  "kind":it.get("kind"),"actor_id":it.get("actor_id"),
                  "project":it.get("project"),"score":it.get("score"),
                  "item_ts":it.get("timestamp"),
                  "hash":hashlib.sha256((it.get("actor_name","")+it.get("action","")).encode()).hexdigest()[:12]})+"\n")

def to_spec(shown, now=None):
    now = now or datetime.datetime.now(datetime.timezone.utc)
    entries=[]
    for it in shown:
        glyph = GLYPH.get(it.get("kind","event"),"·")
        import re as _re
        action=_re.sub(r"\b[0-9a-f]{7,40}\b","",it["action"]).replace("  "," ").strip(" ·")
        actor=it["actor_name"]+("@"+it["dept"] if it.get("dept") else "")
        entries.append({"timestamp":it["timestamp"],
          "message":f"{actor}|{glyph} {action}",
          "level":it.get("level","neutral")})
    return {"schema_version":2,"id":"mru-list","kind":"event_log","title":" ",
      "entries":entries,
      "data":{"state":"ready","provenance":"live",
        "source":"feed pipeline: signal+agents+directors+github (rerank hook, widest aperture)",
        "detail":f"{len(entries)} shown",
        "observed_at":now.strftime("%Y-%m-%dT%H:%M:%SZ")}}
