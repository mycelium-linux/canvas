#!/usr/bin/env python3
"""Merge finance arg8 into agora's tv_publish_envelope (arg7=clock)."""
s = open('tv_publish_envelope.py.agora').read()
assert 'clock-card' in s and 'finance-card' not in s
s = s.replace('ck=json.load(open(sys.argv[7])) if len(sys.argv)>7 else None',
 'ck=json.load(open(sys.argv[7])) if len(sys.argv)>7 else None\n'
 '  fn=json.load(open(sys.argv[8])) if len(sys.argv)>8 else None')
s = s.replace('if ck and w["id"]=="clock-card": w["spec"]=ck',
 'if ck and w["id"]=="clock-card": w["spec"]=ck\n'
 '   if fn and w["id"]=="finance-card": w["spec"]=fn')
s = s.replace('(("status-card",st),("todos-card",td),("desktops-card",dk),("clock-card",ck))',
 '(("status-card",st),("todos-card",td),("desktops-card",dk),("clock-card",ck),("finance-card",fn))')
s = s.replace('_specs=[s for s in (org,ev,st,td,dk) if s]',
              '_specs=[s for s in (org,ev,st,td,dk,fn) if s]')
open('tv_publish_envelope.py', 'w').write(s)
for f in ('tile_kick.py', 'refresh_loop.sh'):
    s = open(f).read()
    s = s.replace('~/spec-desktops.json ~/spec-finance.json',
                  '~/spec-desktops.json ~/spec-clock.json ~/spec-finance.json')
    if f == 'tile_kick.py':
        s = s.replace('"spec-desktops.json", "spec-finance.json"]',
                      '"spec-desktops.json", "spec-clock.json", "spec-finance.json", "tv_publish_envelope.py"]')
    else:
        s = s.replace('spec-desktops.json spec-finance.json |',
                      'spec-desktops.json spec-clock.json spec-finance.json tv_publish_envelope.py |')
    open(f, 'w').write(s)
print('synced publisher arg8 finance, callers ship clock+publisher')
