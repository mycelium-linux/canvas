#!/usr/bin/env python3
"""Canonical identity normalization for Canvas Feed + org chart.

One clear identity everywhere: Avery is Avery whether the source says
ajmwagar, avery@fpl.dev, avery@wagar.cc, Avery Wagar, or a session id
owned by him. Resolution order for icons (Avery, Dec 20):
contact-picture override (VFS/contacts) > FPL Auth profile > deterministic.
Registry: identity-registry.json (stable id -> name/team/icon/aliases).
Agent display names: character first names, renameable pointers; new
agents auto-unlock the next name in the pool and persist in registry.
"""
import hashlib, json, os, re

HERE = os.path.dirname(os.path.abspath(__file__))
REG_PATH = os.path.join(HERE, "identity-registry.json")

NAME_POOL = ["Timothy","Stella","Felix","Juniper","Marlowe","Odette","Caspar",
 "Beatrix","Hugo","Ines","Rocco","Sable","Ambrose","Cleo","Dashiell","Elowen",
 "Fergus","Greta","Hollis","Isadora","Jasper","Kit","Lorraine","Milo","Nadia",
 "Obie","Paloma","Quentin","Rosalind","Silas","Tallulah","Ulysses","Vera",
 "Wendell","Ximena","Yorick","Zelda","Algernon","Blythe","Caspian","Delia"]

def load():
    return json.load(open(REG_PATH))

def save(reg):
    tmp = REG_PATH + ".tmp"
    json.dump(reg, open(tmp, "w"), indent=1)
    os.replace(tmp, REG_PATH)

def _norm(s):
    return re.sub(r"[^a-z0-9@.]", "", str(s or "").lower())

def resolve(raw, reg=None):
    """raw alias/title/email/handle -> canonical identity dict or None."""
    reg = reg or load()
    key = _norm(raw)
    if not key:
        return None
    for pid, p in reg.get("people", {}).items():
        aliases = [_norm(a) for a in p.get("aliases", [])] + [_norm(pid), _norm(p.get("name"))]
        if key in aliases:
            return {"id": pid, "name": p["name"], "kind": p.get("kind", "person"),
                    "role": p.get("role", ""), "icon": p.get("icon", ""),
                    "photo": p.get("photo", ""), "team": p.get("team", "")}
    # prefix match for agent titles like ajmwagar · 01a2975c
    for aid, a in reg.get("agents", {}).items():
        if _norm(aid) and (key.startswith(_norm(aid)) or _norm(aid).startswith(key)):
            return {"id": aid, "name": a["name"], "kind": "agent",
                    "role": "", "icon": a.get("icon", ""), "photo": "",
                    "team": a.get("team", "")}
    return None

def agent_name(title, team="", reg=None, persist=True):
    """Character name for an agent title; unlocks+persist a new hire."""
    reg = reg or load()
    hit = resolve(title, reg)
    if hit and hit["kind"] == "agent":
        return hit["name"], hit["team"] or team
    used = {a["name"] for a in reg.get("agents", {}).values()}
    # deterministic pick from pool so same title -> same name pre-persist
    h = int(hashlib.sha256(str(title).encode()).hexdigest()[:8], 16)
    for i in range(len(NAME_POOL)):
        cand = NAME_POOL[(h + i) % len(NAME_POOL)]
        if cand not in used:
            break
    else:
        cand = NAME_POOL[h % len(NAME_POOL)] + "-" + str(len(used))
    reg.setdefault("agents", {})[str(title)] = {"name": cand, "team": team}
    if persist:
        save(reg)
    return cand, team

def department(lane, reg=None):
    reg = reg or load()
    return reg.get("departments", {}).get(lane, lane)

def mono(name):
    parts = [p for p in re.split(r"[^A-Za-z0-9]+", str(name or "")) if p]
    if not parts:
        return "?"
    if len(parts) == 1:
        return parts[0][:3].upper()
    return "".join(p[0] for p in parts[:3]).upper()
