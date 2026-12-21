// Canvas Mu per-widget tile program (served live from hysteresis.myc).
// One isolated WebView/iframe per widget: receives only its own typed
// canvas.mu_surface@1 envelope revision on the host bridge, performs no
// network/file/shell IO, and emits only typed canvas.mu_surface.intent@1.
(function () {
  'use strict';
  var state = { envelope: null, widget: null, requestSeq: 0, focused: false };

  function esc(value) {
    return String(value == null ? '' : value)
      .replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;').replace(/'/g, '&#39;');
  }
  function stateClass(s) {
    s = String(s || 'neutral').toLowerCase();
    if (s === 'good' || s === 'ok' || s === 'success') return 'good';
    if (s === 'warning' || s === 'warn') return 'warning';
    if (s === 'critical' || s === 'bad' || s === 'error') return 'critical';
    return 'neutral';
  }
  function colorState(s) {
    var c = stateClass(s);
    return c === 'good' ? '#4be3b8' : c === 'warning' ? '#ffd166' : c === 'critical' ? '#ff7c7c' : '#71808f';
  }
  function formatTick(value, span) {
    if (!isFinite(value)) return '';
    if (Math.abs(value) >= 1000) return String(Math.round(value));
    if (span > 0 && span < 5) return String(Math.round(value * 10) / 10);
    return String(Math.round(value));
  }
  function labelForX(spec, series, x) {
    if (Array.isArray(spec.table)) {
      for (var i = 0; i < spec.table.length; i++) {
        var row = spec.table[i];
        if (row && Number(row.x) === x && row.label != null) return String(row.label);
      }
    }
    for (var s = 0; s < series.length; s++) {
      var pts = Array.isArray(series[s].points) ? series[s].points : [];
      for (var p = 0; p < pts.length; p++) {
        if (Number(pts[p].x) === x && pts[p].label != null) return String(pts[p].label);
      }
    }
    return '';
  }

  // Safe, dependency-free markdown for rich cards and reader text.
  function mdInline(raw) {
    var text = esc(raw);
    var slots = [];
    text = text.replace(/`([^`]+)`/g, function (_, code) {
      slots.push('<code>' + code + '</code>');
      return '\u0000' + (slots.length - 1) + '\u0000';
    });
    text = text.replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, function (_, label, url) {
      return '<span class="md-link" title="' + url + '">' + label + '</span>';
    });
    text = text.replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>')
      .replace(/__([^_]+)__/g, '<strong>$1</strong>')
      .replace(/(^|[\s(])\*([^*\n]+)\*/g, '$1<em>$2</em>')
      .replace(/(^|[\s(])_([^_\n]+)_/g, '$1<em>$2</em>');
    return text.replace(/\u0000(\d+)\u0000/g, function (_, idx) { return slots[Number(idx)] || ''; });
  }
  function normalizeText(value) {
    return String(value == null ? '' : value).trim().toLowerCase().replace(/[^a-z0-9]+/g, ' ').trim();
  }
  function cleanBarLabel(label) {
    return String(label == null ? '' : label).replace(/^[0-9a-f]{7,40}\s*[·:-]\s*/i, '');
  }
  function fitRows(rows, rowPx, reservePx) {
    var h = window.innerHeight || 0;
    if (!h) return rows;
    var max = Math.max(1, Math.floor((h - (reservePx || 64)) / rowPx));
    return rows.slice(0, max);
  }
  function mdToHtml(markdown, title) {
    var source = String(markdown == null ? '' : markdown).replace(/\r\n?/g, '\n');
    var lines = source.split('\n');
    var out = [], para = [], list = null, code = null, codeLang = '';
    var titleKey = normalizeText(title);
    var seenTitle = false;
    function flushPara() {
      if (!para.length) return;
      out.push('<p>' + para.map(mdInline).join('<br>') + '</p>');
      para = [];
    }
    function flushList() {
      if (!list) return;
      out.push('<' + list.tag + '>' + list.items.map(function (i) { return '<li>' + mdInline(i) + '</li>'; }).join('') + '</' + list.tag + '>');
      list = null;
    }
    for (var i = 0; i < lines.length; i++) {
      var line = lines[i];
      var fence = line.match(/^\s*```\s*([\w+-]*)\s*$/);
      if (fence) {
        if (code === null) {
          flushPara(); flushList();
          code = []; codeLang = fence[1] || '';
        } else {
          out.push('<pre class="code-block"' + (codeLang ? ' data-lang="' + esc(codeLang) + '"' : '') + '><code>' + esc(code.join('\n')) + '</code></pre>');
          code = null; codeLang = '';
        }
        continue;
      }
      if (code !== null) { code.push(line); continue; }
      if (!line.trim()) { flushPara(); flushList(); continue; }
      var heading = line.match(/^\s*(#{1,6})\s+(.*)$/);
      if (heading) {
        flushPara(); flushList();
        var level = heading[1].length, text = heading[2].trim();
        if (!seenTitle && level === 1 && normalizeText(text) === titleKey) { seenTitle = true; continue; }
        out.push('<div class="md-h md-h' + level + '">' + mdInline(text) + '</div>');
        continue;
      }
      if (/^\s*(-{3,}|\*{3,}|_{3,})\s*$/.test(line)) { flushPara(); flushList(); out.push('<hr>'); continue; }
      var bullet = line.match(/^\s*[-*+]\s+(.*)$/);
      var ordered = line.match(/^\s*\d+[.)]\s+(.*)$/);
      if (bullet || ordered) {
        flushPara();
        var tag = bullet ? 'ul' : 'ol';
        if (!list || list.tag !== tag) { flushList(); list = { tag: tag, items: [] }; }
        list.items.push((bullet || ordered)[1].trim());
        continue;
      }
      var quote = line.match(/^\s*>\s?(.*)$/);
      if (quote) {
        flushPara(); flushList();
        out.push('<blockquote>' + mdInline(quote[1]) + '</blockquote>');
        continue;
      }
      flushList();
      para.push(line.trim());
    }
    if (code !== null) out.push('<pre class="code-block"><code>' + esc(code.join('\n')) + '</code></pre>');
    flushPara(); flushList();
    return out.join('');
  }

  function plotSvg(kind, spec) {
    var series = Array.isArray(spec.series) ? spec.series : [];
    var points = [];
    series.forEach(function (s) {
      (Array.isArray(s.points) ? s.points : []).forEach(function (p) {
        var x = Number(p.x), y = Number(p.y);
        if (isFinite(x) && isFinite(y)) points.push({ x: x, y: y });
      });
    });
    if (!points.length) return '<div class="empty">plot has no points</div>';
    var minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
    points.forEach(function (p) {
      if (p.x < minX) minX = p.x; if (p.x > maxX) maxX = p.x;
      if (p.y < minY) minY = p.y; if (p.y > maxY) maxY = p.y;
    });
    if (minX === maxX) maxX = minX + 1;
    if (minY === maxY) maxY = minY + 1;
    var xLabel = String(spec['x-label'] || '');
    var yLabel = String(spec['y-label'] || spec.unit || '');
    if (kind === 'bars') {
      var first = series[0] || { points: [] };
      var raw = Array.isArray(first.points) ? first.points : [];
      var max = 0;
      raw.forEach(function (p) { max = Math.max(max, Number(p.y) || 0); });
      if (max <= 0) max = 1;
      var caption = (xLabel || yLabel) ? '<div class="bars-axis"><span>' + esc(xLabel) + '</span><span>' + esc(yLabel) + '</span></div>' : '';
      return '<div class="bars">' + caption + fitRows(raw, 24, 72).map(function (p) {
        var value = Number(p.y) || 0;
        var label = cleanBarLabel(p.label != null ? p.label : (p.id != null ? p.id : p.x));
        return '<div class="bar-row"><span class="bar-label">' + esc(label) + '</span>'
          + '<span class="bar-track"><span class="bar-fill" style="width:' + Math.min(100, value / max * 100).toFixed(1) + '%"></span></span>'
          + '<span class="bar-value">' + esc(value) + '</span></div>';
      }).join('') + '</div>';
    }
    var W = 800, H = 300, pad = 24;
    function sx(x) { return pad + (x - minX) / (maxX - minX) * (W - pad * 2); }
    function sy(y) { return H - pad - (y - minY) / (maxY - minY) * (H - pad * 2); }
    var grid = '';
    for (var g = 1; g <= 3; g++) {
      var gy = pad + (H - pad * 2) * g / 4;
      grid += '<line x1="' + pad + '" y1="' + gy.toFixed(1) + '" x2="' + (W - pad) + '" y2="' + gy.toFixed(1) + '" stroke="rgba(120,150,175,.18)" stroke-width="1"/>';
    }
    var showLegend = series.length > 1;
    var legend = '';
    var paths = series.map(function (s, idx) {
      var pts = (Array.isArray(s.points) ? s.points : []).filter(function (p) {
        return isFinite(Number(p.x)) && isFinite(Number(p.y));
      }).map(function (p) { return sx(Number(p.x)).toFixed(1) + ',' + sy(Number(p.y)).toFixed(1); });
      if (!pts.length) return '';
      var color = esc(s.color || ['#5ce1c2', '#ffd166', '#7aa7ff', '#ff8fab'][idx % 4]);
      if (showLegend) legend += '<span class="legend-item"><span class="legend-swatch" style="background:' + color + '"></span>' + esc(s.name || s.label || ('series ' + (idx + 1))) + '</span>';
      if (kind === 'scatter') {
        return pts.map(function (pair) {
          var xy = pair.split(',');
          return '<circle cx="' + xy[0] + '" cy="' + xy[1] + '" r="6" fill="' + color + '"/>';
        }).join('');
      }
      return '<polyline fill="none" stroke="' + color + '" stroke-width="5" stroke-linejoin="round" stroke-linecap="round" points="' + pts.join(' ') + '"/>';
    }).join('');
    var spanY = maxY - minY;
    var yTicks = [formatTick(maxY, spanY), formatTick((maxY + minY) / 2, spanY), formatTick(minY, spanY)];
    var firstLabel = labelForX(spec, series, minX);
    var lastLabel = labelForX(spec, series, maxX);
    var top = '';
    if (legend || yLabel) {
      top = '<div class="chart-top">' + (legend ? '<div class="legend">' + legend + '</div>' : '<span></span>')
        + (yLabel ? '<span class="axis-name">' + esc(yLabel) + '</span>' : '') + '</div>';
    }
    return '<div class="chart">' + top
      + '<div class="chart-plot">'
      + '<div class="chart-y-ticks">' + yTicks.map(function (t) { return '<span>' + esc(t) + '</span>'; }).join('') + '</div>'
      + '<svg class="plot" viewBox="0 0 ' + W + ' ' + H + '" preserveAspectRatio="none">' + grid + paths + '</svg>'
      + '<div class="chart-x-ticks"><span>' + esc(firstLabel) + '</span>'
      + '<span class="axis-name">' + esc(xLabel) + '</span>'
      + '<span>' + esc(lastLabel) + '</span></div>'
      + '</div></div>';
  }
  function dedupeDetail(label, detail) {
    var l = String(label || '').trim(), d = String(detail || '').trim();
    if (!l || !d) return d;
    var lk = normalizeText(l);
    if (normalizeText(d) === lk) return '';
    if (normalizeText(d).indexOf(lk + ' ') === 0) {
      var stripped = d.replace(new RegExp('^' + l.replace(/[.*+?^${}()|[\]\\]/g, '\\$&') + '\\s*[·:—–-]?\\s*', 'i'), '');
      if (normalizeText(stripped) !== lk) return stripped;
    }
    return d;
  }
  function statusList(nodes, title) {
    if (!Array.isArray(nodes) || !nodes.length) return '<div class="empty">no nodes</div>';
    var dense = nodes.length > 4 ? ' dense' : '';
    return fitRows(nodes, dense ? 34 : 44, 64).map(function (n) {
      var label = String(n.label || '');
      if (title && normalizeText(label) === normalizeText(title)) label = 'Status';
      var detail = dedupeDetail(n.label, n.detail);
      return '<div class="node' + dense + '"><span class="dot ' + stateClass(n.state) + '"></span>'
        + '<span class="node-label">' + esc(label) + '</span>'
        + '<span class="node-detail">' + esc(detail) + '</span></div>';
    }).join('');
  }
  function rankedBars(bars, unit) {
    bars = Array.isArray(bars) ? bars : [];
    if (!bars.length) return '<div class="empty">no bars</div>';
    var max = 0;
    bars.forEach(function (b) { max = Math.max(max, Number(b.value) || 0); });
    if (max <= 0) max = 1;
    return '<div class="bars">' + fitRows(bars, 24, 64).map(function (b) {
      var value = Number(b.value) || 0;
      return '<div class="bar-row"><span class="bar-label">' + esc(cleanBarLabel(b.label || '')) + '</span>'
        + '<span class="bar-track"><span class="bar-fill" style="width:' + Math.min(100, value / max * 100).toFixed(1) + '%"></span></span>'
        + '<span class="bar-value">' + esc(value) + '</span></div>';
    }).join('') + '</div>';
  }
  function metricBoard(spec) {
    var metrics = Array.isArray(spec.metrics) ? spec.metrics : [];
    if (!metrics.length) return '<div class="empty">no metrics</div>';
    return '<div class="kpis' + (metrics.length > 4 ? ' kpis-many' : '') + '">' + metrics.map(function (m) {
      var max = Number(m.max) || 1;
      var value = Number(m.value) || 0;
      var pct = Math.max(0, Math.min(100, value / max * 100));
      return '<div class="kpi"><div class="kpi-label">' + esc(m.label || '') + '</div>'
        + '<div class="kpi-value">' + esc(m.value) + '</div>'
        + '<div class="kpi-track"><div class="kpi-fill ' + stateClass(m.state) + '" style="width:' + pct.toFixed(1) + '%"></div></div></div>';
    }).join('') + '</div>';
  }
  function spanTimeline(spec) {
    var spans = Array.isArray(spec.spans) ? spec.spans : [];
    if (!spans.length) return '<div class="empty">no spans</div>';
    var min = Infinity, max = -Infinity;
    spans.forEach(function (s) { min = Math.min(min, Number(s.start) || 0); max = Math.max(max, Number(s.end) || 0); });
    if (max <= min) max = min + 1;
    return '<div class="timeline">' + spans.map(function (s) {
      var start = Number(s.start) || 0, end = Number(s.end) || 0;
      var left = (start - min) / (max - min) * 100;
      var width = Math.max(2, (end - start) / (max - min) * 100);
      var color = colorState(s.state);
      return '<div class="span-row"><span class="span-label">' + esc(s.label || s.id) + '</span>'
        + '<span class="span-track"><span class="span-fill" style="left:' + left.toFixed(1) + '%;width:' + Math.min(100 - left, width).toFixed(1) + '%;background:' + color + '"></span></span></div>';
    }).join('') + '</div>';
  }
  function stateTimeline(spec) {
    var lanes = Array.isArray(spec.lanes) ? spec.lanes : [];
    if (!lanes.length) return '<div class="empty">no lanes</div>';
    var min = Infinity, max = -Infinity;
    lanes.forEach(function (lane) {
      (Array.isArray(lane.segments) ? lane.segments : []).forEach(function (s) {
        min = Math.min(min, Number(s.start) || 0); max = Math.max(max, Number(s.end) || 0);
      });
    });
    if (max <= min) max = min + 1;
    return lanes.map(function (lane) {
      var segs = (Array.isArray(lane.segments) ? lane.segments : []).map(function (s) {
        var left = (Number(s.start) - min) / (max - min) * 100;
        var width = Math.max(1, (Number(s.end) - Number(s.start)) / (max - min) * 100);
        var cls = stateClass(s.state);
        var title = (s.label || cls) + ' [' + s.start + ',' + s.end + ']';
        return '<span class="state-seg state-' + cls + '" title="' + esc(title) + '" style="left:' + left.toFixed(1) + '%;width:' + Math.min(100 - left, width).toFixed(1) + '%"></span>';
      }).join('');
      return '<div class="state-lane"><span class="span-label">' + esc(lane.label || '') + '</span><span class="state-track">' + segs + '</span></div>';
    }).join('');
  }

  function safeImgSrc(src) {
    src = String(src || '');
    if (/^https:\/\/hysteresis\.myc\//.test(src) || src.indexOf('/vfs/') === 0 || src.indexOf('data:image/') === 0) return src;
    return '';
  }
  function mediaCard(spec) {
    var art = (spec.artwork && typeof spec.artwork === 'object') ? spec.artwork : {};
    var src = safeImgSrc(spec.artwork_source || art.source || spec.preview_url || spec.image_url || '');
    var caption = spec.subtitle || spec.album || spec.source || '';
    var items = Array.isArray(spec.items) ? spec.items.slice(0, 5) : [];
    var list = items.length ? '<div class="files-list">' + items.map(function (it) {
      return '<div class="files-row"><span class="files-kind">' + esc(it.kind || it.preview || 'file') + '</span>'
        + '<span class="files-name">' + esc(it.name || '') + '</span>'
        + '<span class="files-detail">' + esc(it.detail || '') + '</span></div>';
    }).join('') + '</div>' : '';
    if (!src) return '<div class="empty">No preview available</div>' + list;
    return '<div class="media-card"><img class="media-img" src="' + esc(src) + '" alt="' + esc(caption || spec.title || 'preview') + '">'
      + (caption ? '<div class="media-caption">' + esc(caption) + '</div>' : '') + list + '</div>';
  }
  function commitTree(spec) {
    var all = Array.isArray(spec.nodes) ? spec.nodes : [];
    var fit = Math.max(3, Math.floor(((window.innerHeight || 520) - 56) / 40));
    var nodes = all.slice(0, Math.min(8, fit));
    if (!nodes.length) return '<div class="empty">no commits</div>';
    var edges = Array.isArray(spec.edges) ? spec.edges : [];
    var hasParent = {}, isParent = {};
    edges.forEach(function (e) { hasParent[e.from] = e.to; isParent[e.to] = true; });
    // main lane = longest chain following child->parent edges from a head
    var main = {};
    var head = nodes.filter(function (n) { return hasParent[n.id] && !isParent[n.id]; })[0] || nodes[0];
    var cur = head && head.id, guard = 0;
    while (cur && guard++ < 32) { main[cur] = true; cur = hasParent[cur]; }
    return '<div class="commit-tree">' + nodes.map(function (n) {
      var lane = main[n.id] ? 0 : 1;
      var glyph = lane === 0 ? '\u25cf' : '\u25cb';
      var rail = lane === 0 ? '\u2502' : '\u2571';
      return '<div class="commit-row lane' + lane + '"><span class="commit-rail">' + rail + ' ' + glyph + '</span>'
        + '<span class="commit-main"><span class="commit-subject">' + esc(n.label || n.subject || n.id) + '</span>'
        + (n.detail ? '<span class="commit-detail">' + esc(n.detail) + '</span>' : '') + '</span></div>';
    }).join('') + '</div>';
  }

  var IDENTITY_PHOTOS = {"john-calloway": "", "avery": "", "muse": "", "james-wagar": "", "james-merrill": "", "puget": "", "hugo": "", "jacob": "", "ella": "", "mom": "", "hayden": "", "duncan": ""};
  function orgIcon(n) {
    if (n.label === 'Hermes') return '<span class="org-icon org-mono org-hermes">\u2695</span>';
    if (n.label === 'Muse') return '<img class="org-icon org-photo" src="' + IDENTITY_PHOTOS.muse + '" alt="">';
    if (n.kind === 'root') return '<img class="org-icon org-photo" src="' + IDENTITY_PHOTOS.avery + '" alt="">';
    if (n.kind === 'person') {
      var pid = String(n.id || '').replace('person:', '');
      if (IDENTITY_PHOTOS[pid]) return '<img class="org-icon org-photo" src="' + IDENTITY_PHOTOS[pid] + '" alt="">';
      return '<span class="org-icon org-mono org-person">' + esc(String(n.label||'?').split(' ').map(function(w){return w[0]}).join('').slice(0,2).toUpperCase()) + '</span>';
    }
    var src = String(n.icon || '');
    if (src.indexOf('data:image/svg+xml') === 0 || src.indexOf('data:image/png') === 0)
      return '<img class="org-icon" src="' + esc(src) + '" alt="">';
    var mono = esc(String(n.label || '?').replace(/[^A-Za-z0-9]/g, '').slice(0, 2).toUpperCase() || '?');
    return '<span class="org-icon org-mono">' + mono + '</span>';
  }
  function orgCard(n, colors) {
    var accent = (n.label==='Avery'||n.label==='Muse') ? 'rgba(104,226,199,.55)' : 'rgba(255,255,255,.14)';
    var style = ' style="position:relative' + (accent ? ';border-top:3px solid ' + esc(accent) : '') + '"';
    return '<div class="org-card org-' + esc(n.kind || 'agent') + (n.state==='good'?' org-online':' org-offline') + '" data-org-id="' + esc(n.id) + '"' + style + '>'
      + orgIcon(n)
      + '<span class="org-main"><span class="org-label">' + esc(n.label || n.id) + '</span>'
      + (n.description && n.kind!=='root' ? (n.kind==='person' ? '<span style="position:absolute;top:-10px;right:-10px;z-index:5;display:inline-flex;align-items:center;justify-content:center;min-width:15px;height:15px;padding:0 4px;border-radius:999px;background:#ff3b30;color:#fff;font-size:10px;font-weight:800;line-height:1;box-shadow:0 1px 3px rgba(0,0,0,.5)">' + esc(n.description) + '</span>' : '<span class="org-desc">' + esc(n.description) + '</span>') : '')
      + '<span class="org-sub">' + esc([n.project].filter(Boolean).join(' · ')) + '</span></span>'
      + '<span class="dot ' + stateClass(n.state) + '"></span></div>';
  }

  var WORLD_BG = {'world-mycelium':'','world-fpl':'','world-puget':'','world-ohm':''};
  var WORLD_GLYPH = {'world-player':'\u25b6'};
  function worldCard(n) {
    var bg = WORLD_BG[n.id] || '';
    var fade = (n.id==='world-mycelium'); var style = bg ? 'background-image:' + (fade ? 'linear-gradient(rgba(6,12,18,.45),rgba(6,12,18,.72)),' : '') + 'url(' + bg + ');background-size:cover;background-position:center;'
                   : 'background:linear-gradient(135deg,rgba(124,199,255,.28),rgba(104,226,199,.10));';
    var glyph = WORLD_GLYPH[n.id] ? '<span class="org-world-glyph">' + WORLD_GLYPH[n.id] + '</span>' : '';
    return '<div class="org-card org-world" data-org-id="' + esc(n.id) + '" style="position:relative;' + style + '">'
      + glyph + '<span class="org-main">' + ((n.id==='world-fpl'||n.id==='world-puget') ? '' : '<span class="org-label org-world-label">' + esc(n.label || n.id) + '</span>')
      + (n.description ? '<span class="org-world-desc">' + esc(n.description) + '</span>' : '')
      + (n.id==='world-mycelium' ? '<span class="org-card-links" style="gap:3px;margin-top:4px;flex-wrap:nowrap;max-width:none">' + [['Spores','\u273f'],['Canvas','\u25a6'],['Loam','\u2699'],['MCP','\u26a1'],['Backlog','\u25a4']].map(function(l){return '<span class="org-link" title="' + l[0] + '" style="text-decoration:none;font-size:12px;line-height:1;padding:2px 5px;border:1px solid rgba(124,199,255,.35);border-radius:999px;background:rgba(6,12,18,.55)">' + l[1] + '</span>';}).join('') + '</span>' : '')
      + '</span>' + (n.project ? '<span style="position:absolute;top:-10px;right:-10px;z-index:5;display:inline-flex;align-items:center;justify-content:center;min-width:15px;height:15px;padding:0 4px;border-radius:999px;background:#ff3b30;color:#fff;font-size:10px;font-weight:800;line-height:1">' + esc(n.project) + '</span>' : '') + '<span class="dot ' + stateClass(n.state) + '"></span></div>';
  }
  function orgChart(spec) {
    var nodes = Array.isArray(spec.nodes) ? spec.nodes : [];
    if (!nodes.length) return '<div class="empty">no agents</div>';
    var colors = {'agora-one':'#68e2c7','studio':'#f5c542','pris':'#7cc7ff','batty':'#c792ea','boat':'#ff9e64','titan':'#ff7c7c','fleet':'#8a94a6'}, byId = {}, kids = {};
    nodes.forEach(function (n) {
      if (String(n.detail || '').indexOf('org|') === 0) {
        var f = String(n.detail).split('|');
        n.parent = f[1] || null; n.kind = f[2] || n.kind; n.description = f[3] || '';
        n.project = f[4] || ''; n.host = f[5] || ''; n.ping = f[6] || '';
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
    var people = nodes.filter(function(n){return n.kind==='person';});
    var root = byId['avery'], muse = byId['muse'];
    var worlds = nodes.filter(function(n){return String(n.id).indexOf('world-')===0;});
    var hermes = byId['hermes'];
    function card(n){ return n ? orgCard(n, colors) : ''; }
    // Person + chief-of-staff pairs flanking Avery (Avery 23:50):
    // left: James Wagar+Hermes pair, James Merrill, John Calloway;
    // right: Nick, Duncan. Pair = person card with agent card tucked under.
    var meetingGuests = nodes.filter(function(n){return n.host && n.state==='good' && n.id!=='avery' && n.id!=='muse' && (n.kind==='person'||n.kind==='agent');});
    var inMeeting = {}; meetingGuests.forEach(function(n){inMeeting[n.id]=true;});
    function pair(personId, agentNode) {
      var p = byId[personId]; if (!p || inMeeting[personId]) return '';
      return '<div class="org-pair">' + card(p)
        + (agentNode ? '<div class="org-pair-agent">' + card(agentNode) + '</div>' : '')
        + '</div>';
    }
    var blockers = nodes.filter(function(n){return String(n.id).indexOf('blocker-')===0;});
    var directorsRow = nodes.filter(function(n){return String(n.id).indexOf('director-')===0 || String(n.id).indexOf('agent-')===0 || n.id==='agents-total';});
    var desktopsOnly = spec.id === 'desktops-diagram';
    var flank = desktopsOnly
      ? '<div style="display:flex;flex-direction:column;align-items:stretch;justify-content:center;height:100%;gap:6px;overflow:hidden;padding:6px 10px;zoom:.68;box-sizing:border-box">'
        + '<div style="display:flex;flex-direction:row;gap:8px;flex-wrap:wrap;justify-content:flex-end">' + worlds.map(worldCard).join('') + '</div>'
        + (blockers.length ? '<div class="org-blockers">' + blockers.map(function(b){
            return '<span class="org-blocker-chip">\u26a0 ' + esc(b.label) + (b.description ? ' · ' + esc(b.description) : '') + '</span>';
          }).join('') + '</div>' : '')
        + (directorsRow.length ? '<div style="display:flex;flex-direction:row;gap:5px;flex-wrap:wrap;justify-content:flex-end;zoom:.7">' + directorsRow.map(card).join('') + '</div>' : '')
        + '</div>'
      : '<div style="display:flex;flex-direction:column;align-items:stretch;justify-content:flex-start;height:100%;gap:5px;zoom:.84;overflow:hidden;padding:10px 14px;box-sizing:border-box">'
      + '<div style="display:flex;flex-direction:row;align-items:flex-start;gap:6px;width:100%;padding:0 2px;box-sizing:border-box;justify-content:flex-end;margin-left:auto">'
      + '<div style="display:flex;flex-direction:column;gap:10px;align-items:flex-end">'
      + pair('james-wagar', hermes) + pair('james-merrill', null) + pair('john-calloway', null) + '</div>'
      + '<div style="display:flex;flex-direction:column;align-items:center;gap:10px">' + pair('ben-jacqmotte', null) + card(root) + meetingGuests.map(card).join('') + card(muse) + '</div>'
      + '<div style="display:flex;flex-direction:column;gap:10px;align-items:flex-end">'
      + pair('nick', null) + pair('duncan', byId['instinct']) + '</div></div>'
      + '<div style="display:flex;flex-direction:row;gap:6px;justify-content:flex-end;width:100%;padding:0 14px;box-sizing:border-box;opacity:.92;zoom:.8">' + pair('mike-yeung', null) + pair('brian-leslie', null) + pair('hugo', null) + pair('jacob', null) + '</div>'
      + (directorsRow.length ? '<div style="display:flex;flex-direction:row;gap:5px;flex-wrap:wrap;justify-content:flex-end;width:100%;padding:0 14px;box-sizing:border-box;zoom:.62">' + directorsRow.map(card).join('') + '</div>' : '')
      + '</div>';
    var zoomIcons = window.__orgZoomIcons != null ? !!window.__orgZoomIcons : !!(root && /zoom:icons/.test(root.description || ''));
    var out = '<style>@keyframes orgLivePulse{0%,100%{box-shadow:0 0 0 1px rgba(104,226,199,.32),0 0 5px rgba(104,226,199,.16)}50%{box-shadow:0 0 0 2px rgba(104,226,199,.45),0 0 9px rgba(104,226,199,.26)}}'
      + (['avery','muse'].concat(meetingGuests.map(function(n){return n.id;})).map(function(id){return '[data-org-id="'+id+'"]';}).join(',') + '{animation:orgLivePulse 2.4s ease-in-out infinite}')
      + '.org-zoom-icons .org-label,.org-zoom-icons .org-desc,.org-zoom-icons .org-sub{display:none}'
      + '.org-zoom-icons .org-icon{width:44px;height:44px;font-size:18px}'
      + '.org-zoom-icons .org-card{padding:8px}.org-offline{opacity:.52;animation:none!important;box-shadow:none!important}.org-offline .dot{background:#5f7285!important;box-shadow:none!important}</style>'
      + '<div class="org-chart' + (zoomIcons ? ' org-zoom-icons' : '') + '" id="org-chart-root" title="click: zoom icons/names" style="zoom:1;height:100%;cursor:pointer">' + ((root || worlds.length) ? flank : (kids['__root'] || []).map(function (r) { return branch(r, 0); }).join(''))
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

      var pingNode = nodes.filter(function(n){return n.ping;})[0];
      if (pingNode) {
        var parts = String(pingNode.ping).split('@'), targetId = parts[0], pingTs = parts[1] || '';
        if (window.__pingSeen !== pingTs) {
          window.__pingSeen = pingTs;
          var fromEl = document.querySelector('[data-org-id="' + pingNode.id + '"]');
          var toEl = document.querySelector('[data-org-id="' + targetId + '"]');
          if (fromEl && toEl) {
            var fr = fromEl.getBoundingClientRect(), tr = toEl.getBoundingClientRect();
            var dot = document.createElement('div');
            dot.className = 'org-ping-dot';
            dot.style.left = (fr.left + fr.width/2) + 'px'; dot.style.top = (fr.top + fr.height/2) + 'px';
            document.body.appendChild(dot);
            requestAnimationFrame(function(){
              dot.style.transform = 'translate(' + (tr.left + tr.width/2 - fr.left - fr.width/2) + 'px,' + (tr.top + tr.height/2 - fr.top - fr.height/2) + 'px)';
              dot.style.opacity = '0.15';
            });
            setTimeout(function(){ if (dot.parentNode) dot.parentNode.removeChild(dot); }, 1600);
            toEl.classList.add('org-pinged');
            setTimeout(function(){ toEl.classList.remove('org-pinged'); }, 1800);
          }
        }
      }
      window.__orgPrev = next;
      var oc = document.getElementById('org-chart-root');
      if (oc && !oc.__zoomBound) { oc.__zoomBound = true; oc.addEventListener('click', function(){ window.__orgZoomIcons = !window.__orgZoomIcons; if (state.envelope) window.__canvasMuRecv(state.envelope); }); }
    });
    return out;
  }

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

  var GLYPH_SVG = {
    '●':'<circle cx="8" cy="8" r="4" fill="currentColor"/>',
    '➤':'<path d="M2 8 L14 2 L9 14 L7 9 Z" fill="currentColor"/>',
    '◆':'<path d="M8 1 L15 8 L8 15 L1 8 Z" fill="currentColor"/>',
    '⑂':'<circle cx="4" cy="3" r="2" fill="none" stroke="currentColor" stroke-width="1.6"/><circle cx="4" cy="13" r="2" fill="none" stroke="currentColor" stroke-width="1.6"/><circle cx="12" cy="5" r="2" fill="none" stroke="currentColor" stroke-width="1.6"/><path d="M4 5 V11 M12 7 C12 10 7 9 5 11" fill="none" stroke="currentColor" stroke-width="1.6"/>',
    '◔':'<path d="M8 2 a5 5 0 0 1 5 5 c0 3 1 4 2 5 H1 c1-1 2-2 2-5 a5 5 0 0 1 5-5Z" fill="currentColor"/><circle cx="8" cy="14.5" r="1.4" fill="currentColor"/>',
    '◉':'<circle cx="8" cy="8" r="6" fill="none" stroke="currentColor" stroke-width="1.8"/><circle cx="8" cy="8" r="2.4" fill="currentColor"/>',
    '◐':'<circle cx="8" cy="8" r="6" fill="none" stroke="currentColor" stroke-width="1.8"/><path d="M8 2 a6 6 0 0 1 0 12 Z" fill="currentColor"/>',
    '✓':'<path d="M2 9 L6 13 L14 3" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"/>',
    '⚠':'<path d="M8 1 L15 14 H1 Z" fill="currentColor"/><rect x="7.2" y="6" width="1.6" height="4.5" fill="#0b141d"/><circle cx="8" cy="12.2" r="1" fill="#0b141d"/>',
    '⚙':'<circle cx="8" cy="8" r="2.6" fill="none" stroke="currentColor" stroke-width="2"/><path d="M8 1v3M8 12v3M1 8h3M12 8h3M3 3l2 2M11 11l2 2M13 3l-2 2M5 11l-2 2" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>',
    '◍':'<circle cx="5.5" cy="5" r="2.6" fill="currentColor"/><path d="M1 14c.6-2.8 2.3-4.2 4.5-4.2S9.4 11.2 10 14Z" fill="currentColor"/><circle cx="11.5" cy="5.8" r="2.2" fill="currentColor" opacity=".65"/><path d="M10.2 10.2c2.3-.3 4.2 1.1 4.8 3.8h-3.4c-.3-1.6-.8-2.9-1.4-3.8Z" fill="currentColor" opacity=".65"/>',
    '✆':'<path d="M3 2h3l1.5 4L5.8 8a11 11 0 0 0 4.2 4.2l2-1.7 4 1.5v3c0 .6-.4 1-1 1C8.5 15.6 2.4 9.5 2 3c0-.6.4-1 1-1Z" fill="currentColor"/>',
    '⎇':'<circle cx="4" cy="3" r="2" fill="none" stroke="currentColor" stroke-width="1.6"/><circle cx="4" cy="13" r="2" fill="none" stroke="currentColor" stroke-width="1.6"/><path d="M4 5 V11" stroke="currentColor" stroke-width="1.6"/>'
  };
  function glyphSvg(action) {
    var g = String(action || '').charAt(0);
    if (GLYPH_SVG[g]) return '<svg class="event-glyph" width="13" height="13" style="width:13px;height:13px;min-height:0;display:inline-block;vertical-align:-2px;margin-right:5px;color:#9ff3dc" viewBox="0 0 16 16" aria-hidden="true">' + GLYPH_SVG[g] + '</svg>' + esc(String(action).slice(1).trim());
    return esc(action);
  }
  var DEPT_COLORS = {'Mycelium':'#68e2c7','Legal':'#ff7c7c','Asset Library':'#f5c542','Devices':'#7cc7ff','Umie':'#c792ea'};
  function eventLog(spec) {
    var entries = Array.isArray(spec.entries) ? spec.entries : [];
    if (!entries.length) return '<div class="empty">no events</div>';
    var live = null, blockers = [], rows = [], todos = [], ondeck = [];
    entries.forEach(function (e) {
      var msg = String(e.message || '');
      if (msg.indexOf('ONDECK|') === 0) ondeck.push(e);
      else if (msg.indexOf('TODO|') === 0) todos.push(e);
      else if (msg.indexOf('LIVE') >= 0) live = e;
      else if (msg.indexOf('blocked') >= 0) { /* blockers: projects strip, not feed */ }
      else rows.push(e);
    });
    var html = '<div style="display:flex;flex-direction:column;height:100%;box-sizing:border-box;padding:2px 0">';
    html += '<div style="display:flex;flex-direction:row;align-items:stretch;gap:8px;margin-bottom:6px">';
    if (live) {
      var start = Date.parse(live.timestamp) || Date.now();
      html += '<div style="display:flex;flex-direction:row;align-items:center;gap:8px;padding:4px 10px;border-radius:999px;opacity:.95;min-height:32px;box-sizing:border-box;background:rgba(104,226,199,.12);border:1px solid rgba(104,226,199,.45);align-self:flex-start">'
        + '<span style="position:relative;width:34px;height:22px;flex:0 0 auto"><img src="' + IDENTITY_PHOTOS.avery + '" style="width:22px;height:22px;border-radius:50%;object-fit:cover;position:absolute;left:0;top:0"><img src="' + IDENTITY_PHOTOS.muse + '" style="width:22px;height:22px;border-radius:50%;object-fit:cover;position:absolute;left:13px;top:0;border:1px solid #0b0f14"></span>'
        + '<span style="width:7px;height:7px;border-radius:50%;background:#ff5c5c;box-shadow:0 0 6px #ff5c5c"></span>'
        + '<span class="live-elapsed" data-start="' + start + '" style="font-variant-numeric:tabular-nums;color:#d7e3ee;font-size:13px">0:00</span></div>'
        + '<style>@keyframes livepulse{0%,100%{opacity:1;transform:scale(1)}50%{opacity:.45;transform:scale(.72)}}</style>';
    }
    if (ondeck.length) {
      var chips = ondeck.slice(0,4).map(function(e,i){
        var op = String(e.message).split('|');
        var ostart = Date.parse(op[1]) || Date.now();
        var mins = Math.round((ostart - Date.now()) / 60000);
        var when = mins < 60 ? mins + 'm' : mins < 1440 ? Math.round(mins/60) + 'h' : Math.round(mins/1440) + 'd';
        var initials = (op[2]||'?').split(/[ +]+/).filter(Boolean).map(function(w){return w[0]}).join('').slice(0,3).toUpperCase();
        var slug=(op[2]||'').split(' + ')[0].toLowerCase().replace(/[^a-z]+/g,'-');
        var ph=IDENTITY_PHOTOS[slug]||IDENTITY_PHOTOS[slug.split('-')[0]];
        var av=ph?'<img src="'+ph+'" style="width:22px;height:22px;border-radius:50%;object-fit:cover">':'<span style="width:22px;height:22px;border-radius:50%;display:inline-flex;align-items:center;justify-content:center;font-size:9px;font-weight:800;background:rgba(124,199,255,.2);color:#7cc7ff">'+esc(initials)+'</span>';
        return '<span title="' + esc((op[2]||'') + ' \u00b7 ' + (op[3]||'')) + '" style="display:inline-flex;align-items:center;gap:5px;opacity:' + (i? .65:1) + '">' + av + '<span style="font-size:13px;color:#7cc7ff;font-variant-numeric:tabular-nums">' + when + '</span></span>';
      }).join('<span style="color:#41566b">\u203a</span>');
      var fp=String(ondeck[0].message).split('|');
      var fname=(fp[2]||'').split(' + ').map(function(n){return n.split(' ')[0]}).join(' + ');
      html += '<div style="display:flex;flex-direction:column;gap:2px"><div style="display:flex;align-items:center;gap:7px;padding:4px 12px;border-radius:999px;border:1px solid rgba(124,199,255,.35);background:rgba(124,199,255,.07);min-height:32px;box-sizing:border-box"><span style="font-size:11px;font-weight:800;letter-spacing:.08em;color:#7cc7ff">next up</span>' + chips + '</div>'
        + '<div style="padding:0 12px;font-size:13px;color:#d7e3ee;white-space:nowrap;overflow:hidden;text-overflow:ellipsis">' + esc(fname) + ' \u00b7 ' + esc(fp[3]||'') + '</div></div>';
    }
    html += '</div>';
    if (todos.length) {
      // Avery Dec 21 00:39-40: dense, muted (no gold attention grab),
      // useful detail, reply-age pressure bar grows with days waiting.
      html += '<div style="flex:0 0 auto;margin-bottom:5px;padding:4px 8px;border:1px solid rgba(139,152,165,.28);border-radius:8px;background:rgba(139,152,165,.05)">'
        +  '<div style="font-size:10px;font-weight:800;letter-spacing:.1em;color:#8b98a5;margin-bottom:2px">NEEDS AVERY</div>'
        + todos.slice(0,6).map(function(e){ var p=String(e.message).split('|');
            var wait=parseInt(String(p[1]||'').replace('wait:',''))||0;
            var pressure=wait?Math.min(100,wait*14):0;
            var wcol=wait>=5?'#ff7c7c':wait>=3?'#f5c542':'#68e2c7';
            return '<div style="display:flex;align-items:center;gap:6px;padding:1px 0;font-size:12px;color:#d7e3ee;line-height:1.35">'
              + '<span style="width:10px;height:10px;border:1.4px solid #5f7285;border-radius:2px;flex:0 0 auto"></span>'
              + '<span style="flex:1 1 auto;white-space:nowrap;overflow:hidden;text-overflow:ellipsis">' + ((p[4]||'').charAt(0)==='\u21a9' ? '<span style="color:#68e2c7">\u21a9</span> <b>' + esc((p[4]||'').slice(2)) + '</b>' : esc(p[4]||'')) + '</span>'
              + (wait ? '<span style="flex:0 0 54px;height:4px;border-radius:2px;background:rgba(139,152,165,.25);overflow:hidden"><span style="display:block;height:100%;width:'+pressure+'%;background:'+wcol+'"></span></span><span style="font-size:11px;color:'+wcol+';white-space:nowrap;font-variant-numeric:tabular-nums">'+wait+'d waiting</span>' : '')
              + (p[2] ? '<span style="font-size:10px;color:#8b98a5;white-space:nowrap">' + esc(p[2]) + '</span>' : '') + '</div>'; }).join('')
        + '</div>';
    }
    // Avery Dec 21 00:45: feed arrivals animate once (Unibus feel-live,
    // never stopped), no replay on refresh -- seen-set keyed by item.
    if (!window.__feedSeen) { window.__feedSeen = {}; window.__feedSeeded = false; }
    html += '<style>@keyframes feedIn{0%{opacity:0;transform:translateY(-8px);background:rgba(104,226,199,.22)}60%{opacity:1;background:rgba(104,226,199,.10)}100%{opacity:1;transform:none;background:transparent}}.feed-new{animation:feedIn 1.6s ease-out both;border-radius:6px}</style>';
    var groups=[], byActor={};
    rows.slice(0, 14).forEach(function (e) {
      var msg=String(e.message||''), bar=msg.indexOf('|');
      var actor=bar>0?msg.slice(0,bar):'', action=bar>0?msg.slice(bar+1):msg;
      if (!byActor[actor]) { byActor[actor]={actor:actor,items:[]}; groups.push(byActor[actor]); }
      byActor[actor].items.push({action:action,timestamp:e.timestamp});
    });
    html += '<div style="flex:1 1 auto;overflow:hidden">' + groups.map(function (g) {
      var actor=g.actor, dept='', at=actor.indexOf('@');
      if (at>0) { dept=actor.slice(at+1); actor=actor.slice(0,at); }
      var color=DEPT_COLORS[dept]||actorColor(dept||actor), avatar;
      if (actor==='Avery') avatar='<img src="'+IDENTITY_PHOTOS.avery+'" style="width:20px;height:20px;border-radius:50%;object-fit:cover;flex:0 0 auto">';
      else if (actor==='Muse') avatar='<img src="'+IDENTITY_PHOTOS.muse+'" style="width:20px;height:20px;border-radius:50%;object-fit:cover;flex:0 0 auto">';
      else avatar='<span style="width:20px;height:20px;border-radius:50%;flex:0 0 auto;display:inline-flex;align-items:center;justify-content:center;font-size:9px;font-weight:800;background:'+color+'26;color:'+color+'">'+esc(actor.slice(0,3).toUpperCase())+'</span>';
      var head='<div style="display:flex;flex-direction:row;align-items:center;gap:6px;padding:2px 6px 0;width:100%;box-sizing:border-box;border-left:3px solid '+color+';background:linear-gradient(90deg,'+color+'14,transparent 55%)">'
        +avatar+'<span style="font-weight:800;color:'+color+';font-size:13px">'+esc(actor)+'</span>'
        +(g.items.length>1?'<span style="font-size:11px;color:#8a9cae">'+g.items.length+' things</span>':'')
        +'<span style="flex:1 1 auto"></span><span style="font-size:12px;color:#8a9cae;font-variant-numeric:tabular-nums">'+esc(relTime(g.items[0].timestamp))+'</span></div>';
      var subs=g.items.map(function (it) {
        var fkey=g.actor+'|'+String(it.action||'').slice(0,64);
        var isNew=window.__feedSeeded && !window.__feedSeen[fkey];
        window.__feedSeen[fkey]=1;
        var newCls=isNew?' feed-new':'';
        var g0=String(it.action||'').charAt(0);
        if (g0==='\u2706' || g0==='\u25cd') {
          // Conversation card (Avery Dec 21 00:40): icon, face, name,
          // duration; less dense, outcomes follow beneath in group.
          var txt=String(it.action).slice(1).trim();
          var chPart='', outPart='';
          var chSplit=txt.split(' ||ch|| ');
          if (chSplit.length>1) { txt=chSplit[0]; chPart=chSplit.slice(1).join(' ||ch|| '); }
          var outSplit=(chPart||txt).split(' ||out|| ');
          if (outSplit.length>1) { outPart=outSplit.slice(1).join(' ||out|| '); if (chPart) chPart=outSplit[0]; else txt=outSplit[0]; }
          var chapters=chPart?chPart.split(' ;; ').filter(Boolean):[];
          var outcomes=outPart?outPart.split(' ;; ').filter(Boolean):[];
          var dur=(txt.match(/\((\d+h\d+m|\d+m)\)/)||[])[1]||'';
          var who=txt.indexOf('with Muse')>=0?'Avery + Muse':actor;
          var title=txt.replace(/^talked with Muse \u00b7 /,'').replace(/^had a (conversation|call) \u00b7 /,'').replace(/\s*\(\d+h?\d*m\)$/,'');
          var agenda='';
          if (chapters.length) agenda += '<span style="display:block;margin-top:3px;font-size:11px;color:#7d93a8;line-height:1.35">'
            + chapters.slice(-4).map(function(c,i){return esc((chapters.length>4?chapters.length-3+i:i+1)+'. '+c)}).join(' \u203a ')
            + (chapters.length>4?' <span style="opacity:.6">+'+(chapters.length-4)+' earlier</span>':'') + '</span>';
          if (outcomes.length) agenda += '<span style="display:block;margin-top:4px;font-size:11px;color:#a9c6bb;line-height:1.35">'
            + outcomes.slice(0,3).map(function(o){return glyphSvg(o.replace('captured on to-do list: ',''))}).join('<br>') + '</span>';
          var face='<img src="'+IDENTITY_PHOTOS.avery+'" style="width:24px;height:24px;border-radius:50%;object-fit:cover;flex:0 0 auto">'
            +(who.indexOf('Muse')>=0?'<img src="'+IDENTITY_PHOTOS.muse+'" style="width:24px;height:24px;border-radius:50%;object-fit:cover;flex:0 0 auto;margin-left:-8px;border:2px solid #0a141f">':'');
          return '<div class="'+newCls.trim()+'" style="display:flex;flex-direction:row;align-items:flex-start;gap:8px;padding:5px 8px;margin:2px 0 2px 14px;width:calc(100% - 14px);box-sizing:border-box;border:1px solid rgba(124,199,255,.3);border-radius:10px;background:rgba(124,199,255,.06)">'
            +'<span style="flex:0 0 auto;color:#7cc7ff">'+glyphSvg(it.action).split('</svg>')[0]+'</svg></span>'+face
            +'<span style="flex:1 1 auto;min-width:0"><span style="display:block;font-size:14px;font-weight:700;color:#eef4f8;white-space:nowrap;overflow:hidden;text-overflow:ellipsis">'+esc(who)+(dur?' \u00b7 '+esc(dur):'')+'</span>'
            +'<span style="display:block;font-size:12px;color:#8b98a5;white-space:nowrap;overflow:hidden;text-overflow:ellipsis">'+esc(title)+'</span>'+agenda+'</span>'
            +'</div>';
        }
        return '<div class="'+newCls.trim()+'" style="display:flex;flex-direction:row;align-items:center;gap:6px;padding:0 6px 0 32px;width:100%;box-sizing:border-box;border-left:3px solid '+color+'">'
          +'<span style="flex:1 1 auto;min-width:0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;font-size:13px;color:#d7e3ee;line-height:1.3">'+glyphSvg(it.action)+'</span>'
          +'</div>';
      }).join('');
      return head+subs;
    }).join('') + '</div>';
    window.__feedSeeded = true;
    return html + '</div>';
  }
  setInterval(function () {
    document.querySelectorAll('.live-elapsed').forEach(function (el) {
      var s = Math.max(0, Math.floor((Date.now() - Number(el.getAttribute('data-start'))) / 1000));
      el.textContent = Math.floor(s / 60) + ':' + String(s % 60).padStart(2, '0');
    });
  }, 1000);
  function mapSvg(spec) {
    var nodes = Array.isArray(spec.nodes) ? spec.nodes : [];
    if (!nodes.length) return '<div class="empty">no map nodes</div>';
    var W = 800, H = 420, pad = 54;
    var pos = {};
    nodes.forEach(function (n, i) {
      var angle = (i / nodes.length) * Math.PI * 2 - Math.PI / 2;
      var ring = i % 2 === 0 ? 1 : 0.62;
      pos[n.id] = { x: W / 2 + Math.cos(angle) * (W / 2 - pad) * ring * 0.9,
                    y: H / 2 + Math.sin(angle) * (H / 2 - pad) * ring };
    });
    var links = Array.isArray(spec.links) ? spec.links : (Array.isArray(spec.edges) ? spec.edges : []);
    var lines = links.map(function (l) {
      var a = pos[l.from], b = pos[l.to];
      if (!a || !b) return '';
      var mx = ((a.x + b.x) / 2).toFixed(1), my = ((a.y + b.y) / 2 - 6).toFixed(1);
      return '<line x1="' + a.x.toFixed(1) + '" y1="' + a.y.toFixed(1) + '" x2="' + b.x.toFixed(1) + '" y2="' + b.y.toFixed(1) + '" stroke="' + colorState(l.state) + '" stroke-width="3" opacity="0.8"/>'
        + (l.label ? '<text x="' + mx + '" y="' + my + '" text-anchor="middle" fill="#8b98a5" font-size="14">' + esc(l.label) + '</text>' : '');
    }).join('');
    var dots = nodes.map(function (n) {
      var p = pos[n.id];
      var heat = Math.max(0, Math.min(1, Number(n.heat != null ? n.heat : (n.activity != null ? n.activity : 0.5))));
      var r = (16 + heat * 14).toFixed(1);
      return '<circle cx="' + p.x.toFixed(1) + '" cy="' + p.y.toFixed(1) + '" r="' + r + '" fill="' + colorState(n.state) + '" opacity="0.9" stroke="#0a0e13" stroke-width="3"/>'
        + '<text x="' + p.x.toFixed(1) + '" y="' + (p.y + Number(r) + 22).toFixed(1) + '" text-anchor="middle" fill="#e6edf3" font-size="18" font-weight="650">' + esc(n.label || n.id) + '</text>'
        + (n.detail ? '<text x="' + p.x.toFixed(1) + '" y="' + (p.y + Number(r) + 43).toFixed(1) + '" text-anchor="middle" fill="#8b98a5" font-size="14">' + esc(n.detail) + '</text>' : '');
    }).join('');
    return '<div class="map-wrap"><svg viewBox="0 0 ' + W + ' ' + H + '" preserveAspectRatio="xMidYMid meet">' + lines + dots + '</svg></div>';
  }
  function tableHtml(spec) {
    var cols = Array.isArray(spec.columns) ? spec.columns : [];
    var rows = Array.isArray(spec.rows) ? spec.rows : [];
    if (!cols.length && !rows.length) return '<div class="empty">no rows</div>';
    var tpl = 'grid-template-columns:repeat(' + Math.max(1, cols.length || 1) + ',minmax(0,1fr));';
    var html = '<div class="table-grid" style="' + tpl + '">';
    cols.forEach(function (c) { html += '<div class="table-cell table-head">' + esc(c) + '</div>'; });
    rows.forEach(function (r) {
      (Array.isArray(r) ? r : [r]).forEach(function (c) { html += '<div class="table-cell">' + esc(c) + '</div>'; });
    });
    return html + '</div>';
  }
  function heatmapHtml(spec) {
    var rows = Array.isArray(spec.rows) ? spec.rows : [];
    var cols = Array.isArray(spec.columns) ? spec.columns : [];
    var values = Array.isArray(spec.values) ? spec.values : [];
    if (!rows.length || !values.length) return '<div class="empty">no heatmap data</div>';
    var max = 1;
    values.forEach(function (row) { (Array.isArray(row) ? row : []).forEach(function (v) { max = Math.max(max, Math.abs(Number(v) || 0)); }); });
    var html = '';
    values.forEach(function (row, ri) {
      html += '<div class="heat-row" style="grid-template-columns:78px repeat(' + Math.max(1, cols.length) + ',minmax(0,1fr));">'
        + '<span class="span-label">' + esc(rows[ri] || ri) + '</span>';
      (Array.isArray(row) ? row : []).forEach(function (v) {
        var intensity = Math.min(1, Math.max(0, (Number(v) || 0) / max));
        html += '<span class="heat-cell" style="background:rgba(47,111,237,' + (0.18 + intensity * 0.78).toFixed(2) + ')">' + esc(v) + '</span>';
      });
      html += '</div>';
    });
    return html;
  }
  function renderBody(widget) {
    var spec = widget.spec || {};
    var schema = String(spec.schema || '');
    var kind = String(spec.kind || '');
    var title = String(spec.title || spec.name || widget.id || '');
    if (schema === 'soil.mu.plot.v1') return plotSvg(kind, spec);
    if (schema === 'soil.mu.status_list.v1' || kind === 'status_list') return statusList(spec.nodes, title);
    if (kind === 'debug_overlay') return '';
    if (kind === 'time_series') return plotSvg(spec.kind === 'bars' ? 'bars' : 'line', spec);
    if (kind === 'ranked_bar') return rankedBars(spec.bars, spec.unit);
    if (kind === 'metric_board') return metricBoard(spec);
    if (kind === 'stat') {
      return '<div class="stat-label">' + esc(spec.label || '') + '</div><div class="stat-big">' + esc(spec.value)
        + '<span style="font-size:18px">' + esc(spec.unit || '') + '</span></div>';
    }
    if (kind === 'gauge') {
      var pct = Math.max(0, Math.min(100, Number(spec.value) || 0));
      return '<div class="stat-label">' + esc(spec.label || 'gauge') + '</div><div class="stat-big">' + esc(spec.value) + '%</div>'
        + '<div class="kpi-track" style="height:12px"><div class="kpi-fill" style="width:' + pct + '%"></div></div>';
    }
    if (kind === 'span_timeline') return spanTimeline(spec);
    if (kind === 'state_timeline') return stateTimeline(spec);
    if (kind === 'dag_graph') return commitTree(spec);
    if (kind === 'org_chart' || (spec.nodes && spec.nodes[0] && String(spec.nodes[0].detail || '').indexOf('org|') === 0)) return orgChart(spec);
    if (kind === 'network_topology' || kind === 'neural_graph') return mapSvg(spec);
    if (kind === 'media_card' || kind === 'image' || kind === 'file_preview') return mediaCard(spec);
    if (kind === 'table') return tableHtml(spec);
    if (kind === 'heatmap') return heatmapHtml(spec);
    if (kind === 'event_log') return eventLog(spec);
    if (typeof spec.body === 'string' && spec.body.indexOf('data:image/') === 0) {
      var cap = String(spec.caption || spec.album || '');
      return '<div class="media-card"><img class="media-img" src="' + spec.body + '" alt="preview">'
        + (cap ? '<div class="media-caption">' + esc(cap) + '</div>' : '') + '</div>';
    }
    if ((spec.renderer === 'mu-ssr' || String((spec.data&&spec.data.detail)||'').indexOf('renderer:mu-ssr')>=0) && typeof spec.body === 'string') {
      return '<div class="mu-ssr">' + spec.body + '</div>';
    }
    if (kind === 'rich_card' || typeof spec.body === 'string') {
      var fmt = String(spec.format || 'markdown');
      if (fmt === 'diff') {
        return '<div class="card-body">' + String(spec.body || '').split('\n').map(function (line) {
          var cls = line.charAt(0) === '+' ? ' diff-add' : (line.charAt(0) === '-' ? ' diff-del' : '');
          return '<span class="diff-line' + cls + '">' + esc(line) + '</span>';
        }).join('') + '</div>';
      }
      if (fmt === 'code') return '<div class="card-body"><pre class="code-block"><code>' + esc(spec.body || '') + '</code></pre></div>';
      return '<div class="card-body">' + mdToHtml(spec.body || '', title) + '</div>';
    }
    if (kind === 'clock' && spec.mode === 'analog') {
      // Actual preserved-clock widget: old analog face, cream/serif.
      var ticks = '', nums = [[50,25,'12'],[78,54,'3'],[50,85,'6'],[22,54,'9']], i;
      for (i = 0; i < 12; i++) ticks += '<line x1="50" y1="' + (i % 3 ? 9 : 7) + '" x2="50" y2="' + (i % 3 ? 13 : 15) + '" stroke="#2b2118" stroke-width="' + (i % 3 ? 1.6 : 3) + '" transform="rotate(' + i * 30 + ' 50 50)"/>';
      var numSvg = nums.map(function (n) { return '<text x="' + n[0] + '" y="' + n[1] + '" text-anchor="middle" font-size="13" font-family="Georgia,serif" fill="#2b2118">' + n[2] + '</text>'; }).join('');
      var det = String((spec.data && spec.data.detail) || '');
      var mus = (det.match(/music:([^|]+)\|(.+?)( data:| debug:| annotate:|$)/) || []);
      return '<div style="height:100%;display:flex;flex-direction:row;align-items:center;gap:8px;padding:0 4px">'
        + '<svg viewBox="0 0 100 100" style="width:54px!important;height:54px!important;min-height:0!important;flex:0 0 auto">'
        + '<circle cx="50" cy="50" r="47" fill="#f3ead8" stroke="#8a6d3b" stroke-width="3"/>' + ticks + numSvg
        + '<line data-hand="hour" x1="50" y1="54" x2="50" y2="29" stroke="#2b2118" stroke-width="5" stroke-linecap="round"/>'
        + '<line data-hand="minute" x1="50" y1="55" x2="50" y2="17" stroke="#2b2118" stroke-width="3.2" stroke-linecap="round"/>'
        + '<line data-hand="second" x1="50" y1="58" x2="50" y2="13" stroke="#c0392b" stroke-width="1.5" stroke-linecap="round"/>'
        + '<circle cx="50" cy="50" r="3.2" fill="#2b2118"/></svg>'
        + (mus.length ? '<div style="min-width:0"><div style="font-size:13px;font-weight:750;white-space:nowrap;overflow:hidden;text-overflow:ellipsis">♪ ' + esc(mus[1]) + '</div>'
          + '<div style="font-size:10.5px;color:#8b98a5;white-space:nowrap;overflow:hidden;text-overflow:ellipsis">' + esc(mus[2]) + '</div>'
          + '<div style="display:flex;gap:10px;font-size:12px;margin-top:4px;color:#c8d6e2"><span>|◀</span><span>❚❚</span><span>▶|</span></div>'
          + '</div>' : '')
        + '</div>';
    }
    if (kind === 'clock') return '<div class="clock-big" id="clock-big">--:--:--</div>';
    if (kind === 'text') return '<div class="card-body">' + mdToHtml(spec.text || '', title) + '</div>';
    if (kind === 'signal_view') {
      var panel = (spec.frame && spec.frame.panel) || {};
      var items = Array.isArray(panel.items) ? panel.items : [];
      if (items.length) return statusList(items.map(function (i) { return { label: i.label || i.title || i.id, detail: i.detail || '', state: i.state }; }), title);
      return '<div class="card-body">' + mdToHtml(panel.headline || panel.body || spec.title || 'signal view', title) + '</div>';
    }
    return '<div class="empty">Unavailable</div>';
  }

  function applySizeClasses(tile) {
    if (!tile) return;
    var w = window.innerWidth || tile.clientWidth || 0;
    var h = window.innerHeight || tile.clientHeight || 0;
    var cls = [];
    if (w > h * 1.7) cls.push('tile-wide');
    if (h < 240) cls.push('tile-short');
    if (w >= 700 || h >= 500) cls.push('tile-large');
    if (w >= 900 && h >= 480) cls.push('tile-hero');
    if (w < 520 || h < 300) cls.push('tile-small');
    if (state.focused) cls.push('focused');
    tile.className = cls.join(' ');
  }


  var dbg={frames:0,fps:0,last:performance.now(),envBytes:0,envAt:0,bw:0,rafOn:false};
  // F3 perf (Avery Dec 21 02:17 PT): no perpetual rAF in every tile;
  // frame counting runs only while the debug overlay is on.
  function rafLoop(){ if(!dbg.rafOn) return; dbg.frames++; var now=performance.now();
    if(now-dbg.last>=1000){ dbg.fps=Math.round(dbg.frames*1000/(now-dbg.last)); dbg.frames=0; dbg.last=now; }
    requestAnimationFrame(rafLoop); }
  function setRaf(on){ if(on&&!dbg.rafOn){ dbg.rafOn=true; dbg.frames=0; dbg.last=performance.now(); requestAnimationFrame(rafLoop); }
    else if(!on) dbg.rafOn=false; }
  function debugOn(spec){
    var detail=String((spec.data&&spec.data.detail)||'');
    return state.debug!==undefined?state.debug:(detail.indexOf('debug:off')<0);
  }
  // Canvas edit/annotation mode (Avery Dec 21 01:00): index badges are
  // annotation, shown only while editing. F2 toggles in-tile; voice via
  // annotate_mode.py -> detail token annotate:on|off. Default on.
  function annotateOn(spec){
    var detail=String((spec.data&&spec.data.detail)||'');
    if(state.badges!==undefined) return state.badges;
    return detail.indexOf('annotate:off')<0;
  }
  function isDebugOverlay(spec){
    return spec.kind==='debug_overlay'||(state.widget&&state.widget.id==='debug-overlay');
  }
  function debugOverlay(spec){
    var el=document.getElementById('debug'); if(!el) return;
    var tile=document.getElementById('tile');
    var overlay=isDebugOverlay(spec);
    if(tile) tile.classList.toggle('debug-overlay',overlay);
    var on=debugOn(spec);
    var prov=document.getElementById('provenance');
    if(prov) prov.style.display=(!overlay&&annotateOn(spec)&&prov.textContent)?'':'none'; // annotation badges: F2/voice toggle, independent of F3
    if(!overlay){ setRaf(false); el.style.display='none'; return; }
    if(!on){ setRaf(false); if(el.style.display!=='none'){ el.classList.add('clip'); setTimeout(function(){ el.style.display='none'; el.classList.remove('clip'); },130); } return; }
    var detail=String((spec.data&&spec.data.detail)||'');
    var heap=(performance.memory&&performance.memory.usedJSHeapSize)?Math.round(performance.memory.usedJSHeapSize/1048576)+' MB':'n/a';
    var tok=(detail.match(/tok:([0-9.]+)/)||[])[1]||'-';
    var tiles=(detail.match(/tiles:(\d+)/)||[])[1]||'-';
    var js=(detail.match(/\bjs:(\d+)/)||[])[1]||'-';
    var soil=(detail.match(/soil:(\d+)/)||[])[1]||'-';
    var env=state.envelope||{};
    var frameMs=dbg.fps?Math.round(1000/Math.max(dbg.fps,1)):0;
    var lines='<span class="dbg-head">Canvas F3</span> rev '+(env.revision!=null?env.revision:'-')+'\n'
      +dbg.fps+' fps ('+frameMs+' ms frame)\n'
      +'RAM heap: '+heap+'\n'
      +'BW: '+(dbg.bw?Math.round(dbg.bw/102.4)/10+' KB/s':'-')+'  env '+(dbg.envBytes?Math.round(dbg.envBytes/102.4)/10+' KB':'-')+'\n'
      +'tok/s: '+tok+'\n'
      +'tiles: '+tiles+'  JS '+js+'  Soil '+soil+'\n'
      +'fleet: '+((detail.match(/fleet:(\d+)/)||[])[1]||'-')+' computers  agents '+((detail.match(/agents:(\d+)/)||[])[1]||'-')+'  dir '+((detail.match(/\bdir:(\d+)/)||[])[1]||'-')+'  desk '+((detail.match(/desk:(\d+)/)||[])[1]||'-')+'\n'
      +'blocked: '+((detail.match(/blk:(\d+)/)||[])[1]||'-')+'  backlog: '+((detail.match(/backlog:(\d+)/)||[])[1]||'-')+'\n'
      +'viewport: '+window.innerWidth+'x'+window.innerHeight+'  page '+(env.page_key||env.page_id||'-');
    var jsN=parseInt(js,10)||0, soilN=parseInt(soil,10)||0, tot=Math.max(jsN+soilN,1);
    var jsFrac=jsN/tot, C=2*Math.PI*22;
    var pie='<svg width="30" height="30" viewBox="0 0 58 58">'
      +'<circle cx="29" cy="29" r="22" fill="none" stroke="#68e2c7" stroke-width="11"/>'
      +'<circle cx="29" cy="29" r="22" fill="none" stroke="#f5c542" stroke-width="11" stroke-dasharray="'+(jsFrac*C).toFixed(1)+' '+C.toFixed(1)+'" transform="rotate(-90 29 29)"/>'
      +'</svg>\nJS '+jsN+' · Soil '+soilN;
    setRaf(true);
    el.innerHTML='<div class="dbg-col">'+lines+'</div><div class="dbg-col right">'+pie+'</div>';
    el.style.display='flex';
  }
  function render() {
    var env = state.envelope, widget = state.widget;
    var title = document.getElementById('title'), body = document.getElementById('body');
    var tile = document.getElementById('tile');
    if (!tile) return;
    applySizeClasses(tile);
    if (!env || !widget) return;
    var spec = widget.spec || {};
    var resolvedTitle = spec.kind === 'clock' ? '' : (spec.title || spec.name || widget.id);
    title.textContent = resolvedTitle;
    if (title.parentNode) title.parentNode.style.display = String(resolvedTitle).trim() ? '' : 'none';
    var prov = document.getElementById('provenance');
    if (prov) {
      var isMu = spec.renderer === 'mu-ssr' || spec.provenance === 'mu' || String((spec.data&&spec.data.detail)||'').indexOf('renderer:mu-ssr')>=0;
      // Avery Dec 21 00:53: semantic verbal reference index on every
      // card (A1 status, A2 needs, A3 feed, B1 org, B2 desktops);
      // JS tiles keep JS marker, Soil badge word replaced by index.
      var CARD_INDEX = {'status-card':'A1','todos-card':'A2','mru-list':'A3','agent-diagram':'B1','desktops-card':'B2'};
      var idx = CARD_INDEX[widget.id] || CARD_INDEX[spec.id] || '';
      // Titled cards carry their index in the title line (A2 beside
      // NEEDS AVERY, far right, same font) or need none: title is the
      // verbal reference. Suppress the bottom-corner badge there.
      var titled = widget.id==='mru-list' || widget.id==='todos-card' || widget.id==='agent-diagram' || widget.id==='status-card' || widget.id==='clock-card' || widget.id==='desktops-card' || String(resolvedTitle||'').trim().length>1;
      if(titled) idx='';
      // Honest badge (Avery Dec 21 01:13): never default to live.
      // Producer must declare data:live|mixed|fixture in detail;
      // undeclared = fixture. A1 mixed, A2 fixture, A3/B1/B2 mixed.
      var tag = (String((spec.data&&spec.data.detail)||'').match(/data:(live|mixed|fixture)/)||[])[1] || 'fixture';
      prov.textContent = idx ? (isMu ? tag + ' · ' + idx : 'JS · ' + tag + ' · ' + idx) : (titled ? '' : (isMu ? '' : 'JS · ' + tag)); // flipped: index outermost corner
      prov.className = isMu ? 'mu' : 'js';
      prov.title = (idx ? idx + ' ' : '') + (isMu ? 'Mu Soil SSR' : 'HTML/JS legacy tile program');
      prov.style.display = (!annotateOn(spec) || !prov.textContent) ? 'none' : '';
    }
    debugOverlay(spec);
    // No full refresh (Avery Dec 21 02:03 PT): unchanged spec keeps
    // its DOM/timers; only changed tiles repaint.
    var sig = '';
    try { sig = JSON.stringify(spec); } catch (e) {}
    if (sig && sig === state.lastSig && body.innerHTML) return;
    state.lastSig = sig;
    try {
      body.innerHTML = renderBody(widget);
    } catch (error) {
      body.innerHTML = '<div class="empty error-surface">Tile render failed: ' + esc(error && error.message ? error.message : String(error)) + '</div>';
    }
    // Mu SSR live tick (Avery Dec 21 01:02): wall clock + elapsed
    // h:mm:ss ticking seconds in Soil cards, renderer-driven.
    if (state.muTick) { clearInterval(state.muTick); clearTimeout(state.muTick); state.muTick = null; }
    var tickEls = body.querySelectorAll('[data-clock],[data-elapsed-start],[data-date],[data-hand],[data-remaining-end],[data-progress-end],[data-rel-ts]');
    if (tickEls.length) {
      var pad = function (n) { return (n < 10 ? '0' : '') + n; };
      var tick = function () {
        var now = new Date();
        Array.prototype.forEach.call(tickEls, function (el) {
          if (el.hasAttribute('data-clock'))
            el.textContent = pad(now.getHours()) + ':' + pad(now.getMinutes()) + ':' + pad(now.getSeconds());
          if (el.hasAttribute('data-date'))
            el.textContent = now.toLocaleDateString('en-US', { weekday: 'short', month: 'short', day: 'numeric' });
          if (el.hasAttribute('data-hand')) {
            var h = el.getAttribute('data-hand');
            var deg = h === 'hour' ? (now.getHours() % 12) * 30 + now.getMinutes() / 2
              : h === 'minute' ? now.getMinutes() * 6 + now.getSeconds() / 10
              : now.getSeconds() * 6;
            el.setAttribute('transform', 'rotate(' + deg + ' 50 50)');
          }
          if (el.hasAttribute('data-remaining-end')) {
            var end = Number(el.getAttribute('data-remaining-end'));
            if (end > 0) {
              var rem = Math.max(0, Math.round((end - now.getTime()) / 1000));
              var est = el.textContent.charAt(0) === '~' ? '~' : '';
              el.textContent = est + '-' + Math.floor(rem / 60) + ':' + pad(rem % 60);
            }
          }
          if (el.hasAttribute('data-progress-end')) {
            var pend = Number(el.getAttribute('data-progress-end'));
            var dur = Number(el.getAttribute('data-duration-ms'));
            if (pend > 0 && dur > 0) {
              var pct = Math.max(0, Math.min(100, 100 * (1 - (pend - now.getTime()) / dur)));
              el.style.width = pct.toFixed(1) + '%';
            }
          }
          if (el.hasAttribute('data-rel-ts')) {
            var rts = Number(el.getAttribute('data-rel-ts'));
            if (rts > 0) {
              var rs = Math.max(0, Math.floor((now.getTime() - rts) / 1000));
              // Granularity (Avery Dec 21 02:13 PT): 5s steps under
              // a minute, then minutes, then hours.
              el.textContent = rs < 60 ? Math.max(5, Math.floor(rs / 5) * 5) + 's ago'
                : rs < 3600 ? Math.floor(rs / 60) + 'm ago'
                : Math.floor(rs / 3600) + 'h ago';
            }
          }
          if (el.hasAttribute('data-elapsed-start')) {
            var start = Number(el.getAttribute('data-elapsed-start'));
            if (start > 0) {
              var sec = Math.max(0, Math.floor((now.getTime() - start) / 1000));
              el.textContent = Math.floor(sec / 3600) + ':' + pad(Math.floor(sec / 60) % 60) + ':' + pad(sec % 60);
            }
          }
        });
      };
      tick();
      // Align to the wall-clock second so hands/elapsed tick once a
      // second on the second, not whenever the tile happened to load.
      state.muTick = setTimeout(function(){ tick(); state.muTick = setInterval(tick, 1000); },
        1000 - (Date.now() % 1000) + 15);
    }
    if (spec.kind === 'clock') {
      var updateClock = function () {
        var el = document.getElementById('clock-big');
        if (el) el.textContent = new Date().toLocaleTimeString('en-US', { hour12: false });
      };
      updateClock();
      if (state.clockTimer) clearInterval(state.clockTimer);
      state.clockTimer = setInterval(updateClock, 1000);
    }
  }
  function sendIntent(action, target, params) {
    var env = state.envelope;
    if (!env) return;
    var intent = {
      schema: 'canvas.mu_surface.intent@1', contract_version: 1,
      project_id: env.project_id, page_id: env.page_id, page_key: env.page_key,
      action: action, target: target, params: params || {},
      request_id: 'tile-' + Date.now() + '-' + (++state.requestSeq)
    };
    try {
      if (window.CanvasMuBridge && typeof window.CanvasMuBridge.postIntent === 'function') {
        window.CanvasMuBridge.postIntent(JSON.stringify(intent));
      }
    } catch (error) { /* host records failures; no blind retry */ }
  }
  document.addEventListener('click', function (ev) {
    var el = ev.target && ev.target.closest ? ev.target.closest('[data-desktop]') : null;
    if (el) { el.classList.add('mu-opening');
      setTimeout(function(){ sendIntent('desktop.open', el.getAttribute('data-desktop'), {}); }, 320); }
  });
  window.__canvasMuRecv = function (env) {
    if (!env || env.schema !== 'canvas.mu_surface@1') return;
    var widgets = Array.isArray(env.widgets) ? env.widgets : [];
    if (!widgets.length) return;
    var _bytes=0; try{_bytes=JSON.stringify(env).length;}catch(e){}
    var _now=Date.now(); if(dbg.envAt&&_now>dbg.envAt) dbg.bw=_bytes*1000/(_now-dbg.envAt);
    dbg.envBytes=_bytes; dbg.envAt=_now;
    var _lb=document.getElementById('loadbar');
    if(_lb){ _lb.classList.remove('run'); void _lb.offsetWidth; _lb.classList.add('run'); }
    state.envelope = env;
    state.widget = widgets[0];
    render();
    if (typeof window.__canvasMuRendered === 'function') window.__canvasMuRendered(env.revision, env.delivery);
  };
  window.__canvasMuKey = function (name) {
    if (name === 'F3' || name === 'f3') { state.debug = state.debug === false ? true : false; render(); return; }
    if (name === 'F2' || name === 'f2') { state.badges = state.badges === false ? true : false; render(); return; }
    if (!state.envelope || !state.widget) return;
    if (name === 'ArrowRight' || name === 'ArrowDown' || name === 'ArrowLeft' || name === 'ArrowUp') {
      state.focused = true;
      render();
      sendIntent('focus', state.widget.id, { key: name });
    } else if (name === 'Enter') {
      sendIntent('action', 'page.overview', { key: name });
    }
  };
  window.__canvasMuState = function () {
    return { revision: state.envelope ? state.envelope.revision : null,
      delivery: state.envelope ? state.envelope.delivery : null,
      widget: state.widget ? state.widget.id : null,
      page: state.envelope ? state.envelope.page_id : null };
  };
  setInterval(function(){ if(state.widget) debugOverlay(state.widget.spec||{}); },1000);
  window.addEventListener('resize', function () { applySizeClasses(document.getElementById('tile')); });
  if (Array.isArray(window.__canvasMuQueue)) {
    var queued = window.__canvasMuQueue;
    window.__canvasMuQueue = [];
    queued.forEach(function (env) { window.__canvasMuRecv(env); });
  }
})();
