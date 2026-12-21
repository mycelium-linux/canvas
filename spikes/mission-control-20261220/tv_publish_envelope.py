#!/usr/bin/env python3
import subprocess,socket,json,sys,copy,datetime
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
try:
 env=json.load(open(sys.argv[1]))
 # optional spec overrides
 if len(sys.argv)>2:
  org=json.load(open(sys.argv[2])); ev=json.load(open(sys.argv[3])) if len(sys.argv)>3 else None
  for w in env["widgets"]:
   if w["id"]=="agent-diagram": w["spec"]=org
   if ev and w["id"]=="mru-list": w["spec"]=ev
 r=ex({"schema_version":1,"request_id":"i","expected_revision":None,"command":{"command":"inspect"}})
 pages=(r["data"].get("mu_surface_pages") or {})
 if "watching" in pages:
  live=pages["watching"]["snapshot"]; env=copy.deepcopy(live)
  org=json.load(open(sys.argv[2])); ev=json.load(open(sys.argv[3])) if len(sys.argv)>3 else None
  st=json.load(open(sys.argv[4])) if len(sys.argv)>4 else None
  td=json.load(open(sys.argv[5])) if len(sys.argv)>5 else None
  dk=json.load(open(sys.argv[6])) if len(sys.argv)>6 else None
  fn=json.load(open(sys.argv[7])) if len(sys.argv)>7 else None
  ck=json.load(open(sys.argv[8])) if len(sys.argv)>8 else None
  cal=json.load(open(sys.argv[9])) if len(sys.argv)>9 else None
  prj=json.load(open(sys.argv[10])) if len(sys.argv)>10 else None
  c30=json.load(open(sys.argv[11])) if len(sys.argv)>11 else None
  myc=json.load(open(sys.argv[12])) if len(sys.argv)>12 else None
  for w in env["widgets"]:
   if w["id"]=="agent-diagram": w["spec"]=org
   if ev and w["id"]=="mru-list": w["spec"]=ev
   if st and w["id"]=="status-card": w["spec"]=st
   if td and w["id"]=="todos-card": w["spec"]=td
   if dk and w["id"]=="desktops-card": w["spec"]=dk
   if fn and w["id"]=="finance-card": w["spec"]=fn
   if ck and w["id"]=="clock-card": w["spec"]=ck
   if cal and w["id"]=="calendar-card": w["spec"]=cal
   if prj and w["id"]=="projects-card": w["spec"]=prj
   if c30 and w["id"]=="calendar30-card": w["spec"]=c30
   if myc and w["id"]=="mycelium-card": w["spec"]=myc
  # Mycelium ranked tiles (Avery 2026-12-21): auto-load spec-myc-*.json
  import glob as _g, os as _o2
  _extra={}
  _transition={}
  try: _transition=json.load(open(_o2.path.expanduser("~/transition-state.json")))
  except Exception: pass
  for _f in _g.glob(_o2.path.expanduser("~/spec-myc-*.json"))+_g.glob(_o2.path.expanduser("~/spec-fpl-*.json"))+_g.glob(_o2.path.expanduser("~/spec-people-*.json"))+_g.glob(_o2.path.expanduser("~/spec-bucket-*.json"))+[_o2.path.expanduser("~/spec-switcher-handle.json"),_o2.path.expanduser("~/spec-breadcrumb.json"),_o2.path.expanduser("~/spec-bucket.json"),_o2.path.expanduser("~/spec-project-view.json"),_o2.path.expanduser("~/spec-resource.json")]:
   try:
    _s=json.load(open(_f))
    _detail=str((_s.get("data") or {}).get("detail",""))
    _m=_re.search(r"ctx:([a-z]+) gen:(\d+)",_detail) if "_re" in dir() else None
    # Stale shared-tile update from previous desktop/generation: reject.
    if _transition.get("phase")=="committed" and "ctx:" in _detail:
     import re as _re2
     _m=_re2.search(r"ctx:([a-z]+) gen:(\d+)",_detail)
     if _m and int(_m.group(2))<int(_transition.get("generation",0)) and _m.group(1)!=_transition.get("desktop"):
      continue
    _extra[_s["id"]]=_s
   except Exception: pass
  for w in env["widgets"]:
   if w["id"] in _extra: w["spec"]=_extra[w["id"]]
  for wid,wspec in  (("status-card",st),("todos-card",td),("desktops-card",dk),("finance-card",fn),("calendar-card",cal),("projects-card",prj),("calendar30-card",c30),("mycelium-card",myc))+tuple(_extra.items()):
   if wspec and not any(w["id"]==wid for w in env["widgets"]):
    base=next((w for w in env["widgets"] if w["id"]==("agent-diagram" if wid=="desktops-card" else "mru-list")),None)
    if base:
     nw=copy.deepcopy(base); nw["id"]=wid
     nw["key"]=base.get("key","").rsplit("/",1)[0]+"/"+wid; nw["spec"]=wspec
     env["widgets"].append(nw)
  # Global F3 debug overlay (Avery Dec 21 00:31): one full-canvas widget,
  # provenance summary counted from the tile specs being published.
  _specs=[s for s in (org,ev,st,td,dk,fn) if s]
  _soil=sum(1 for s in _specs if s.get("renderer")=="mu-ssr" or s.get("provenance")=="mu")
  _detail=" ".join(str((s.get("data") or {}).get("detail","")) for s in _specs)
  import re as _re
  _tok=_re.search(r"tok:([0-9.]+)",_detail)
  _dbg_override=None
  try:
   import os as _os
   _dbg_override=json.load(open(_os.path.expanduser("~/debug-mode.json"))).get("debug")
  except Exception: pass
  _ov={"schema_version":2,"id":"debug-overlay","kind":"text","text":"debug",
       "data":{"state":"ready","provenance":"live","source":"global debug overlay",
               "detail":"tiles:%d js:%d soil:%d debug:%s%s"%(len(_specs),len(_specs)-_soil,_soil,
                        "off" if (_dbg_override is False or (_dbg_override is None and "debug:off" in _detail)) else "on",
                        (" tok:"+_tok.group(1)) if _tok else ""
                        + "".join(" %s:%s"%(k,m.group(1)) for k in ("fleet","agents","dir","desk","blk","backlog")
                                  for m in [_re.search(r"\b"+k+r":(\d+)",_detail)] if m))}}
  _found=False
  for w in env["widgets"]:
   if w["id"]=="debug-overlay": w["spec"]=_ov; _found=True
  if not _found:
   _base=next((w for w in env["widgets"] if w["id"]=="status-card"),env["widgets"][0] if env["widgets"] else None)
   if _base:
    _nw=copy.deepcopy(_base); _nw["id"]="debug-overlay"
    _nw["key"]=_base.get("key","").rsplit("/",1)[0]+"/debug-overlay"; _nw["spec"]=_ov
    env["widgets"].append(_nw)
  env["revision"]=live["revision"]+1
 now=datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
 env["widgets"]=[w for w in env["widgets"] if w["id"]!="watch-note"]
 env["removed"]=["watch-note"]
 env["freshness"]={"state":"live","observed_at":now,"read_at":now,"stale":False,"reason":"live refresh org+events"}
 r2=ex({"schema_version":1,"request_id":"p","expected_revision":r["revision"],
  "command":{"command":"mu_surface_publish","envelope":env,
             "allowed_actions":["page.overview","project.open","widget.focus"]}})
 print("publish",r2.get("ok"),r2.get("revision"),r2.get("error"),"env_rev",env["revision"])
finally: subprocess.run([ADB,"-s",S,"forward","--remove",f"tcp:{port}"])
