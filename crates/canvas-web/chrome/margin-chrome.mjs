// Shared Canvas Margin/Agent/Share chrome renderer.
//
// Canonical renderer for the typed `fpl.margin.chrome-context@1` contract from
// `canvas-core::margin`. It is dependency-free ESM so the same bytes can be
// served by Canvas web surfaces and the FPL Sites preview host. It never creates
// grants, never publishes, and only enables deploy/rollback when the typed
// context's `allowed_actions` names them AND an explicit approval is checked.

export const CHROME_RENDERER_ID = 'fpl.margin.chrome-renderer@1';
export const TABS = Object.freeze(['margin', 'agent', 'share']);
export const TAB_LABELS = Object.freeze({ margin: 'Margin', agent: 'Agent', share: 'Share' });
export const ACTIONS = Object.freeze([
  'select_element',
  'create_annotation',
  'reply_annotation',
  'resolve_annotation',
  'reopen_annotation',
  'invoke_agent',
  'save_checkpoint',
  'preview_diff',
  'list_revisions',
  'deploy_revision',
  'rollback_revision',
]);

function esc(value) {
  return String(value ?? '').replace(/[&<>"']/g, (char) => ({
    '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;',
  }[char]));
}

export function actionsOf(context) {
  const list = context && Array.isArray(context.allowed_actions) ? context.allowed_actions : [];
  return new Set(list);
}

export function actionAllowed(context, action) {
  return actionsOf(context).has(action);
}

function scopeOf(context) {
  const share = context?.share || {};
  return share.scope || share.resource || context?.scope || context?.resource || {};
}

function aclOf(context) {
  const share = context?.share || {};
  if (share.acl) return share.acl;
  return {
    desktop_id: scopeOf(context).desktop_id,
    project_id: scopeOf(context).project_id,
    resource_kind: scopeOf(context).resource_kind,
    resource_id: scopeOf(context).resource_id,
    mode: share.mode || 'view',
    authorized: Boolean(share.authorized),
  };
}

function currentTab(context) {
  const tab = context?.tab_intent?.tab;
  return TABS.includes(tab) ? tab : 'margin';
}

function modeLabel(context) {
  const mode = aclOf(context).mode || context?.tab_intent?.mode || 'view';
  if (context?.principal === 'owner' && mode === 'edit') return 'owner edit';
  if (mode === 'edit') return 'grant edit';
  return mode;
}

export function renderPanelShell(context = null) {
  const active = currentTab(context);
  const tabButton = (tab) => `<button type="button" role="tab" aria-selected="${tab === active}" data-tab="${tab}" class="${tab === active ? 'on' : ''}">${TAB_LABELS[tab]}</button>`;
  const pane = (tab, body) => `<section role="tabpanel" data-pane="${tab}"${tab === active ? '' : ' hidden'}>${body}</section>`;
  return `<header class="cy-head">
  <div class="cy-brand"><span class="cy-mark" aria-hidden="true">T</span><div><strong>Theseus</strong><span class="cy-sub">Canvas chrome</span></div></div>
  <div class="cy-head-actions"><span data-mode class="cy-mode">${esc(modeLabel(context))}</span><button type="button" data-collapse aria-label="Collapse assistant">›</button></div>
</header>
<div class="cy-tabs" role="tablist" aria-label="Canvas chrome">${TABS.map(tabButton).join('')}</div>
${pane('margin', `<p class="cy-hint">Margin tools are secondary. Select text, right-click an element, or use Element/Region. Drawing tools are edit-only.</p>
<div class="cy-actions cy-tools"><button type="button" data-pick-element>Element</button><button type="button" data-region>Region</button><button type="button" data-draw="pen">Pen</button><button type="button" data-draw="highlight">Highlight</button><button type="button" data-draw="arrow">Arrow</button><button type="button" data-draw="rect">Rect</button><button type="button" data-undo>Undo</button><button type="button" data-clear>Clear</button></div>
<div class="cy-actions"><button type="button" data-shot disabled>Screenshot</button><button type="button" data-save disabled>Save annotation</button><button type="button" data-resolve disabled>Resolve</button><button type="button" data-reopen disabled>Reopen</button></div>
<div class="cy-selection" data-selection>Nothing selected</div><textarea data-text placeholder="What should change or be reviewed?"></textarea><div class="cy-list" data-list></div>`)}
${pane('agent', `<p class="cy-hint">Ask for a scoped edit. Selected page context is attached automatically; the server chooses the model and only an authorized edit grant can apply a draft.</p><label class="cy-model">Model <select data-model disabled></select></label><div class="cy-agent" data-agent>Select an element or annotation first.</div><div class="cy-actions"><button type="button" data-run disabled>Send to agent draft</button><button type="button" data-refresh>Refresh preview</button></div><div class="cy-log" data-log></div>`)}
${pane('share', `<div class="cy-share" data-share></div><div class="cy-actions"><button type="button" data-diff>Preview diff</button><button type="button" data-mobile>Mobile preview</button><button type="button" data-copy-link>Copy private link</button></div><pre class="cy-diff" data-diff-out></pre><div class="cy-revisions" data-revisions></div>`)}
<div class="cy-resizer" data-resizer title="Resize assistant"></div>`;
}

