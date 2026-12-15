import test from 'node:test';
import assert from 'node:assert/strict';
import * as renderer from '../crates/canvas-web/chrome/margin-chrome.mjs';

const ownerContext = (overrides = {}) => ({
  schema: 'fpl.sites.margin-chrome@1',
  scope: {
    schema: 'fpl.resource-ref@1',
    desktop_id: 'fpl',
    project_id: 'calloway',
    resource_kind: 'site',
    resource_id: 'fab-site:player-aerospace',
    revision: 2,
    content_id: 'sha256:abc',
  },
  tab_intent: { schema: 'fpl.margin.tab-intent@1', tab: 'share', mode: 'edit', publish: 'explicit-only' },
  share: {
    schema: 'fpl.sites.share-state@1',
    scope: {
      schema: 'fpl.resource-ref@1',
      desktop_id: 'fpl',
      project_id: 'calloway',
      resource_kind: 'site',
      resource_id: 'fab-site:player-aerospace',
      revision: 2,
      content_id: 'sha256:abc',
    },
    acl: {
      desktop_id: 'fpl',
      project_id: 'calloway',
      resource_kind: 'site',
      resource_id: 'fab-site:player-aerospace',
      mode: 'edit',
      authorized: true,
    },
    collaborators: [],
    grants_created: false,
    publish: 'explicit-only',
  },
  principal: 'owner',
  allowed_actions: [
    'select_element', 'create_annotation', 'reply_annotation', 'resolve_annotation', 'reopen_annotation',
    'invoke_agent', 'save_checkpoint', 'preview_diff', 'list_revisions', 'deploy_revision', 'rollback_revision',
  ],
  revisions: {
    current: 2,
    snapshots: [
      { revision: 1, content_id: 'sha256:one', artifact: 'player-aerospace/1', event: 'baseline' },
      { revision: 2, content_id: 'sha256:two', artifact: 'player-aerospace/2', event: 'agent-draft' },
    ],
    deployments: [],
  },
  ...overrides,
});

const reviewContext = (overrides = {}) => ownerContext({
  tab_intent: { schema: 'fpl.margin.tab-intent@1', tab: 'margin', mode: 'review', publish: 'explicit-only' },
  share: {
    ...ownerContext().share,
    acl: { ...ownerContext().share.acl, mode: 'review', authorized: false },
  },
  principal: 'review',
  allowed_actions: ['select_element', 'preview_diff', 'list_revisions'],
  ...overrides,
});

test('shared renderer renders the typed Margin/Agent/Share shell', () => {
  const html = renderer.renderPanelShell(ownerContext());
  assert.equal(renderer.CHROME_RENDERER_ID, 'fpl.margin.chrome-renderer@1');
  assert.match(html, /data-tab="margin"/);
  assert.match(html, /data-tab="agent"/);
  assert.match(html, /data-tab="share" class="on"/);
  assert.match(html, /data-pane="agent"/);
  assert.match(html, /cy-resizer/);
  assert.match(html, /owner edit/);
  assert.match(renderer.CHROME_CSS, /--cy-w/);
  assert.match(renderer.CHROME_CSS, /prefers-reduced-motion/);
});

test('share/revision renderer uses typed actions and explicit approval only', () => {
  const share = renderer.renderShareState(ownerContext());
  assert.match(share, /fab-site:player-aerospace/);
  assert.match(share, /no new grants/);
  assert.match(share, /publish explicit-only/);
  assert.equal((share.match(/grants created/g) || []).length, 0);

  const ownerApproved = renderer.renderRevisions(ownerContext(), { approved: true });
  assert.doesNotMatch(ownerApproved, /data-deploy="2" disabled/);
  assert.doesNotMatch(ownerApproved, /data-rollback="2" disabled/);
  const ownerUnapproved = renderer.renderRevisions(ownerContext(), { approved: false });
  assert.match(ownerUnapproved, /data-deploy="2" disabled/);
  const reviewApproved = renderer.renderRevisions(reviewContext(), { approved: true });
  assert.match(reviewApproved, /data-deploy="2" disabled/);
  assert.match(reviewApproved, /data-rollback="2" disabled/);
});

test('preview shell is polished, mobile-sized, and carries no publish action', () => {
  const html = renderer.renderPreviewShell({
    site: 'player-aerospace',
    viewport: 'mobile',
    src: '/calloway/preview/player-aerospace/?embed=1',
    revision: 2,
  });
  assert.match(html, /width="390"/);
  assert.match(html, /height="844"/);
  assert.match(html, /data-viewport="mobile"/);
  assert.match(html, /rev=2/);
  assert.doesNotMatch(html, /deploy-preview|Publish…/i);
});
