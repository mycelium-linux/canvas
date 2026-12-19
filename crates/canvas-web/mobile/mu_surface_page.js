// Canvas Mu surface page program (served live from hysteresis.myc).
// Presentation only: receives typed canvas.mu_surface@1 revisions from the host
// bridge, performs no network/file/shell IO, and emits only typed
// canvas.mu_surface.intent@1 messages through CanvasMuBridge.postIntent.
(function () {
  'use strict';
  var state = {
    envelope: null,
    widgets: {},
    order: [],
    focus: -1,
    requestSeq: 0
  };

  function esc(value) {
    return String(value == null ? '' : value)
      .replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;').replace(/'/g, '&#39;');
  }

  function stateClass(state) {
    var s = String(state || 'neutral').toLowerCase();
    if (s === 'good' || s === 'ok' || s === 'success') return 'good';
    if (s === 'warning' || s === 'warn') return 'warning';
    if (s === 'critical' || s === 'bad' || s === 'error') return 'critical';
    return 'neutral';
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
      if (p.x < minX) minX = p.x;
      if (p.x > maxX) maxX = p.x;
      if (p.y < minY) minY = p.y;
      if (p.y > maxY) maxY = p.y;
    });
    if (minX === maxX) maxX = minX + 1;
    if (minY === maxY) maxY = minY + 1;
    var W = 800, H = 300, pad = 24;
    function sx(x) { return pad + (x - minX) / (maxX - minX) * (W - pad * 2); }
    function sy(y) { return H - pad - (y - minY) / (maxY - minY) * (H - pad * 2); }
    var paths = series.map(function (s, idx) {
      var pts = (Array.isArray(s.points) ? s.points : []).filter(function (p) {
        return isFinite(Number(p.x)) && isFinite(Number(p.y));
      }).map(function (p) { return sx(Number(p.x)).toFixed(1) + ',' + sy(Number(p.y)).toFixed(1); });
      if (!pts.length) return '';
      var color = esc(s.color || ['#5ce1c2', '#ffd166', '#7aa7ff', '#ff8fab'][idx % 4]);
      if (kind === 'scatter') {
        return pts.map(function (pair) {
          var xy = pair.split(',');
          return '<circle cx="' + xy[0] + '" cy="' + xy[1] + '" r="4" fill="' + color + '"/>';
        }).join('');
      }
      return '<polyline fill="none" stroke="' + color + '" stroke-width="3" points="' + pts.join(' ') + '"/>';
    }).join('');
    if (kind === 'bars') {
      var first = series[0] || { points: [] };
      var raw = Array.isArray(first.points) ? first.points : [];
      var max = 0;
      raw.forEach(function (p) { max = Math.max(max, Number(p.y) || 0); });
      if (max <= 0) max = 1;
      return '<div class="bars">' + raw.map(function (p) {
        var value = Number(p.y) || 0;
        var label = p.label != null ? p.label : (p.id != null ? p.id : p.x);
        return '<div class="bar-row"><span class="bar-label">' + esc(label) + '</span>'
          + '<span class="bar-track"><span class="bar-fill" style="width:' + Math.min(100, value / max * 100).toFixed(1) + '%"></span></span>'
          + '<span class="bar-value">' + esc(value) + '</span></div>';
      }).join('') + '</div>';
    }
    return '<svg class="plot" viewBox="0 0 ' + W + ' ' + H + '" preserveAspectRatio="none">' + paths + '</svg>';
  }

  function renderBody(widget) {
    var spec = widget.spec || {};
    var schema = String(spec.schema || '');
    var kind = String(spec.kind || '');
    if (schema === 'soil.mu.status_list.v1' || kind === 'status_list') {
      var nodes = Array.isArray(spec.nodes) ? spec.nodes : [];
      if (!nodes.length) return '<div class="empty">no status nodes</div>';
      return nodes.map(function (node) {
        return '<div class="node"><span class="dot ' + stateClass(node.state) + '"></span>'
          + '<span class="node-label">' + esc(node.label || '') + '</span>'
          + '<span class="node-detail">' + esc(node.detail || '') + '</span></div>';
      }).join('');
    }
    if (schema === 'soil.mu.plot.v1') return plotSvg(kind, spec);
    if (kind === 'event_log') {
      var entries = Array.isArray(spec.entries) ? spec.entries : [];
      if (!entries.length) return '<div class="empty">no events</div>';
      return entries.map(function (entry) {
        return '<div class="event"><span class="event-time">' + esc(entry.timestamp || '') + '</span>'
          + '<span>' + esc(entry.message || '') + '</span></div>';
      }).join('');
    }
    if (kind === 'rich_card' || typeof spec.body === 'string') {
      return '<div class="card-body">' + esc(spec.body || '') + '</div>';
    }
    return '<div class="empty">' + esc(widget.contract || 'unsupported widget') + '</div>';
  }

  function widgetSource(widget) {
    var spec = widget.spec || {};
    var data = spec.data && typeof spec.data === 'object' ? spec.data : {};
    var bits = [];
    if (spec.source) bits.push(spec.source);
    if (data.source && bits.indexOf(data.source) < 0) bits.push(data.source);
    if (spec.title && /FIXTURE/i.test(spec.title)) bits.push('FIXTURE');
    if (data.provenance) bits.push('provenance=' + data.provenance);
    if (data.state) bits.push('state=' + data.state);
    return bits.join(' · ');
  }

  function render() {
    var app = document.getElementById('app');
    var env = state.envelope;
    if (!env) return;
    var fresh = env.freshness || {};
    var freshState = String(fresh.state || 'unavailable');
    var staleLabel = fresh.stale ? ' · stale=true' : '';
    var freshReason = fresh.reason ? ' · ' + fresh.reason : '';
    var observed = fresh.observed_at ? ' · observed ' + fresh.observed_at : '';
    var readAt = fresh.read_at ? ' · read ' + fresh.read_at : '';
    var head = '<div class="mu-head">'
      + '<div class="mu-title-row"><div class="mu-title">Mu Gallery · ' + esc(env.page_id) + ' · ' + esc(env.project_id) + '</div>'
      + '<div class="mu-rev">revision ' + esc(env.revision) + ' · ' + esc(env.delivery || 'snapshot') + '</div></div>'
      + '<div class="mu-meta">'
      + '<span class="mu-chip ' + esc(freshState) + '">' + esc(freshState.toUpperCase()) + esc(staleLabel) + '</span>'
      + '<span>canvas.mu_surface@1 · typed data-in</span>'
      + '<span>source ' + esc(env.source || '') + '</span>'
      + '<span>' + esc(observed + readAt + freshReason) + '</span>'
      + '<span>live document from hysteresis.myc · host overlay/mTLS</span>'
      + '</div></div>';
    var cards = state.order.map(function (id) {
      var w = state.widgets[id];
      if (!w) return '';
      var spec = w.spec || {};
      var title = spec.title || spec.name || id;
      var focused = state.order[state.focus] === id ? ' focused' : '';
      return '<article class="widget' + focused + '" data-widget-id="' + esc(id) + '">'
        + '<div class="widget-head"><div class="widget-title">' + esc(title) + '</div>'
        + '<div class="widget-tag">' + esc(w.contract || '') + '</div></div>'
        + '<div class="widget-source">' + esc(widgetSource(w)) + '</div>'
        + '<div class="widget-body">' + renderBody(w) + '</div></article>';
    }).join('');
    app.innerHTML = head + '<div class="mu-grid">' + cards + '</div>';
  }

  function sendIntent(action, target, params) {
    var env = state.envelope;
    if (!env) return;
    var requestId = 'dpad-' + Date.now() + '-' + (++state.requestSeq);
    var intent = {
      schema: 'canvas.mu_surface.intent@1',
      contract_version: 1,
      project_id: env.project_id,
      page_id: env.page_id,
      page_key: env.page_key,
      action: action,
      target: target,
      params: params || {},
      request_id: requestId
    };
    try {
      if (window.CanvasMuBridge && typeof window.CanvasMuBridge.postIntent === 'function') {
        window.CanvasMuBridge.postIntent(JSON.stringify(intent));
      }
    } catch (error) {
      // The host records rejected/unavailable intents; the page never retries blindly.
    }
  }

  window.__canvasMuRecv = function (env) {
    if (!env || env.schema !== 'canvas.mu_surface@1') return;
    if (env.delivery === 'snapshot') {
      var next = {};
      var order = [];
      (Array.isArray(env.widgets) ? env.widgets : []).forEach(function (widget) {
        if (!widget || !widget.id) return;
        if (!next[widget.id]) order.push(widget.id);
        next[widget.id] = widget;
      });
      state.widgets = next;
      state.order = order;
    } else if (env.delivery === 'delta') {
      (Array.isArray(env.removed) ? env.removed : []).forEach(function (id) {
        delete state.widgets[id];
        var at = state.order.indexOf(id);
        if (at >= 0) state.order.splice(at, 1);
      });
      (Array.isArray(env.widgets) ? env.widgets : []).forEach(function (widget) {
        if (!widget || !widget.id) return;
        if (!state.widgets[widget.id]) state.order.push(widget.id);
        state.widgets[widget.id] = widget;
      });
    } else {
      return;
    }
    state.envelope = env;
    if (state.focus >= state.order.length) state.focus = state.order.length - 1;
    render();
    if (typeof window.__canvasMuRendered === 'function') window.__canvasMuRendered(env.revision, env.delivery);
  };

  window.__canvasMuKey = function (name, phase) {
    if (!state.envelope || !state.order.length) return;
    if (name === 'ArrowRight' || name === 'ArrowDown') {
      state.focus = (state.focus + 1) % state.order.length;
    } else if (name === 'ArrowLeft' || name === 'ArrowUp') {
      state.focus = (state.focus - 1 + state.order.length) % state.order.length;
    } else if (name === 'Enter') {
      sendIntent('action', 'page.overview', { key: name });
      return;
    } else {
      return;
    }
    render();
    var target = state.order[state.focus];
    if (target) {
      sendIntent('focus', target, { key: name, phase: phase || 'down' });
    }
  };

  window.__canvasMuState = function () {
    return {
      revision: state.envelope ? state.envelope.revision : null,
      delivery: state.envelope ? state.envelope.delivery : null,
      focus: state.focus >= 0 ? state.order[state.focus] : null,
      order: state.order.slice()
    };
  };

  if (Array.isArray(window.__canvasMuQueue)) {
    var queued = window.__canvasMuQueue;
    window.__canvasMuQueue = [];
    queued.forEach(function (env) { window.__canvasMuRecv(env); });
  }
})();
