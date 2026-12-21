#!/usr/bin/env python3
"""Run ON agora. Apply Hysteresis solver placements to Mycelium,
FPL, and Project pages. Mission page is preserved verbatim (strip
visible); desktop pages use collapsed switcher handle overlay.
Preserves active_page unless --activate PAGE. Backup first.
Never force-stops Canvas.
Usage: tv_hysteresis_layout.py [--activate "FPL desktop"]"""
import copy, hashlib, json, socket, subprocess, sys, time
import hysteresis_layout
ADB = "/home/ajmwagar/tools/android/platform-tools/adb"
S = "192.168.2.97:5555"
BACKUP = "/home/ajmwagar/tv-hysteresis-backup.json"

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

try:
    r = inspect("hyst-inspect")
    owner_rev = r["revision"]; doc = r["data"]["document"]
    names = [p["name"] for p in doc["pages"]]
    print("live owner_rev", owner_rev, "active", doc.get("active_page"), names)
    try:
        json.dump(doc, open(BACKUP, "w"), indent=1)
        print("backup", BACKUP, hashlib.sha256(
            json.dumps(doc, sort_keys=True).encode()).hexdigest()[:16])
    except Exception as e:
        print("backup write failed (quota?)", e)
    new = copy.deepcopy(doc)
    # Add any missing surfaces from Mu contracts.
    for wid, c in hysteresis_layout.CONTRACTS.items():
        sid = c["surface"]
        existing = next((sf for sf in new.get("surfaces", []) if sf.get("id") == sid), None)
        if existing is not None:
            existing["title"] = c["title"]
            existing.setdefault("content", {})["widget_id"] = wid
            existing["content"]["title"] = c["title"]
            continue
        if True:
            base = next((sf for sf in new.get("surfaces", [])
                         if sf.get("id") == "watching-desktops-card"), None)
            assert base, "no desktops surface to clone"
            sf2 = copy.deepcopy(base)
            sf2["id"] = sid; sf2["title"] = c["title"]
            sf2["content"]["widget_id"] = wid
            sf2["content"]["title"] = c["title"]
            new["surfaces"].append(sf2); print("added surface", sid, wid)
    for context in ("mission-existing", "mycelium", "fpl", "project", "puget", "ohm", "wagar"):
        solved = (hysteresis_layout.mission_layout("--mission-call" in sys.argv)
                  if context == "mission-existing" else hysteresis_layout.solve(context))
        assert solved["validation"]["ok"], solved["validation"]
        placements = []
        for p in solved["placements"]:
            placements.append({"bounds": p["bounds"],
                               "layer": p.get("layer", 0),
                               "surface_id": p["surface"]})
        page = {"name": solved["page"],
                "layout": {"kind": "canvas", "placements": placements}}
        names_now = [p["name"] for p in new["pages"]]
        if solved["page"] in names_now:
            new["pages"][names_now.index(solved["page"])] = page
        elif "FPL desktop" in names_now and context == "project":
            new["pages"].insert(names_now.index("FPL desktop") + 1, page)
        else:
            new["pages"].append(page)
        print(context, solved["page"], solved["validation"],
              "overflow", [o["widget"] for o in solved["overflow_studio_drilldown"]])
    # Preserve active page by name (insertions shift indexes).
    active_idx = (doc.get("active_page") or 1) - 1
    active_name = names[active_idx] if 0 <= active_idx < len(names) else "Mission control"
    if "--activate" in sys.argv:
        active_name = sys.argv[sys.argv.index("--activate") + 1]
    new_names = [p["name"] for p in new["pages"]]
    assert active_name in new_names, active_name
    new["active_page"] = new_names.index(active_name) + 1
    # Mission and all non-target pages preserved verbatim.
    for p in doc["pages"]:
        if p["name"] in ("Mission control", "Mycelium desktop", "FPL desktop",
                         "Project", "Puget desktop", "Ohm desktop", "Wagar Family"):
            continue
        assert p in new["pages"], "page clobbered: " + p["name"]
    new["revision"] = max(int(time.strftime("%Y%m%d%H%M%S", time.gmtime())),
                          int(new.get("revision", 0)) + 1)
    r2 = exchange({"schema_version": 1, "request_id": "hyst-apply",
                   "expected_revision": owner_rev,
                   "command": {"command": "workspace_import",
                               "document": new, "activate": True}})
    print("hyst-apply ok", r2.get("ok"), "owner_rev", r2.get("revision"),
          "active", active_name, "err", r2.get("error"))
    assert r2.get("ok"), r2
    time.sleep(6)
    r3 = inspect("hyst-verify"); d3 = r3["data"]["document"]
    print("verify owner_rev", r3["revision"], "active",
          d3.get("active_page"), [p["name"] for p in d3["pages"]])
    for p in d3["pages"]:
        if p["name"] in ("Mission control", "Mycelium desktop", "FPL desktop",
                         "Project", "Puget desktop", "Ohm desktop", "Wagar Family"):
            print(p["name"], [pl["surface_id"] for pl in p["layout"]["placements"]])
finally:
    subprocess.run([ADB, "-s", S, "forward", "--remove", "tcp:%d" % port])
