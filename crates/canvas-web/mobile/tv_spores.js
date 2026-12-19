/* Canvas FireTV Spore selector — minimal platform binding.
 * Soil/Mu renders the selector DOM and snapshot; this file only translates
 * D-pad/search/filter presentation state and sends allowlisted typed intents. */
(() => {
  'use strict';
  const PROJECT = 'canvas-tv-spores';
  const PAGE = 'spores';
  const PAGE_KEY = 'fpl/canvas/tv/spores';
  const state = { filter: 'all', selectedGame: null, selectedSpore: 'dev.fungos.arcade.library', session: null };
  const $ = (id) => document.getElementById(id);
  const cards = () => [...document.querySelectorAll('.game-card')];
  const spores = () => [...document.querySelectorAll('.spore-card')];
  function status(text) { const el = $('tv-status'); if (!el) return; el.textContent = text; el.style.display = text ? 'block' : 'none'; }
  function post(action, target, params = {}) {
    const intent = {
      schema: 'canvas.mu_surface.intent@1', contract_version: 1,
      project_id: PROJECT, page_id: PAGE, page_key: PAGE_KEY,
      action: 'action', target: action, params, request_id: `tv-${Date.now()}-${Math.random().toString(16).slice(2)}`,
    };
    const raw = JSON.stringify(intent);
    if (window.CanvasMuBridge && typeof window.CanvasMuBridge.postIntent === 'function') {
      window.CanvasMuBridge.postIntent(raw);
    } else if (typeof window.__canvasTvFixtureIntent === 'function') {
      window.__canvasTvFixtureIntent(raw);
    } else {
      status('Host bridge unavailable');
    }
  }
  function applyFilter() {
    const q = ($('tv-search')?.value || '').trim().toLowerCase();
    let visible = 0;
    for (const card of cards()) {
      const title = (card.getAttribute('data-game-title') || '').toLowerCase();
      const installed = card.getAttribute('data-game-installed') === 'true';
      const ready = card.getAttribute('data-game-ready') === 'true';
      const owned = card.getAttribute('data-game-owned') === 'true';
      const filterOk = state.filter === 'all' || (state.filter === 'installed' && installed) ||
        (state.filter === 'ready' && ready) || (state.filter === 'owned' && owned && !installed);
      const searchOk = !q || q.split(/\s+/).every((term) => title.includes(term));
      const show = filterOk && searchOk;
      card.hidden = !show;
      if (show) visible++;
    }
    const empty = $('tv-empty'); if (empty) empty.hidden = visible !== 0;
    for (const button of document.querySelectorAll('.tv-filter')) {
      button.setAttribute('aria-pressed', button.getAttribute('data-filter') === state.filter ? 'true' : 'false');
    }
  }
  function selectGame(id) {
    state.selectedGame = id;
    for (const card of cards()) card.setAttribute('aria-current', card.getAttribute('data-game-id') === id ? 'true' : 'false');
  }
  function selectSpore(id) {
    state.selectedSpore = id;
    for (const card of spores()) card.setAttribute('data-active', card.getAttribute('data-spore-id') === id ? 'true' : 'false');
  }
  function renderSession(session) {
    state.session = session || null;
    const el = $('tv-session-state');
    if (el) el.textContent = session ? `${session.title || session.title_id} · ${session.status} · ${session.game_ready ? 'GAME READY' : 'NOT READY'}` : 'no active session';
  }
  function openSpore(id) {
    const card = spores().find((item) => item.getAttribute('data-spore-id') === id);
    if (!card) return status('Unknown spore');
    if (card.getAttribute('data-spore-authorized') !== 'true') return status('Spore is not authorized on this Canvas host');
    post('spore.open', id, { spore_id: id, workspace: card.getAttribute('data-spore-workspace') || '' });
  }
  function playSelected(mode) {
    if (state.selectedGame) {
      state.session = { title_id: state.selectedGame, title: state.selectedGame, status: 'starting' };
      renderSession(state.session);
      post(mode === 'reconnect' ? 'arcade.reconnect' : 'arcade.play', 'arcade', { title_id: state.selectedGame });
    } else status('Select an Arcade title first');
  }
  function quit() {
    const sid = state.session?.session_id || '';
    if (!sid) return status('No active managed session to quit');
    post('arcade.quit', 'arcade', { session_id: sid, title_id: state.session?.title_id || state.selectedGame || '' });
  }
  window.__canvasTvReceipt = (receipt) => {
    if (!receipt) return;
    if (receipt.session) renderSession(receipt.session);
    if (receipt.handoff) status(`Moonlight handoff · ${receipt.handoff.package || 'com.limelight'} · ${receipt.handoff.state || 'launched'}`);
    else if (receipt.message) status(receipt.message);
    else if (receipt.accepted === false) status(`Rejected · ${receipt.error || 'ACL'}`);
    else if (receipt.accepted) status(`${receipt.target || receipt.action} accepted`);
  };
  function focusable() {
    return [...document.querySelectorAll('button:not([hidden]):not([disabled]), input:not([hidden])')].filter((el) => el.offsetParent !== null);
  }
  function moveFocus(direction) {
    const list = focusable(); if (!list.length) return;
    const active = document.activeElement;
    let index = list.indexOf(active);
    if (index < 0) index = 0;
    if (direction === 'ArrowRight' || direction === 'ArrowDown') index = Math.min(list.length - 1, index + 1);
    if (direction === 'ArrowLeft' || direction === 'ArrowUp') index = Math.max(0, index - 1);
    list[index].focus();
  }
  window.__canvasMuKey = (name) => {
    if (['ArrowUp','ArrowDown','ArrowLeft','ArrowRight'].includes(name)) { moveFocus(name); return true; }
    if (name === 'Enter') {
      const active = document.activeElement;
      if (active && typeof active.click === 'function') { active.click(); return true; }
    }
    return false;
  };
  document.addEventListener('keydown', (event) => {
    if (event.key === 'Backspace' || event.key === 'Escape') { if (event.target?.id === 'tv-search') { $('tv-search').value=''; applyFilter(); return; } event.preventDefault(); post('back', 'canvas', {}); return; }
    if (event.key === 'ArrowRight' || event.key === 'ArrowDown' || event.key === 'ArrowLeft' || event.key === 'ArrowUp') {
      if (event.target?.id === 'tv-search') return;
      event.preventDefault(); moveFocus(event.key); return;
    }
  });
  document.addEventListener('DOMContentLoaded', () => {
    $('tv-back')?.addEventListener('click', () => post('back', 'canvas', {}));
    $('tv-play')?.addEventListener('click', () => playSelected('play'));
    $('tv-reconnect')?.addEventListener('click', () => playSelected('reconnect'));
    $('tv-quit')?.addEventListener('click', quit);
    $('tv-search')?.addEventListener('input', applyFilter);
    for (const filter of document.querySelectorAll('.tv-filter')) filter.addEventListener('click', () => { state.filter = filter.getAttribute('data-filter'); applyFilter(); });
    for (const card of cards()) card.addEventListener('click', () => { selectGame(card.getAttribute('data-game-id')); playSelected('play'); });
    for (const card of spores()) card.addEventListener('click', () => { selectSpore(card.getAttribute('data-spore-id')); if (card.getAttribute('data-spore-id') !== 'dev.fungos.arcade.library') openSpore(card.getAttribute('data-spore-id')); });
    for (const card of cards()) card.addEventListener('focus', () => selectGame(card.getAttribute('data-game-id')));
    selectSpore('dev.fungos.arcade.library');
    applyFilter();
    const initial = document.querySelector('.game-card[data-game-ready="true"]') || document.querySelector('.game-card');
    if (initial) initial.focus();
  });
})();