export function renderShareState(context) {
  const share = context?.share || {};
  const scope = scopeOf(context);
  const acl = aclOf(context);
  const collaborators = Array.isArray(share.collaborators) ? share.collaborators : [];
  const grantsCreated = Boolean(share.grants_created);
  const publish = share.publish || context?.tab_intent?.publish || 'explicit-only';
  return `<p class="cy-hint">Resource control center</p>
<div class="cy-card" data-share-mode="${esc(acl.mode || 'view')}">
  <div class="cy-scope"><span>Desktop</span><b>${esc(scope.desktop_id || '-')}</b><span>Project</span><b>${esc(scope.project_id || '-')}</b></div>
  <div class="cy-kv">Resource <code>${esc(scope.resource_id || '-')}</code></div>
  <div class="cy-kv">Revision <b>${esc(scope.revision ?? '-')}</b> · Mode <b>${esc(acl.mode || 'view')}</b> · Authorized <b>${acl.authorized ? 'yes' : 'no'}</b></div>
  <div class="cy-kv">Collaborators: ${collaborators.length ? collaborators.map((c) => `${esc(c.principal)} <span class="cy-pill">${esc(c.mode)}</span>`).join(' ') : 'none recorded'}</div>
  <div class="cy-policy"><span class="cy-pill">${grantsCreated ? 'grants created' : 'no new grants'}</span><span class="cy-pill">publish ${esc(publish)}</span></div>
</div>`;
}

export function renderRevisions(context, { approved = false } = {}) {
  const history = context?.revisions || {};
  const snapshots = Array.isArray(history.snapshots) ? history.snapshots : [];
  const deployments = Array.isArray(history.deployments) ? history.deployments : [];
  const canDeploy = actionAllowed(context, 'deploy_revision');
  const canRollback = actionAllowed(context, 'rollback_revision');
  const deployReady = canDeploy && approved;
  const rollbackReady = canRollback && approved;
  const rows = snapshots.slice().reverse().map((snapshot) => {
    const current = Number(history.current) === Number(snapshot.revision);
    return `<div class="cy-rev" data-rev="${esc(snapshot.revision)}">
  <div class="cy-rev-head"><b>rev ${esc(snapshot.revision)}</b><code>${esc(String(snapshot.content_id || '').slice(0, 22))}</code>${current ? '<span class="cy-pill on">current</span>' : ''}</div>
  <div class="cy-kv">${esc(snapshot.event || 'snapshot')} · <code>${esc(snapshot.artifact || '')}</code></div>
  <div class="cy-rev-actions"><button type="button" data-deploy="${esc(snapshot.revision)}"${deployReady ? '' : ' disabled'}>Deploy</button><button type="button" data-rollback="${esc(snapshot.revision)}"${rollbackReady ? '' : ' disabled'}>Rollback</button></div>
</div>`;
  }).join('');
  const deployRows = deployments.slice(-6).reverse().map((deployment) => `<div class="cy-rev cy-deploy-row"><b>${esc(deployment.action)}</b> rev ${esc(deployment.revision)} · ${esc(deployment.principal)} · ${esc(new Date(deployment.at).toISOString())}</div>`).join('');
  return `<p class="cy-hint">Revisions and deploy history</p>
<label class="cy-approve"><input type="checkbox" data-approve${approved ? ' checked' : ''}><span>Explicit owner approval for this exact local preview revision</span></label>
<div class="cy-rev-list">${rows || '<p class="cy-hint">No immutable preview revisions recorded yet.</p>'}</div>
${deployments.length ? `<p class="cy-hint">Deployments</p><div class="cy-rev-list">${deployRows}</div>` : ''}`;
}

