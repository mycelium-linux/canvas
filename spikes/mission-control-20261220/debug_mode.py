#!/usr/bin/env python3
"""Voice/debug toggle: debug_mode.py on|off|toggle|status.
Fast path: pushes debug-mode.json to agora and republishes the envelope
immediately (overlay hides/shows in seconds, 120ms clip). Per-tile JS/Soil
badges follow on the next refresh cycle (~40s). F3 on TV toggles instantly."""
import json, os, subprocess, sys
p = os.path.join(os.path.dirname(os.path.abspath(__file__)), "debug-mode.json")
cur = True
try:
    cur = json.load(open(p)).get("debug", True)
except Exception:
    pass
a = sys.argv[1] if len(sys.argv) > 1 else "status"
new = {"on": True, "off": False, "toggle": not cur}.get(a, cur)
json.dump({"debug": new}, open(p, "w"))
print("debug", new)
if a in ("on", "off", "toggle"):
    env = dict(os.environ)
    if ":3128" in env.get("https_proxy", ""):
        env["https_proxy"] = env["https_proxy"].replace(":3128", ":3130")
    ssh = ["ssh", "-o", "ConnectTimeout=10",
           "-o", "UserKnownHostsFile=/home/hatch/.ssh/known_hosts",
           "-o", "StrictHostKeyChecking=accept-new",
           "-F", "/home/hatch/.ssh/config", "-i", "/home/hatch/.ssh/id_ed25519",
           "-o", "ProxyCommand=/home/hatch/workspace/tools/ssh-proxy-connect.sh %h %p",
           "ajmwagar@agora-one.tail5ba253.ts.net"]
    try:
        subprocess.run(ssh + ["cat > ~/debug-mode.json && python3 ~/tv_publish_envelope.py "
                              "~/watching-envelope-v2.json ~/spec-orgchart-v2.json ~/spec-events.json "
                              "~/spec-status.json ~/spec-todos.json ~/spec-desktops.json"],
                       input=json.dumps({"debug": new}).encode(), env=env, timeout=30)
    except Exception as e:
        print("fast publish failed, next refresh cycle will apply:", e)
