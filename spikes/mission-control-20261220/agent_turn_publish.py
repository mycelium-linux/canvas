#!/usr/bin/env python3
"""Typed agent.turn publisher for Theseus REPL/agents, managed pi, ACP.
Usage: echo '{"actor":"theseus","action":"edited spore X","kind":"done","project":"Mycelium","session":"...","task":"..."}' | agent_turn_publish.py
Metadata only; rejects junk/non-events; publishes via Unibus producer.
"""
import json, subprocess, sys, os
HERE=os.path.dirname(os.path.abspath(__file__))
def main():
    ev=json.load(sys.stdin)
    action=str(ev.get("action") or "").strip()
    if action.lower() in ("--help","-h","help","") or len(action)<4:
        print("rejected junk/non-event"); return 2
    actor=str(ev.get("actor") or "agent")[:40]
    kind=str(ev.get("kind") or "dispatch")
    if kind not in ("dispatch","done","blocked","review"): kind="dispatch"
    project=str(ev.get("project") or "Mycelium")[:40]
    label=action
    if ev.get("task"): label+=" · "+str(ev["task"])[:60]
    r=subprocess.run([sys.executable,os.path.join(HERE,"unibus_dispatch.py"),label,kind,actor,project],
                     capture_output=True,text=True,timeout=90)
    print(r.stdout.strip()); print(r.stderr.strip(),file=sys.stderr)
    return r.returncode
if __name__=="__main__": sys.exit(main())
