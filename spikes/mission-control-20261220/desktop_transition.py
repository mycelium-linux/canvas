#!/usr/bin/env python3
"""Atomic desktop transition.

Diagnosis: shared agent-diagram slot + global people-context meant
context switched before the desktop page, leaking Puget people into
Mission/FPL. Fix: desktop-scoped widget identity (people-<desktop>,
bucket-<desktop>, fpl-*/myc-* tiles), preload target specs while the
previous frame stays visible, publish envelope, then one workspace
import swaps layout + active page together. Generation/context token
in transition-state.json; publisher rejects stale shared-tile updates.
Usage: desktop_transition.py mission|mycelium|fpl|puget|ohm|wagar|project|bucket|resource
"""
import json, os, subprocess, sys, time
HERE = os.path.dirname(os.path.abspath(__file__))
PAGES = {"mission": "Mission control", "mycelium": "Mycelium desktop",
         "fpl": "FPL desktop", "puget": "Puget desktop",
         "ohm": "Ohm desktop", "wagar": "Wagar Family",
         "project": "Project", "bucket": "Project", "resource": "Project"}
CONTEXT = {"mission": "mission", "mycelium": "mycelium", "fpl": "fpl",
           "puget": "puget", "ohm": "ohm", "wagar": "wagar",
           "project": "fpl", "bucket": "fpl", "resource": "fpl"}

def load_state():
    try:
        return json.load(open(os.path.join(HERE, "transition-state.json")))
    except Exception:
        return {"generation": 0, "desktop": "mission", "phase": "committed"}

def write_state(state):
    json.dump(state, open(os.path.join(HERE, "transition-state.json"), "w"), indent=1)

def ssh_env():
    env = dict(os.environ)
    if ":3128" in env.get("https_proxy", ""):
        env["https_proxy"] = env["https_proxy"].replace(":3128", ":3130")
    return env

def mission_mode():
    try:
        pres = json.load(open(os.path.join(HERE, "presence.json")))
        return "call" if (pres.get("avery") or {}).get("meeting") == "live-call" else "idle"
    except Exception:
        return "idle"
def apply_layout(page):
    tar = subprocess.Popen(["tar", "czf", "-", "tv_hysteresis_layout.py",
                            "hysteresis_layout.py"], cwd=HERE,
                           stdout=subprocess.PIPE)
    ssh = subprocess.run(
        ["ssh", "-o", "ConnectTimeout=10",
         "-o", "UserKnownHostsFile=/home/hatch/.ssh/known_hosts",
         "-o", "StrictHostKeyChecking=accept-new",
         "-F", "/home/hatch/.ssh/config", "-i", "/home/hatch/.ssh/id_ed25519",
         "-o", "ProxyCommand=/home/hatch/workspace/tools/ssh-proxy-connect.sh %h %p",
         "ajmwagar@agora-one.tail5ba253.ts.net",
         "tar xzf - -C ~ && python3 ~/tv_hysteresis_layout.py --activate '%s' --mission-%s" % (page, mission_mode())],
        stdin=tar.stdout, capture_output=True, text=True, env=ssh_env())
    tar.wait()
    print(ssh.stdout.strip() or ssh.stderr.strip()[:800])
    if ssh.returncode:
        raise RuntimeError("layout apply failed rc=%d" % ssh.returncode)

def transition(name):
    if name not in PAGES:
        raise SystemExit("unknown desktop " + name)
    state = load_state()
    generation = int(state.get("generation", 0)) + 1
    # Phase 1: preload. Previous frame stays; context files not flipped yet.
    write_state({"generation": generation, "desktop": name,
                 "phase": "preload", "started_at": time.time()})
    sys.path.insert(0, HERE)
    import tile_kick
    # Scoped people for every desktop (no slot reuse), target producers.
    tile_kick.rebuild("people")
    if name in ("fpl", "project", "bucket", "resource"):
        tile_kick.rebuild("fpl")
    if name == "mycelium":
        tile_kick.rebuild("mycelium")
    if name in ("mission",):
        for t in ("status", "clock", "needs", "calendar30", "desktops"):
            tile_kick.rebuild(t)
    if name in ("bucket", "project", "resource", "puget", "ohm", "wagar"):
        import project_recursion
        project_recursion.write(name if name in ("bucket", "project", "resource") else "bucket")
    # Switcher handle carries target desktop only after commit below;
    # preload a handle spec for target without flipping current files.
    import capacity_policy
    json.dump({"desktop": name}, open(os.path.join(HERE, "current-desktop.json"), "w"))
    json.dump(capacity_policy.switcher_handle_spec(),
              open(os.path.join(HERE, "spec-switcher-handle.json"), "w"), indent=1)
    # Phase 2: publish scoped widgets into envelope (not yet visible).
    out = tile_kick.publish()
    if "publish True" not in str(out):
        raise RuntimeError("envelope publish failed: " + str(out)[:500])
    # Phase 3: one workspace import swaps placements + active page.
    apply_layout(PAGES[name])
    # Phase 4: commit context/generation; stale updates now rejected.
    json.dump({"context": CONTEXT[name]},
              open(os.path.join(HERE, "people-context.json"), "w"))
    write_state({"generation": generation, "desktop": name,
                 "phase": "committed", "committed_at": time.time()})
    print("transition committed", name, "generation", generation, PAGES[name])
    return generation

if __name__ == "__main__":
    transition(sys.argv[1] if len(sys.argv) > 1 else "mission")
