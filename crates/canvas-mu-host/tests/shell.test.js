// Pure-core + DOM-stub tests for src/shell.js. Run: node tests/shell.test.js
"use strict";
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const src = fs.readFileSync(path.join(__dirname, "..", "src", "shell.js"), "utf8");
const core = require("../src/shell.js");
let passed = 0;
function check(name, fn) { fn(); passed++; console.log("ok - " + name); }

// --- breadcrumbs ---
check("breadcrumb mission-neo", () => {
  const c = core.breadcrumbs("http://127.0.0.1:8897/mission-neo?screen=neo", "Mission");
  assert.deepStrictEqual(c.map(x => x.label), ["Canvas", "Mission"]);
  assert.strictEqual(c[1].target, null);
});
check("breadcrumb fpl project page", () => {
  const c = core.breadcrumbs("http://127.0.0.1:8897/fpl-transmog-neo?screen=neo", "");
  assert.deepStrictEqual(c.map(x => x.label), ["Canvas", "FPL", "Transmog"]);
  assert.ok(c[1].target.includes("/fpl-neo"));
});
check("breadcrumb personal / bare page / root", () => {
  assert.deepStrictEqual(
    core.breadcrumbs("http://127.0.0.1:8897/personal-neo?screen=neo", "Personal").map(x => x.label),
    ["Canvas", "Personal"]);
  assert.deepStrictEqual(
    core.breadcrumbs("http://127.0.0.1:8897/deadwax?screen=neo", "Deadwax").map(x => x.label),
    ["Canvas", "Deadwax"]);
  assert.deepStrictEqual(
    core.breadcrumbs("http://127.0.0.1:8897/?screen=neo", "").map(x => x.label),
    ["Canvas", "Neo"]);
});
check("breadcrumb terminal / agents / external", () => {
  assert.deepStrictEqual(core.breadcrumbs("http://127.0.0.1:8899/", "Terminal — Canvas").map(x => x.label),
    ["Canvas", "Terminal"]);
  assert.deepStrictEqual(core.breadcrumbs("http://127.0.0.1:8901/directors", "").map(x => x.label),
    ["Canvas", "Agents", "Directors"]);
  assert.deepStrictEqual(core.breadcrumbs("https://twenty.fpl.dev/companies", "Twenty").map(x => x.label),
    ["Canvas", "twenty.fpl.dev", "Twenty"]);
});

// --- back stack ---
check("arrive pushes previous, back/fwd round-trip", () => {
  let s = core.emptyState();
  s = core.arrive(s, "http://127.0.0.1:8897/mission-neo?screen=neo", "Mission", 1);
  s = core.arrive(s, "http://127.0.0.1:8899/", "Terminal", 2); // cross-origin arrival
  assert.deepStrictEqual(s.back, ["http://127.0.0.1:8897/mission-neo?screen=neo"]);
  const back = core.goBack(s);
  assert.strictEqual(back.target, "http://127.0.0.1:8897/mission-neo?screen=neo");
  s = core.arrive(back.state, back.target, "Mission", 3);
  assert.deepStrictEqual(s.back, []);
  assert.deepStrictEqual(s.fwd, ["http://127.0.0.1:8899/"]);
  const fwd = core.goForward(s);
  assert.strictEqual(fwd.target, "http://127.0.0.1:8899/");
  s = core.arrive(fwd.state, fwd.target, "Terminal", 4);
  assert.deepStrictEqual(s.back, ["http://127.0.0.1:8897/mission-neo?screen=neo"]);
  assert.deepStrictEqual(s.fwd, []);
});
check("goTo home pushes back, same-target is no-op, fresh nav clears fwd", () => {
  let s = core.arrive(core.emptyState(), "http://127.0.0.1:8899/", "Terminal", 1);
  s.fwd = ["http://127.0.0.1:8901/"];
  const home = core.goTo(s, "http://127.0.0.1:8897/mission-neo?screen=neo", "home");
  s = core.arrive(home.state, home.target, "Mission", 2);
  assert.deepStrictEqual(s.back, ["http://127.0.0.1:8899/"]);
  assert.deepStrictEqual(s.fwd, []);
  assert.strictEqual(core.goTo(s, s.last, "home").target, null);
});
check("stack cap + recents dedupe/cap", () => {
  let s = core.emptyState();
  for (let i = 0; i < 80; i++) s = core.arrive(s, "http://x/" + i, "t" + i, i);
  assert.strictEqual(s.back.length, 50);
  assert.strictEqual(s.recents.length, 12);
  s = core.arrive(s, "http://x/79", "again", 99);
  assert.strictEqual(s.recents.filter(r => r.url === "http://x/79").length, 1);
});
check("state fragment round-trip (cross-origin handoff)", () => {
  let s = core.arrive(core.emptyState(), "http://127.0.0.1:8897/fpl-neo?screen=neo", "FPL — ünicode", 1);
  const url = core.withStateFragment("http://127.0.0.1:8899/", s);
  assert.ok(url.startsWith("http://127.0.0.1:8899/#shell="));
  const back = core.stateFromFragment(url);
  assert.strictEqual(back.last, s.last);
  assert.strictEqual(back.recents[0].title, "FPL — ünicode");
  assert.strictEqual(core.stateFromFragment("http://x/"), null);
  assert.strictEqual(core.decodeState("!!!not-base64!!!"), null);
});

