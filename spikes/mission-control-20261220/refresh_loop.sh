#!/bin/bash
# Live refresh: MCP agents/directors/desktops -> org+events specs -> TV CAS publish.
# Runs in Muse sandbox (MCP credential here). Interval ~45s + fetch time.
cd "$(dirname "$0")" || exit 1
exec 9>/tmp/canvas-refresh-loop.lock
flock -n 9 || { echo "refresh loop already running"; exit 0; }
SSH="ssh -o ConnectTimeout=10 -o UserKnownHostsFile=/home/hatch/.ssh/known_hosts -o StrictHostKeyChecking=accept-new -F /home/hatch/.ssh/config -i /home/hatch/.ssh/id_ed25519 -o ProxyCommand=/home/hatch/workspace/tools/ssh-proxy-connect.sh\ %h\ %p"
echo '{}' > /tmp/args.json
cycle=0
while true; do
  start=$(date +%s)
  for t in agents_list directors_list desktops_list; do
    (python3 ~/workspace/custom-connectors/custom.fpl-mcp/bin/client.py call-tool --name $t --arguments-file /tmp/args.json > $t.json.tmp 2>/dev/null && mv $t.json.tmp $t.json) &
  done; wait
  (timeout 30 python3 github_events.py 30 > github-events-raw.json 2>/dev/null && python3 -c "import json;rows=json.load(open('github-events-raw.json'));json.dump([r for r in rows if r['repo'].split('/')[0] in ('mycelium-linux','FuturePresentLabs','ajmwagar') or r['kind']=='watch'],open('github-events.json','w'))") &
  cycle=$((cycle+1)); if [ $((cycle % 5)) -eq 1 ]; then (timeout 120 python3 marbles_human.py; python3 kaneo_human.py >/dev/null 2>&1 &); fi
  if [ $((cycle % 10)) -eq 2 ]; then (timeout 180 sh -c "python3 ../../scribe-spore/omi_feed.py && python3 ../../scribe-spore/outcomes.py" >/dev/null 2>&1 &); fi
  (python3 now_playing.py >/dev/null 2>&1 &)
  (timeout 30 python3 token_metrics.py >/dev/null 2>&1 &)
  python3 agent_tap.py >/dev/null 2>&1; python3 fpl_desktop.py >/dev/null 2>&1; if [ $((cycle % 5)) -eq 3 ]; then (timeout 120 python3 mycelium_desktop.py >/dev/null 2>&1 &); else python3 mycelium_desktop.py --cached >/dev/null 2>&1; fi
  python3 presence_producer.py >/dev/null 2>&1; python3 build_org_collapsed.py
  python3 -c "import sys,json; sys.path.insert(0,'../../mu-ssr-status-tile'); import mu_ssr_spec; dm=json.load(open('debug-mode.json')); tok=' debug:'+('on' if dm.get('debug',True) else 'off')+' annotate:'+('on' if dm.get('annotate',True) else 'off'); [json.dump(dict(sp,data=dict(sp['data'],detail=sp['data']['detail']+tok)),open(f,'w'),indent=1) for sp,f in tuple((mu_ssr_spec.people_spec(c),'spec-people-%s.json'%c) for c in ('mission','fpl','mycelium','puget','ohm','wagar'))+((mu_ssr_spec.people_spec('mission'),'spec-orgchart-v2.json'),(mu_ssr_spec.finance_spec(),'spec-finance.json'))]" 2>/dev/null
  python3 build_events.py agents_list.json directors_list.json >/dev/null
  python3 -c "import sys,json; sys.path.insert(0,'../../mu-ssr-status-tile'); import mu_ssr_spec; s=mu_ssr_spec.feed_spec(); dm=json.load(open('debug-mode.json')); s['data']['detail']+=' debug:'+('on' if dm.get('debug',True) else 'off')+' annotate:'+('on' if dm.get('annotate',True) else 'off'); json.dump(s,open('spec-events.json','w'),indent=1)" 2>/dev/null
  tar czf - spec-orgchart-v2.json spec-events.json spec-status.json spec-todos.json spec-desktops.json spec-finance.json spec-clock.json spec-calendar.json spec-projects.json spec-calendar30.json spec-mycelium.json spec-myc-active.json spec-myc-projects.json spec-myc-directors.json spec-myc-marbles.json spec-myc-feed.json spec-myc-lanes.json spec-myc-capacity.json spec-fpl-feed.json spec-fpl-todos.json spec-fpl-capacity.json spec-switcher-handle.json spec-breadcrumb.json spec-bucket.json spec-project-view.json spec-resource.json spec-people-*.json spec-bucket-*.json transition-state.json tv_publish_envelope.py | https_proxy="${https_proxy/:3128/:3130}" ssh -o ConnectTimeout=10 -o UserKnownHostsFile=/home/hatch/.ssh/known_hosts -o StrictHostKeyChecking=accept-new -F /home/hatch/.ssh/config -i /home/hatch/.ssh/id_ed25519 -o ProxyCommand="/home/hatch/workspace/tools/ssh-proxy-connect.sh %h %p" ajmwagar@agora-one.tail5ba253.ts.net 'tar xzf - -C ~ && python3 ~/tv_publish_envelope.py ~/watching-envelope-v2.json ~/spec-orgchart-v2.json ~/spec-events.json ~/spec-status.json ~/spec-todos.json ~/spec-desktops.json ~/spec-finance.json ~/spec-clock.json ~/spec-calendar.json ~/spec-projects.json ~/spec-calendar30.json ~/spec-mycelium.json' 2>/dev/null
  mode=$(python3 -c "import json;p=json.load(open('presence.json'));print('call' if (p.get('avery') or {}).get('meeting')=='live-call' else 'idle')" 2>/dev/null)
  prev=$(cat layout-mode.txt 2>/dev/null || echo none)
  if [ "$mode" != "$prev" ]; then echo "$mode" > layout-mode.txt; cur=$(python3 -c "import json;print(json.load(open('current-desktop.json')).get('desktop','mission'))" 2>/dev/null); if [ "$cur" = "mission" ] && [ "$prev" != "none" ]; then echo "$(date -Is) presence mode $prev->$mode rearrange Mission"; (timeout 120 python3 desktop_transition.py mission >> refresh-loop.log 2>&1 &); fi; fi
  date +%s > refresh-heartbeat.txt
  echo "$(date -Is) cycle $(( $(date +%s) - start ))s"
  sleep 6
done