export function applyActionGating(panel, context) {
  if (!panel) return;
  const allowed = actionsOf(context);
  if (allowed.size === 0) return;
  const map = [
    ['[data-pick-element]', 'create_annotation'],
    ['[data-region]', 'create_annotation'],
    ['[data-draw]', 'create_annotation'],
    ['[data-undo]', 'create_annotation'],
    ['[data-clear]', 'create_annotation'],
    ['[data-shot]', 'create_annotation'],
    ['[data-save]', 'create_annotation'],
    ['[data-resolve]', 'resolve_annotation'],
    ['[data-reopen]', 'reopen_annotation'],
    ['[data-run]', 'invoke_agent'],
  ];
  for (const [selector, action] of map) {
    for (const button of panel.querySelectorAll(selector)) {
      if (!allowed.has(action)) button.disabled = true;
    }
  }
}

export function renderPreviewShell({
  site = '',
  viewport = 'mobile',
  src = '',
  revision = null,
  title = null,
} = {}) {
  const safe = String(site).replace(/[^a-z0-9-]/gi, '');
  const safeTitle = title || safe;
  const mobile = viewport === 'mobile';
  const srcWithRevision = revision ? `${src}${src.includes('?') ? '&' : '?'}rev=${encodeURIComponent(revision)}` : src;
  return `<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover"><meta name="robots" content="noindex,nofollow"><title>${esc(safeTitle)} preview</title><style>${CHROME_CSS}</style></head><body class="cy-preview-shell${mobile ? ' is-mobile' : ' is-desktop'}">
<header class="cy-shell-bar">
  <div class="cy-shell-title"><span class="cy-mark" aria-hidden="true">S</span><div><strong>${esc(safe)}</strong><span>local preview shell</span></div></div>
  <nav class="cy-viewport-switch" aria-label="Preview viewport">
    <a class="${mobile ? '' : 'on'}" href="/calloway/editor/preview-shell?site=${encodeURIComponent(safe)}&viewport=desktop">Desktop</a>
    <a class="${mobile ? 'on' : ''}" href="/calloway/editor/preview-shell?site=${encodeURIComponent(safe)}&viewport=mobile">Mobile</a>
  </nav>
  <span class="cy-shell-meta">${mobile ? '390 × 844' : '1280 × 900'} · local pointer only</span>
</header>
<main class="cy-shell-stage">
  <div class="cy-device-frame" data-viewport="${mobile ? 'mobile' : 'desktop'}">
    <iframe id="preview-frame" title="${esc(safeTitle)} preview" src="${srcWithRevision}" width="${mobile ? '390' : '1280'}" height="${mobile ? '844' : '900'}"></iframe>
  </div>
</main>
</body></html>`;
}

