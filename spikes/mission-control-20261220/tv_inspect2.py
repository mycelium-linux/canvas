#!/usr/bin/env python3
import subprocess,socket,json,sys
ADB="/home/ajmwagar/tools/android/platform-tools/adb"; S="192.168.2.97:5555"
def adb(*a): return subprocess.check_output([ADB,"-s",S]+list(a))
ns={"adb":adb}; exec(open("/tmp/tvctl.py").read().splitlines()[3],ns); token=ns["token"]
port=int(adb("forward","tcp:0","tcp:27841").strip())
try:
 with socket.create_connection(("127.0.0.1",port),timeout=25) as s:
  s.sendall(token+b"\n"+json.dumps({"schema_version":1,"request_id":"i","expected_revision":None,"command":{"command":"inspect"}}).encode()+b"\n"); d=b""
  while not d.endswith(b"\n"):
   c=s.recv(262144)
   if not c: break
   d+=c
 r=json.loads(d); data=r["data"]
 print("rev",r["revision"],"active",data["document"].get("active_page"))
 ms=data.get("mu_surface") or {}
 print("mu_surface type",type(ms).__name__, list(ms.keys()) if isinstance(ms,dict) else len(ms))
 print(json.dumps(ms)[:1200])
 print("pages",data.get("mu_surface_pages"))
finally: subprocess.run([ADB,"-s",S,"forward","--remove",f"tcp:{port}"])
