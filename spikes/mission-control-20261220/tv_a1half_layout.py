#!/usr/bin/env python3
"""Run ON agora. Mission control: orbit vs desktops separate host tiles (Avery Dec 21 00:19).
Left placements preserved verbatim from live page. Right column splits:
watching-agent-diagram (orbit) top, watching-desktops-card bottom.
Clones watching-agent-diagram surface -> watching-desktops-card (widget desktops-card).
Backup ~/tv-a1half-backup.json; --restore re-imports it. CAS owner_rev.
Never force-stops Canvas."""
import copy, hashlib, json, socket, subprocess, sys, time
ADB="/home/ajmwagar/tools/android/platform-tools/adb"; S="192.168.2.97:5555"
BACKUP="/home/ajmwagar/tv-a1half-backup.json"
def adb(*a): return subprocess.check_output([ADB,"-s",S]+list(a))
ns={"adb":adb}; exec(open("/tmp/tvctl.py").read().splitlines()[3],ns); token=ns["token"]
port=int(adb("forward","tcp:0","tcp:27841").strip())
def exchange(req):
    with socket.create_connection(("127.0.0.1",port),timeout=25) as s:
        s.sendall(token+b"\n"+json.dumps(req).encode()+b"\n"); d=b""
        while not d.endswith(b"\n"):
            c=s.recv(262144)
            if not c: break
            d+=c
    return json.loads(d)
def inspect(rid):
    return exchange({"schema_version":1,"request_id":rid,"expected_revision":None,"command":{"command":"inspect"}})
def shot(path):
    png=subprocess.check_output([ADB,"-s",S,"exec-out","screencap","-p"])
    png=png[png.find(b"\x89PNG"):]; open(path,"wb").write(png); print("screenshot",path,len(png))
def import_doc(doc,owner_rev,rid):
    doc=copy.deepcopy(doc)
    doc["revision"]=max(int(time.strftime("%Y%m%d%H%M%S",time.gmtime())),int(doc.get("revision",0))+1)
    r=exchange({"schema_version":1,"request_id":rid,"expected_revision":owner_rev,
        "command":{"command":"workspace_import","document":doc,"activate":True}})
    print(rid,"ok",r.get("ok"),"owner_rev",r.get("revision"),"err",r.get("error")); return r
try:
    r=inspect("os-inspect"); owner_rev=r["revision"]; doc=r["data"]["document"]
    print("live owner_rev",owner_rev,"doc",doc["id"],"active",doc.get("active_page"))
    if "--inspect-only" in sys.argv:
        surfs=doc["surfaces"]; items=surfs.items() if isinstance(surfs,dict) else [(s.get("id"),s) for s in surfs]
        for k,s in items:
            if "watching" in str(k): print(k,json.dumps(s)[:1000])
        for p in doc["pages"]:
            if p["name"]=="Mission control": print("PAGE",json.dumps(p)[:1000])
        sys.exit(0)
    if "--restore" in sys.argv:
        r2=import_doc(json.load(open(BACKUP)),owner_rev,"os-restore"); assert r2.get("ok")
        time.sleep(6); shot("/home/ajmwagar/tv-a1half-restored.png"); sys.exit(0)
    json.dump(doc,open(BACKUP,"w"),indent=1)
    print("backup",BACKUP,hashlib.sha256(json.dumps(doc,sort_keys=True).encode()).hexdigest()[:16])
    idx=[p["name"] for p in doc["pages"]].index("Mission control")
    new=copy.deepcopy(doc); page=new["pages"][idx]
    print("placements before",json.dumps(page["layout"]["placements"]))
    surfs=new["surfaces"]
    def get_surf(sid):
        return surfs[sid] if isinstance(surfs,dict) else next(s for s in surfs if s.get("id")==sid)
    def has_surf(sid):
        return sid in surfs if isinstance(surfs,dict) else any(s.get("id")==sid for s in surfs)
    # A1 half card + analog clock beside it (Avery Dec 21 01:51 PT)
    for surf_id,wid,title in (("watching-clock-card","clock-card","Clock"),):
        if not has_surf(surf_id):
            clone=copy.deepcopy(get_surf("watching-status-card"))
            def swap(o,surf_id=surf_id,wid=wid):
                if isinstance(o,dict): return {k:swap(v) for k,v in o.items()}
                if isinstance(o,list): return [swap(v) for v in o]
                if o=="watching-status-card": return surf_id
                if o=="status-card": return wid
                if isinstance(o,str) and o.endswith("/status-card"): return o[:-11]+wid
                return o
            clone=swap(clone)
            clone["title"]=title
            if isinstance(clone.get("content"),dict): clone["content"]["title"]=title
            if isinstance(surfs,dict): surfs[surf_id]=clone
            else: surfs.append(clone)
            print("added surface",surf_id)
    pls=[p for p in page["layout"]["placements"] if p["surface_id"]!="watching-clock-card"]
    for p in pls:
        if p["surface_id"]=="watching-status-card":
            p["bounds"].update({"x":0.008,"y":0.052,"width":0.240,"height":0.170})
    pls.append({"surface_id":"watching-clock-card","layer":0,
                "bounds":{"x":0.256,"y":0.052,"width":0.240,"height":0.170}})
    page["layout"]["placements"]=pls
    print("placements after",json.dumps(pls))
    for i,p in enumerate(doc["pages"]):
        if i!=idx: assert new["pages"][i]==p,f"page {i} clobbered"
    r2=import_doc(new,owner_rev,"os-apply")
    if not r2.get("ok"): print("APPLY FAILED"); sys.exit(3)
    time.sleep(7)
    r3=inspect("os-verify"); d3=r3["data"]["document"]
    print("verify owner_rev",r3["revision"],"placements",json.dumps(d3["pages"][idx]["layout"]["placements"]))
    snap=((r3["data"].get("mu_surface_pages") or {}).get("watching") or {}).get("snapshot") or {}
    print("envelope widgets",[w["id"] for w in snap.get("widgets",[])],"env_rev",snap.get("revision"))
    shot("/home/ajmwagar/tv-a1half-after.png")
finally:
    subprocess.run([ADB,"-s",S,"forward","--remove",f"tcp:{port}"])
