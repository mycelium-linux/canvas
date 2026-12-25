// Target-id scheme + snapshot tests. Run: node tests/target-ids.test.js
"use strict";
const assert = require("assert");
const TID = require("../src/target-ids.js");
let passed = 0;
function check(name, fn) { fn(); passed++; console.log("ok - " + name); }

check("scheme matches Dec 23 canon", () => {
  assert.strictEqual(TID.id.shell("back"), "shell:back");
  assert.strictEqual(TID.id.dock("mission"), "dock:mission");
  assert.strictEqual(TID.id.desktop("FPL"), "desktop:fpl");
  assert.strictEqual(TID.id.crumb(["FPL", "Transmog"]), "crumb:fpl/transmog");
  assert.strictEqual(TID.id.guide("desktop:fpl"), "guide:desktop:fpl");
  assert.strictEqual(TID.id.launcher("dev.fungos.deadwax"), "launcher:dev.fungos.deadwax");
  assert.strictEqual(TID.id.page("mission-neo"), "page:mission-neo");
  assert.strictEqual(TID.id.widget("fpl", "todo", "add"), "widget:fpl:todo:add");
  assert.strictEqual(TID.id.card("project", "Transmog"), "card:project:transmog");
  assert.strictEqual(TID.id.person("Ange"), "person:ange");
  assert.strictEqual(TID.id.todo("task-42"), "todo:task-42");
  assert.strictEqual(TID.id.feed("evt-7"), "feed:evt-7");
  assert.strictEqual(TID.id.flow("margin"), "flow:margin");
});

check("stable across re-renders, content never consulted", () => {
  const render = () => [TID.id.card("project", "transmog"), TID.id.todo("t1", "done")];
  assert.deepStrictEqual(render(), render());
  assert.strictEqual(TID.slug("  Hello, World! "), "hello-world");
  assert.strictEqual(TID.slug(""), "unnamed");
});

check("validity", () => {
  assert.ok(TID.isValid("shell:back") && TID.isValid("crumb:fpl/transmog"));
  assert.ok(!TID.isValid("shell") && !TID.isValid("Shell:back") &&
            !TID.isValid("shell:") && !TID.isValid("shell:back now"));
});

check("redaction drops personal on shared/tv, keeps private", () => {
  const page = [
    { target_id: "desktop:fpl", label: "FPL" },
    { target_id: "desktop:personal", label: "Personal", private: true },
    { target_id: "shell:badge", label: "3", private: true },
    { target_id: "flow:margin", label: "Margin $2,700", shared_label: "Margin lump" }
  ];
  for (const aud of ["shared", "tv"]) {
    const out = TID.redact(page, aud);
    assert.deepStrictEqual(out.map(d => d.target_id), ["desktop:fpl", "flow:margin"]);
    assert.strictEqual(out[1].label, "Margin lump");
  }
  assert.strictEqual(TID.redact(page, "private").length, 4);
});

check("uniqueness per page", () => {
  const page = [{ target_id: "shell:back" }, { target_id: "dock:mission" },
                { target_id: "shell:back" }];
  assert.deepStrictEqual(TID.duplicates(page), ["shell:back"]);
  assert.deepStrictEqual(TID.duplicates(page.slice(0, 2)), []);
});

// Minimal DOM stub: elements with getAttribute/tagName/textContent.
function fakeEl(attrs, text, tag) {
  return { tagName: tag || "BUTTON", textContent: text || "", disabled: false,
           getAttribute: k => (k in attrs ? attrs[k] : null) };
}
check("snapshot contains ids, redacted by audience", () => {
  const els = [
    fakeEl({ "data-target-id": "shell:back", "data-tip": "Back" }, "‹"),
    fakeEl({ "data-target-id": "desktop:personal", "data-private": "1" }, "Personal"),
    fakeEl({ "data-target-id": "card:project:transmog" }, "Transmog", "DIV")
  ];
  const root = { querySelectorAll: () => els };
  const priv = TID.snapshot(root, "private");
  assert.deepStrictEqual(priv.map(d => d.target_id),
    ["shell:back", "desktop:personal", "card:project:transmog"]);
  assert.strictEqual(priv[0].label, "Back");
  assert.strictEqual(priv[2].role, "region");
  assert.deepStrictEqual(TID.snapshot(root, "tv").map(d => d.target_id),
    ["shell:back", "card:project:transmog"]);
});

check("stamp sets data-target-id beside data-tip", () => {
  const attrs = {};
  const el = { setAttribute: (k, v) => { attrs[k] = v; } };
  TID.stamp(el, "dock:mission", "Home / Mission");
  assert.strictEqual(attrs["data-target-id"], "dock:mission");
  assert.strictEqual(attrs["data-tip"], "Home / Mission");
  TID.stamp(el, "not valid", "x");
  assert.strictEqual(attrs["data-target-id"], "dock:mission");
});

console.log(passed + " passed");
