// Audited mobile canary transport. No authored dashboard HTML or second DSL:
// every rendered card is still produced by Soil; this script only swaps the
// server-rendered #mu-live region and pauses refresh while hidden.
(() => {
  const refreshMs = 15000;
  let timer = 0;
  let busy = false;

  async function load(url, push) {
    if (busy) return;
    busy = true;
    const y = window.scrollY;
    try {
      const response = await fetch(url, { credentials: 'same-origin', cache: 'no-store' });
      if (!response.ok) return;
      const text = await response.text();
      const doc = new DOMParser().parseFromString(text, 'text/html');
      const next = doc.getElementById('mu-live');
      const current = document.getElementById('mu-live');
      if (!next || !current) return;
      const openDetails = [...current.querySelectorAll('details')]
        .map((node, index) => node.open ? index : -1)
        .filter((index) => index >= 0);
      current.innerHTML = next.innerHTML;
      const refreshedDetails = [...current.querySelectorAll('details')];
      openDetails.forEach((index) => { if (refreshedDetails[index]) refreshedDetails[index].open = true; });
      const nextNav = doc.querySelector('.mu-nav');
      const currentNav = document.querySelector('.mu-nav');
      if (nextNav && currentNav) currentNav.outerHTML = nextNav.outerHTML;
      const nextPolybar = doc.querySelector('.mu-polybar');
      const currentPolybar = document.querySelector('.mu-polybar');
      if (nextPolybar && currentPolybar) currentPolybar.outerHTML = nextPolybar.outerHTML;
      document.title = doc.title;
      if (push) history.pushState({}, '', url);
      else window.scrollTo(0, y);
      bind();
    } catch (_) {
      // Keep the last rendered state; the source freshness label is server-owned.
    } finally {
      busy = false;
    }
  }

  function isLiveLink(link) {
    if (!link || link.target || link.hasAttribute('download')) return false;
    try {
      const url = new URL(link.href, location.origin);
      return url.origin === location.origin && url.pathname === location.pathname &&
             url.searchParams.has('scope');
    } catch (_) { return false; }
  }

  function bind() {
    document.querySelectorAll('a[href]').forEach((link) => {
      if (link.dataset.liveBound) return;
      link.dataset.liveBound = '1';
      link.addEventListener('click', (event) => {
        if (!isLiveLink(link)) return;
        if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey || event.button !== 0) return;
        event.preventDefault();
        load(link.href, true);
      });
    });
  }

  function schedule() {
    clearTimeout(timer);
    if (document.visibilityState !== 'visible') return;
    timer = window.setTimeout(async () => {
      await load(location.href, false);
      schedule();
    }, refreshMs);
  }

  addEventListener('popstate', () => load(location.href, false));
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'visible') load(location.href, false).finally(schedule);
    else clearTimeout(timer);
  });
  bind();
  schedule();
})();
