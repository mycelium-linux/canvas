// Canvas spore launcher overlay (Mu host). Injected at document start;
// catalog JSON is substituted by the host (__CANVAS_LAUNCHER_CATALOG__).
// Keyboard-first: Cmd/Ctrl-K or the corner button opens, type to fuzzy
// search, arrows + Enter launch, Esc closes. Launch navigates directly
// (select+poll throttles to ~60s when occluded) but syncs the screen
// selection first, or the page's /state poll yanks back to the
// previously selected page (2026-12-22 Personal bug).
(function () {
  if (window.__canvasLauncher) return;
  var catalog = __CANVAS_LAUNCHER_CATALOG__;
  var audience = __CANVAS_LAUNCHER_AUDIENCE__; // "private" | "shared" | "tv"
  var recents = [];
  try { recents = JSON.parse(localStorage.getItem("canvas-launcher-recents") || "[]"); } catch (e) {}
  var open = false, query = "", selected = 0, t0 = 0;

  function fuzzy(q, s) {
    if (!q) return 0;
    var score = 0, qi = 0, prev = false, boundary = true;
    for (var i = 0; i < s.length && qi < q.length; i++) {
      if (s[i].toLowerCase() === q[qi].toLowerCase()) {
        score += 10 + (prev ? 15 : 0) + (boundary ? 20 : 0) + (i === 0 ? 25 : 0);
        prev = true; qi++;
      } else { prev = false; score -= 1; }
      boundary = " -_./".indexOf(s[i]) >= 0;
    }
    return qi === q.length ? score : null;
  }
  function ranked() {
    return catalog
      .filter(function (e) { return audience === "private" || !e.private; })
      .map(function (e) {
        var base = 0;
        if (query) {
          var scores = [fuzzy(query, e.name),
            (function (v) { return v === null ? null : v - 30; })(fuzzy(query, e.id)),
            (function (v) { return v === null ? null : v - 60; })(fuzzy(query, e.summary || ""))]
            .filter(function (v) { return v !== null; });
          if (!scores.length) return null;
          base = Math.max.apply(null, scores);
        }
        var total = base * 1000;
        var r = recents.indexOf(e.id);
        if (r >= 0) total += (12 - r) * 10;
        if (e.running) total += 50;
        if (e.health === "missing" || e.health === "down") total -= 100000;
        return { e: e, total: total };
      })
      .filter(Boolean)
      .sort(function (a, b) { return b.total - a.total || a.e.name.localeCompare(b.e.name); })
      .map(function (x) { return x.e; });
  }
  var root, input, list;
  function build() {
    root = document.createElement("div");
    root.id = "canvas-launcher";
    root.style.cssText = "position:fixed;inset:0;z-index:2147483647;display:none;background:rgba(0,0,0,.55);font-family:-apple-system,system-ui,sans-serif";
    root.innerHTML =
      '<div style="width:min(560px,92vw);margin:12vh auto;background:#05090c;border:1px solid #164e63;border-radius:14px;color:#e8fbff;box-shadow:0 24px 80px rgba(0,0,0,.7);overflow:hidden">' +
      '<input id="cl-q" placeholder="Open spore…" autocomplete="off" style="width:100%;box-sizing:border-box;background:#05090c;color:#e8fbff;border:0;border-bottom:1px solid #164e63;padding:16px 18px;font-size:18px;outline:none">' +
      '<div id="cl-list" style="max-height:46vh;overflow:auto"></div>' +
      '<div style="padding:8px 14px;font-size:11px;color:#7d93a5;border-top:1px solid #0e2a38">↑↓ select · Enter open · Esc close</div></div>';
    document.documentElement.appendChild(root);
    input = root.querySelector("#cl-q");
    if (window.__canvasTargetIds)
      window.__canvasTargetIds.stamp(input, "launcher:query", "Open spore");
    list = root.querySelector("#cl-list");
    input.addEventListener("input", function () { query = input.value.trim(); selected = 0; paint(); });
    root.addEventListener("click", function (ev) { if (ev.target === root) close(); });
    // DE shell bar carries the launcher button; corner pill only when
    // the shell is absent (CANVAS_SHELL=0).
    if (window.__canvasShell) return;
    var btn = document.createElement("button");
    btn.textContent = "⌘K Apps";
    btn.style.cssText = "position:fixed;top:10px;right:12px;z-index:2147483646;background:rgba(5,9,12,.82);color:#67e8f9;border:1px solid #164e63;border-radius:999px;padding:6px 12px;font-size:12px;cursor:pointer";
    if (window.__canvasTargetIds)
      window.__canvasTargetIds.stamp(btn, "shell:launcher", "Spore launcher (⌘K)");
    btn.addEventListener("click", show);
    document.documentElement.appendChild(btn);
  }
  function dot(e) {
    var c = e.health === "healthy" ? "#4ade80" : e.health === "degraded" ? "#facc15"
      : e.health === "missing" || e.health === "down" ? "#f87171" : "#64748b";
    return '<span style="color:' + c + '">●</span>';
  }
  function paint() {
    var rows = ranked();
    if (selected >= rows.length) selected = Math.max(0, rows.length - 1);
    list.innerHTML = rows.map(function (e, i) {
      var dead = e.health === "missing" || e.health === "down";
      var tid = window.__canvasTargetIds ? window.__canvasTargetIds.id.launcher(e.id) : "";
      return '<div data-i="' + i + '" data-target-id="' + tid + '"' +
        (e.private ? ' data-private="1"' : "") +
        ' data-tip="' + e.name.replace(/"/g, "") + '" style="padding:10px 16px;cursor:' + (dead ? "default" : "pointer") +
        ';opacity:' + (dead ? .45 : 1) + ';background:' + (i === selected ? "#0b2231" : "transparent") + '">' +
        dot(e) + ' <b>' + e.name + '</b>' + (e.running ? ' <span style="color:#67e8f9;font-size:11px">running</span>' : "") +
        (e.host ? ' <span style="color:#7d93a5;font-size:11px">' + e.host + '</span>' : "") +
        '<div style="color:#94a3b8;font-size:12px;margin-left:18px">' + (e.summary || "") +
        (dead ? " · not installed" : !e.target ? " · native launch only" : "") + '</div></div>';
    }).join("") || '<div style="padding:16px;color:#94a3b8">No spores match</div>';
    Array.prototype.forEach.call(list.children, function (el) {
      el.addEventListener("click", function () { launch(rows[+el.dataset.i]); });
      el.addEventListener("mouseenter", function () { selected = +el.dataset.i; paint(); prefetch(rows[selected]); });
    });
    // Warm top launchable rows so Enter lands on a cached surface.
    rows.filter(function (e) { return e.health !== "missing" && e.health !== "down" && !e.running; })
      .slice(0, 3).forEach(prefetch);
  }
  var warmed = {};
  function prefetch(e) {
    if (!e || !e.target || warmed[e.id]) return;
    warmed[e.id] = 1;
    var l = document.createElement("link");
    l.rel = "prefetch"; l.href = e.target;
    document.head && document.head.appendChild(l);
  }
  function launch(e) {
    if (!e || !e.target || e.health === "missing" || e.health === "down") return;
    recents = [e.id].concat(recents.filter(function (id) { return id !== e.id; })).slice(0, 12);
    try { localStorage.setItem("canvas-launcher-recents", JSON.stringify(recents)); } catch (err) {}
    console.log("canvas-launcher launch " + e.id + " in " + Math.round(performance.now() - t0) + "ms");
    close();
    try {
      var u = new URL(e.target), scr = u.searchParams.get("screen");
      var slug = u.pathname.replace(/^\//, "").replace(/\.html$/, "");
      if (scr && slug && slug.indexOf("/") < 0)
        fetch(u.origin + "/select/" + encodeURIComponent(scr) + "/" +
          encodeURIComponent(slug), { keepalive: true }).catch(function () {});
    } catch (err) {}
    window.location.href = e.target; // direct navigation, selection synced
  }
  function show() {
    if (audience === "tv") return; // TV view-only, never types
    if (!root) build();
    open = true; query = ""; selected = 0; t0 = performance.now();
    root.style.display = "block";
    input.value = ""; paint(); input.focus();
    requestAnimationFrame(function () {
      console.log("canvas-launcher open " + Math.round(performance.now() - t0) + "ms");
    });
  }
  function close() { open = false; if (root) root.style.display = "none"; }
  document.addEventListener("keydown", function (ev) {
    if ((ev.metaKey || ev.ctrlKey) && ev.key.toLowerCase() === "k") { ev.preventDefault(); open ? close() : show(); return; }
    if (!open) return;
    var rows = ranked();
    if (ev.key === "Escape") close();
    else if (ev.key === "ArrowDown") { ev.preventDefault(); selected = Math.min(rows.length - 1, selected + 1); paint(); }
    else if (ev.key === "ArrowUp") { ev.preventDefault(); selected = Math.max(0, selected - 1); paint(); }
    else if (ev.key === "Enter") { ev.preventDefault(); launch(rows[selected]); }
  }, true);
  window.__canvasLauncher = { show: show, close: close, ranked: ranked,
    snapshot: function () {
      return window.__canvasTargetIds && root
        ? window.__canvasTargetIds.snapshot(root, audience) : [];
    } };
})();
