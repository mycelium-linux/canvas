// Canvas DE top shell (Mu host). Injected at document start, same path
// as launcher.js, so the bar exists on every surface the webview shows:
// Mu pages (8897), terminal bridge (8899), agent chats (8901), and any
// spore web surface navigated to directly. It navigates Avery's own
// webview only and never flips the TV (page-hold). Mu pages carry a
// server-injected /state poll that follows select/<screen>/<page>;
// a direct shell navigation that does not sync the selection is
// yanked back to the previously selected page within ~2 poll ticks
// (2026-12-22: forced back to Personal). So every shell move to a Mu
// page — and arrival on one — first syncs select for this screen.
//
// State (back/forward stacks, last surface, recents) lives in
// localStorage, which is per-origin, so shell-initiated navigations
// also carry the state in the URL fragment (#shell=…) and the receiving
// page strips it via replaceState. That keeps Back working across
// 8897 <-> 8899 <-> 8901 and across relaunch (last surface + stacks
// restore; Home is always one click). A native message handler owning
// session state is the owed upgrade; this needs no host round-trip.
//
// Console-mode shell layer (2026-12-23, WinRust/NXE steals, grade
// tests): dock-channel focus memory, guide/control-center overlay
// with exact resume, grade badge, latency instrumentation, shell
// journal, background scope resolver, idle-by-events clock/badge.
// Shell = top bar + dock + control center only; page content is
// Mu/Hysteresis and is never redesigned or reflowed by this file.
//
// Audience: private | shared | tv (host env, same as launcher).
// tv = no bar at all (view-only). shared = bar, but no attention
// badge, no Personal desktop, no recents titles. The audience pill
// toggles private<->shared locally for walk-up privacy; presence-spore
// signals will drive it later (not built yet — pill is manual today).
(function () {
  "use strict";
  var t0 = (typeof performance !== "undefined" ? performance.now() : 0);
  var CONFIG = (typeof __CANVAS_SHELL_CONFIG__ !== "undefined")
    ? __CANVAS_SHELL_CONFIG__
    : {};
  var BASE = (CONFIG.base || "http://127.0.0.1:8897").replace(/\/$/, "");
  var SCREEN = CONFIG.screen || "neo";
  var TERMINAL = CONFIG.terminal || "http://127.0.0.1:8899/";
  var AGENTS = CONFIG.agents || "http://127.0.0.1:8901/";
  var DIRECTORS = CONFIG.directors || "http://127.0.0.1:8901/api/directors";
  var NONCE = CONFIG.nonce || "";
  var RESTORE = CONFIG.restore !== false;
  var DESKTOPS = CONFIG.desktops || [
    "mission", "fpl", "personal", "mycelium", "wagar", "puget", "ohm"
  ].map(function (id) {
    var names = { fpl: "FPL" };
    return { id: id, name: names[id] || titleCase(id), target: desktopTarget(id), private: id === "personal" };
  });
  var HOME = CONFIG.home || desktopTarget("mission");

  function titleCase(s) {
    return String(s).split(/[-_ ]+/).filter(Boolean).map(function (w) {
      return w.charAt(0).toUpperCase() + w.slice(1);
    }).join(" ");
  }
  function desktopTarget(id) { return BASE + "/" + id + "-" + SCREEN + "?screen=" + SCREEN; }

  // ---------- pure core (node-tested, no DOM) ----------

  function parseUrl(url) {
    var m = String(url || "").match(/^([a-z]+:)\/\/([^/?#]+)([^?#]*)(\?[^#]*)?(#.*)?$/i);
    if (!m) return { protocol: "", host: "", port: "", path: String(url || ""), query: "" };
    var hostport = m[2], colon = hostport.lastIndexOf(":");
    return {
      protocol: m[1], host: colon > 0 ? hostport.slice(0, colon) : hostport,
      port: colon > 0 ? hostport.slice(colon + 1) : "",
      path: m[3] || "/", query: m[4] || ""
    };
  }
  // Server selection sync URL for a Mu page on BASE, else null
  // (terminal/agents/external/root never sync: root serves whatever
  // page is already selected, the others have no screen state).
  function selectUrl(url, base, screen) {
    var u = parseUrl(url), b = parseUrl(base || BASE);
    if (!u.host || u.host !== b.host || u.port !== b.port) return null;
    var slug = u.path.replace(/^\//, "").replace(/\.html$/, "");
    if (!slug || slug.indexOf("/") >= 0) return null;
    return (base || BASE).replace(/\/$/, "") + "/select/" +
      encodeURIComponent(screen || SCREEN) + "/" + encodeURIComponent(slug);
  }
  function stripFragment(url) { return String(url || "").split("#")[0]; }
  function normUrl(url) {
    var u = stripFragment(url);
    return u.length > 1 && u.charAt(u.length - 1) === "/" ? u.slice(0, -1) : u;
  }

  // Breadcrumb crumbs [{label, target|null}] from URL + title.
  // Mu page slugs: <desktop>[-<project>]-<screen> (fpl-transmog-neo),
  // bare page (deadwax), or screen root (/?screen=neo).
  function breadcrumbs(url, title, cfg) {
    cfg = cfg || {};
    var base = (cfg.base || BASE).replace(/\/$/, "");
    var screen = cfg.screen || SCREEN;
    var desktops = cfg.desktops || DESKTOPS;
    var p = parseUrl(url);
    var home = { label: "Canvas", target: base + "/mission-" + screen + "?screen=" + screen };
    if (p.port === "8899") return [home, { label: "Terminal", target: null }];
    if (p.port === "8901") {
      var seg = p.path.split("/").filter(Boolean)[0];
      var crumbs = [home, { label: "Agents", target: seg ? "http://127.0.0.1:8901/" : null }];
      if (seg) crumbs.push({ label: titleCase(seg), target: null });
      return crumbs;
    }
    var basePort = parseUrl(base).port;
    if (p.port === basePort || p.host === parseUrl(base).host) {
      var slug = p.path.replace(/^\//, "").replace(/\.html$/, "");
      if (!slug) return [home, { label: titleCase(screen), target: null }];
      var stem = slug;
      var suffix = "-" + screen;
      if (stem.slice(-suffix.length) === suffix) stem = stem.slice(0, -suffix.length);
      var parts = stem.split("-").filter(Boolean);
      var desk = desktops.filter(function (d) { return d.id === parts[0]; })[0];
      if (desk) {
        var out = [home, { label: desk.name, target: parts.length > 1 ? desk.target : null }];
        if (parts.length > 1) out.push({ label: titleCase(parts.slice(1).join("-")), target: null });
        return out;
      }
      return [home, { label: title || titleCase(stem), target: null }];
    }
    return [home, { label: p.host || "Web", target: null },
      { label: title || titleCase(p.path.split("/").filter(Boolean).pop() || "page"), target: null }];
  }

  function emptyState() { return { back: [], fwd: [], last: "", recents: [], pending: null, byDesktop: {} }; }
  var STACK_CAP = 50, RECENT_CAP = 12;

  // Record arrival at `url`. pending describes a shell-initiated move
  // (back/fwd/home/close) whose stack edit was already applied before
  // navigating; a plain arrival pushes the previous surface onto back.
  function arrive(state, url, title, now, desktops) {
    var s = {
      back: (state.back || []).slice(), fwd: (state.fwd || []).slice(),
      last: state.last || "", recents: (state.recents || []).slice(), pending: null,
      byDesktop: Object.assign({}, state.byDesktop || {})
    };
    var cur = normUrl(url);
    if (state.pending && normUrl(state.pending.target) === cur) {
      // Stacks already edited by the initiating action.
    } else if (s.last && normUrl(s.last) !== cur) {
      s.back.push(s.last);
      if (s.back.length > STACK_CAP) s.back = s.back.slice(-STACK_CAP);
      s.fwd = [];
    }
    s.last = stripFragment(url);
    s.recents = [{ url: s.last, title: title || "", ts: now || 0 }]
      .concat(s.recents.filter(function (r) { return normUrl(r.url) !== cur; }))
      .slice(0, RECENT_CAP);
    // Channel focus memory: remember where each desktop was left so
    // dock/L1-R1 channel switching returns there, not to its root.
    var deskId = desktopIdForUrl(url, desktops);
    if (deskId) s.byDesktop[deskId] = s.last;
    return s;
  }
  // Each returns {state, target|null}; caller persists + navigates.
  function goBack(state) {
    if (!state.back.length) return { state: state, target: null };
    var back = state.back.slice(), target = back.pop();
    var s = { back: back, fwd: [state.last].concat(state.fwd || []),
      last: state.last, recents: state.recents || [],
      pending: { action: "back", target: target }, byDesktop: state.byDesktop || {} };
    return { state: s, target: target };
  }
  function goForward(state) {
    if (!state.fwd.length) return { state: state, target: null };
    var fwd = (state.fwd || []).slice(), target = fwd.shift();
    var s = { back: (state.back || []).concat([state.last]), fwd: fwd,
      last: state.last, recents: state.recents || [],
      pending: { action: "fwd", target: target }, byDesktop: state.byDesktop || {} };
    return { state: s, target: target };
  }
  function goTo(state, target, action) {
    if (normUrl(target) === normUrl(state.last)) return { state: state, target: null };
    var s = { back: (state.back || []).concat(state.last ? [state.last] : []),
      fwd: [], last: state.last, recents: state.recents || [],
      pending: { action: action || "goto", target: target }, byDesktop: state.byDesktop || {} };
    if (s.back.length > STACK_CAP) s.back = s.back.slice(-STACK_CAP);
    return { state: s, target: target };
  }

  function encodeState(state) {
    var json = JSON.stringify(state);
    var b64 = (typeof btoa !== "undefined")
      ? btoa(unescape(encodeURIComponent(json)))
      : Buffer.from(json, "utf8").toString("base64");
    return b64.replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
  }
  function decodeState(text) {
    try {
      var b64 = String(text).replace(/-/g, "+").replace(/_/g, "/");
      var json = (typeof atob !== "undefined")
        ? decodeURIComponent(escape(atob(b64)))
        : Buffer.from(b64, "base64").toString("utf8");
      var s = JSON.parse(json);
      if (!s || !Array.isArray(s.back) || !Array.isArray(s.fwd)) return null;
      s.recents = Array.isArray(s.recents) ? s.recents : [];
      s.last = s.last || ""; s.pending = s.pending || null;
      s.byDesktop = (s.byDesktop && typeof s.byDesktop === "object") ? s.byDesktop : {};
      return s;
    } catch (e) { return null; }
  }
  function withStateFragment(url, state) {
    return stripFragment(url) + "#shell=" + encodeState(state);
  }
  function stateFromFragment(url) {
    var m = String(url || "").match(/#shell=([A-Za-z0-9\-_]+)/);
    return m ? decodeState(m[1]) : null;
  }

  // Blocked-director count from whatever shape 8901 serves; null when
  // the payload carries no usable signal (badge stays hidden).
  function blockedCount(payload) {
    if (!payload || typeof payload !== "object") return null;
    if (typeof payload.blocked === "number") return payload.blocked;
    if (payload.summary && typeof payload.summary.blocked === "number") return payload.summary.blocked;
    if (payload.counts && typeof payload.counts.blocked === "number") return payload.counts.blocked;
    var list = payload.directors || payload.agents || payload.items;
    if (Array.isArray(list)) {
      return list.filter(function (d) {
        if (!d || typeof d !== "object") return false;
        if (d.blocked === true) return true;
        if (typeof d.blocked_reason === "string" && d.blocked_reason.trim()) return true;
        var st = (d.state && (d.state.status || d.state.phase)) || d.status || "";
        return /blocked|escalated|needs[-_ ]?(avery|human|input)/i.test(String(st));
      }).length;
    }
    return null;
  }

  // Shortcut map. ev: {meta, ctrl, shift, key}. typing: focus is in an
  // input/textarea/contentEditable/xterm — only Cmd combos act, plain
  // keys (incl. Esc, vital in vim) pass through untouched.
  function shortcutFor(ev, typing) {
    var key = String(ev.key || "");
    if (!ev.meta && !ev.ctrl) {
      if (key === "Escape" && !typing) return "escape";
      return null;
    }
    if (ev.ctrl && !ev.meta && typing) return null; // Ctrl-K etc. belong to the terminal
    var k = key.toLowerCase();
    if (k === "g") return "guide";
    if (ev.shift && key === "ArrowRight") return "channel-next";
    if (ev.shift && key === "ArrowLeft") return "channel-prev";
    if (k === "k") return "launcher";
    if (k === "0") return "home";
    if (k === "[") return "back";
    if (k === "]") return "forward";
    if (k === "t") return "terminal";
    if (k === "j") return "agents";
    if (k === "r") return "recents";
    if (k === "w") return "close";
    if (k === "m") return "maximize";
    if (k === "/" || k === "?") return "help";
    if (/^[1-7]$/.test(k)) return "desktop-" + k;
    return null;
  }

  // ---------- console-mode shell core (pure, node-tested) ----------

  var MOTION = { ringMs: 140, menuMs: 140, guideMs: 160, channelMs: 240,
    darkRampMs: 600, latencyCeilingMs: 50 };
  function motionMs(name, reducedMotion) {
    if (reducedMotion) return 0;
    return MOTION[name] || 0;
  }

  // Desktop id for a Mu page URL slug <desktop>[-<project>]-<screen>.
  function desktopIdForUrl(url, desktops) {
    var slug = parseUrl(url).path.replace(/^\//, "").replace(/\.html$/, "");
    var first = slug.split("-").filter(Boolean)[0];
    var hit = (desktops || DESKTOPS).filter(function (d) { return d.id === first; })[0];
    return hit ? hit.id : null;
  }
  // Where a channel switch lands: remembered surface for that
  // desktop (focus memory), else the desktop root.
  function desktopTargetFor(state, desktop) {
    var remembered = state && state.byDesktop && state.byDesktop[desktop.id];
    return remembered || desktop.target;
  }
  // L1/R1 channel step over the dock order, wrapping, skipping
  // private desktops for non-private audiences. Null if none visible.
  function channelStep(desktops, currentId, dir, audience) {
    var vis = (desktops || []).filter(function (d) {
      return audience === "private" || !d.private;
    });
    if (!vis.length) return null;
    var i = vis.map(function (d) { return d.id; }).indexOf(currentId);
    if (i < 0) return dir < 0 ? vis[vis.length - 1] : vis[0];
    return vis[(i + (dir < 0 ? -1 : 1) + vis.length) % vis.length];
  }

  // Guide / control-center rows. Shell surfaces only; page content
  // (Mu) is resumed, never listed as shell rows beyond recents.
  function guideRows(ctx) {
    ctx = ctx || {};
    var rows = [
      { id: "resume", label: "Resume", hint: "Esc", section: "Now" },
      { id: "launcher", label: "Search / launcher", hint: "⌘K", section: "Now" },
      { id: "agents", label: "Agents", hint: "⌘J", section: "Go" },
      { id: "terminal", label: "Terminal", hint: "⌘T", section: "Go" },
      { id: "home", label: "Mission home", hint: "⌘0", section: "Go" },
      { id: "recents", label: "Recents", hint: "⌘R", section: "Go" }
    ];
    (ctx.desktops || []).forEach(function (d) {
      if (ctx.audience !== "private" && d.private) return;
      rows.push({ id: "desktop:" + d.id, label: d.name,
        hint: d.id === ctx.currentDesktopId ? "current" : "channel",
        section: "Channels", current: d.id === ctx.currentDesktopId });
    });
    rows.push({ id: "audience", section: "Shell",
      label: ctx.audience === "private" ? "Audience: Private" : "Audience: Shared",
      hint: "toggle" });
    rows.push({ id: "help", label: "Shortcuts", hint: "⌘?", section: "Shell" });
    return rows;
  }
  // Exact-resume snapshot: guide open captures focus/scroll/page;
  // close returns it untouched (guide never reflows the page).
  function guideSnapshot(focusId, scrollY, url) {
    return { focusId: focusId || null, scrollY: scrollY || 0, url: stripFragment(url || "") };
  }

  // Personalized background resolver: personal-scope backgrounds
  // never resolve on shared/tv surfaces (by construction, tested).
  function backgroundFor(desktopId, audience, backgrounds) {
    var bg = (backgrounds || {})[desktopId];
    if (!bg || !bg.url) return { kind: "dark", url: null, scope: "shared" };
    var scope = bg.scope || (desktopId === "personal" ? "personal" : "shared");
    if (scope === "personal" && audience !== "private")
      return { kind: "dark", url: null, scope: scope };
    return { kind: "photo", url: bg.url, scope: scope };
  }

  // Grade badge (WinRust tests/built/ran/e2e): shell surfaces label
  // their backing; fixture/cached/stale can never pose as live.
  var GRADES = ["tests", "built", "ran", "e2e"];
  function gradeBadge(grade, backing) {
    var g = GRADES.indexOf(grade) >= 0 ? grade : "tests";
    var b = backing || "live";
    return { grade: g, backing: b,
      label: b === "live" ? g : g + " · " + b,
      warn: b !== "live" };
  }

  // Shell journal (Spike 3 pattern, shell scope): prior state is
  // recorded before a shell change; dry-run lists touched surfaces
  // and writes nothing.
  function appendJournal(journal, entry, cap) {
    var j = (journal || []).slice();
    var seq = j.length ? (j[j.length - 1].seq || 0) + 1 : 1;
    j.push(Object.assign({ seq: seq }, entry));
    var c = cap || 100;
    return j.length > c ? j.slice(-c) : j;
  }
  function dryRunShellChange(change) {
    change = change || {};
    return { dryRun: true, writes: 0,
      touched: change.touched || ["top-bar"],
      action: change.action || "unknown",
      from: change.from || null, to: change.to || null };
  }

  // Latency instrumentation: action -> next paint samples.
  function percentile(samples, p) {
    if (!samples || !samples.length) return null;
    var sorted = samples.slice().sort(function (a, b) { return a - b; });
    var i = Math.min(sorted.length - 1,
      Math.max(0, Math.ceil(p / 100 * sorted.length) - 1));
    return sorted[i];
  }
  function latencySummary(samples) {
    return { n: (samples || []).length,
      p50: percentile(samples, 50), p95: percentile(samples, 95),
      ceilingMs: MOTION.latencyCeilingMs,
      withinBudget: samples && samples.length
        ? percentile(samples, 95) <= MOTION.latencyCeilingMs : null };
  }
  // Idle-by-events clock: wake on the minute boundary, not 10s polls.
  function nextClockDelay(nowMs) {
    var into = nowMs % 60000;
    return 60000 - into + 50;
  }

  var core = {
    breadcrumbs: breadcrumbs, arrive: arrive, goBack: goBack,
    goForward: goForward, goTo: goTo, emptyState: emptyState,
    encodeState: encodeState, decodeState: decodeState,
    withStateFragment: withStateFragment, stateFromFragment: stateFromFragment,
    blockedCount: blockedCount, shortcutFor: shortcutFor,
    parseUrl: parseUrl, normUrl: normUrl, titleCase: titleCase,
    selectUrl: selectUrl, MOTION: MOTION, motionMs: motionMs,
    desktopIdForUrl: desktopIdForUrl, desktopTargetFor: desktopTargetFor,
    channelStep: channelStep, guideRows: guideRows,
    guideSnapshot: guideSnapshot, backgroundFor: backgroundFor,
    gradeBadge: gradeBadge, appendJournal: appendJournal,
    dryRunShellChange: dryRunShellChange, percentile: percentile,
    latencySummary: latencySummary, nextClockDelay: nextClockDelay
  };
  if (typeof module !== "undefined" && module.exports) module.exports = core;
  if (typeof document === "undefined" || typeof window === "undefined") return;
  if (window.__canvasShell) return;

  // ---------- DOM shell ----------
  var audience = CONFIG.audience || "private";
  try {
    var savedAudience = localStorage.getItem("canvas-shell-audience");
    if (audience === "private" && savedAudience === "shared") audience = "shared";
  } catch (e) {}
  if (audience === "tv") { window.__canvasShell = { tv: true, core: core }; return; }

  var STORE_KEY = "canvas-shell-state";
  function loadStored() {
    try { return decodeState(localStorage.getItem(STORE_KEY) || ""); } catch (e) { return null; }
  }
  function persist(state) {
    try { localStorage.setItem(STORE_KEY, encodeState(state)); } catch (e) {}
  }
  // Shell journal: prior surface recorded before every shell change
  // (Spike 3 pattern). Local only; never rides the state fragment.
  var JOURNAL_KEY = "canvas-shell-journal";
  function journal(action, to) {
    try {
      var j = JSON.parse(localStorage.getItem(JOURNAL_KEY) || "[]");
      j = appendJournal(j, { ts: Date.now(), action: action,
        from: stripFragment(here), to: to ? stripFragment(to) : null,
        grade: CONFIG.grade || "tests" }, 100);
      localStorage.setItem(JOURNAL_KEY, JSON.stringify(j));
    } catch (e) {}
  }
  var latencySamples = [];
  try { latencySamples = JSON.parse(localStorage.getItem("canvas-shell-latency") || "[]"); }
  catch (e) { latencySamples = []; }
  function recordLatency(t0) {
    if (typeof requestAnimationFrame === "undefined") return;
    requestAnimationFrame(function () {
      latencySamples.push(Math.round((performance.now() - t0) * 10) / 10);
      latencySamples = latencySamples.slice(-100);
      try { localStorage.setItem("canvas-shell-latency", JSON.stringify(latencySamples)); }
      catch (e) {}
    });
  }
  // Tell the screen server this window is on `url`'s page, so its
  // /state poll holds the page instead of yanking back to the
  // previously selected one. Fire-and-forget; arrival re-syncs.
  function syncSelect(url) {
    var u = selectUrl(url);
    if (u && typeof fetch !== "undefined")
      try { fetch(u, { keepalive: true }).catch(function () {}); } catch (e) {}
  }

  var here = window.location.href;
  var state = stateFromFragment(here) || loadStored() || emptyState();
  if (/#shell=/.test(here) && window.history && history.replaceState) {
    try { history.replaceState(null, "", stripFragment(here)); } catch (e) {}
  }

  // Session restore: fresh launch (nonce changed) on the screen-root
  // URL returns to the last surface. Explicit host URL disables this.
  var freshLaunch = false;
  try {
    freshLaunch = !!NONCE && localStorage.getItem("canvas-shell-nonce") !== NONCE;
    if (NONCE) localStorage.setItem("canvas-shell-nonce", NONCE);
  } catch (e) {}
  var isRoot = normUrl(here) === normUrl(BASE + "/?screen=" + SCREEN) ||
    normUrl(here) === normUrl(BASE + "/");
  if (RESTORE && freshLaunch && isRoot && state.last &&
      normUrl(state.last) !== normUrl(here)) {
    var restoreMove = goTo(state, state.last, "restore");
    // Restore is not a user move: don't push the root onto back.
    restoreMove.state.back = state.back; restoreMove.state.fwd = state.fwd;
    persist(restoreMove.state);
    syncSelect(state.last);
    window.location.replace(withStateFragment(state.last, restoreMove.state));
    return;
  }

  // Arrival on a Mu page asserts the selection (covers launcher and
  // any direct navigation, not just shell moves).
  syncSelect(here);
  state = arrive(state, here, document.title, Date.now(), DESKTOPS);
  persist(state);

  var BAR_H = 38;
  var maximized = false, openMenu = null, helpOpen = false;
  var lastFocus = null, badgeCount = null;
  try {
    var lastBadge = localStorage.getItem("canvas-shell-badge");
    if (lastBadge !== null) badgeCount = parseInt(lastBadge, 10);
  } catch (e) {}

  var style = document.createElement("style");
  // Deus theme: Avery's own rice (ajmwagar/dotfiles + vim-deus).
  // Slate/green, square, 4px borders, no blur. Input is commercial:
  // named in stack only, never bundled; licensing is Avery's call.
  style.textContent =
    ":root{--deus-bg:#242a32;--deus-raise:#2c323b;--deus-inactive:#383c4a;" +
    "--deus-fg:#eaeaea;--deus-dim:#9aa3ad;--deus-green:#98c379;--deus-green-soft:#8ec07c;" +
    "--deus-red:#fb4934;--deus-yellow:#fabd2f;--deus-blue:#83a598;--deus-purple:#c678dd;" +
    "--deus-teal:#70c0ba;--deus-font:'Input Sans Condensed','Input Sans',system-ui,sans-serif;" +
    "--deus-mono:'Input Mono Condensed','Input Mono',ui-monospace,monospace}" +
    "#canvas-shell{position:fixed;top:0;left:0;right:0;height:" + BAR_H + "px;z-index:2147483640;" +
    "display:flex;align-items:stretch;gap:0;padding:0 10px;box-sizing:border-box;overflow:hidden;" +
    "background:var(--deus-bg);border-bottom:4px solid var(--deus-green);color:var(--deus-fg);" +
    "font:15px var(--deus-font);user-select:none;-webkit-user-select:none}" +
    "#canvas-shell button{background:transparent;color:var(--deus-green);border:0;border-radius:0;" +
    "padding:0 10px;font:inherit;cursor:pointer;white-space:nowrap}" +
    "#canvas-shell button:hover{background:var(--deus-raise);color:var(--deus-fg)}" +
    "#canvas-shell button:focus-visible{outline:2px solid var(--deus-green);outline-offset:-2px}" +
    "#canvas-shell button:disabled{color:#4c5563;cursor:default;background:transparent}" +
    "#canvas-shell .cs-crumb{color:var(--deus-dim);align-self:center}" +
    "#canvas-shell .cs-here{color:var(--deus-fg);font-weight:700;padding:0 6px;white-space:nowrap;align-self:center}" +
    "#canvas-shell .cs-spacer{flex:1}" +
    "#canvas-shell .cs-badge{background:var(--deus-red);color:#242a32;padding:2px 8px;font-weight:700;align-self:center}" +
    "#canvas-shell .cs-pill{background:var(--deus-green);color:#242a32;font-weight:700;" +
    "clip-path:polygon(10px 0,100% 0,calc(100% - 10px) 100%,0 100%);padding:0 18px}" +
    "#canvas-shell .cs-clock{background:var(--deus-yellow);color:#242a32;font-family:var(--deus-mono);" +
    "font-weight:700;padding:0 16px;display:flex;align-items:center;" +
    "clip-path:polygon(10px 0,100% 0,100% 100%,0 100%)}" +
    ".cs-menu{position:fixed;top:" + (BAR_H + 4) + "px;z-index:2147483641;min-width:260px;" +
    "background:rgba(36,42,50,.97);border:4px solid var(--deus-green);border-radius:0;padding:6px;" +
    "box-shadow:1px 1px 5px rgba(0,0,0,.3);font:14px var(--deus-font);color:var(--deus-fg)}" +
    ".cs-menu button{display:flex;width:100%;box-sizing:border-box;background:transparent;color:var(--deus-green);" +
    "border:0;border-radius:0;padding:8px 10px;font:inherit;cursor:pointer;text-align:left;gap:8px}" +
    ".cs-menu button:hover{background:var(--deus-green);color:#242a32}" +
    ".cs-menu .cs-hint{margin-left:auto;color:var(--deus-dim);font-family:var(--deus-mono)}" +
    "#canvas-shell-help{position:fixed;inset:0;z-index:2147483642;display:none;" +
    "background:rgba(10,13,16,.38);font:14px var(--deus-font)}" +
    "#canvas-shell-help .cs-card{width:min(540px,92vw);margin:10vh auto;background:rgba(36,42,50,.97);" +
    "border:4px solid var(--deus-green);border-radius:0;color:var(--deus-fg);padding:18px 22px;" +
    "box-shadow:1px 1px 5px rgba(0,0,0,.3)}" +
    "#canvas-shell-help td{padding:4px 16px 4px 0;color:var(--deus-fg)}" +
    "#canvas-shell-help td:first-child{color:var(--deus-green);font-family:var(--deus-mono);white-space:nowrap}" +
    "#canvas-shell-guide{position:fixed;inset:0;z-index:2147483642;display:none;" +
    "background:rgba(10,13,16,.34);font:17px var(--deus-mono)}" +
    "#canvas-shell-guide .cs-card{width:min(640px,92vw);max-height:88vh;overflow:auto;margin:6vh auto;" +
    "background:#242a32;border:4px solid var(--deus-green);border-radius:0;color:var(--deus-green);" +
    "padding:15px 0 10px;box-sizing:border-box;box-shadow:1px 1px 5px rgba(0,0,0,.3)}" +
    "#canvas-shell-guide .cs-title{display:flex;align-items:baseline;gap:12px;margin:0 15px 8px}" +
    "#canvas-shell-guide .cs-title b{font-size:19px;color:var(--deus-green);font-weight:700}" +
    "#canvas-shell-guide .cs-title span{margin-left:auto;color:var(--deus-dim);font-size:13px}" +
    "#canvas-shell-guide .cs-section{color:var(--deus-teal);font-size:11px;font-weight:700;letter-spacing:.16em;" +
    "text-transform:uppercase;margin:14px 15px 4px}" +
    "#canvas-shell-guide button{display:flex;align-items:center;width:100%;box-sizing:border-box;background:transparent;" +
    "color:var(--deus-green);border:0;border-radius:0;padding:8px 15px;font:inherit;cursor:pointer;text-align:left}" +
    "#canvas-shell-guide button:hover{background:var(--deus-raise)}" +
    "#canvas-shell-guide button.cs-selected{background:var(--deus-green);color:#242a32;font-weight:700}" +
    "#canvas-shell-guide button:focus-visible{outline:none}" +
    "#canvas-shell-guide .cs-dot{width:8px;height:8px;border-radius:0;border:2px solid var(--deus-dim);margin-right:12px;flex:none}" +
    "#canvas-shell-guide .cs-current .cs-dot{background:var(--deus-green);border-color:var(--deus-green)}" +
    "#canvas-shell-guide .cs-selected .cs-dot{border-color:#242a32}" +
    "#canvas-shell-guide .cs-selected.cs-current .cs-dot{background:#242a32}" +
    "#canvas-shell-guide .cs-hint{margin-left:auto;color:var(--deus-dim);font-size:13px;padding-left:24px;white-space:nowrap}" +
    "#canvas-shell-guide .cs-selected .cs-hint{color:#242a32}" +
    "#canvas-shell .cs-grade{color:#242a32;background:var(--deus-purple);padding:0 16px;" +
    "font:700 13px var(--deus-mono);white-space:nowrap;display:flex;align-items:center;" +
    "clip-path:polygon(10px 0,100% 0,calc(100% - 10px) 100%,0 100%)}" +
    "#canvas-shell .cs-grade.cs-warn{background:var(--deus-yellow)}" +
    "@media (prefers-reduced-motion: reduce){#canvas-shell button{transition:none}}" +
    (parseUrl(here).port === "8899"
      ? "#bar{margin-top:" + BAR_H + "px}#term{top:" + (45 + BAR_H) + "px !important}"
      : (parseUrl(here).port === "8901" || parseUrl(here).port === "8897")
        ? "body{padding-top:" + BAR_H + "px !important;box-sizing:border-box}"
        : "");
  document.documentElement.appendChild(style);

  var bar = document.createElement("div");
  bar.id = "canvas-shell";
  document.documentElement.appendChild(bar);

  function el(tag, cls, text) {
    var n = document.createElement(tag);
    if (cls) n.className = cls;
    if (text != null) n.textContent = text;
    return n;
  }
  function barButton(label, title, fn) {
    var b = el("button", null, label);
    b.title = title; b.tabIndex = -1;
    b.addEventListener("mousedown", function (ev) { ev.preventDefault(); });
    b.addEventListener("click", function () { fn(); });
    return b;
  }
  function navigate(move) {
    if (!move.target) return;
    journal((move.state.pending && move.state.pending.action) || "goto", move.target);
    persist(move.state);
    syncSelect(move.target);
    window.location.href = withStateFragment(move.target, move.state);
  }
  function goHome() { navigate(goTo(state, HOME, "home")); }
  function closeSurface() {
    // Cmd-W / close: back to Mission home, never quit the app.
    if (normUrl(here) !== normUrl(HOME)) goHome();
  }

  function closeMenus() {
    if (openMenu) { openMenu.remove(); openMenu = null; }
  }
  function showMenu(anchor, rows) {
    var wasOpen = openMenu && openMenu.dataset.anchor === anchor;
    closeMenus();
    if (wasOpen) return;
    var menu = el("div", "cs-menu");
    menu.dataset.anchor = anchor;
    var rect = anchor.getBoundingClientRect();
    menu.style.left = Math.max(4, Math.min(rect.left, window.innerWidth - 240)) + "px";
    rows.forEach(function (row) {
      var b = el("button");
      b.tabIndex = -1;
      b.appendChild(el("span", null, row.label));
      if (row.hint) b.appendChild(el("span", "cs-hint", row.hint));
      b.addEventListener("mousedown", function (ev) { ev.preventDefault(); });
      b.addEventListener("click", function () { closeMenus(); row.fn(); });
      menu.appendChild(b);
    });
    document.documentElement.appendChild(menu);
    openMenu = menu;
  }

  function currentDesktop() {
    var crumbs = breadcrumbs(here, document.title);
    var name = crumbs.length > 1 ? crumbs[1].label : "";
    return DESKTOPS.filter(function (d) { return d.name === name; })[0] || null;
  }
  function visibleDesktops() {
    return DESKTOPS.filter(function (d) { return audience === "private" || !d.private; });
  }
  function desktopMenu(anchor) {
    var cur = currentDesktop();
    showMenu(anchor, visibleDesktops().map(function (d, i) {
      return {
        label: (cur && cur.id === d.id ? "● " : "○ ") + d.name,
        hint: "⌘" + (DESKTOPS.indexOf(d) + 1),
        fn: function () { navigate(goTo(state, desktopTargetFor(state, d), "desktop")); }
      };
    }).concat([{ label: "Mission grid (all desktops)", hint: "⌘0", fn: goHome }]));
  }
  function recentsMenu(anchor) {
    var rows = state.recents
      .filter(function (r) { return normUrl(r.url) !== normUrl(here); })
      .map(function (r) {
        var crumbs = breadcrumbs(r.url, r.title);
        var label = audience === "private"
          ? (r.title || crumbs.map(function (c) { return c.label; }).join(" / "))
          : crumbs.map(function (c) { return c.label; }).join(" / ");
        return { label: label, hint: "", fn: function () { navigate(goTo(state, r.url, "recent")); } };
      });
    if (!rows.length) rows = [{ label: "No recents yet", hint: "", fn: function () {} }];
    rows.push({ label: "Open launcher…", hint: "⌘K", fn: openLauncher });
    showMenu(anchor, rows);
  }
  function openLauncher() {
    closeMenus();
    if (window.__canvasLauncher) window.__canvasLauncher.show();
  }

  var clockEl, badgeEl, audienceEl;
  function paint() {
    bar.innerHTML = "";
    var backBtn = barButton("<", "Back (⌘[)", function () { navigate(goBack(state)); });
    backBtn.disabled = !state.back.length;
    bar.appendChild(backBtn);
    var fwdBtn = barButton(">", "Forward (⌘])", function () { navigate(goForward(state)); });
    fwdBtn.disabled = !state.fwd.length;
    bar.appendChild(fwdBtn);
    bar.appendChild(barButton("Mission", "Home / Mission (⌘0)", goHome));

    breadcrumbs(here, document.title).slice(1).forEach(function (crumb, i) {
      if (i > 0) bar.appendChild(el("span", "cs-crumb", "/"));
      if (crumb.target) {
        bar.appendChild(barButton(crumb.label, crumb.label, (function (t) {
          return function () { navigate(goTo(state, t, "crumb")); };
        })(crumb.target)));
      } else {
        bar.appendChild(el("span", "cs-here", crumb.label));
      }
    });

    var desk = currentDesktop();
    var deskBtn = barButton("Desktops v",
      "Desktop quick-switch (full grid on Mission)", function () { desktopMenu(deskBtn); });
    bar.appendChild(deskBtn);
    bar.appendChild(barButton("Cmd-K Apps", "Spore launcher (⌘K)", openLauncher));
    bar.appendChild(barButton("Terminal", "Fleet terminal (⌘T)",
      function () { navigate(goTo(state, TERMINAL, "terminal")); }));

    var agentsBtn = barButton("Agents", "Agent chats / directors (⌘J)",
      function () { navigate(goTo(state, AGENTS, "agents")); });
    bar.appendChild(agentsBtn);
    badgeEl = el("span", "cs-badge", "");
    badgeEl.title = "Directors blocked / needing Avery";
    bar.appendChild(badgeEl);
    paintBadge();

    bar.appendChild(el("span", "cs-spacer"));
    if (CONFIG.grade) {
      var gb = gradeBadge(CONFIG.grade, CONFIG.backing);
      var gradeEl = el("span", "cs-grade" + (gb.warn ? " cs-warn" : ""), gb.label);
      gradeEl.title = "Shell grade " + gb.grade + ", backing " + gb.backing;
      bar.appendChild(gradeEl);
    }
    bar.appendChild(barButton("Guide", "Guide / control center (⌘G)",
      function () { toggleGuide(); }));
    audienceEl = barButton("", "Audience mode — click to toggle private/shared", toggleAudience);
    audienceEl.className = "cs-pill";
    bar.appendChild(audienceEl);
    paintAudience();
    bar.appendChild(barButton("?", "Shortcuts (⌘?)", toggleHelp));
    clockEl = el("span", "cs-clock", "");
    bar.appendChild(clockEl);
    paintClock();
  }
  function paintBadge() {
    if (!badgeEl) return;
    var show = audience === "private" && typeof badgeCount === "number" && badgeCount > 0;
    badgeEl.style.display = show ? "" : "none";
    if (show) badgeEl.textContent = String(badgeCount);
  }
  function paintAudience() {
    if (audienceEl) audienceEl.textContent =
      audience === "private" ? "Private" : "Shared";
  }
  function paintClock() {
    if (!clockEl) return;
    var d = new Date();
    clockEl.textContent =
      ("0" + d.getHours()).slice(-2) + ":" + ("0" + d.getMinutes()).slice(-2);
  }
  function toggleAudience() {
    audience = audience === "private" ? "shared" : "private";
    try { localStorage.setItem("canvas-shell-audience", audience); } catch (e) {}
    journal("audience:" + audience, null);
    closeMenus(); paint();
  }

  // Attention badge: keep-last-good, silent on failure (8901 may be
  // down or lack CORS until the agents lane lands it).
  function pollBadge() {
    if (audience !== "private" || typeof fetch === "undefined") return;
    fetch(DIRECTORS, { cache: "no-store" })
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(function (payload) {
        var n = blockedCount(payload);
        if (typeof n === "number") {
          badgeCount = n;
          try { localStorage.setItem("canvas-shell-badge", String(n)); } catch (e) {}
          paintBadge();
        }
      })
      .catch(function () {});
  }

  var help = document.createElement("div");
  help.id = "canvas-shell-help";
  help.innerHTML = '<div class="cs-card"><b>Canvas shell shortcuts</b>' +
    '<table style="border-collapse:collapse;margin-top:10px">' +
    [["⌘K", "Spore launcher"], ["⌘G", "Guide / control center"],
     ["⌘⇧←/→", "Channel prev/next (dock order, focus memory)"], ["⌘0", "Home / Mission"], ["⌘[ / ⌘]", "Back / forward"],
     ["⌘T", "Terminal"], ["⌘J", "Agents"], ["⌘1–7", "Desktops: " +
       DESKTOPS.map(function (d) { return d.name; }).join(", ")],
     ["⌘R", "Recents"], ["⌘W", "Close surface → Mission (never quits)"],
     ["⌘M", "Maximize / restore surface"], ["⌘? or ⌘/", "This help"],
     ["Esc", "Close menu/help, else back (passes through while typing)"]]
      .map(function (r) { return "<tr><td>" + r[0] + "</td><td>" + r[1] + "</td></tr>"; }).join("") +
    '</table><div style="margin-top:10px;color:#7d93a5;font-size:11px">' +
    "Shell navigates this window only; TV/page-hold untouched. " +
    "Full desktop grid lives on Mission.</div></div>";
  document.documentElement.appendChild(help);
  help.addEventListener("click", function () { toggleHelp(false); });
  function toggleHelp(force) {
    helpOpen = typeof force === "boolean" ? force : !helpOpen;
    help.style.display = helpOpen ? "block" : "none";
    if (!helpOpen && lastFocus && lastFocus.focus) lastFocus.focus();
  }

  // Guide / control center: overlay over page content, exact resume.
  var guide = document.createElement("div");
  guide.id = "canvas-shell-guide";
  document.documentElement.appendChild(guide);
  var guideOpen = false, guideSnap = null, guideSel = 0, guideBtns = [];
  function paintGuideSel() {
    guideBtns.forEach(function (b, i) {
      var on = i === guideSel;
      b.className = (b.className || "").replace(/ ?cs-selected/g, "") +
        (on ? " cs-selected" : "");
      if (on && b.focus) b.focus({ preventScroll: true });
    });
  }
  function toggleGuide(force) {
    var open = typeof force === "boolean" ? force : !guideOpen;
    if (open === guideOpen) return;
    guideOpen = open;
    if (open) {
      guideSnap = guideSnapshot(
        document.activeElement && document.activeElement.id,
        (window.scrollY || 0), here);
      var cur = currentDesktop();
      var card = el("div", "cs-card");
      var title = el("div", "cs-title");
      title.appendChild(el("b", null, "guide:"));
      title.appendChild(el("span", null, "Esc resumes exactly where you were"));
      card.appendChild(title);
      guideSel = 0; guideBtns = [];
      var lastSection = null;
      guideRows({ audience: audience, desktops: DESKTOPS,
        currentDesktopId: cur && cur.id }).forEach(function (row) {
        if (row.section && row.section !== lastSection) {
          lastSection = row.section;
          card.appendChild(el("div", "cs-section", row.section));
        }
        var b = el("button", row.current ? "cs-current" : null);
        if (row.section === "Channels") b.appendChild(el("span", "cs-dot"));
        b.appendChild(el("span", null, row.label));
        if (row.hint) b.appendChild(el("span", "cs-hint", row.hint));
        b.addEventListener("mouseenter", function () {
          guideSel = guideBtns.indexOf(b); paintGuideSel();
        });
        b.addEventListener("click", function () { guideAction(row.id); });
        guideBtns.push(b);
        card.appendChild(b);
      });
      guide.innerHTML = ""; guide.appendChild(card);
      guide.style.display = "block";
      paintGuideSel();
    } else {
      guide.style.display = "none";
      // Exact resume: restore scroll + focus captured at open.
      if (guideSnap && window.scrollTo) window.scrollTo(0, guideSnap.scrollY);
      if (lastFocus && lastFocus.focus) lastFocus.focus();
      guideSnap = null;
    }
  }
  function guideAction(id) {
    toggleGuide(false);
    if (id === "resume") return;
    if (id === "launcher") openLauncher();
    else if (id === "agents") navigate(goTo(state, AGENTS, "agents"));
    else if (id === "terminal") navigate(goTo(state, TERMINAL, "terminal"));
    else if (id === "home") goHome();
    else if (id === "recents") { var a = bar.querySelector("button"); if (a) recentsMenu(a); }
    else if (id === "audience") toggleAudience();
    else if (id === "help") toggleHelp();
    else if (id.indexOf("desktop:") === 0) {
      var d = DESKTOPS.filter(function (x) { return x.id === id.slice(8); })[0];
      if (d) navigate(goTo(state, desktopTargetFor(state, d), "desktop"));
    }
  }
  guide.addEventListener("click", function (ev) {
    if (ev.target === guide) toggleGuide(false);
  });

  function toggleMaximize() {
    maximized = !maximized;
    if (maximized) {
      bar.style.display = "none";
      var root = document.documentElement;
      if (root.requestFullscreen) {
        var p = root.requestFullscreen();
        if (p && p.catch) p.catch(function () {});
      }
    } else {
      bar.style.display = "flex";
      if (document.fullscreenElement && document.exitFullscreen) document.exitFullscreen();
    }
  }
  document.addEventListener("fullscreenchange", function () {
    if (!document.fullscreenElement && maximized) {
      maximized = false; bar.style.display = "flex";
    }
  });

  function isTyping(ev) {
    var t = ev.target;
    if (!t) return false;
    var tag = (t.tagName || "").toLowerCase();
    return tag === "input" || tag === "textarea" || tag === "select" ||
      t.isContentEditable === true ||
      (t.className && String(t.className).indexOf("xterm") >= 0);
  }

  document.addEventListener("keydown", function (ev) {
    if (guideOpen && (ev.key === "ArrowDown" || ev.key === "ArrowUp")) {
      ev.preventDefault();
      guideSel = (guideSel + (ev.key === "ArrowDown" ? 1 : -1) +
        guideBtns.length) % guideBtns.length;
      paintGuideSel();
      return;
    }
    if (guideOpen && ev.key === "Enter" && guideBtns[guideSel]) {
      ev.preventDefault(); guideBtns[guideSel].click(); return;
    }
    var action = shortcutFor(
      { meta: ev.metaKey, ctrl: ev.ctrlKey, shift: ev.shiftKey, key: ev.key },
      isTyping(ev));
    if (!action) return;
    if (action === "escape") {
      if (guideOpen) { toggleGuide(false); }
      else if (helpOpen) { toggleHelp(false); }
      else if (openMenu) { closeMenus(); }
      else if (maximized) { toggleMaximize(); }
      else { navigate(goBack(state)); }
      return;
    }
    ev.preventDefault();
    recordLatency(performance.now());
    lastFocus = document.activeElement;
    if (action === "guide") toggleGuide();
    else if (action === "channel-next" || action === "channel-prev") {
      var curD = currentDesktop();
      var nextD = channelStep(DESKTOPS, curD && curD.id,
        action === "channel-next" ? 1 : -1, audience);
      if (nextD) navigate(goTo(state, desktopTargetFor(state, nextD), "channel"));
    }
    else if (action === "launcher") openLauncher();
    else if (action === "home") goHome();
    else if (action === "back") navigate(goBack(state));
    else if (action === "forward") navigate(goForward(state));
    else if (action === "terminal") navigate(goTo(state, TERMINAL, "terminal"));
    else if (action === "agents") navigate(goTo(state, AGENTS, "agents"));
    else if (action === "close") closeSurface();
    else if (action === "maximize") toggleMaximize();
    else if (action === "help") toggleHelp();
    else if (action === "recents") {
      var anchor = bar.querySelector("button");
      if (anchor) recentsMenu(anchor);
    } else if (action.indexOf("desktop-") === 0) {
      var d = DESKTOPS[parseInt(action.slice(8), 10) - 1];
      if (d && (audience === "private" || !d.private)) {
        navigate(goTo(state, desktopTargetFor(state, d), "desktop"));
      }
    }
  }, true);
  document.addEventListener("click", function (ev) {
    if (openMenu && !openMenu.contains(ev.target) && !bar.contains(ev.target)) closeMenus();
  }, true);

  paint();
  var bgDesk = currentDesktop();
  var bg = backgroundFor(bgDesk && bgDesk.id, audience, CONFIG.backgrounds);
  bar.dataset.background = bg.kind;
  if (bg.kind === "photo") {
    bar.style.background = "rgba(5,9,12,.78)";
    bar.style.backdropFilter = "blur(14px)";
  }
  // Title may arrive after document-start paint; refresh breadcrumb +
  // recents title once parsed, without stealing focus.
  document.addEventListener("DOMContentLoaded", function () {
    if (document.title) {
      state.recents = state.recents.map(function (r, i) {
        return i === 0 ? { url: r.url, title: document.title, ts: r.ts } : r;
      });
      persist(state);
    }
    paint();
  });

  // Idle-by-events: clock wakes on the minute boundary; badge polls
  // only while visible+private, and re-checks on visibility return.
  function scheduleClock() {
    setTimeout(function () { paintClock(); scheduleClock(); },
      nextClockDelay(Date.now()));
  }
  function scheduleBadge() {
    setTimeout(function () {
      if (!document.hidden) pollBadge();
      scheduleBadge();
    }, 30000);
  }
  document.addEventListener("visibilitychange", function () {
    if (!document.hidden) { paintClock(); pollBadge(); }
  });
  pollBadge();
  scheduleBadge();
  scheduleClock();

  var paintMs = null;
  if (typeof requestAnimationFrame !== "undefined") {
    requestAnimationFrame(function () {
      paintMs = Math.round((performance.now() - t0) * 10) / 10;
      console.log("canvas-shell paint " + paintMs + "ms back=" + state.back.length +
        " here=" + stripFragment(here));
      try { localStorage.setItem("canvas-shell-paint-ms", String(paintMs)); } catch (e) {}
    });
  }


  // Quadrant/white guard U58 (Avery 2026-12-28): host owns stage
  // centering + black under-page on Studio like Neo U43. Page fit()
  // death (escaped-quote generator class) cannot quadrant/white.
  try {
    var qstyle = document.createElement("style");
    qstyle.id = "quadrant-guard-u58-host";
    qstyle.textContent = "html,body{background:#000!important}" +
      "#stage{transform:translate(-50%,-50%)}";
    (document.head || document.documentElement).appendChild(qstyle);
  } catch (e) {}
  function applyStageFit() {
    var st = document.getElementById("stage");
    if (!st) return;
    var cs = getComputedStyle(st);
    if (cs.left !== "50%" && Math.abs(parseFloat(cs.left) - innerWidth / 2) > 2) return;
    var bar = 38, tx = innerWidth / 2, ty = bar + (innerHeight - bar) / 2;
    // Nominal authored size, never rect/zoom: a tiny early
    // measurement self-locked giant (Avery studio-1 17:14 PT).
    var W = parseFloat(cs.width), H = parseFloat(cs.height);
    if (!(W >= 320 && W <= 1280)) W = 960;
    if (!(H >= 240 && H <= 960)) H = 600;
    var s = Math.min(innerWidth / W, (innerHeight - bar) / H);
    s = Math.max(0.3, Math.min(3, s)); // U36 zoom sanity clamp
    var r = st.getBoundingClientRect();
    var cx = r.left + r.width / 2, cy = r.top + r.height / 2;
    var z = parseFloat(st.style.zoom) || 0;
    if (Math.abs(z - s) < 0.01 && Math.abs(cx - tx) < 4 &&
        Math.abs(cy - ty) < 4 && r.width <= innerWidth + 1 &&
        r.height <= innerHeight - bar + 1) return;
    st.style.transform = "translate(-50%,-50%)";
    st.style.zoom = s;
  }
  applyStageFit();
  addEventListener("resize", applyStageFit);
  setInterval(applyStageFit, 500);

  window.__canvasShell = {
    core: core, state: function () { return state; },
    audience: function () { return audience; },
    paintMs: function () { return paintMs; },
    goHome: goHome, back: function () { navigate(goBack(state)); },
    guide: toggleGuide,
    latency: function () { return latencySummary(latencySamples); },
    dryRun: dryRunShellChange
  };
})();
