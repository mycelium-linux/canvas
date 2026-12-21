#!/usr/bin/env python3
"""Run ON agora. Mission = life, FPL desktop = work glimpse
(Avery Dec 21 02:17-02:18 PT).

Mission control keeps status/music/to-do/people/entities (B2 full
width bottom, room for badges to land). A3 feed + B3 lanes move to
a new "FPL desktop" page right after Mission (same surfaces, so the
refresh loop keeps them live): feed left, entities top-right, lanes
mid-right, to-do bottom-right. Drill: mission -> FPL -> project
(open_desktop.py). --activate NAME switches page; --restore reverts.
Backup ~/tv-mission-fpl-backup.json. Never force-stops Canvas."""
import copy, hashlib, json, socket, subprocess, sys, time
ADB = "/home/ajmwagar/tools/android/platform-tools/adb"; S = "192.168.2.97:5555"
BACKUP = "/home/ajmwagar/tv-mission-fpl-backup.json"
def adb(*a): return subprocess.check_output([ADB, "-s", S] + list(a))
ns = {"adb": adb}; exec(open("/tmp/tvctl.py").read().splitlines()[3], ns); token = ns["token"]
port = int(adb("forward", "tcp:0", "tcp:27841").strip())
def exchange(req):
    with socket.create_connection(("127.0.0.1", port), timeout=25) as s:
        s.sendall(token + b"\n" + json.dumps(req).encode() + b"\n"); d = b""
        while not d.endswith(b"\n"):
            c = s.recv(262144)
            if not c: break
            d += c
    return json.loads(d)
def inspect(rid):
    return exchange({"schema_version": 1, "request_id": rid, "expected_revision": None,
                     "command": {"command": "inspect"}})
def shot(path):
    try:
        png = subprocess.check_output([ADB, "-s", S, "exec-out", "screencap", "-p"])
        png = png[png.find(b"\x89PNG"):]; open(path, "wb").write(png)
        print("screenshot", path, len(png))
    except Exception as e:
        print("screenshot skipped", e)
def import_doc(doc, owner_rev, rid):
    doc = copy.deepcopy(doc)
    doc["revision"] = max(int(time.strftime("%Y%m%d%H%M%S", time.gmtime())),
                          int(doc.get("revision", 0)) + 1)
    r = exchange({"schema_version": 1, "request_id": rid, "expected_revision": owner_rev,
                  "command": {"command": "workspace_import", "document": doc, "activate": True}})
    print(rid, "ok", r.get("ok"), "owner_rev", r.get("revision"), "err", r.get("error"))
    return r
def place(sid, x, y, w, h, layer=0):
    return {"bounds": {"x": x, "y": y, "width": w, "height": h},
            "layer": layer, "surface_id": sid}
MISSION = [
    # Dec 21 02:53 PT: A1/Deadwax less tall, To Do collapsed-fit,
    # B2 rotating calendar just above squashed bottom selector,
    # People farther down right column.
    place("watching-status-card", 0.003, 0.003, 0.243, 0.225),
    place("watching-clock-card", 0.250, 0.003, 0.245, 0.225),
    place("watching-todos-card", 0.003, 0.235, 0.492, 0.235),
    place("watching-calendar30-card", 0.003, 0.477, 0.492, 0.401),
    place("watching-agent-diagram", 0.499, 0.003, 0.498, 0.875),
    place("watching-desktops-card", 0.003, 0.885, 0.994, 0.112),
    place("watching-debug-overlay", 0.0, 0.0, 1.0, 1.0, 1),
]
FPL = [
    place("watching-mru-list", 0.003, 0.003, 0.492, 0.875),
    place("watching-projects-card", 0.499, 0.003, 0.498, 0.300),
    place("watching-agent-diagram", 0.499, 0.310, 0.498, 0.568),
    place("watching-todos-card", 0.003, 0.885, 0.994, 0.112),
    place("watching-debug-overlay", 0.0, 0.0, 1.0, 1.0, 1),
]
def desktop_page(name):
    return {"name": name, "layout": {"kind": "canvas", "placements": [
        place("watching-mru-list", 0.003, 0.003, 0.492, 0.875),
        place("watching-agent-diagram", 0.499, 0.003, 0.498, 0.875),
        place("watching-desktops-card", 0.003, 0.885, 0.994, 0.112),
        place("watching-debug-overlay", 0.0, 0.0, 1.0, 1.0, 1)]}}
