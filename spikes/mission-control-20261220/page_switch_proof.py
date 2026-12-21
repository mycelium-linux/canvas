#!/usr/bin/env python3
"""Page-switch proof: DPAD away/back, inspect active_page/owner/env revs, screenshots.
Content-only publishes from refresh loop continue throughout; no workspace_import."""
import subprocess, socket, json, time, os
ADB="/home/ajmwagar/tools/android/platform-tools/adb"; S="192.168.2.97:5555"
def adb(*a): return subprocess.check_output([ADB,"-s",S]+list(a))
ns={"adb":adb}; exec(open("/tmp/tvctl.py").read().splitlines()[3],ns); token=ns["token"]
def inspect():
    port=int(adb("forward","tcp:0","tcp:27841").strip())
    try:
        with socket.create_connection(("127.0.0.1",port),timeout=25) as s:
            s.sendall(token+b"\n"+json.dumps({"schema_version":1,"request_id":"i","expected_revision":None,"command":{"command":"inspect"}}).encode()+b"\n"); d=b""
            while not d.endswith(b"\n"):
                c=s.recv(262144)
                if not c: break
                d+=c
        r=json.loads(d); doc=r["data"]["document"]; pages=r["data"].get("mu_surface_pages") or {}
        snap=(pages.get("watching") or {}).get("snapshot") or {}
        return {"owner_rev":r["revision"],"active_page":doc.get("active_page"),
                "page_name":doc["pages"][doc["active_page"]]["name"] if doc.get("active_page") is not None and doc["active_page"]<len(doc["pages"]) else "overview",
                "env_rev":snap.get("revision"),"widgets":[w["id"] for w in snap.get("widgets",[])],
                "mu_pages":sorted(pages.keys())}
    finally: subprocess.run([ADB,"-s",S,"forward","--remove",f"tcp:{port}"])
def shot(name):
    p=os.path.expanduser(f"~/{name}")
    with open(p,"wb") as f: f.write(adb("exec-out","screencap","-p"))
    print("shot",p,os.path.getsize(p),flush=True)
def key(code): adb("shell","input","keyevent",str(code))
out={}
out["before"]=inspect(); print("before",out["before"],flush=True); shot("tv-pageswitch-before.png")
key(22); time.sleep(3)  # DPAD_RIGHT
out["away"]=inspect(); print("away",out["away"],flush=True); shot("tv-pageswitch-away.png")
time.sleep(55)  # at least one full refresh cycle publishes while unfocused
out["away_after_cycle"]=inspect(); print("away_after_cycle",out["away_after_cycle"],flush=True)
key(21); time.sleep(3)  # DPAD_LEFT back
out["back"]=inspect(); print("back",out["back"],flush=True); shot("tv-pageswitch-back.png")
json.dump(out,open(os.path.expanduser("~/page-switch-proof.json"),"w"),indent=1)
print("RESULT",json.dumps(out))
