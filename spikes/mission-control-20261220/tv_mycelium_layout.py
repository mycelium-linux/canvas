#!/usr/bin/env python3
"""Run ON agora. Add/refresh the "Mycelium desktop" page only
(Avery Dec 21 02:39 PT): mycelium-card (Marbles + open projects +
directors) left, feed/latest right, lanes/burn bottom-right.
Preserves active_page and every other page verbatim -- applying
this must never flip Avery off the page he is looking at.
Backup ~/tv-mycelium-backup.json. Never force-stops Canvas."""
import copy, hashlib, json, socket, subprocess, sys, time
ADB = "/home/ajmwagar/tools/android/platform-tools/adb"
S = "192.168.2.97:5555"
BACKUP = "/home/ajmwagar/tv-mycelium-backup.json"


def adb(*a):
    return subprocess.check_output([ADB, "-s", S] + list(a))


ns = {"adb": adb}
exec(open("/tmp/tvctl.py").read().splitlines()[3], ns)
token = ns["token"]
port = int(adb("forward", "tcp:0", "tcp:27841").strip())


def exchange(req):
    with socket.create_connection(("127.0.0.1", port), timeout=25) as s:
        s.sendall(token + b"\n" + json.dumps(req).encode() + b"\n")
        d = b""
        while not d.endswith(b"\n"):
            c = s.recv(262144)
            if not c:
                break
            d += c
    return json.loads(d)


def inspect(rid):
    return exchange({"schema_version": 1, "request_id": rid,
                     "expected_revision": None,
                     "command": {"command": "inspect"}})


def place(sid, x, y, w, h, layer=0):
    return {"bounds": {"x": x, "y": y, "width": w, "height": h},
            "layer": layer, "surface_id": sid}


# Ranked tiles, no mega-widget (Avery 2026-12-21): active epics,
# projects, directors, Marbles, feed/latest, lanes. Finance overflow.
MYCELIUM = [
    place("watching-mycelium-card", 0.003, 0.003, 0.326, 0.360),
    place("watching-myc-directors-card", 0.003, 0.370, 0.326, 0.270),
    place("watching-myc-marbles-card", 0.003, 0.647, 0.326, 0.350),
    place("watching-myc-projects-card", 0.336, 0.003, 0.326, 0.640),
    place("watching-myc-lanes-card", 0.336, 0.650, 0.326, 0.347),
    place("watching-myc-feed-card", 0.669, 0.003, 0.328, 0.640),
    place("watching-mru-list", 0.669, 0.650, 0.328, 0.347),
    place("watching-debug-overlay", 0.0, 0.0, 1.0, 1.0, 1),
]
SURFACES = [("watching-mycelium-card","mycelium-card","Active epics"),
  ("watching-myc-projects-card","myc-projects-card","Projects"),
  ("watching-myc-directors-card","myc-directors-card","Directors"),
  ("watching-myc-marbles-card","myc-marbles-card","Marbles"),
  ("watching-myc-feed-card","myc-feed-card","Feed latest"),
  ("watching-myc-lanes-card","myc-lanes-card","Lanes")]

try:
    r = inspect("myc-inspect")
    owner_rev = r["revision"]
    doc = r["data"]["document"]
    names = [p["name"] for p in doc["pages"]]
    print("live owner_rev", owner_rev, "active", doc.get("active_page"),
          names)
    try:
        json.dump(doc, open(BACKUP, "w"), indent=1)
        print("backup", BACKUP, hashlib.sha256(
            json.dumps(doc, sort_keys=True).encode()).hexdigest()[:16])
    except Exception as e:
        print("backup write failed (quota?)", e)
    new = copy.deepcopy(doc)
    for sid, wid, ttl in SURFACES:
        if not any(sf.get("id") == sid for sf in new.get("surfaces", [])):
            base = next((sf for sf in new.get("surfaces", [])
                         if sf.get("id") == "watching-desktops-card"), None)
            assert base, "no desktops surface to clone"
            sf2 = copy.deepcopy(base)
            sf2["id"] = sid; sf2["title"] = ttl
            sf2["content"]["widget_id"] = wid; sf2["content"]["title"] = ttl
            new["surfaces"].append(sf2); print("added", sid)
    page = {"name": "Mycelium desktop",
            "layout": {"kind": "canvas",
                       "placements": copy.deepcopy(MYCELIUM)}}
    if "Mycelium desktop" in names:
        new["pages"][names.index("Mycelium desktop")] = page
    elif "FPL desktop" in names:
        new["pages"].insert(names.index("FPL desktop") + 1, page)
    else:
        new["pages"].append(page)
    # Preserve where Avery is; inserting a page before active shifts it.
    active = doc.get("active_page") or 1
    if "Mycelium desktop" not in names and \
            names.index("FPL desktop") + 1 < active:
        active += 1
    new["active_page"] = active
    for p in doc["pages"]:
        if p["name"] == "Mycelium desktop":
            continue
        assert p in new["pages"], "page clobbered: " + p["name"]
    new["revision"] = max(int(time.strftime("%Y%m%d%H%M%S", time.gmtime())),
                          int(new.get("revision", 0)) + 1)
    r2 = exchange({"schema_version": 1, "request_id": "myc-apply",
                   "expected_revision": owner_rev,
                   "command": {"command": "workspace_import",
                               "document": new, "activate": True}})
    print("myc-apply ok", r2.get("ok"), "owner_rev", r2.get("revision"),
          "err", r2.get("error"))
    assert r2.get("ok"), r2
    time.sleep(6)
    r3 = inspect("myc-verify")
    d3 = r3["data"]["document"]
    print("verify owner_rev", r3["revision"], "active",
          d3.get("active_page"), [p["name"] for p in d3["pages"]])
finally:
    subprocess.run([ADB, "-s", S, "forward", "--remove", "tcp:%d" % port])
