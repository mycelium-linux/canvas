#!/usr/bin/env python3
"""Run on agora: CAS publish spec-orgchart-v2.json replacing ONLY
agent-diagram in Watching envelope; all other widget spec hashes verified
unchanged. Usage: tv_publish_orgchart_v2.py [spec_path]"""
import subprocess, socket, json, sys, hashlib, copy, datetime
ADB="/home/ajmwagar/tools/android/platform-tools/adb"; S="192.168.2.97:5555"
def adb(*a): return subprocess.check_output([ADB,"-s",S]+list(a))
src=open("/tmp/tvctl.py").read().splitlines(); ns={"adb":adb}; exec(src[3],ns)
token=ns["token"] if "token" in ns else None
# tvctl.py line 4 defines token via exec in prior scripts as bare name
port=int(adb("forward","tcp:0","tcp:27841").strip())
def exchange(req):
    with socket.create_connection(("127.0.0.1",port),timeout=25) as s:
        s.sendall(token+b"\n"+json.dumps(req).encode()+b"\n"); data=b""
        while not data.endswith(b"\n"):
            chunk=s.recv(262144)
            if not chunk: break
            data+=chunk
    return json.loads(data)
def inspect():
    return exchange({"schema_version":1,"request_id":"orgchart-inspect","expected_revision":None,
                     "command":{"command":"inspect"}})
def hashes(env):
    return {w["id"]:hashlib.sha256(json.dumps(w["spec"],sort_keys=True).encode()).hexdigest()[:16]
            for w in env["widgets"]}
try:
    spec=json.load(open(sys.argv[1] if len(sys.argv)>1 else "/tmp/spec-orgchart-v2.json"))
    r=inspect(); doc_rev=r["revision"]
    page=r["data"]["mu_surface_pages"]["watching"]; env=copy.deepcopy(page.get("snapshot") or page["envelope"])
    before=hashes(env); print("live doc_rev",doc_rev,"env_rev",env["revision"],"widgets",list(before))
    assert "agent-diagram" in before, "agent-diagram widget missing"
    env["widgets"]=[{"id":w["id"],"spec":spec if w["id"]=="agent-diagram" else w["spec"]} for w in env["widgets"]]
    env.pop("base_revision",None)
    env["revision"]=env["revision"]+1
    now=datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    env["freshness"]={"state":"live","observed_at":now,"read_at":now,"stale":False,
      "reason":f"org chart v2 classic central, host color, directors described rev {env['revision']}"}
    r2=exchange({"schema_version":1,"request_id":"orgchart-publish","expected_revision":doc_rev,
      "command":{"command":"mu_surface_publish","envelope":env,
                 "allowed_actions":page.get("allowed_actions") or ["page.overview","project.open","widget.focus"]}})
    print("publish ok",r2.get("ok"),"rev",r2.get("revision"),"err",r2.get("error"))
    if not r2.get("ok"): sys.exit(3)
    r3=inspect(); p3=r3["data"]["mu_surface_pages"]["watching"]; env3=p3.get("snapshot") or p3["envelope"]; after=hashes(env3)
    others={k:(before[k],after.get(k)) for k in before if k!="agent-diagram"}
    print("verify doc_rev",r3["revision"],"env_rev",env3["revision"],
          "others_unchanged",all(a==b for a,b in others.values()),
          "agent_kind",[w["spec"].get("kind") for w in env3["widgets"] if w["id"]=="agent-diagram"])
finally:
    subprocess.run([ADB,"-s",S,"forward","--remove",f"tcp:{port}"])