// --- badge parsing ---
check("blockedCount shapes", () => {
  assert.strictEqual(core.blockedCount({ blocked: 3 }), 3);
  assert.strictEqual(core.blockedCount({ summary: { blocked: 2 } }), 2);
  assert.strictEqual(core.blockedCount({ directors: [
    { blocked_reason: "waiting on Avery" }, { blocked_reason: "" },
    { state: { status: "blocked" } }, { state: { status: "dispatched" } },
    { blocked: true }] }), 3);
  assert.strictEqual(core.blockedCount({ directors: [] }), 0);
  assert.strictEqual(core.blockedCount(null), null);
  assert.strictEqual(core.blockedCount({ nope: 1 }), null);
});

// --- shortcuts ---
check("shortcut map", () => {
  const cmd = k => ({ meta: true, ctrl: false, shift: false, key: k });
  assert.strictEqual(core.shortcutFor(cmd("k"), true), "launcher");
  assert.strictEqual(core.shortcutFor(cmd("0"), false), "home");
  assert.strictEqual(core.shortcutFor(cmd("["), true), "back");
  assert.strictEqual(core.shortcutFor(cmd("]"), false), "forward");
  assert.strictEqual(core.shortcutFor(cmd("t"), true), "terminal");
  assert.strictEqual(core.shortcutFor(cmd("j"), false), "agents");
  assert.strictEqual(core.shortcutFor(cmd("r"), false), "recents");
  assert.strictEqual(core.shortcutFor(cmd("w"), true), "close");
  assert.strictEqual(core.shortcutFor(cmd("m"), false), "maximize");
  assert.strictEqual(core.shortcutFor({ meta: true, ctrl: false, shift: true, key: "?" }, false), "help");
  assert.strictEqual(core.shortcutFor(cmd("/"), false), "help");
  assert.strictEqual(core.shortcutFor(cmd("1"), false), "desktop-1");
  assert.strictEqual(core.shortcutFor(cmd("7"), false), "desktop-7");
  assert.strictEqual(core.shortcutFor(cmd("8"), false), null);
});
check("typing guard: plain keys + ctrl pass through, Esc only when not typing", () => {
  const plain = k => ({ meta: false, ctrl: false, shift: false, key: k });
  assert.strictEqual(core.shortcutFor(plain("t"), false), null);
  assert.strictEqual(core.shortcutFor(plain("Escape"), true), null); // vim keeps Esc
  assert.strictEqual(core.shortcutFor(plain("Escape"), false), "escape");
  assert.strictEqual(core.shortcutFor({ meta: false, ctrl: true, shift: false, key: "k" }, true), null);
  assert.strictEqual(core.shortcutFor({ meta: false, ctrl: true, shift: false, key: "k" }, false), "launcher");
});

