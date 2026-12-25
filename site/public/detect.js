(() => {
  const root = document.documentElement, store = (k, v) => { try { localStorage.setItem(k, v); } catch {} };
  const read = (k, s) => { try { return (s ? sessionStorage : localStorage).getItem(k); } catch { return null; } };
  // platform: the choice made in a tab box, else the reader's system
  let os = read('tessera-os');
  if (!os) { const p = (navigator.userAgent + ' ' + (navigator.userAgentData?.platform || navigator.platform || '')).toLowerCase(); os = p.includes('windows') || p.includes('win32') ? 'windows' : /linux|x11|cros/.test(p) && !p.includes('android') ? 'linux' : 'macos'; }
  root.dataset.os = os;
  addEventListener('click', (e) => { const b = e.target.closest?.('.os-tabs button'); if (b) { root.dataset.os = b.dataset.os; store('tessera-os', b.dataset.os); } });
  // language: a first visit on the English page goes to the French one when the browser speaks French (once per session, if that page exists);
  // the language picked in the selector is remembered and wins
  const base = '/tessera-studio/', fr = base + 'fr/';
  addEventListener('DOMContentLoaded', () => document.querySelector('starlight-lang-select select')?.addEventListener('change', (e) => store('tessera-lang', /\/fr\/?(\?|#|$)/.test(e.target.value) || e.target.value.includes('/fr/') ? 'fr' : 'en')));
  const wanted = read('tessera-lang') || ((navigator.languages?.[0] || navigator.language || '').toLowerCase().startsWith('fr') ? 'fr' : 'en');
  if (wanted === 'fr' && !read('tessera-lang-checked', true) && location.pathname.startsWith(base) && !location.pathname.startsWith(fr) && !location.pathname.startsWith(base + 'developer/')) {
    try { sessionStorage.setItem('tessera-lang-checked', '1'); } catch {}
    const target = fr + location.pathname.slice(base.length) + location.search + location.hash;
    fetch(target, { method: 'HEAD' }).then((r) => { if (r.ok) location.replace(target); }).catch(() => {});
  }
})();
