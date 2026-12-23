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
      tagName: tag.toUpperCase(), children: [], style: {}, dataset: {},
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
    console, performance, setInterval: () => 0, Date, JSON, Math, btoa, atob,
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

console.log("\n" + passed + " checks passed");
