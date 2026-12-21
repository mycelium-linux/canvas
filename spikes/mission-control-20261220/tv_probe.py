#!/usr/bin/env python3
import subprocess,socket,json,copy,datetime,sys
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
def attempt(label,mut):
 r=ex({"schema_version":1,"request_id":"i","expected_revision":None,"command":{"command":"inspect"}})
 page=r["data"]["mu_surface_pages"]["watching"]; env=copy.deepcopy(page["snapshot"])
 mut(env,page)
 r2=ex({"schema_version":1,"request_id":"p","expected_revision":r["revision"],
  "command":{"command":"mu_surface_publish","envelope":env,"allowed_actions":page["allowed_actions"]}})
 print(label,r2.get("ok"),r2.get("revision"),r2.get("error"),flush=True)
 return r2.get("ok")
try:
 mode=sys.argv[1]
 if mode=="exact":
  attempt("exact+rev",lambda e,p: e.__setitem__("revision",e["revision"]+1))
 elif mode=="spec":
  spec=json.load(open(sys.argv[2]))
  events=json.load(open(sys.argv[3])) if len(sys.argv)>3 else None
  def mut(e,p):
   e["revision"]+=1
   for w in e["widgets"]:
    if w["id"]=="agent-diagram": w["spec"]=spec
    if events and w["id"]=="mru-list": w["spec"]=events
   now=datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
   e["freshness"]={"state":"live","observed_at":now,"read_at":now,"stale":False,"reason":"org chart v2"}
  attempt("spec-exact-envelope",mut)
finally:
 subprocess.run([ADB,"-s",S,"forward","--remove",f"tcp:{port}"])