try:
    r = inspect("mf-inspect"); owner_rev = r["revision"]; doc = r["data"]["document"]
    names = [p["name"] for p in doc["pages"]]
    print("live owner_rev", owner_rev, "active", doc.get("active_page"), names)
    if "--restore" in sys.argv:
        r2 = import_doc(json.load(open(BACKUP)), owner_rev, "mf-restore")
        assert r2.get("ok"); time.sleep(6); shot("/home/ajmwagar/tv-mission-fpl-restored.png")
        sys.exit(0)
    if "--activate" in sys.argv:
        want = sys.argv[sys.argv.index("--activate") + 1]
        idx = names.index(want)
        new = copy.deepcopy(doc); new["active_page"] = idx + 1  # 1-indexed
        r2 = import_doc(new, owner_rev, "mf-activate")
        assert r2.get("ok"), r2
        time.sleep(6)
        r3 = inspect("mf-verify")
        print("active now", r3["data"]["document"].get("active_page"), want)
        shot("/home/ajmwagar/tv-activate-%s.png" % want.split()[0].lower())
        sys.exit(0)
    try:
        json.dump(doc, open(BACKUP, "w"), indent=1)
    except Exception as e:
        print("backup write failed (quota?)", e)
    print("backup", BACKUP, hashlib.sha256(json.dumps(doc, sort_keys=True).encode()).hexdigest()[:16])
    new = copy.deepcopy(doc)
    mi = [p["name"] for p in new["pages"]].index("Mission control")
    new["pages"][mi]["layout"]["placements"] = copy.deepcopy(MISSION)
    person_page = {"name": "Person", "layout": {"kind": "canvas", "placements": [
        place("watching-mru-list", 0.003, 0.003, 0.994, 0.994),
        place("watching-clock-card", 0.700, 0.003, 0.297, 0.235, 1),
        place("watching-debug-overlay", 0.0, 0.0, 1.0, 1.0, 2)]}}
    if "Person" in names:
        new["pages"][names.index("Person")] = person_page
    else:
        new["pages"].append(person_page)
    # Calendar surface (A3 mission, feed replaced Dec 21 02:31 PT):
    # clone desktops surface entry, retarget widget_id.
    for sid, wid, ttl in (("watching-calendar-card", "calendar-card", "Calendar"),
                          ("watching-projects-card", "projects-card", "FPL projects"),
                          ("watching-calendar30-card", "calendar30-card", "Next 30 days")):
        if not any(sf.get("id") == sid for sf in new.get("surfaces", [])):
            base = next((sf for sf in new.get("surfaces", []) if sf.get("id") == "watching-desktops-card"), None)
            if base:
                sf2 = copy.deepcopy(base); sf2["id"] = sid; sf2["title"] = ttl
                sf2["content"]["widget_id"] = wid; sf2["content"]["title"] = ttl
                new["surfaces"].append(sf2)
                print("added", sid, "surface")
    switcher_page = {"name": "Switcher", "layout": {"kind": "canvas", "placements": [
        place("watching-desktops-card", 0.003, 0.003, 0.994, 0.994),
        place("watching-debug-overlay", 0.0, 0.0, 1.0, 1.0, 1)]}}
    feed_page = {"name": "Feed", "layout": {"kind": "canvas", "placements": [
        place("watching-mru-list", 0.003, 0.003, 0.994, 0.875),
        place("watching-desktops-card", 0.003, 0.885, 0.994, 0.112),
        place("watching-debug-overlay", 0.0, 0.0, 1.0, 1.0, 1)]}}
    deadwax_page = {"name": "Deadwax", "layout": {"kind": "canvas", "placements": [
        place("watching-clock-card", 0.003, 0.003, 0.994, 0.875),
        place("watching-desktops-card", 0.003, 0.885, 0.994, 0.112),
        place("watching-debug-overlay", 0.0, 0.0, 1.0, 1.0, 1)]}}
    for pg in (switcher_page, feed_page, deadwax_page,
               desktop_page("Ohm desktop"), desktop_page("Puget desktop"),
               desktop_page("Wagar Family")):
        if pg["name"] in names:
            new["pages"][names.index(pg["name"])] = pg
        else:
            new["pages"].append(pg)
    fpl_page = {"name": "FPL desktop",
                "layout": {"kind": "canvas", "placements": copy.deepcopy(FPL)}}
    if "FPL desktop" in names:
        new["pages"][names.index("FPL desktop")] = fpl_page
    else:
        new["pages"].insert(mi + 1, fpl_page)
    new["active_page"] = mi + 1
    for i, p in enumerate(doc["pages"]):
        if p["name"] in ("Mission control", "FPL desktop", "Person", "Switcher", "Feed", "Deadwax", "Ohm desktop", "Puget desktop", "Wagar Family"):
            continue
        assert p in new["pages"], "page clobbered: " + p["name"]
    r2 = import_doc(new, owner_rev, "mf-apply")
    if not r2.get("ok"):
        print("APPLY FAILED"); sys.exit(3)
    time.sleep(7)
    r3 = inspect("mf-verify"); d3 = r3["data"]["document"]
    print("verify owner_rev", r3["revision"], "active", d3.get("active_page"),
          [p["name"] for p in d3["pages"]])
    for p in d3["pages"]:
        if p["name"] in ("Mission control", "FPL desktop", "Switcher", "Feed"):
            print(p["name"], [pl["surface_id"] for pl in p["layout"]["placements"]])
    shot("/home/ajmwagar/tv-mission-after.png")
finally:
    subprocess.run([ADB, "-s", S, "forward", "--remove", f"tcp:{port}"])