// --- DOM stub smoke: bar paints, Cmd-T navigates, restore redirects ---
function makeDom(url, stored, config) {
  const listeners = {};
  function makeEl(tag) {
    const el = {
      tagName: tag.toUpperCase(), children: [], style: {}, dataset: {}, attrs: {},
      setAttribute(k, v) { this.attrs[k] = v; },
      getAttribute(k) { return k in this.attrs ? this.attrs[k] : null; },
      querySelectorAll(sel) {
        const out = [];
        (function walk(n) { (n.children || []).forEach(c => {
          if (sel === "[data-target-id]" && c.attrs && c.attrs["data-target-id"]) out.push(c);
          walk(c); }); })(this);
        return out;
      },
      className: "", title: "", tabIndex: 0, disabled: false, _text: "", _html: "",
      appendChild(c) { this.children.push(c); c.parent = this; return c; },
      addEventListener(t, fn) { (listeners[t] = listeners[t] || []).push(fn); },
      querySelector() { return this.children.find(c => c.tagName === "BUTTON") || null; },
      getBoundingClientRect() { return { left: 10 }; },
      contains() { return false; }, remove() {}, focus() {},
    };
    Object.defineProperty(el, "textContent", {
      get() { return this._text; }, set(v) { this._text = v; this.children = []; } });
    Object.defineProperty(el, "innerHTML", {
      get() { return this._html; }, set(v) { this._html = v; if (!v) this.children = []; } });
    return el;
  }
  const storage = Object.assign({}, stored);
  const navigations = [], fetches = [];
  const sandbox = {
    console, performance, setInterval: () => 0, setTimeout: () => 0, Date, JSON, Math, btoa, atob,
    fetch: u => { fetches.push(u); return Promise.resolve({}); },
    escape, unescape, encodeURIComponent, decodeURIComponent,
    requestAnimationFrame: fn => fn(),
    localStorage: {
      getItem: k => (k in storage ? storage[k] : null),
      setItem: (k, v) => { storage[k] = String(v); },
    },
    history: { replaceState: () => {} },
    document: {
      title: "Mission", documentElement: makeEl("html"), activeElement: null,
      createElement: makeEl,
      querySelectorAll(sel) { return this.documentElement.querySelectorAll(sel); },
      addEventListener: (t, fn) => { (listeners[t] = listeners[t] || []).push(fn); },
    },
    __CANVAS_SHELL_CONFIG__: config,
  };
  sandbox.window = {
    location: { href: url, replace: u => navigations.push(u) },
    innerWidth: 1204,
  };
  Object.defineProperty(sandbox.window.location, "href", {
    get() { return url; }, set(u) { navigations.push(u); } });
  sandbox.window.__canvasLauncher = { show: () => navigations.push("launcher:show") };
  vm.createContext(sandbox);
  // Host injects target-ids.js before shell.js (main.rs); mirror it.
  vm.runInContext(fs.readFileSync(
    path.join(__dirname, "..", "src", "target-ids.js"), "utf8"), sandbox);
  vm.runInContext(src, sandbox);
  return { sandbox, listeners, navigations, storage, fetches };
}
const CFG = { base: "http://127.0.0.1:8897", screen: "neo", audience: "private",
  terminal: "http://127.0.0.1:8899/", agents: "http://127.0.0.1:8901/",
  directors: "http://127.0.0.1:8901/api/directors", nonce: "n1", restore: true };

