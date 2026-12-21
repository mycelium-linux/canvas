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

  function orgIcon(n) {
    var src = String(n.icon || '');
    if (src.indexOf('data:image/svg+xml') === 0 || src.indexOf('data:image/png') === 0)
      return '<img class="org-icon" src="' + esc(src) + '" alt="">';
    var mono = esc(String(n.label || '?').replace(/[^A-Za-z0-9]/g, '').slice(0, 2).toUpperCase() || '?');
    return '<span class="org-icon org-mono">' + mono + '</span>';
  }
  function orgCard(n) {
    var cls = stateClass(n.state);
    return '<div class="org-card org-' + esc(n.kind || 'agent') + '" data-org-id="' + esc(n.id) + '">'
      + orgIcon(n)
      + '<span class="org-main"><span class="org-label">' + esc(n.label || n.id) + '</span>'
      + '<span class="org-sub">' + esc([n.project, n.host].filter(Boolean).join(' · ')) + '</span></span>'
      + '<span class="dot ' + cls + '" title="' + esc(n.state || '') + '"></span></div>';
  }
  function orgChart(spec) {
    var nodes = Array.isArray(spec.nodes) ? spec.nodes : [];
    if (!nodes.length) return '<div class="empty">no agents</div>';
    var byId = {}, kids = {};
    nodes.forEach(function (n) { byId[n.id] = n; });
    nodes.forEach(function (n) {
      var p = (n.parent && byId[n.parent]) ? n.parent : '__root';
      (kids[p] = kids[p] || []).push(n);
    });
    function branch(n, depth) {
      var cs = kids[n.id] || [];
      var html = '<div class="org-branch depth' + depth + '">' + orgCard(n);
      if (cs.length) html += '<div class="org-kids">' + cs.map(function (c) { return branch(c, depth + 1); }).join('') + '</div>';
      return html + '</div>';
    }
    var roots = kids['__root'] || [];
    var out = '<div class="org-chart">' + roots.map(function (r) { return branch(r, 0); }).join('') + '</div>';
    // FLIP: animate nodes that moved host/project between republishes.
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
            el.style.transform = '';
            el.classList.add('org-moved');
          });
        }
      });
      window.__orgPrev = next;
    });
    return out;
  }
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
      return '<line x1="' + a.x.toFixed(1) + '" y1="' + a.y.toFixed(1) + '" x2="' + b.x.toFixed(1) + '" y2="' + b.y.toFixed(1) + '" stroke="' + colorState(l.state) + '" stroke-width="2.5" opacity="0.75"/>';
    }).join('');
    var dots = nodes.map(function (n) {
      var p = pos[n.id];
      return '<circle cx="' + p.x.toFixed(1) + '" cy="' + p.y.toFixed(1) + '" r="14" fill="' + colorState(n.state) + '" opacity="0.85"/>'
        + '<text x="' + p.x.toFixed(1) + '" y="' + (p.y + 31).toFixed(1) + '" text-anchor="middle" fill="#dce6ee" font-size="13">' + esc(n.label || n.id) + '</text>';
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
    if (kind === 'org_chart') return orgChart(spec);
    if (kind === 'network_topology' || kind === 'neural_graph' || kind === 'dag_graph') return mapSvg(spec);
    if (kind === 'table') return tableHtml(spec);
    if (kind === 'heatmap') return heatmapHtml(spec);
    if (kind === 'event_log') {
      var entries = Array.isArray(spec.entries) ? spec.entries : [];
      if (!entries.length) return '<div class="empty">no events</div>';
      return fitRows(entries, 38, 64).map(function (e) {
        return '<div class="event"><span class="event-time">' + esc(e.timestamp || '') + '</span><span>'
          + '<span class="event-message"><span class="dot ' + stateClass(e.level) + '" style="display:inline-block;margin-right:6px"></span>'
          + esc(e.message || '') + '</span></div>';
      }).join('');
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

  function render() {
    var env = state.envelope, widget = state.widget;
    var title = document.getElementById('title'), body = document.getElementById('body');
    var tile = document.getElementById('tile');
    if (!tile) return;
    applySizeClasses(tile);
    if (!env || !widget) return;
    var spec = widget.spec || {};
    var resolvedTitle = spec.title || spec.name || widget.id;
    title.textContent = resolvedTitle;
    try {
      body.innerHTML = renderBody(widget);
    } catch (error) {
      body.innerHTML = '<div class="empty error-surface">Tile render failed: ' + esc(error && error.message ? error.message : String(error)) + '</div>';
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
  window.__canvasMuRecv = function (env) {
    if (!env || env.schema !== 'canvas.mu_surface@1') return;
    var widgets = Array.isArray(env.widgets) ? env.widgets : [];
    if (!widgets.length) return;
    state.envelope = env;
    state.widget = widgets[0];
    render();
    if (typeof window.__canvasMuRendered === 'function') window.__canvasMuRendered(env.revision, env.delivery);
  };
  window.__canvasMuKey = function (name) {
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
  window.addEventListener('resize', function () { applySizeClasses(document.getElementById('tile')); });
  if (Array.isArray(window.__canvasMuQueue)) {
    var queued = window.__canvasMuQueue;
    window.__canvasMuQueue = [];
    queued.forEach(function (env) { window.__canvasMuRecv(env); });
  }
})();
