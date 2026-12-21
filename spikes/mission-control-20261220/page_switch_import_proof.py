#!/usr/bin/env python3
"""Run ON agora. Page-switch proof via page-only workspace_import (only switch
path that exists; no remote key / tvctl page verb found). Changes ONLY
active_page, preserved-checks everything else, screenshots away/back, waits a
full refresh cycle while away so content-only publishes prove unfocused."""
import copy, json, socket, subprocess, time
ADB="/home/ajmwagar/tools/android/platform-tools/adb"; S="192.168.2.97:5555"
def adb(*a): return subprocess.check_output([ADB,"-s",S]+list(a))
ns={"adb":adb}; exec(open("/tmp/tvctl.py").read().splitlines()[3],ns); token=ns["token"]
port=int(adb("forward","tcp:0","tcp:27841").strip())
def ex(req):
    with socket.create_connection(("127.0.0.1",port),timeout=25) as s:
        s.sendall(token+b"\n"+json.dumps(req).encode()+b"\n"); d=b""
        while not d.endswith(b"\n"):
            c=s.recv(262144)
            if not c: break
            d+=c
    return json.loads(d)
def inspect():
    r=ex({"schema_version":1,"request_id":"i","expected_revision":None,"command":{"command":"inspect"}})
    doc=r["data"]["document"]; snap=((r["data"].get("mu_surface_pages") or {}).get("watching") or {}).get("snapshot") or {}
    return r,{"owner_rev":r["revision"],"active_page":doc.get("active_page"),
      "page":doc["pages"][doc["active_page"]-1]["name"] if doc.get("active_page") else "overview",
      "env_rev":snap.get("revision"),"widgets":[w["id"] for w in snap.get("widgets",[])]}
def shot(name):
    png=adb("exec-out","screencap","-p"); png=png[png.find(b"\x89PNG"):]
    open(f"/home/ajmwagar/{name}","wb").write(png); print("shot",name,len(png),flush=True)
def switch(active,rid):
    r,state=inspect(); doc=r["data"]["document"]
    new=copy.deepcopy(doc); new["active_page"]=active
    for k in doc:
        if k not in ("active_page","revision"): assert new[k]==doc[k],k
    new["revision"]=max(int(time.strftime("%Y%m%d%H%M%S",time.gmtime())),int(doc.get("revision",0))+1)
    r2=ex({"schema_version":1,"request_id":rid,"expected_revision":r["revision"],
           "command":{"command":"workspace_import","document":new,"activate":True}})
    print(rid,"ok",r2.get("ok"),"owner_rev",r2.get("revision"),"err",r2.get("error"),flush=True)
    assert r2.get("ok"),r2.get("error")
try:
    r,before=inspect(); print("before",before,flush=True)
    json.dump(r["data"]["document"],open("/home/ajmwagar/tv-pageswitch-backup.json","w"),indent=1)
    shot("tv-pageswitch2-before.png")
    switch(5,"ps-away"); time.sleep(4)
    _,away=inspect(); print("away",away,flush=True); shot("tv-pageswitch2-away.png")
    time.sleep(55)
    _,away2=inspect(); print("away_after_cycle",away2,flush=True)
    switch(4,"ps-back"); time.sleep(4)
    _,back=inspect(); print("back",back,flush=True); shot("tv-pageswitch2-back.png")
    time.sleep(45)
    _,back2=inspect(); print("back_after_cycle",back2,flush=True); shot("tv-pageswitch2-back2.png")
    json.dump({"before":before,"away":away,"away_after_cycle":away2,"back":back,"back_after_cycle":back2},
              open("/home/ajmwagar/page-switch-import-proof.json","w"),indent=1)
finally:
    subprocess.run([ADB,"-s",S,"forward","--remove",f"tcp:{port}"])