export const CHROME_CSS = `
#calloway-margin{box-sizing:border-box;--cy-w:380px;position:fixed;z-index:2147483647;right:0;top:0;height:100dvh;width:var(--cy-w);max-width:100vw;overflow:auto;background:#fbfaf7;color:#141414;border-left:1px solid #c9cbc4;box-shadow:-1px 0 0 #0001;font:14px/1.42 Inter,ui-sans-serif,system-ui,-apple-system,BlinkMacSystemFont,"Segoe UI",sans-serif;padding:12px;transition:width .18s ease,transform .18s ease;overscroll-behavior:contain}
#calloway-margin *{box-sizing:border-box}
#calloway-margin .cy-head{display:flex;justify-content:space-between;align-items:center;gap:8px;margin:-2px 0 10px;position:sticky;top:-12px;background:#fbfaf7;padding:8px 0;z-index:2}
#calloway-margin .cy-brand{display:flex;align-items:center;gap:8px;min-width:0}
#calloway-margin .cy-mark{display:grid;place-items:center;width:26px;height:26px;border-radius:7px;background:#141414;color:#fff;font-weight:800;font-size:11px;letter-spacing:.02em;flex:0 0 auto}
#calloway-margin .cy-brand strong{display:block;font-size:11px;letter-spacing:.12em;text-transform:uppercase;color:#343631;line-height:1.15}
#calloway-margin .cy-sub{display:block;font-size:10px;color:#777a74;line-height:1.2;letter-spacing:.02em}
#calloway-margin .cy-head-actions{display:flex;align-items:center;gap:4px}
#calloway-margin header button{background:none;border:0;color:#141414;font-size:22px;min-width:32px;min-height:32px;cursor:pointer;padding:0 4px}
#calloway-margin button{background:#fff;border:1px solid #c9cbc4;color:#141414;border-radius:0;padding:8px 10px;cursor:pointer;font:inherit;min-height:40px;transition:background .12s,border-color .12s}
#calloway-margin button:hover:not([disabled]){background:#f2f1ec;border-color:#a9aca4}
#calloway-margin button[disabled]{opacity:.4;cursor:not-allowed}
#calloway-margin .cy-tabs{display:flex;gap:0;margin:0 0 12px;border-bottom:1px solid #c9cbc4;overflow:auto}
#calloway-margin .cy-tabs button{border:0;border-bottom:2px solid transparent;background:none;padding:9px 10px;font-size:11px;text-transform:uppercase;letter-spacing:.08em;min-height:40px;white-space:nowrap;flex:1}
#calloway-margin .cy-tabs .on{background:#141414;color:#fff;border-color:#141414}
#calloway-margin textarea{width:100%;min-height:96px;background:#fff;border:1px solid #c9cbc4;border-radius:0;color:#141414;padding:10px;margin:7px 0;font:inherit;resize:vertical}
#calloway-margin textarea:focus{outline:2px solid #14141433;border-color:#141414}
#calloway-margin .cy-hint{color:#5f625d;font-size:12px;line-height:1.45;margin:6px 0}
#calloway-margin .cy-actions{display:flex;gap:6px;flex-wrap:wrap;margin:8px 0}
#calloway-margin .cy-tools button{font-size:12px;padding:6px 8px;min-height:34px}
#calloway-margin .cy-selection{background:#f5f5f2;border:1px solid #d6d4cc;border-radius:0;padding:8px;font-size:12px;color:#343631;word-break:break-word}
#calloway-margin .cy-list{display:grid;gap:6px;margin-top:6px}
#calloway-margin .cy-item{display:block;width:100%;text-align:left;margin:0;background:#fff;border:1px solid #d6d4cc;line-height:1.35}
#calloway-margin .cy-item b{color:#1f6b4f;font-size:10px;text-transform:uppercase;letter-spacing:.04em}
#calloway-margin .cy-log{white-space:pre-wrap;font:11px/1.45 ui-monospace,SFMono-Regular,Menlo,monospace;color:#4f514c;max-height:220px;overflow:auto;background:#f5f5f2;padding:8px;margin-top:8px;border:1px solid #d6d4cc}
#calloway-margin .cy-agent{background:#f5f5f2;border:1px solid #d6d4cc;padding:8px;font-size:12px;color:#343631;margin:6px 0;white-space:pre-wrap}
#calloway-margin .cy-mode{font-size:10px;color:#5f625d;margin-left:auto;margin-right:6px;text-transform:uppercase;letter-spacing:.08em;white-space:nowrap}
#calloway-margin.review-only [data-draw],#calloway-margin.review-only [data-undo],#calloway-margin.review-only [data-clear]{display:none}
#calloway-margin .cy-model{display:block;color:#5f625d;font-size:11px;margin:6px 0;text-transform:uppercase;letter-spacing:.06em}
#calloway-margin .cy-model select{background:#fff;color:#141414;border:1px solid #c9cbc4;border-radius:0;margin-left:4px;padding:4px}
#calloway-margin.cy-collapsed{width:44px;padding:8px 6px;overflow:hidden}
#calloway-margin.cy-collapsed>*:not(header),#calloway-margin.cy-collapsed header>*:not(button){display:none}
#calloway-margin.cy-collapsed header{justify-content:center}
.cy-resizer{position:absolute;left:-3px;top:0;width:6px;height:100%;cursor:col-resize;background:transparent}
.cy-resizer:hover{background:#0000ff55}
#calloway-draw-overlay{position:fixed;inset:0;z-index:2147483646;pointer-events:none}#calloway-draw-overlay.active{pointer-events:auto;cursor:crosshair}
#calloway-context-menu{position:fixed;z-index:2147483647;background:#fbfaf7;border:1px solid #c9cbc4;padding:4px;box-shadow:0 12px 30px #0002}
#calloway-context-menu button{display:block;width:100%;text-align:left;background:none;border:0;color:#141414;padding:7px 12px;font:13px Inter,sans-serif}
#calloway-context-menu button:hover{background:#ecede8}
#calloway-margin .cy-share{margin:4px 0}
#calloway-margin .cy-card{background:#f5f5f2;border:1px solid #d6d4cc;padding:9px 10px;display:grid;gap:5px}
#calloway-margin .cy-scope{display:grid;grid-template-columns:auto 1fr;gap:3px 8px;font-size:12px;color:#5f625d}
#calloway-margin .cy-scope b{color:#141414;font-weight:650;overflow-wrap:anywhere}
#calloway-margin .cy-kv{font-size:12px;color:#343631;overflow-wrap:anywhere}
#calloway-margin .cy-card code,#calloway-margin .cy-rev code{font:10.5px/1.35 ui-monospace,SFMono-Regular,Menlo,monospace;color:#4f514c}
#calloway-margin .cy-policy{display:flex;gap:5px;flex-wrap:wrap;margin-top:2px}
#calloway-margin .cy-pill{display:inline-block;padding:2px 6px;border-radius:999px;border:1px solid #c9cbc4;background:#fff;color:#5f625d;font-size:10px;letter-spacing:.02em}
#calloway-margin .cy-pill.on{color:#fff;background:#141414;border-color:#141414;font-weight:700}
#calloway-margin .cy-rev-list{display:grid;gap:6px}
#calloway-margin .cy-rev{margin:0;padding:8px;border:1px solid #d6d4cc;background:#f5f5f2;font-size:12px}
#calloway-margin .cy-rev-head{display:flex;gap:6px;align-items:center;flex-wrap:wrap}
#calloway-margin .cy-rev-actions{display:flex;gap:5px;margin-top:6px}
#calloway-margin .cy-rev-actions button{font-size:11px;padding:4px 8px;min-height:30px}
#calloway-margin .cy-deploy-row{color:#4f514c}
#calloway-margin .cy-approve{display:flex;gap:7px;align-items:flex-start;font-size:12px;color:#4f514c;margin:6px 0 8px;background:#f1f5f0;border:1px solid #c8d6c5;padding:8px;cursor:pointer}
#calloway-margin .cy-approve input{margin:2px 0 0;accent-color:#1f6b4f}
#calloway-margin .cy-diff{white-space:pre-wrap;font:11px/1.4 ui-monospace,SFMono-Regular,Menlo,monospace;color:#4f514c;background:#f5f5f2;border:1px solid #d6d4cc;padding:8px;max-height:180px;overflow:auto;margin:6px 0 0}
body.cy-element{cursor:crosshair}body.cy-element #calloway-margin{cursor:auto}
body.cy-region{cursor:crosshair}body.cy-region #calloway-margin{cursor:auto}
body.cy-preview-shell{margin:0;background:radial-gradient(900px 500px at 20% -10%,#182838 0,#080d13 62%);color:#e8eef4;font:14px/1.4 -apple-system,BlinkMacSystemFont,"Segoe UI",sans-serif;min-height:100dvh}
.cy-shell-bar{display:flex;align-items:center;gap:12px;flex-wrap:wrap;padding:10px 16px;border-bottom:1px solid #223142;background:#0b1219e6;backdrop-filter:blur(10px);position:sticky;top:0;z-index:5}
.cy-shell-title{display:flex;align-items:center;gap:8px;min-width:0}.cy-shell-title strong{display:block;font-size:13px;line-height:1.15}.cy-shell-title span:not(.cy-mark){display:block;color:#8fa2b4;font-size:10px}
.cy-shell-title .cy-mark{display:grid;place-items:center;width:26px;height:26px;border-radius:8px;background:linear-gradient(135deg,#5ce1c2,#7d8cff);color:#06110e;font-weight:800;font-size:12px}
.cy-viewport-switch{display:inline-flex;gap:3px;padding:3px;background:#080e14;border:1px solid #243444;border-radius:10px;margin-left:auto}
.cy-viewport-switch a{padding:5px 10px;border-radius:7px;border:1px solid transparent;color:#9fb0bf;text-decoration:none;font-size:12px;font-weight:650}
.cy-viewport-switch a.on{background:#1f4d45;border-color:#43a68c;color:#d8fff4}
.cy-shell-meta{color:#7f92a4;font:10.5px/1.3 ui-monospace,SFMono-Regular,Menlo,monospace}
.cy-shell-stage{display:flex;justify-content:center;align-items:flex-start;padding:18px 14px 32px;min-height:calc(100dvh - 58px)}
.cy-device-frame{border:1px solid #2b3e51;border-radius:16px;background:#05090d;box-shadow:0 22px 70px #0009;overflow:hidden;max-width:100%}
.cy-device-frame iframe{display:block;border:0;background:#fff;max-width:100%}
.cy-device-frame[data-viewport="mobile"]{border-radius:26px;padding:8px;border-color:#34495e}
.cy-device-frame[data-viewport="mobile"] iframe{border-radius:18px}
@media(max-width:760px){
  #calloway-margin{left:8px;right:8px;top:auto;bottom:8px;width:auto;max-width:none;height:auto;max-height:74dvh;border:1px solid #c9cbc4;border-radius:14px;transform:translateY(110%);box-shadow:0 -16px 55px #0005}
  body.cy-rail-open #calloway-margin{transform:none}
  body.cy-rail-open{overflow:hidden}
  #calloway-margin.cy-collapsed{transform:none;width:44px;left:auto;border-radius:12px 0 0 12px;padding:8px 6px}
  .cy-resizer{display:none}
  .cy-shell-bar{padding:9px 10px;gap:8px}.cy-shell-meta{display:none}
  .cy-shell-stage{padding:10px 8px 22px}
  .cy-device-frame[data-viewport="desktop"] iframe{width:1280px;height:900px;zoom:.3}
  .cy-device-frame[data-viewport="mobile"]{padding:6px;border-radius:22px}
  .cy-device-frame[data-viewport="mobile"] iframe{width:min(390px,calc(100vw - 32px));height:auto;aspect-ratio:390/844}
}
@media(prefers-reduced-motion:reduce){#calloway-margin{transition:none}}
`;
