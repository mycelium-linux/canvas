#!/bin/bash
# Deadwax fast updates (Avery Dec 21 02:50 PT): poll now-playing
# every ~5s; on track/state change, kick the clock tile immediately
# instead of waiting for the ~33-63s refresh loop. Renderer already
# ticks remaining/progress every second between publishes.
cd "$(dirname "$0")" || exit 1
exec 9>/tmp/deadwax-fast.lock
flock -n 9 || { echo "deadwax fast already running"; exit 0; }
last=""
while true; do
  python3 now_playing.py >/dev/null 2>&1
  cur=$(python3 -c "import json;d=json.load(open('now-playing.json'));print(d.get('track_uri'),d.get('state'))" 2>/dev/null)
  if [ -n "$cur" ] && [ "$cur" != "$last" ]; then
    last="$cur"
    echo "$(date -Is) deadwax change: $cur"
    python3 tile_kick.py clock 2>&1 | tail -1
  fi
  sleep 5
done
