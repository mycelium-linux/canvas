const SCOPE_LABELS = {
  mission_control: "Mission Control",
  desktop: "Desktop",
  project: "Project",
  resource: "Resource",
};

const WIDGET_ORDER = [
  "presence-route",
  "exceptions",
  "outcomes",
  "milestones",
  "logs",
  "decisions",
  "kpis",
  "dependencies",
  "diffs",
  "resources",
  "notes",
  "scope-summary",
];

const expanded = new Set();
let bundle = null;
let scope = "mission_control";
let sheetTab = "margin";

const app = document.getElementById("app");
const scopeLabel = document.getElementById("scope-label");
const sheet = document.getElementById("sheet");
const sheetBackdrop = document.getElementById("sheet-backdrop");
const sheetBody = document.getElementById("sheet-body");

function esc(value) {
  return String(value ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}

function sourceLabel(source) {
  if (!source) return "Canvas snapshot";
  return String(source).replace(/^snapshot:/, "");
}

function observedLabel(value) {
  const n = Number(value);
  if (!Number.isFinite(n) || n <= 0) return "";
  const date = new Date(n);
  if (Number.isNaN(date.getTime())) return "";
  return date.toLocaleString([], {
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

function timeLabel(value) {
  const n = Number(value);
  if (!Number.isFinite(n) || n <= 0) return "";
  const date = new Date(n);
  if (Number.isNaN(date.getTime())) return String(value);
  return date.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
}

function stateClass(state) {
  return ["good", "warning", "critical", "neutral"].includes(state)
    ? state
    : "neutral";
}

function footer(data) {
  const parts = [sourceLabel(data?.source)];
  const at = observedLabel(data?.observed_at);
  if (at) parts.push(at);
  return `<div class="source">${esc(parts.join(" · "))}</div>`;
}

function emptyState(data) {
  const detail = data?.detail || "No observed data for this scope.";
  return `<div class="empty">${esc(detail)}</div>`;
}

function rowMarkup(node) {
  return `
    <div class="row">
      <span class="dot ${stateClass(node.state)}" aria-hidden="true"></span>
      <div>
        <div class="row-label">${esc(node.label)}</div>
        ${node.detail ? `<div class="row-detail">${esc(node.detail)}</div>` : ""}
      </div>
    </div>`;
}

function eventMarkup(entry) {
  return `
    <div class="log">
      <time>${esc(timeLabel(entry.timestamp) || entry.timestamp)}</time>
      <span class="dot event-dot ${stateClass(entry.level)}" aria-hidden="true"></span>
      ${esc(entry.message)}
    </div>`;
}

function showMore(key, shown, total) {
  const isOpen = expanded.has(key);
  if (isOpen) {
    return `<button class="show-more" type="button" data-toggle="${esc(key)}">Show fewer</button>`;
  }
  const count = total - shown;
  if (count <= 0) return "";
  return `<button class="show-more" type="button" data-toggle="${esc(key)}">Show ${count} more</button>`;
}

function renderStatusList(id, spec) {
  const data = spec.data || {};
  const nodes = Array.isArray(spec.nodes) ? spec.nodes : [];
  const key = `${scope}:${id}`;
  const open = expanded.has(key);
  const shown = open ? nodes : nodes.slice(0, 3);
  const rows = shown.map(rowMarkup).join("");
  const more = nodes.length > 3 ? showMore(key, 3, nodes.length) : "";
  const content =
    data.state === "no_data"
      ? emptyState(data)
      : rows || `<div class="empty">No rows observed.</div>`;
  return `<section class="card">
    <h2>${esc(spec.title || id)}</h2>
    ${content}
    ${more}
    ${footer(data)}
  </section>`;
}

function renderEventLog(id, spec) {
  const data = spec.data || {};
  const entries = Array.isArray(spec.entries) ? spec.entries : [];
  const key = `${scope}:${id}`;
  const open = expanded.has(key);
  const shown = open ? entries : entries.slice(0, 4);
  const rows = shown.map(eventMarkup).join("");
  const more = entries.length > 4 ? showMore(key, 4, entries.length) : "";
  const content =
    data.state === "no_data"
      ? emptyState(data)
      : rows || `<div class="empty">No events observed.</div>`;
  return `<section class="card">
    <h2>${esc(spec.title || id)}</h2>
    ${content}
    ${more}
    ${footer(data)}
  </section>`;
}

function renderRichCard(id, spec) {
  const data = spec.data || {};
  return `<section class="card">
    <h2>${esc(spec.title || id)}</h2>
    ${
      data.state === "no_data"
        ? emptyState(data)
        : `<p class="body">${esc(spec.body || "")}</p>`
    }
    ${footer(data)}
  </section>`;
}

function renderWidget(id, widget) {
  const spec = widget?.spec || {};
  const kind = spec.kind?.kind || spec.kind || "";
  if (kind === "status_list") return renderStatusList(id, spec);
  if (kind === "event_log") return renderEventLog(id, spec);
  if (kind === "rich_card") return renderRichCard(id, spec);
  if (kind === "table") {
    const data = spec.data || {};
    const columns = Array.isArray(spec.columns) ? spec.columns : [];
    const rows = Array.isArray(spec.rows) ? spec.rows : [];
    const head = columns.length
      ? `<div class="row-detail"><strong>${columns.map(esc).join(" · ")}</strong></div>`
      : "";
    const body = rows
      .slice(0, 4)
      .map(
        (row) =>
          `<div class="log">${row.map((cell) => esc(cell)).join(" · ")}</div>`,
      )
      .join("");
    return `<section class="card"><h2>${esc(spec.title || id)}</h2>
      ${head}${body || emptyState(data)}${footer(data)}</section>`;
  }
  return `<section class="card">
    <h2>${esc(spec.title || id)}</h2>
    <p class="body">${esc(JSON.stringify(spec, null, 2)).slice(0, 2000)}</p>
    ${footer(spec.data)}
  </section>`;
}

function orderedWidgets(view) {
  const widgets = view?.widgets || {};
  return Object.keys(widgets).sort((a, b) => {
    const ai = WIDGET_ORDER.indexOf(a);
    const bi = WIDGET_ORDER.indexOf(b);
    return (ai < 0 ? 99 : ai) - (bi < 0 ? 99 : bi) || a.localeCompare(b);
  });
}

function render() {
  if (!bundle) return;
  const view = bundle.views?.[scope];
  scopeLabel.textContent = SCOPE_LABELS[scope] || scope;
  if (!view) {
    app.innerHTML = `<div class="banner">No verified view document for ${esc(
      SCOPE_LABELS[scope],
    )}.</div>`;
    return;
  }
  const widgets = orderedWidgets(view)
    .map((id) => renderWidget(id, view.widgets[id]))
    .join("");
  const missing = Array.isArray(bundle.missing) && bundle.missing.length
    ? `<div class="banner">Missing view(s): ${esc(bundle.missing.join(", "))}</div>`
    : "";
  app.innerHTML = missing + widgets;
  for (const button of document.querySelectorAll(".bottom-nav button")) {
    button.setAttribute(
      "aria-selected",
      String(button.dataset.scope === scope),
    );
  }
  if (!sheet.hidden) renderSheet();
}

function findWidget(id) {
  const view = bundle?.views?.[scope];
  return view?.widgets?.[id]?.spec || null;
}

function routeText() {
  const route = findWidget("presence-route");
  if (!route) return "No presence route was observed at this scope.";
  return route.body || "No presence route was observed at this scope.";
}

function renderSheet() {
  for (const tab of document.querySelectorAll(".sheet-tabs button")) {
    tab.setAttribute("aria-selected", String(tab.dataset.tab === sheetTab));
  }
  if (sheetTab === "agent") {
    sheetBody.innerHTML = `
      <h3>Agent</h3>
      <p class="body">${esc(routeText())}</p>
      <p class="hint">Canvas owns the selected recipient. The shell must not reroute chat or voice.</p>`;
    return;
  }
  if (sheetTab === "margin") {
    const notes = findWidget("notes");
    const hasNotes = notes?.data?.state !== "no_data" && notes?.nodes?.length;
    sheetBody.innerHTML = hasNotes
      ? `<h3>Margin</h3><div class="rows">${notes.nodes
          .slice(0, 5)
          .map(rowMarkup)
          .join("")}</div>
         <p class="hint">${esc(notes.data?.detail || "Observed notes only.")}</p>`
      : `<h3>Margin</h3>
         <p>No canonical note store is observed at this scope.</p>
         <p class="hint">${esc(
           notes?.data?.detail ||
             "Open Resource for detailed notes. No annotation is invented.",
         )}</p>`;
    return;
  }
  const view = bundle?.views?.[scope];
  sheetBody.innerHTML = `
    <h3>Share</h3>
    <p><strong>Scope:</strong> ${esc(SCOPE_LABELS[scope] || scope)}</p>
    <p><strong>View:</strong> ${esc(view?.id || "unavailable")}</p>
    <p><span class="pill">ACL inherited from the resource</span>
       <span class="pill">Review only</span>
       <span class="pill">No publish authority</span></p>
    <p class="hint">No share link or collaborator grant is observed. Canvas does not create one from this sheet.</p>`;
}

function openSheet() {
  sheet.hidden = false;
  sheetBackdrop.hidden = false;
  renderSheet();
}

function closeSheet() {
  sheet.hidden = true;
  sheetBackdrop.hidden = true;
}

async function load() {
  try {
    const response = await fetch("/api/views", { cache: "no-store" });
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    bundle = await response.json();
    render();
  } catch (error) {
    app.innerHTML = `<div class="banner">Could not load observed views: ${esc(
      error.message,
    )}</div>`;
  }
}

document.querySelector(".bottom-nav").addEventListener("click", (event) => {
  const button = event.target.closest("button[data-scope]");
  if (!button) return;
  scope = button.dataset.scope;
  render();
  window.scrollTo({ top: 0, behavior: "smooth" });
});

app.addEventListener("click", (event) => {
  const button = event.target.closest("button[data-toggle]");
  if (!button) return;
  const key = button.dataset.toggle;
  if (expanded.has(key)) expanded.delete(key);
  else expanded.add(key);
  render();
});

document.getElementById("sheet-open").addEventListener("click", openSheet);
document.getElementById("sheet-close").addEventListener("click", closeSheet);
sheetBackdrop.addEventListener("click", closeSheet);

document.querySelector(".sheet-tabs").addEventListener("click", (event) => {
  const button = event.target.closest("button[data-tab]");
  if (!button) return;
  sheetTab = button.dataset.tab;
  renderSheet();
});

document.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && !sheet.hidden) closeSheet();
});

load();
