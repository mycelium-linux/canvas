#!/usr/bin/env python3
import subprocess,socket,json,time
ADB="/home/ajmwagar/tools/android/platform-tools/adb";S="192.168.2.97:5555"
def adb(*a):return subprocess.check_output([ADB,"-s",S]+list(a))
ns={"adb":adb};exec(open("/tmp/tvctl.py").read().splitlines()[3],ns);token=ns["token"]
def insp():
 port=int(adb("forward","tcp:0","tcp:27841").strip())
 try:
  with socket.create_connection(("127.0.0.1",port),timeout=25) as s:
   s.sendall(token+b"\n"+json.dumps({"schema_version":1,"request_id":"i","expected_revision":None,"command":{"command":"inspect"}}).encode()+b"\n");d=b""
   while not d.endswith(b"\n"):
    c=s.recv(262144)
    if not c:break
    d+=c
  r=json.loads(d);doc=r["data"]["document"]
  return r["revision"],doc.get("active_page"),doc.get("focused_surface_id"),[p["name"] for p in doc["pages"]]
 finally:subprocess.run([ADB,"-s",S,"forward","--remove",f"tcp:{port}"])
print("start",insp(),flush=True)
for name,code in [("DPAD_RIGHT",22),("PAGE_DOWN",93),("CHANNEL_UP",166),("BUTTON_R1",103),("MEDIA_NEXT",87)]:
 n=6 if name=="DPAD_RIGHT" else 1
 for i in range(n):
  adb("shell","input","keyevent",str(code));time.sleep(1.2);print(name,i+1,insp()[:3],flush=True)
print("end",insp(),flush=True)
