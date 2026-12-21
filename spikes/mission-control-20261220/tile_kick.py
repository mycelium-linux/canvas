#!/usr/bin/env python3
"""Fast tile kick by name/index (Avery Dec 21 00:53 PT): REPL edit -> kick
one tile, socket publish in seconds instead of waiting the ~40s loop.
Usage: tile_kick.py A1|A2|A3|B1|B2|status|needs|feed|org|desktops|all
Rebuilds only that tile's spec (Mu SSR fetch / feed build from cached
inputs), then envelope-publishes via agora (CAS, live snapshot base)."""
import json, os, subprocess, sys, time
HERE = os.path.dirname(os.path.abspath(__file__))
NAMES = {"a1": "status", "status": "status", "a2": "needs", "needs": "needs",
         "todos": "needs", "a3": "calendar", "calendar": "calendar", "feed": "feed",
         "b1": "people", "org": "people", "people": "people", "b3": "finance", "finance": "finance", "b2": "calendar30", "calendar30": "calendar30", "cal30": "calendar30", "desktops": "desktops", "projects": "projects",
         "a1b": "clock", "clock": "clock", "music": "clock",
         "mycelium": "mycelium", "myc": "mycelium", "fpl": "fpl", "project": "project"}

def rebuild(name):
    os.chdir(HERE)
    if name == "people":
        sys.path.insert(0, os.path.expanduser("~/workspace/documents/boat-plan-2027/mu-ssr-status-tile"))
        import mu_ssr_spec
        for ctx in ("mission", "fpl", "mycelium", "puget", "ohm", "wagar"):
            spec = mu_ssr_spec.people_spec(ctx)
            json.dump(spec, open("spec-people-%s.json" % ctx, "w"), indent=1)
            if ctx == "mission":
                json.dump(spec, open("spec-orgchart-v2.json", "w"), indent=1)
    elif name in ("status", "needs", "clock", "desktops", "finance", "calendar", "projects", "calendar30"):
        sys.path.insert(0, os.path.expanduser(
            "~/workspace/documents/boat-plan-2027/mu-ssr-status-tile"))
        import mu_ssr_spec
        spec = (mu_ssr_spec.spec() if name == "status" else
                mu_ssr_spec.needs_spec() if name == "needs" else
                mu_ssr_spec.desktops_spec() if name == "desktops" else mu_ssr_spec.finance_spec() if name == "finance" else mu_ssr_spec.calendar_spec() if name == "calendar" else mu_ssr_spec.calendar30_spec() if name == "calendar30" else mu_ssr_spec.projects_spec() if name == "projects" else mu_ssr_spec.clock_spec())
        # debug token parity with build_events
        try:
            _dm = json.load(open("debug-mode.json"))
            spec["data"]["detail"] += " debug:" + ("on" if _dm.get("debug", True) else "off")
            spec["data"]["detail"] += " annotate:" + ("on" if _dm.get("annotate", True) else "off")
        except Exception:
            pass
        out = {"status": "spec-status.json", "needs": "spec-todos.json",
               "desktops": "spec-desktops.json", "people": "spec-orgchart-v2.json", "finance": "spec-finance.json", "calendar": "spec-calendar.json", "projects": "spec-projects.json", "calendar30": "spec-calendar30.json",
               "clock": "spec-clock.json"}[name]
        json.dump(spec, open(out, "w"), indent=1)
    elif name == "fpl":
        subprocess.check_call([sys.executable, "fpl_desktop.py"], stdout=subprocess.DEVNULL)
    elif name == "project":
        subprocess.check_call([sys.executable, "project_recursion.py", "bucket"], stdout=subprocess.DEVNULL)
    elif name == "mycelium":
        subprocess.check_call([sys.executable, "agent_tap.py"], stdout=subprocess.DEVNULL)
        subprocess.check_call([sys.executable, "mycelium_desktop.py",
                               "--cached"], stdout=subprocess.DEVNULL)
    elif name == "feed":
        subprocess.check_call([sys.executable, "build_events.py",
                               "agents_list.json", "directors_list.json"],
                              stdout=subprocess.DEVNULL)
        sys.path.insert(0, os.path.expanduser(
            "~/workspace/documents/boat-plan-2027/mu-ssr-status-tile"))
        import mu_ssr_spec
        _spec = mu_ssr_spec.feed_spec()
        try:
            _dm = json.load(open("debug-mode.json"))
            _spec["data"]["detail"] += " debug:" + ("on" if _dm.get("debug", True) else "off")
            _spec["data"]["detail"] += " annotate:" + ("on" if _dm.get("annotate", True) else "off")
        except Exception:
            pass
        json.dump(_spec, open("spec-events.json", "w"), indent=1)
    # org/desktops: publish cached spec as-is (producer is MCP loop)

def publish():
    env = dict(os.environ)
    if ":3128" in env.get("https_proxy", ""):
        env["https_proxy"] = env["https_proxy"].replace(":3128", ":3130")
    files = ["spec-orgchart-v2.json", "spec-events.json", "spec-status.json",
             "spec-todos.json", "spec-desktops.json", "spec-finance.json", "spec-clock.json", "spec-calendar.json", "spec-projects.json", "spec-calendar30.json", "spec-mycelium.json", "spec-myc-active.json", "spec-myc-projects.json", "spec-myc-directors.json", "spec-myc-marbles.json", "spec-myc-feed.json", "spec-myc-lanes.json", "spec-myc-capacity.json", "spec-fpl-feed.json", "spec-fpl-todos.json", "spec-fpl-capacity.json", "spec-switcher-handle.json", "spec-breadcrumb.json", "spec-bucket.json", "spec-project-view.json", "spec-resource.json", "spec-people-mission.json", "spec-people-fpl.json", "spec-people-mycelium.json", "spec-people-puget.json", "spec-people-ohm.json", "spec-people-wagar.json", "spec-bucket-fpl.json", "spec-bucket-puget.json", "spec-bucket-ohm.json", "spec-bucket-wagar.json", "transition-state.json", "tv_publish_envelope.py"]
    tar = subprocess.Popen(["tar", "czf", "-"] + files, cwd=HERE,
                           stdout=subprocess.PIPE)
    ssh = subprocess.run(
        ["ssh", "-o", "ConnectTimeout=10",
         "-o", "UserKnownHostsFile=/home/hatch/.ssh/known_hosts",
         "-o", "StrictHostKeyChecking=accept-new",
         "-F", "/home/hatch/.ssh/config", "-i", "/home/hatch/.ssh/id_ed25519",
         "-o", "ProxyCommand=/home/hatch/workspace/tools/ssh-proxy-connect.sh %h %p",
         "ajmwagar@agora-one.tail5ba253.ts.net",
         "tar xzf - -C ~ && python3 ~/tv_publish_envelope.py "
         "~/watching-envelope-v2.json ~/spec-orgchart-v2.json "
         "~/spec-events.json ~/spec-status.json ~/spec-todos.json "
         "~/spec-desktops.json ~/spec-finance.json ~/spec-clock.json ~/spec-calendar.json ~/spec-projects.json ~/spec-calendar30.json ~/spec-mycelium.json"],
        stdin=tar.stdout, capture_output=True, text=True, env=env)
    tar.wait()
    out = ssh.stdout.strip() or ssh.stderr.strip()[:300]
    print(out)
    return out

if __name__ == "__main__":
    t0 = time.time()
    name = NAMES.get((sys.argv[1] if len(sys.argv) > 1 else "all").lower(), "all")
    if name != "all":
        rebuild(name)
    publish()
    print(f"kick {name} {time.time()-t0:.1f}s")
