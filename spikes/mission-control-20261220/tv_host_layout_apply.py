#!/usr/bin/env python3
"""Run ON agora. Host-layout edit for Watching page via workspace_import.

- Backs up live document to ~/tv-host-layout-backup.json (restore: --restore)
- Watching page -> "Mission control"; drops watching-watch-note placement
  (Omi tile; surface kept for reversibility); feed + org chart inset with
  background frame/gutter; org chart gets full column height.
- Touches nothing else: preserved-check all other pages/surfaces/chrome.
- CAS expected_revision = owner rev (envelope publishes don't move it).
Token read from /tmp/tvctl.py, never printed. Never force-stops Canvas.
"""
import copy, hashlib, json, socket, subprocess, sys, time

ADB = "/home/ajmwagar/tools/android/platform-tools/adb"; S = "192.168.2.97:5555"
BACKUP = "/home/ajmwagar/tv-host-layout-backup.json"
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
    png = subprocess.check_output([ADB, "-s", S, "exec-out", "screencap", "-p"])
    png = png[png.find(b"\x89PNG"):]
    open(path, "wb").write(png)
    print("screenshot", path, len(png))

def import_doc(doc, owner_rev, rid):
    doc = copy.deepcopy(doc)
    doc["revision"] = max(int(time.strftime("%Y%m%d%H%M%S", time.gmtime())),
                          int(doc.get("revision", 0)) + 1)
    r = exchange({"schema_version": 1, "request_id": rid, "expected_revision": owner_rev,
                  "command": {"command": "workspace_import", "document": doc, "activate": True}})
    print(rid, "ok", r.get("ok"), "owner_rev", r.get("revision"), "doc_rev", doc["revision"],
          "err", r.get("error"))
    return r

try:
    r = inspect("hl-inspect"); owner_rev = r["revision"]; doc = r["data"]["document"]
    print("live owner_rev", owner_rev, "doc", doc["id"], doc["revision"],
          "active_page", doc.get("active_page"), "pages", [p["name"] for p in doc["pages"]])
    if "--restore" in sys.argv:
        orig = json.load(open(BACKUP))
        r2 = import_doc(orig, owner_rev, "hl-restore")
        assert r2.get("ok"), r2.get("error")
        time.sleep(6); shot("/home/ajmwagar/tv-host-layout-restored.png"); sys.exit(0)

    json.dump(doc, open(BACKUP, "w"), indent=1)
    print("backup", BACKUP, hashlib.sha256(json.dumps(doc, sort_keys=True).encode()).hexdigest()[:16])
    shot("/home/ajmwagar/tv-host-layout-before.png")

    idx = [p["name"] for p in doc["pages"]].index("Mission control")
    new = copy.deepcopy(doc); page = new["pages"][idx]
    print("watching placements before:", json.dumps(page["layout"]["placements"]))
    page["name"] = "Mission control"
    page["layout"]["placements"] = [
        {"surface_id": "watching-mru-list", "layer": 0,
         "bounds": {"x": 0.008, "y": 0.052, "width": 0.488, "height": 0.94}},
        {"surface_id": "watching-agent-diagram", "layer": 0,
         "bounds": {"x": 0.504, "y": 0.052, "width": 0.488, "height": 0.94}},
    ]
    # preserved-check everything else
    for i, p in enumerate(doc["pages"]):
        if i != idx: assert new["pages"][i] == p, f"page {i} clobbered"
    for k in ("surfaces", "layout", "background", "chrome", "theme", "bindings",
              "id", "project_id", "active_page", "focused_surface_id"):
        assert new.get(k) == doc.get(k), f"{k} clobbered"

    r2 = import_doc(new, owner_rev, "hl-apply")
    if not r2.get("ok"):
        print("APPLY FAILED, document untouched"); sys.exit(3)

    time.sleep(7)  # structural import reloads Mu WebViews
    r3 = inspect("hl-verify"); d3 = r3["data"]["document"]
    p3 = d3["pages"][idx]
    print("verify owner_rev", r3["revision"], "doc_rev", d3["revision"],
          "active_page", d3.get("active_page"), "page", p3["name"],
          "placements", json.dumps(p3["layout"]["placements"]))
    env = (r3["data"].get("mu_surface_pages") or {}).get("watching", {})
    snap = env.get("snapshot") or {}
    print("envelope widgets", [w["id"] for w in snap.get("widgets", [])],
          "env_rev", snap.get("revision"), "catalog selected",
          (r3["data"].get("catalog") or {}).get("selected_project"))
    shot("/home/ajmwagar/tv-host-layout-after.png")
finally:
    subprocess.run([ADB, "-s", S, "forward", "--remove", f"tcp:{port}"])
