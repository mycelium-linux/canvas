#!/usr/bin/env python3
"""Add native Mu kind org_chart v2 to live mu-widget.js/.html assets.
Classic centered org chart: root top-center, children row beneath,
elbow connectors; fleet host = card accent color + legend (spec.host_colors);
director description line; FLIP movement keyed by node id.
Usage: patch-orgchart-v2.py <mu-widget.js> <mu-widget.html> (in place)"""
import pathlib, sys
js_p, html_p = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
js, html = js_p.read_text(), html_p.read_text()
assert "orgChart" not in js, "already patched"
helpers = r'''
  function orgIcon(n) {
    var src = String(n.icon || '');
    if (src.indexOf('data:image/svg+xml') === 0 || src.indexOf('data:image/png') === 0)
      return '<img class="org-icon" src="' + esc(src) + '" alt="">';
    var mono = esc(String(n.label || '?').replace(/[^A-Za-z0-9]/g, '').slice(0, 2).toUpperCase() || '?');
    return '<span class="org-icon org-mono">' + mono + '</span>';
  }
  function orgCard(n, colors) {
    var accent = colors[n.host] || '';
    var style = accent ? ' style="border-top:3px solid ' + esc(accent) + '"' : '';
    return '<div class="org-card org-' + esc(n.kind || 'agent') + '" data-org-id="' + esc(n.id) + '"' + style + '>'
      + orgIcon(n)
      + '<span class="org-main"><span class="org-label">' + esc(n.label || n.id) + '</span>'
      + (n.description ? '<span class="org-desc">' + esc(n.description) + '</span>' : '')
      + '<span class="org-sub">' + esc([n.project, n.host].filter(Boolean).join(' · ')) + '</span></span>'
      + '<span class="dot ' + stateClass(n.state) + '"></span></div>';
  }
  function orgChart(spec) {
    var nodes = Array.isArray(spec.nodes) ? spec.nodes : [];
    if (!nodes.length) return '<div class="empty">no agents</div>';
    var colors = {'agora-one':'#68e2c7','studio':'#f5c542','pris':'#7cc7ff','batty':'#c792ea','boat':'#ff9e64','titan':'#ff7c7c','fleet':'#8a94a6'}, byId = {}, kids = {};
    nodes.forEach(function (n) {
      if (String(n.detail || '').indexOf('org|') === 0) {
        var f = String(n.detail).split('|');
        n.parent = f[1] || null; n.kind = f[2] || n.kind; n.description = f[3] || '';
        n.project = f[4] || ''; n.host = f[5] || '';
      }
      byId[n.id] = n;
    });
    nodes.forEach(function (n) {
      var p = (n.parent && byId[n.parent]) ? n.parent : '__root';
      (kids[p] = kids[p] || []).push(n);
    });
    function branch(n, depth) {
      var cs = kids[n.id] || [];
      var out = '<div class="org-branch">' + orgCard(n, colors);
      if (cs.length) out += '<div class="org-kids">' + cs.map(function (c) { return branch(c, depth + 1); }).join('') + '</div>';
      return out + '</div>';
    }
    var used = {};
    nodes.forEach(function (n) { if (colors[n.host]) used[n.host] = colors[n.host]; });
    var legend = Object.keys(used).map(function (h) {
      return '<span class="org-legend-item"><span class="org-swatch" style="background:' + esc(used[h]) + '"></span>' + esc(h) + '</span>';
    }).join('');
    var out = '<div class="org-chart">' + (kids['__root'] || []).map(function (r) { return branch(r, 0); }).join('')
      + (legend ? '<div class="org-legend">' + legend + '</div>' : '') + '</div>';
    requestAnimationFrame(function () {
      var prev = window.__orgPrev || {}, next = {};
      document.querySelectorAll('[data-org-id]').forEach(function (el) {
        var id = el.getAttribute('data-org-id'), r = el.getBoundingClientRect();
        next[id] = { x: r.left, y: r.top };
        var p = prev[id];
        if (p && (Math.abs(p.x - r.left) > 4 || Math.abs(p.y - r.top) > 4)) {
          el.style.transform = 'translate(' + (p.x - r.left) + 'px,' + (p.y - r.top) + 'px)';
          el.style.transition = 'none';
          requestAnimationFrame(function () {
            el.style.transition = 'transform 900ms cubic-bezier(.22,1,.36,1)';
            el.style.transform = ''; el.classList.add('org-moved');
          });
        }
      });
      window.__orgPrev = next;
    });
    return out;
  }
'''
event_helpers = r"""
  function relTime(ts) {
    var t = Date.parse(ts || '');
    if (isNaN(t)) return String(ts || '');
    var s = Math.max(0, Math.floor((Date.now() - t) / 1000));
    if (s < 45) return 'now';
    if (s < 3600) return Math.round(s / 60) + 'm ago';
    if (s < 86400) return Math.round(s / 3600) + 'h ago';
    return Math.round(s / 86400) + 'd ago';
  }
  function actorColor(name) {
    var palette = ['#68e2c7','#f5c542','#7cc7ff','#c792ea','#ff9e64','#ff7c7c','#9ece6a','#7dcfff'];
    var h = 0, str = String(name || '');
    for (var i = 0; i < str.length; i++) h = (h * 31 + str.charCodeAt(i)) >>> 0;
    return palette[h % palette.length];
  }
  function eventLog(spec) {
    var entries = Array.isArray(spec.entries) ? spec.entries : [];
    if (!entries.length) return '<div class="empty">no events</div>';
    return '<div class="event-log">' + entries.slice(0, 14).map(function (e) {
      var msg = String(e.message || ''), actor = '', action = msg;
      var bar = msg.indexOf('|');
      if (bar > 0) { actor = msg.slice(0, bar); action = msg.slice(bar + 1); }
      else { var colon = msg.indexOf(':'); if (colon > 0 && colon < 40) { actor = msg.slice(0, colon); action = msg.slice(colon + 1).trim(); } }
      var mono = esc(actor.slice(0, 3).toUpperCase() || '•');
      return '<div class="event-row"><span class="event-avatar" style="background:' + actorColor(actor) + '22;color:' + actorColor(actor) + '">' + mono + '</span>'
        + '<span class="event-main">' + (actor ? '<span class="event-actor" style="color:' + actorColor(actor) + '">' + esc(actor) + '</span> ' : '')
        + '<span class="event-action">' + esc(action) + '</span></span>'
        + '<span class="event-rel">' + esc(relTime(e.timestamp)) + '</span></div>';
    }).join('') + '</div>';
  }
"""
anchor = "  function mapSvg(spec) {"
assert anchor in js, "mapSvg anchor missing"
js = js.replace(anchor, helpers + event_helpers + anchor, 1)
import re as _re
js = _re.sub(r"if \(kind === 'event_log'\) \{.*?\n    \}", "if (kind === 'event_log') return eventLog(spec);", js, count=1, flags=_re.S)
olds = ["if (kind === 'network_topology' || kind === 'neural_graph') return mapSvg(spec);",
        "if (kind === 'network_topology' || kind === 'neural_graph' || kind === 'dag_graph') return mapSvg(spec);"]
