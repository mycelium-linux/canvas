#!/usr/bin/env python3
"""Loki token/request metrics -> debug-metrics.json (B3/F3).
Loki /health exposes requests_in_window + in_flight per account,
no token counts: tokens_per_sec stays None (honest dash) until a
usage producer exists. Pools: pris 4010 OpenCode Go, 4012 GOAT."""
import json, os, subprocess, sys, time
HERE = os.path.dirname(os.path.abspath(__file__))
env = dict(os.environ)
if ":3128" in env.get("https_proxy", ""):
    env["https_proxy"] = env["https_proxy"].replace(":3128", ":3130")
cmd = ("for p in 4010 4012; do curl -s --max-time 3 "
       "http://127.0.0.1:$p/health; echo; done")
try:
    out = subprocess.check_output(
        ["ssh", "-o", "ConnectTimeout=8",
         "-o", "UserKnownHostsFile=/home/hatch/.ssh/known_hosts",
         "-o", "StrictHostKeyChecking=accept-new",
         "-F", "/home/hatch/.ssh/config", "-i", "/home/hatch/.ssh/id_ed25519",
         "-o", "ProxyCommand=/home/hatch/workspace/tools/ssh-proxy-connect.sh %h %p",
         "ajmwagar@100.74.130.83", cmd],
        timeout=25, env=env, text=True)
    req = inflight = 0
    pools = {}
    for line in out.splitlines():
        if not line.strip():
            continue
        d = json.loads(line)
        for prov in d.get("accounts", []):
            for a in prov.get("accounts", []):
                req += a.get("requests_in_window", 0)
                inflight += a.get("in_flight", 0)
                pools[a.get("alias", "?")] = {
                    "requests_in_window": a.get("requests_in_window", 0),
                    "in_flight": a.get("in_flight", 0),
                    "state": a.get("state"),
                }
    json.dump({"tokens_per_sec": None, "requests_in_window": req,
               "in_flight": inflight, "pools": pools,
               "updated_at": int(time.time())},
              open(os.path.join(HERE, "debug-metrics.json"), "w"), indent=1)
    print("loki req", req, "in_flight", inflight, pools)
except Exception as e:
    print("token metrics failed, keeping last:", e, file=sys.stderr)
