#!/bin/bash
# Screenshot TV via agora adb, pull to $1
export https_proxy="${https_proxy/:3128/:3130}"
ssh -o ConnectTimeout=10 -o UserKnownHostsFile=/home/hatch/.ssh/known_hosts \
  -o StrictHostKeyChecking=accept-new -F /home/hatch/.ssh/config \
  -i /home/hatch/.ssh/id_ed25519 \
  -o ProxyCommand="/home/hatch/workspace/tools/ssh-proxy-connect.sh %h %p" \
  ajmwagar@agora-one.tail5ba253.ts.net \
  '/home/ajmwagar/tools/android/platform-tools/adb -s 192.168.2.97:5555 exec-out screencap -p' \
  > "$1"
python3 - "$1" <<'PY'
import sys
p = sys.argv[1]; d = open(p, 'rb').read()
i = d.find(b'\x89PNG')
if i > 0: open(p, 'wb').write(d[i:])
print(p, len(d) - max(i, 0))
PY
