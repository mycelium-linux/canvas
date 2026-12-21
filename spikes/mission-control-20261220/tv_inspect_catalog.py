#!/usr/bin/env python3
# Read-only: catalog, document chrome/background/title fields, watching surfaces.
import subprocess, socket, json
ADB = "/home/ajmwagar/tools/android/platform-tools/adb"; S = "192.168.2.97:5555"
def adb(*a): return subprocess.check_output([ADB, "-s", S] + list(a))
ns = {"adb": adb}; exec(open("/tmp/tvctl.py").read().splitlines()[3], ns); token = ns["token"]
port = int(adb("forward", "tcp:0", "tcp:27841").strip())
try:
    with socket.create_connection(("127.0.0.1", port), timeout=25) as s:
        s.sendall(token + b"\n" + json.dumps({"schema_version": 1, "request_id": "i",
            "expected_revision": None, "command": {"command": "inspect"}}).encode() + b"\n"); d = b""
        while not d.endswith(b"\n"):
            c = s.recv(262144)
            if not c: break
            d += c
    r = json.loads(d); data = r["data"]; doc = data["document"]
    print("owner_rev", r["revision"], "capabilities", data.get("capabilities"))
    print("CATALOG", json.dumps(data.get("catalog"), indent=1)[:4000])
    print("DOC scalar/chrome/background:")
    for k, v in doc.items():
        if k not in ("pages", "surfaces", "layout"):
            print(" ", k, "=", json.dumps(v)[:500])
    print("pages:", [p.get("name") for p in doc.get("pages", [])], "active_page", doc.get("active_page"))
    print("surfaces total", len(doc.get("surfaces", [])))
    for s in doc.get("surfaces", []):
        c = s.get("content") or {}
        if c.get("page_id") == "watching" or "watching" in s.get("id", ""):
            print("WATCHING SURFACE", json.dumps(s)[:600])
    print("mu_surface:", {k: (data.get("mu_surface") or {}).get(k) for k in
          ("project_id", "page_id", "page_key", "revision", "allowed_actions", "intent")})
finally:
    subprocess.run([ADB, "-s", S, "forward", "--remove", f"tcp:{port}"])
