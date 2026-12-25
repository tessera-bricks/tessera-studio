// Numbered highlights (screenshots and HTML panel mock-ups): click a mark to jump to its text, copy a link to an item,
// and pulse the mark an address like #viewer-3 points at.
(() => {
  const marks = '.annot-box, .pin';
  const calm = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
  let timer;
  const legendOf = (m) => m.closest('.annot')?.querySelector(`.annot-legend li[data-n="${m.dataset.n}"]`);
  const label = () => document.querySelectorAll('.annot[data-id] .pin').forEach((p) => { p.id = p.closest('.annot').dataset.id + '-' + p.dataset.n; });
  const pulse = (m) => {
    document.querySelectorAll('.pulse').forEach((x) => x.classList.remove('pulse'));
    clearTimeout(timer);
    m.classList.add('pulse');
    m.scrollIntoView({ behavior: calm() ? 'auto' : 'smooth', block: 'center' });
    timer = setTimeout(() => m.classList.remove('pulse'), 8000);
  };
  const go = (m) => {
    const li = legendOf(m);
    if (!li) return;
    li.scrollIntoView({ behavior: calm() ? 'auto' : 'smooth', block: 'center' });
    li.classList.remove('flash'); void li.offsetWidth; li.classList.add('flash');
  };
  const fromHash = () => {
    const h = decodeURIComponent(location.hash.slice(1));
    if (!/^[a-z0-9]+(-[a-z0-9]+)*-\d+$/.test(h)) return;
    const m = document.getElementById(h);
    if (m?.matches(marks)) setTimeout(() => pulse(m), 60);
  };
  // The marks of a panel mock sit in the gutter left of the panel, level with what they point at; marks on the same line are set side by side.
  const gutter = () => document.querySelectorAll('.pm-panel').forEach((panel) => {
    const pr = panel.getBoundingClientRect();
    const rows = [];
    [...panel.querySelectorAll('.pin')].forEach((pin) => {
      const hr = pin.parentElement.getBoundingClientRect();
      const y = hr.top + hr.height / 2;
      const row = rows.find((r) => Math.abs(r.y - y) < 12) || rows[rows.push({ y, n: 0 }) - 1];
      pin.style.left = (pr.left - hr.left - 8 - 21 - row.n * 25) + 'px';
      row.n += 1;
    });
  });
  document.addEventListener('DOMContentLoaded', () => { label(); gutter(); fromHash(); });
  window.addEventListener('load', gutter);
  window.addEventListener('resize', gutter);
  document.fonts?.ready.then(gutter);
  window.addEventListener('hashchange', fromHash);
  document.addEventListener('click', (e) => {
    const l = e.target.closest?.('.annot-link');
    if (l) {
      history.replaceState(null, '', '#' + l.dataset.id);
      navigator.clipboard?.writeText(location.href).catch(() => {});
      const m = document.getElementById(l.dataset.id); if (m) pulse(m);
      const old = l.title; l.title = l.dataset.copied; l.classList.add('copied');
      setTimeout(() => { l.title = old; l.classList.remove('copied'); }, 1800);
      return;
    }
    const m = e.target.closest?.(marks);
    if (!m) document.querySelectorAll('.pulse').forEach((x) => x.classList.remove('pulse'));
    else go(m);
  });
  document.addEventListener('keydown', (e) => {
    if ((e.key === 'Enter' || e.key === ' ') && e.target.matches?.(marks)) { e.preventDefault(); go(e.target); }
  });
})();
