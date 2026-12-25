// Semantic target-ids for Canvas Mu surfaces (Canvas 100x, T1).
// Stable ids a resident screen-driver can act on without pixels:
//   shell:back  dock:mission  desktop:fpl  crumb:fpl/transmog
//   guide:desktop:fpl  launcher:dev.fungos.deadwax  page:deadwax
//   widget:todo  card:project:transmog  person:ange  todo:<task-id>
//   feed:<event-id>  flow:margin (presence-cursor canon)
// Rules: deterministic from identity, never from content/hash/order;
// lowercase slug segments joined by ':'; '/' only inside crumb paths.
// Emitted as data-target-id beside data-tip; snapshot() is the
// semantic tree the driver observes. Personal targets are dropped
// before listing on shared/tv audiences (redaction at emission).
(function () {
  "use strict";
  function slug(s) {
    return String(s == null ? "" : s).toLowerCase()
      .replace(/[^a-z0-9._-]+/g, "-").replace(/^-+|-+$/g, "") || "unnamed";
  }
  function join() {
    return Array.prototype.slice.call(arguments)
      .filter(function (p) { return p != null && p !== ""; })
      .map(function (p) { return String(p); }).join(":");
  }
  var id = {
    shell: function (action) { return join("shell", slug(action)); },
    dock: function (name) { return join("dock", slug(name)); },
    desktop: function (desktopId) { return join("desktop", slug(desktopId)); },
    crumb: function (path) {
      var parts = (Array.isArray(path) ? path : String(path).split("/"))
        .map(slug).filter(Boolean);
      return "crumb:" + (parts.join("/") || "canvas");
    },
    guide: function (rowId) { return join("guide", rowId); },
    launcher: function (appId) { return join("launcher", slug(appId)); },
    page: function (pageSlug) { return join("page", slug(pageSlug)); },
    widget: function (desktopId, widgetId, action) {
      return action ? join("widget", slug(desktopId), slug(widgetId), slug(action))
                    : join("widget", slug(widgetId));
    },
    card: function (kind, key) { return join("card", slug(kind), slug(key)); },
    person: function (key) { return join("person", slug(key)); },
    project: function (key) { return join("project", slug(key)); },
    todo: function (taskId, action) {
      return action ? join("todo", slug(taskId), slug(action)) : join("todo", slug(taskId));
    },
    feed: function (eventId) { return join("feed", slug(eventId)); },
    flow: function (key) { return join("flow", slug(key)); }
  };
  var VALID = /^[a-z][a-z0-9-]*(:[a-z0-9][a-z0-9._/-]*)+$/;
  function isValid(targetId) { return typeof targetId === "string" && VALID.test(targetId); }
  // Descriptor: {target_id,label,role,private?,shared_label?,disabled?}
  // Redaction: shared/tv drop private descriptors entirely (id+label
  // never listed); shared_label replaces label when present.
  function redact(descriptors, audience) {
    var shared = audience === "shared" || audience === "tv";
    return (descriptors || []).filter(function (d) {
      return d && isValid(d.target_id) && !(shared && d.private);
    }).map(function (d) {
      var out = { target_id: d.target_id, label: (shared && d.shared_label) || d.label || "",
                  role: d.role || "button" };
      if (d.disabled) out.disabled = true;
      if (!shared && d.private) out.private = true;
      return out;
    });
  }
  function duplicates(descriptors) {
    var seen = {}, dup = [];
    (descriptors || []).forEach(function (d) {
      if (seen[d.target_id]) dup.push(d.target_id); else seen[d.target_id] = 1;
    });
    return dup;
  }
  // Stamp a DOM element; data-tip beside it when a tip exists.
  function stamp(el, targetId, tip) {
    if (el && isValid(targetId)) {
      el.setAttribute("data-target-id", targetId);
      if (tip) el.setAttribute("data-tip", tip);
    }
    return el;
  }
  // Semantic snapshot from a DOM root: every stamped element, in
  // document order, redacted for audience. data-private="1" marks
  // personal targets; data-shared-label carries the lump label.
  function snapshot(root, audience) {
    if (!root || !root.querySelectorAll) return [];
    var els = root.querySelectorAll("[data-target-id]");
    var desc = Array.prototype.map.call(els, function (el) {
      return {
        target_id: el.getAttribute("data-target-id"),
        label: (el.getAttribute("data-tip") || el.textContent || "").trim().slice(0, 120),
        role: el.getAttribute("data-target-role") || (el.tagName === "BUTTON" ? "button" : "region"),
        private: el.getAttribute("data-private") === "1",
        shared_label: el.getAttribute("data-shared-label") || undefined,
        disabled: !!el.disabled
      };
    });
    return redact(desc, audience);
  }
  var api = { slug: slug, id: id, isValid: isValid, redact: redact,
              duplicates: duplicates, stamp: stamp, snapshot: snapshot };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  if (typeof window !== "undefined") window.__canvasTargetIds = api;
})();