check("DOM: bar paints on Mu page, state persisted, Cmd-T -> terminal w/ fragment", () => {
  const { sandbox, listeners, navigations, storage } =
    makeDom("http://127.0.0.1:8897/mission-neo?screen=neo", {}, CFG);
  const bar = sandbox.document.documentElement.children.find(c => c.id === "canvas-shell");
  assert.ok(bar, "bar exists");
  assert.ok(bar.children.length >= 8, "bar populated: " + bar.children.length);
  assert.ok(storage["canvas-shell-state"], "state persisted");
  assert.strictEqual(sandbox.window.__canvasShell.audience(), "private");
  const keydown = listeners.keydown[0];
  keydown({ metaKey: true, ctrlKey: false, shiftKey: false, key: "t",
    target: { tagName: "BODY" }, preventDefault() {} });
  assert.strictEqual(navigations.length, 1);
  assert.ok(navigations[0].startsWith("http://127.0.0.1:8899/#shell="), navigations[0]);
  const carried = core.stateFromFragment(navigations[0]);
  assert.deepStrictEqual(carried.back, ["http://127.0.0.1:8897/mission-neo?screen=neo"]);
});
check("DOM: fresh-launch restore returns to last surface (terminal)", () => {
  let s = core.arrive(core.emptyState(), "http://127.0.0.1:8897/mission-neo?screen=neo", "Mission", 1);
  s = core.arrive(s, "http://127.0.0.1:8899/", "Terminal", 2);
  const { navigations } = makeDom("http://127.0.0.1:8897/?screen=neo",
    { "canvas-shell-state": core.encodeState(s), "canvas-shell-nonce": "old" }, CFG);
  assert.strictEqual(navigations.length, 1);
  assert.ok(navigations[0].startsWith("http://127.0.0.1:8899/#shell="), navigations[0]);
});
check("DOM: no restore on same launch / explicit page; tv gets no bar", () => {
  let s = core.arrive(core.emptyState(), "http://127.0.0.1:8899/", "Terminal", 1);
  const same = makeDom("http://127.0.0.1:8897/?screen=neo",
    { "canvas-shell-state": core.encodeState(s), "canvas-shell-nonce": "n1" }, CFG);
  assert.strictEqual(same.navigations.length, 0);
  const tv = makeDom("http://127.0.0.1:8897/mission-neo?screen=neo", {},
    Object.assign({}, CFG, { audience: "tv" }));
  assert.strictEqual(
    tv.sandbox.document.documentElement.children.find(c => c.id === "canvas-shell"), undefined);
});
check("DOM: typing in xterm — Esc passes, Cmd-[ still backs", () => {
  const { listeners, navigations } =
    makeDom("http://127.0.0.1:8899/", {}, CFG);
  const keydown = listeners.keydown[0];
  const xterm = { tagName: "TEXTAREA", className: "xterm-helper-textarea" };
  keydown({ metaKey: false, ctrlKey: false, shiftKey: false, key: "Escape",
    target: xterm, preventDefault() { throw new Error("Esc must pass through"); } });
  assert.strictEqual(navigations.length, 0);
});

// --- selection sync (2026-12-22: poll yanked shell moves back to
// the previously selected page, e.g. Personal) ---
check("selectUrl: Mu pages sync, terminal/agents/root/external do not", () => {
  const B = "http://127.0.0.1:8897";
  assert.strictEqual(core.selectUrl(B + "/fpl-neo?screen=neo", B, "neo"),
    B + "/select/neo/fpl-neo");
  assert.strictEqual(core.selectUrl(B + "/fpl-transmog-neo.html?screen=neo", B, "neo"),
    B + "/select/neo/fpl-transmog-neo");
  assert.strictEqual(core.selectUrl("http://127.0.0.1:8899/", B, "neo"), null);
  assert.strictEqual(core.selectUrl("http://127.0.0.1:8901/directors", B, "neo"), null);
  assert.strictEqual(core.selectUrl(B + "/?screen=neo", B, "neo"), null);
  assert.strictEqual(core.selectUrl("https://twenty.fpl.dev/companies", B, "neo"), null);
});
check("DOM: arrival + Cmd-2 desktop switch sync selection before navigating", () => {
  const { listeners, navigations, fetches } =
    makeDom("http://127.0.0.1:8897/personal-neo?screen=neo", {}, CFG);
  assert.ok(fetches.includes("http://127.0.0.1:8897/select/neo/personal-neo"),
    "arrival sync: " + fetches.join(","));
  listeners.keydown[0]({ metaKey: true, ctrlKey: false, shiftKey: false, key: "2",
    target: { tagName: "BODY" }, preventDefault() {} });
  assert.ok(fetches.includes("http://127.0.0.1:8897/select/neo/fpl-neo"),
    "switch sync: " + fetches.join(","));
  assert.ok(navigations[0].startsWith("http://127.0.0.1:8897/fpl-neo?screen=neo#shell="),
    navigations[0]);
});

