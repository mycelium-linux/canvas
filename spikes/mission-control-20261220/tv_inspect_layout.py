#!/usr/bin/env python3
# Read-only tvctl inspect: dump document + mu_surface_pages structure (specs truncated).
import subprocess, socket, json, sys
ADB = "/home/ajmwagar/tools/android/platform-tools/adb"; S = "192.168.2.97:5555"
def adb(*a): return subprocess.check_output([ADB, "-s", S] + list(a))
ns = {"adb": adb}; exec(open("/tmp/tvctl.py").read().splitlines()[3], ns); token = ns["token"]
port = int(adb("forward", "tcp:0", "tcp:27841").strip())
def ex(req):
    with socket.create_connection(("127.0.0.1", port), timeout=25) as s:
        s.sendall(token + b"\n" + json.dumps(req).encode() + b"\n"); d = b""
        while not d.endswith(b"\n"):
            c = s.recv(262144)
            if not c: break
            d += c
    return json.loads(d)
try:
    r = ex({"schema_version": 1, "request_id": "i", "expected_revision": None,
            "command": {"command": "inspect"}})
    print("ok", r.get("ok"), "rev", r.get("revision"), "err", r.get("error"))
    data = r["data"]
    print("DATA KEYS", sorted(data.keys()))
    for k in sorted(data.keys()):
        if k in ("mu_surface_pages", "document"):
            continue
        v = data[k]
        print(k, type(v).__name__, json.dumps(v)[:600] if not isinstance(v, (dict, list)) or len(json.dumps(v)) < 600 else f"len={len(v)} keys={list(v.keys())[:30] if isinstance(v, dict) else ''}")
    print("\n=== DOCUMENT ===")
    print(json.dumps(data.get("document"), indent=1)[:12000])
    print("\n=== MU_SURFACE_PAGES ===")
    pages = data.get("mu_surface_pages") or {}
    print("page ids:", list(pages.keys()))
    for pid, page in pages.items():
        print(f"\n-- page {pid}: keys={sorted(page.keys())}")
        for k, v in page.items():
            if k == "snapshot":
                snap = v or {}
                print("  snapshot keys:", sorted(snap.keys()))
                for sk, sv in snap.items():
                    if sk == "widgets":
                        for w in sv:
                            spec = w.get("spec") or {}
                            print(f"    widget id={w.get('id')} key={w.get('key')} contract={w.get('contract')} "
                                  f"extra={ {kk: vv for kk, vv in w.items() if kk not in ('id','key','contract','spec')} } "
                                  f"spec.kind={spec.get('kind')} spec.title={spec.get('title')!r} spec.keys={sorted(spec.keys())}")
                    else:
                        print(f"  snapshot.{sk} = {json.dumps(sv)[:400]}")
            else:
                print(f"  {k} = {json.dumps(v)[:800]}")
    if len(sys.argv) > 1 and sys.argv[1] == "--dump":
        json.dump(r, open("/tmp/tv-inspect-full.json", "w"), indent=1)
        print("\nfull dump -> /tmp/tv-inspect-full.json")
finally:
    subprocess.run([ADB, "-s", S, "forward", "--remove", f"tcp:{port}"])
