#!/usr/bin/env python3
"""Feed spec: signal + live agents/directors + GitHub -> feed_pipeline."""
import datetime, json, os, re, sys
import identity, feed_pipeline

def _debug_inject(spec):
    try:
        import json as _j, os as _o
        _d=_j.load(open(_o.path.join(_o.path.dirname(_o.path.abspath(__file__)),"debug-mode.json")))
        _on=_d.get("debug",True); _ann=_d.get("annotate",True)
        _tok=""
        try:
            _m=_j.load(open(_o.path.join(_o.path.dirname(_o.path.abspath(__file__)),"debug-metrics.json")))
            if _m.get("tokens_per_sec") is not None: _tok=" tok:"+str(_m["tokens_per_sec"])
        except Exception: pass
        import re as _re
        _base=_re.sub(r"\s*(debug:(on|off)|annotate:(on|off)|tok:[0-9.]+)","",str(spec.get("data",{}).get("detail","")))
        if "data:" not in _base: _base=(_base+" data:mixed").strip()
        spec.setdefault("data",{})["detail"]=(_base+" debug:"+("on" if _on else "off")+" annotate:"+("on" if _ann else "off")+_tok).strip()
    except Exception: pass
    return spec
def load(p):
    d=json.load(open(p)); return json.loads(d["content"][0]["text"]) if "content" in d else d
