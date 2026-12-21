#!/bin/bash
# Deploy people/desktops/finance Soil -> agora hysteresis web SSR.
set -e
export https_proxy="${https_proxy/:3128/:3130}"
tar czf - -C ~/workspace/documents/boat-plan-2027/mu-ssr-status-tile people.soil desktops.soil feed.soil needs.soil status.soil clock.soil mu-header.soil \
  -C ~/workspace/documents/boat-plan-2027/bookkeeping-spore finance.soil | \
ssh -o ConnectTimeout=10 -o UserKnownHostsFile=/home/hatch/.ssh/known_hosts \
  -o StrictHostKeyChecking=accept-new -F /home/hatch/.ssh/config \
  -i /home/hatch/.ssh/id_ed25519 \
  -o ProxyCommand="/home/hatch/workspace/tools/ssh-proxy-connect.sh %h %p" \
  ajmwagar@agora-one.tail5ba253.ts.net '
mkdir -p ~/mu-ssr-src && tar xzf - -C ~/mu-ssr-src
cd ~/work/soil-pages-1217
for pair in "people mu-ssr-people" "desktops mu-ssr-desktops" "finance mu-ssr-finance" "feed mu-ssr-feed" "needs mu-ssr-needs" "status mu-ssr" "clock mu-ssr-clock"; do
  set -- $pair
  ~/work/arcade-library-1217/bin/soil-lang --prelude core/prelude.soil core/ui.soil ~/mu-ssr-src/mu-header.soil \
    ~/mu-ssr-src/$1.soil > ~/hysteresis-spore-feedfix/web/$2.html
  echo "$2 $(wc -c < ~/hysteresis-spore-feedfix/web/$2.html) bytes"
done
cd ~/hysteresis-spore-feedfix
~/.local/bin/soil-spore lock ~/hysteresis-spore-feedfix 2>&1 | tail -2
loam install --allow-unsigned-dev . 2>&1 | tail -3
sleep 2
for p in mu-ssr-people mu-ssr-desktops mu-ssr-finance mu-ssr-feed mu-ssr-needs mu-ssr mu-ssr-clock; do
  echo "$p sections=$(curl -s http://127.0.0.1:8899/$p.html | grep -c section)"
done'