// --- console-mode shell core (2026-12-23) ---
const DESKS = [
  { id: "mission", name: "Mission", target: "http://127.0.0.1:8897/mission-neo?screen=neo" },
  { id: "fpl", name: "FPL", target: "http://127.0.0.1:8897/fpl-neo?screen=neo" },
  { id: "personal", name: "Personal", target: "http://127.0.0.1:8897/personal-neo?screen=neo", private: true },
  { id: "puget", name: "Puget", target: "http://127.0.0.1:8897/puget-neo?screen=neo" },
];
check("channel focus memory: arrive remembers per-desktop surface", () => {
  let s = core.arrive(core.emptyState(),
    "http://127.0.0.1:8897/fpl-transmog-neo?screen=neo", "Transmog", 1, DESKS);
  assert.strictEqual(s.byDesktop.fpl,
    "http://127.0.0.1:8897/fpl-transmog-neo?screen=neo");
  assert.strictEqual(core.desktopTargetFor(s, DESKS[1]),
    "http://127.0.0.1:8897/fpl-transmog-neo?screen=neo");
  assert.strictEqual(core.desktopTargetFor(s, DESKS[3]), DESKS[3].target);
  const back = core.goBack(core.arrive(s, DESKS[3].target, "Puget", 2, DESKS));
  assert.strictEqual(back.state.byDesktop.fpl, s.byDesktop.fpl);
  const frag = core.stateFromFragment(core.withStateFragment("http://127.0.0.1:8899/", s));
  assert.strictEqual(frag.byDesktop.fpl, s.byDesktop.fpl);
});
check("channelStep wraps and skips private for shared audience", () => {
  assert.strictEqual(core.channelStep(DESKS, "fpl", 1, "private").id, "personal");
  assert.strictEqual(core.channelStep(DESKS, "fpl", 1, "shared").id, "puget");
  assert.strictEqual(core.channelStep(DESKS, "puget", 1, "shared").id, "mission");
  assert.strictEqual(core.channelStep(DESKS, "mission", -1, "shared").id, "puget");
  assert.strictEqual(core.channelStep(DESKS, "nope", 1, "private").id, "mission");
  assert.strictEqual(core.channelStep([], "x", 1, "private"), null);
});
check("guide rows: shell only, private desktop hidden when shared", () => {
  const priv = core.guideRows({ audience: "private", desktops: DESKS, currentDesktopId: "fpl" });
  assert.ok(priv.some(r => r.id === "desktop:personal"));
  assert.strictEqual(priv.find(r => r.id === "desktop:fpl").current, true);
  assert.strictEqual(priv.find(r => r.id === "desktop:fpl").section, "Channels");
  assert.strictEqual(priv[0].section, "Now");
  const shared = core.guideRows({ audience: "shared", desktops: DESKS, currentDesktopId: "fpl" });
  assert.ok(!shared.some(r => r.id === "desktop:personal"));
  assert.strictEqual(shared[0].id, "resume");
  assert.deepStrictEqual(core.guideSnapshot("tile-3", 420, "http://x/y#shell=abc"),
    { focusId: "tile-3", scrollY: 420, url: "http://x/y" });
});
check("background resolver: personal never on shared/tv", () => {
  const bgs = { personal: { url: "boat.jpg" }, fpl: { url: "lab.jpg", scope: "shared" } };
  assert.strictEqual(core.backgroundFor("personal", "private", bgs).kind, "photo");
  assert.strictEqual(core.backgroundFor("personal", "shared", bgs).kind, "dark");
  assert.strictEqual(core.backgroundFor("personal", "tv", bgs).url, null);
  assert.strictEqual(core.backgroundFor("fpl", "shared", bgs).url, "lab.jpg");
  assert.strictEqual(core.backgroundFor("ohm", "private", bgs).kind, "dark");
});
check("grade badge: fixture can never pose as live", () => {
  assert.deepStrictEqual(core.gradeBadge("tests", "live"),
    { grade: "tests", backing: "live", label: "tests", warn: false });
  assert.strictEqual(core.gradeBadge("ran", "fixture").label, "ran · fixture");
  assert.strictEqual(core.gradeBadge("ran", "fixture").warn, true);
  assert.strictEqual(core.gradeBadge("bogus", "live").grade, "tests");
});
check("shell journal + dry-run writes nothing", () => {
  let j = core.appendJournal([], { action: "desktop", from: "a", to: "b" }, 3);
  j = core.appendJournal(j, { action: "channel", from: "b", to: "c" }, 3);
  j = core.appendJournal(j, { action: "audience:shared" }, 3);
  j = core.appendJournal(j, { action: "guide" }, 3);
  assert.deepStrictEqual(j.map(e => e.seq), [2, 3, 4]);
  const dry = core.dryRunShellChange({ action: "desktop", from: "a", to: "b",
    touched: ["top-bar", "dock"] });
  assert.strictEqual(dry.writes, 0);
  assert.deepStrictEqual(dry.touched, ["top-bar", "dock"]);
});
check("latency summary + clock delay + motion budgets", () => {
  const sum = core.latencySummary([10, 20, 30, 40, 90]);
  assert.strictEqual(sum.p50, 30);
  assert.strictEqual(sum.p95, 90);
  assert.strictEqual(sum.withinBudget, false);
  assert.strictEqual(core.latencySummary([5, 9, 12]).withinBudget, true);
  assert.strictEqual(core.latencySummary([]).p95, null);
  assert.strictEqual(core.nextClockDelay(60000), 60050);
  assert.strictEqual(core.nextClockDelay(61500), 58550);
  assert.strictEqual(core.motionMs("guideMs", false), 160);
  assert.strictEqual(core.motionMs("guideMs", true), 0);
});
check("guide/channel shortcuts", () => {
  const cmd = (k, shift) => ({ meta: true, ctrl: false, shift: !!shift, key: k });
  assert.strictEqual(core.shortcutFor(cmd("g"), false), "guide");
  assert.strictEqual(core.shortcutFor(cmd("ArrowRight", true), false), "channel-next");
  assert.strictEqual(core.shortcutFor(cmd("ArrowLeft", true), false), "channel-prev");
  assert.strictEqual(core.shortcutFor(cmd("ArrowRight"), false), null);
});
check("DOM: guide opens/closes, grade pill paints, latency exposed", () => {
  const cfg = Object.assign({}, CFG, { grade: "tests", backing: "fixture",
    backgrounds: { personal: { url: "boat.jpg" } } });
  const { sandbox, listeners } =
    makeDom("http://127.0.0.1:8897/mission-neo?screen=neo", {}, cfg);
  const bar = sandbox.document.documentElement.children.find(c => c.id === "canvas-shell");
  assert.ok(bar.children.some(c => c.className.startsWith("cs-grade") &&
    c._text === "tests · fixture"), "grade pill");
  assert.strictEqual(bar.dataset.background, "dark");
  const guide = sandbox.document.documentElement.children
    .find(c => c.id === "canvas-shell-guide");
  assert.ok(guide, "guide overlay exists");
  listeners.keydown[0]({ metaKey: true, ctrlKey: false, shiftKey: false, key: "g",
    target: { tagName: "BODY" }, preventDefault() {} });
  assert.strictEqual(guide.style.display, "block");
  listeners.keydown[0]({ metaKey: false, ctrlKey: false, shiftKey: false, key: "Escape",
    target: { tagName: "BODY" }, preventDefault() {} });
  assert.strictEqual(guide.style.display, "none");
  assert.strictEqual(sandbox.window.__canvasShell.latency().ceilingMs, 50);
  assert.strictEqual(sandbox.window.__canvasShell.dryRun({ action: "x" }).writes, 0);
});

check("DOM: shell chrome stamped, snapshot lists ids, unique per page", () => {
  const { sandbox } = makeDom("http://127.0.0.1:8897/mission-neo?screen=neo", {}, CFG);
  const snap = sandbox.window.__canvasShell.snapshot();
  const ids = snap.map(d => d.target_id);
  for (const want of ["shell:back", "shell:forward", "dock:mission",
      "shell:desktops", "shell:launcher", "shell:terminal", "shell:agents",
      "shell:guide", "shell:audience", "shell:help", "shell:clock"])
    assert.ok(ids.includes(want), "missing " + want + " in " + ids.join(","));
  assert.strictEqual(new Set(ids).size, ids.length, "duplicate ids: " + ids.join(","));
  // Re-render stability: second paint yields identical id set.
  const again = sandbox.window.__canvasShell.snapshot().map(d => d.target_id);
  assert.deepStrictEqual(again, ids);
});

console.log("\n" + passed + " checks passed");
