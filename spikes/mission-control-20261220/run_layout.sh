#!/bin/bash
set -e
export https_proxy="${https_proxy/:3128/:3130}"
tar czf - tv_finance_layout.py | ssh -o ConnectTimeout=10 \
  -o UserKnownHostsFile=/home/hatch/.ssh/known_hosts \
  -o StrictHostKeyChecking=accept-new -F /home/hatch/.ssh/config \
  -i /home/hatch/.ssh/id_ed25519 \
  -o ProxyCommand="/home/hatch/workspace/tools/ssh-proxy-connect.sh %h %p" \
  ajmwagar@agora-one.tail5ba253.ts.net \
  'tar xzf - -C ~ && python3 ~/tv_finance_layout.py'