def ts_of(raw, now):
    if isinstance(raw,(int,float)):
        v=raw/1000 if raw>10**12 else raw
        return datetime.datetime.fromtimestamp(v,datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    return raw or now.strftime("%Y-%m-%dT%H:%M:%SZ")

def shorten(t):
    """Avery Dec 21: first names, @-bold replies, he knows the rest.
    Automatic transform of Marbles titles, no hand-seeded display strings."""
    title=t.get("title",""); person=(t.get("person") or "").strip()
    m=re.match(r"(?i)respond to ([A-Z][a-z]+)",title)
    if m: return "\u21a9 "+m.group(1)
    if person:
        first="Dad" if "Dad" in title else person.split()[0].title()
        rest=title
        for w in person.split()+["Follow up with Sten for","Help","get","set up","—","-","owed, follow up","Car","with Dad (James Wagar)","Dad","Arm Axis"]:
            rest=rest.replace(w," ")
        rest=re.sub(r"[^A-Za-z ]"," ",rest)
        words=[w for w in rest.split() if w.lower() not in ("the","a","for","with","up","owed","follow","ssh","mycelium")]
        # keep the noun he recognises: last 1-2 words, part/websites/Titan/oil change
        tail=" ".join(words[-2:]) if len(words)>1 and words[-2].lower()=="oil" else (words[-1] if words else "")
        return (first+" "+(tail if tail[:1].isupper() and len(tail)>3 else tail.lower())).strip()
    return title

def humanize(action):
    """Avery Dec 21: human-friendly verbs, not dense shorthand."""
    a=action.strip()
    subs=[(r"^feed worker live · Unibus dispatch producer wired$","started the feed worker and wired up dispatch"),
          (r"^feed renderer deployed · dense rows, no animation replay$","deployed the feed renderer with dense rows"),
          (r"^Leave-and-return task (\S+) created, director assign outcome unknown \(timeout\)$",
           r"created to-do \1 for leave-and-return; director assignment unconfirmed"),
          (r"^(\S+) created$","created \\1"),(r"^(\S+) deployed$","deployed \\1")]
    for pat,rep in subs:
        if re.match(pat,a): return re.sub(pat,rep,a)
    return a
def build(agents, directors, now=None):
    now=now or datetime.datetime.now(datetime.timezone.utc)
    reg=identity.load(); items=[]
    if os.path.exists("signal-events.json"):
        for e in json.load(open("signal-events.json")):
            actor,_,action=e["message"].partition("|")
            kind=e.get("kind") or ("live" if "LIVE" in action else "commit" if "commit" in action else "done" if "✓" in action else "dispatch")
            act=action.strip().lstrip("●➤✓◆◈ ").strip()
            # Provenance (Avery Dec 21 00:42): ◈ = captured onto to-do
            # list at signal time, NOT decided then. ◆ = live decision.
            if "◈" in action: act="captured on to-do list: "+act
            items.append({"timestamp":e["timestamp"],"actor":actor.strip(),
              "action":act,"kind":kind,
              "level":e.get("level","neutral"),"source":"signal","project":None})
    if os.path.exists("github-events.json"):
        for e in json.load(open("github-events.json")):
            items.append({"timestamp":e["timestamp"],"actor":e.get("actor",""),
              "action":e.get("action","")+" · "+str(e.get("repo","")).split("/")[-1],"kind":e.get("kind","git"),
              "level":"neutral","source":"github","project":e.get("repo")})
    conv_items=[]
    if os.path.exists("conversation-events.json"):
        conv_items=json.load(open("conversation-events.json"))
    if os.path.exists("conversation-outcomes.json") and conv_items:
        # Outcomes live INSIDE the coalesced conversation card (chapters/
        # agenda), no fabricated relative times of their own. Dedupe
        # against signal captures of the same decision.
        outs=json.load(open("conversation-outcomes.json"))
        seen=set()
        lines=[]
        for o in outs:
            a=o.get("action","")
            key=a.lower().replace("captured on to-do list: ","")[:48]
            if key in seen: continue
            seen.add(key)
            glyph={"decision":"◆","commitment":"✓","task":"✓","meeting":"◐","followup":"➤"}.get(o.get("kind"),"◆")
            lines.append(glyph+" "+a)
        if lines:
            conv_items[0]["action"]=conv_items[0]["action"]+" ||out|| "+" ;; ".join(lines[:5])
        # signal captures already shown as outcomes: drop duplicates
        items=[it for it in items if not (it.get("source")=="signal" and
              it["action"].lower().replace("captured on to-do list: ","")[:48] in seen)]
    items.extend(conv_items)
    if os.path.exists("unibus-events.json"):
        for e in json.load(open("unibus-events.json")):
            if str(e.get("action","")).strip().lower() in ("--help","-h","help",""): continue
            e = dict(e)
            # Dispatched != done, visible (Avery Dec 21 01:19 PT)
            e["action"] = ("✓ done · " if e.get("kind") == "done" else "◌ dispatched · ") + e.get("action", "")
            items.append(e)
    identity.save(reg)  # agents: org chart owns live agents; stale working items killed Dec 20 23:50
    # directors/blockers: projects strip owns them, not feed card (Avery 23:50)
    shown,filtered=feed_pipeline.rerank(items,{"desktop":"top","project":None,"aperture":"widest"})
    spec=feed_pipeline.to_spec(shown,now)
    try:
        import calendar_ondeck
        spec["entries"]=[{"timestamp":nc["start"],"message":"ONDECK|%s|%s|%s"%(nc["start"],nc["who"],nc["title"]),"level":"neutral"} for nc in calendar_ondeck.queue()]+spec["entries"]
    except Exception:
        pass
    if os.path.exists("human-tasks.json"):
        todos=[t for t in json.load(open("human-tasks.json")) if t.get("actor_kind")=="human"]
        todos.sort(key=lambda t:(0 if t["title"].lower().startswith("respond") else 1 if "investor" in t["title"].lower() else 3 if t.get("person") else 2, t.get("due","")))
        # Reply aging (Avery Dec 21 00:40 PT): days waiting on Avery's reply.
        # Grounded: Brian replied Dec 18 (people/brian.md), Mike deck
        # feedback Dec 15 (MEMORY.md). Pressure visual in renderer.
        WAITING={"human-fpl-brian-leslie":"2026-12-18","human-fpl-mike-yeung":"2026-12-15"}
        def todo_msg(t):
            wait=""
            if t.get("id") in WAITING:
                d=(now.date()-datetime.date.fromisoformat(WAITING[t["id"]])).days
                wait="wait:%dd"%d
            detail=" ".join(x for x in [t.get("due",""),t.get("desktop","")] if x)
            return "TODO|%s|%s|%s|%s"%(wait,detail,t.get("badge",""),shorten(t))
        spec["entries"]=[{"timestamp":now.strftime("%Y-%m-%dT%H:%M:%SZ"),
          "message":todo_msg(t),"level":"critical"} for t in todos]+spec["entries"]
    return spec
def split_status(spec):
    """Avery Dec 21 00:09: meetings + to-dos own card, feed pure.
    status-card = LIVE presence + ONDECK meetings + TODO needs-Avery."""
    status=[]; todos=[]; feed=[]
    for e in spec["entries"]:
        m=e.get("message","")
        if m.startswith("TODO|"): todos.append(e)
        elif m.startswith("ONDECK|") or "LIVE" in m: status.append(e)
        else: feed.append(e)
    st=dict(spec); st["id"]="status-card"; st["entries"]=status
    td=dict(spec); td["id"]="todos-card"; td["entries"]=todos
    for e in feed:
        actor,sep,action=e["message"].partition("|")
        if sep:
            glyph=action[:1] if action[:1] in "➤◈⑂◆✓◍✆◐" else "◆"
            e["message"]=actor+"|"+glyph+" "+humanize(action.lstrip("➤◈⑂◆✓◍✆◐ ").strip())
    fd=dict(spec); fd["entries"]=feed
    return fd, st, td
if __name__=="__main__":
    spec=build(load(sys.argv[1]).get("agents",[]),load(sys.argv[2]).get("directors",[]))
    spec,status,todos=split_status(spec); clock=dict(todos,id="clock-card")
    # Mu SSR status tile (Avery Dec 21 00:31): Soil->HTML from
    # dev.fpl.mu-ssr-status served agora:8899/mu-ssr.html, envelope-carried.
    try:
        sys.path.insert(0,os.path.expanduser("~/workspace/documents/boat-plan-2027/mu-ssr-status-tile"))
        import mu_ssr_spec
        status=mu_ssr_spec.spec()
        todos=mu_ssr_spec.needs_spec()
        json.dump(_debug_inject(mu_ssr_spec.desktops_spec()),open("spec-desktops.json","w"),indent=1)  # B2 Mu, not JS
        clock=mu_ssr_spec.clock_spec()
        json.dump(_debug_inject(mu_ssr_spec.calendar30_spec()),open("spec-calendar30.json","w"),indent=1)
        json.dump(_debug_inject(mu_ssr_spec.calendar_spec()),open("spec-calendar.json","w"),indent=1)
    except Exception as e:
        print("mu-ssr producer failed, JS status fallback:",e)
    json.dump(_debug_inject(status),open("spec-status.json","w"),indent=1)
    json.dump(_debug_inject(todos),open("spec-todos.json","w"),indent=1)
    json.dump(_debug_inject(clock),open("spec-clock.json","w"),indent=1)
    print("spec-todos.json",todos.get("kind"),len(todos.get("entries",todos.get("body",""))))
    json.dump(_debug_inject(spec),open("spec-events.json","w"),indent=1)
    print("spec-status.json",status.get("kind"),len(status.get("entries",status.get("body",""))))
    print("spec-events.json",spec["title"],len(spec["entries"]))
    for e in spec["entries"][:6]: print(e["timestamp"],e["message"])