old = next((o for o in olds if o in js), None)
assert old, "dispatch anchor missing"
js = js.replace(old, "if (kind === 'org_chart' || (spec.nodes && spec.nodes[0] && String(spec.nodes[0].detail || '').indexOf('org|') === 0)) return orgChart(spec);\n    " + old, 1)
js_p.write_text(js)
css = """
  .event-log { display: flex; flex-direction: column; }
  @keyframes event-in { from { opacity: 0; transform: translateY(-6px); } to { opacity: 1; transform: none; } }
  .event-row { animation: event-in 600ms ease both; display: flex; align-items: baseline; gap: 8px; padding: 5px 2px; border-bottom: 1px solid rgba(255,255,255,.06); }
  .event-avatar { flex: 0 0 auto; width: 24px; height: 24px; line-height: 24px; padding: 0; box-sizing: border-box; border-radius: 50%; display: inline-flex; align-items: center; justify-content: center; font-size: 10px; font-weight: 800; align-self: center; }
  .event-main { flex: 1 1 auto; min-width: 0; font-size: 14.5px; color: #d7e3ee; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .event-actor { font-weight: 750; }
  .event-rel { flex: 0 0 auto; font-size: 12px; color: #8a9cae; font-variant-numeric: tabular-nums; }
"""+"""
  .org-chart { height: 100%; overflow: hidden; display: flex; flex-direction: column; align-items: center; gap: 4px; }
  .org-branch { display: flex; flex-direction: column; align-items: center; min-width: 0; }
  .org-kids { display: flex; flex-direction: row; flex-wrap: wrap; max-width: 100%; justify-content: center; gap: 5px;
    margin-top: 10px; padding-top: 8px; border-top: 2px solid rgba(255,255,255,.22); position: relative; }
  .org-kids::before { content: ''; position: absolute; top: -14px; left: 50%; width: 2px; height: 14px;
    background: rgba(255,255,255,.22); }
  .org-card { display: flex; align-items: center; gap: 6px; padding: 5px 7px; border-radius: 12px;
    background: rgba(16,26,38,.92); border: 1px solid rgba(120,150,175,.3); max-width: 148px; min-width: 0; }
  .org-root { border-color: rgba(104,226,199,.8); }
  .org-director { border-color: rgba(245,197,66,.6); }
  .org-desktop { border-color: rgba(124,199,255,.6); }
  .org-icon { width: 22px; height: 22px; flex: 0 0 auto; border-radius: 8px; }
  .org-mono { display: inline-flex; align-items: center; justify-content: center;
    background: rgba(104,226,199,.18); color: #68e2c7; font-weight: 800; font-size: 12px; }
  .org-main { display: flex; flex-direction: column; min-width: 0; }
  .org-label { font-size: 13.5px; font-weight: 700; color: #f2f6fa; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .org-desc { display: none; font-size: 10px; color: #c9d6e2; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .org-sub { font-size: 10px; color: #9fb4c6; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .org-legend { display: flex; gap: 14px; margin-top: 6px; font-size: 12px; color: #9fb4c6; }
  .org-swatch { display: inline-block; width: 10px; height: 10px; border-radius: 3px; margin-right: 5px; }
  .org-moved { box-shadow: 0 0 0 2px rgba(104,226,199,.8); }
"""
assert ".org-chart" not in html and "</style>" in html
html = html.replace("</style>", css + "</style>", 1)
html_p.write_text(html)
print("patched v2", js_p, html_p)
