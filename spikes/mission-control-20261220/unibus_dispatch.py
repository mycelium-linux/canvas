#!/usr/bin/env python3
"""Muse dispatch producer -> Unibus + feed consumer file.
Sandbox egress: ssh to batty (Unibus hub host), spool envelope, publish via
fpl-node-health-publish wire format with dedicated producer token when minted
(/etc/unibus/tokens/muse-dispatch.token, producer muse-dispatch, kind
muse.dispatch.v1). Until token exists: spool locally + unibus-events.json
(feed consumer) and report typed blocker; never fake Unibus delivery.
Usage: unibus_dispatch.py "action text" [kind]
"""
import datetime, json, os, subprocess, sys
HERE=os.path.dirname(os.path.abspath(__file__))
def main():
    action=sys.argv[1] if len(sys.argv)>1 else ""
    if action.strip().lower() in ("--help","-h","help","--version",""):
        print("usage: unibus_dispatch.py \"action\" [kind] [actor] [project]"); sys.exit(2)
    kind=sys.argv[2] if len(sys.argv)>2 else "dispatch"
    actor=sys.argv[3] if len(sys.argv)>3 else "Muse"
    project=sys.argv[4] if len(sys.argv)>4 else "Mycelium"
    now=datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    ev={"timestamp":now,"actor":actor,"action":action,"kind":kind,"level":"good","source":"unibus","project":project}
    spool=os.path.join(HERE,"unibus-spool"); os.makedirs(spool,exist_ok=True)
    body={"subject":"muse:dispatch","state":kind,"action":action,"observed_at_unix_ms":int(datetime.datetime.now().timestamp()*1000)}
    json.dump(body,open(os.path.join(spool,f"dispatch-{body['observed_at_unix_ms']}.json"),"w"))
    # try real Unibus publish on batty with dedicated token
    ssh=["ssh","-o","ConnectTimeout=10","-o","UserKnownHostsFile=/home/hatch/.ssh/known_hosts","-o","StrictHostKeyChecking=accept-new","-F","/home/hatch/.ssh/config","-i","/home/hatch/.ssh/id_ed25519","-o","ProxyCommand=/home/hatch/workspace/tools/ssh-proxy-connect.sh %h %p","ajmwagar@batty.tail5ba253.ts.net"]
    env=dict(os.environ); env["https_proxy"]=env.get("https_proxy","").replace(":3128",":3130")
    check=subprocess.run(ssh+["test -r /etc/unibus/tokens/muse-dispatch.token && echo token-ok || echo no-token"],capture_output=True,text=True,env=env,timeout=30)
    print("unibus:",check.stdout.strip() or check.stderr.strip()[:200])
    if "token-ok" in check.stdout:
        subprocess.run(ssh+["mkdir -p ~/unibus-spool"],env=env,timeout=30)
        subprocess.run(["scp","-q","-o","UserKnownHostsFile=/home/hatch/.ssh/known_hosts","-F","/home/hatch/.ssh/config","-i","/home/hatch/.ssh/id_ed25519","-o","ProxyCommand=/home/hatch/workspace/tools/ssh-proxy-connect.sh %h %p",os.path.join(spool,f"dispatch-{body['observed_at_unix_ms']}.json"),"ajmwagar@batty.tail5ba253.ts.net:~/unibus-spool/"],env=env,timeout=30)
        r=subprocess.run(ssh+["mkdir -p ~/unibus-spool; UNIBUS_ZONES=agents,default UNIBUS_CAPABILITIES=muse.dispatch.publish UNIBUS_KIND=muse.dispatch.v1 UNIBUS_PRODUCER=muse-dispatch UNIBUS_TOKEN_FILE=/etc/unibus/tokens/muse-dispatch.token NODE_HEALTH_SPOOL=$HOME/unibus-spool /usr/local/bin/fpl-node-health-publish"],capture_output=True,text=True,env=env,timeout=60)
        print("publish exit",r.returncode,(r.stderr or r.stdout).strip()[:300])
        if r.returncode==0:
            # Feed row ONLY after hub accepted the publish (Avery
            # Dec 21 02:11 PT verify): a visible row now implies a
            # real Unibus delivery, not a local-file side channel.
            # Still not a hub read-back consumer; mixed stays.
            ev["unibus_verified_at"]=datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
            path=os.path.join(HERE,"unibus-events.json")
            rows=json.load(open(path)) if os.path.exists(path) else []
            rows=[ev]+[x for x in rows if x.get("action")!=action][:30]
            json.dump(rows,open(path,"w"),indent=1)
            print("feed row written post-publish")
        else:
            print("BLOCKER: publish failed; no feed row written")
    else:
        print("BLOCKER: muse-dispatch producer token not minted on batty hub; event spooled + in feed consumer file, not delivered to Unibus")
if __name__=="__main__": main()
