// The top bar of the studio pages, and the list of the models in web/src/assets/models/.
export const params = new URLSearchParams(location.search);
/** The studio's language: `?lang=`, else the last choice, else English. */
export const studioLanguage = () => params.get('lang') ?? localStorage.getItem('tessera-lang') ?? 'en';
export const el = (tag, props = {}, ...children) => {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children.filter((c) => c !== null && c !== undefined));
  return node;
};

/** The files of web/src/assets/models/, read from the folder listing of the local server. */
export async function models() {
  const r = await fetch('assets/models/').catch(() => null);
  if (!r?.ok) return [];
  return [...new DOMParser().parseFromString(await r.text(), 'text/html').querySelectorAll('a')]
    .map((a) => decodeURIComponent(a.getAttribute('href')))
    .filter((name) => /\.(mpd|ldr|dat|tsra|json|hdr)$/i.test(name))
    .map((name) => ({ name, url: `assets/models/${encodeURIComponent(name)}`, ext: name.split('.').pop().toLowerCase() }));
}
export const isModel = (file) => ['mpd', 'ldr', 'dat', 'tsra'].includes(file.ext);

export async function topbar(page) {
  const header = document.querySelector('header');
  const model = params.get('model');
  const query = model ? `?model=${encodeURIComponent(model)}` : '';
  const link = (name, href) => el('a', { textContent: name, href, className: name === page ? 'on' : '' });
  header.append(
    el('a', { className: 'brand', href: 'index.html' }, el('img', { src: 'assets/tessera-logo.svg', className: 'logo', alt: '' }), el('span', {}, 'Tessera ', el('small', { textContent: 'studio' }))),
    el('nav', {}, link('Home', 'index.html'), link('Studio', `studio.html${query}`)),
  );
  if (page === 'Home') return;
  const files = (await models()).filter(isModel);
  const select = el('select', { title: 'Model' }, el('option', { value: '', textContent: 'choose a model…' }),
    ...files.map((f) => el('option', { value: `assets/models/${f.name}`, textContent: `assets/models/${f.name}`, selected: model === `assets/models/${f.name}` })));
  select.onchange = () => {
    const next = new URLSearchParams(location.search);
    next.delete('part');
    next.set('model', select.value);
    location.search = next;
  };
  header.append(select);
  // the pages are in English; the studio can also be shown in French
  if (page !== 'Studio') return;
  const languages = el('div', { className: 'languages' }, ...['en', 'fr'].map((code) => {
    const button = el('button', { textContent: code.toUpperCase(), className: code === studioLanguage() ? 'on' : '' });
    button.onclick = () => {
      if (code === studioLanguage()) return;
      // the studio reads its language when it starts: the page is loaded again
      localStorage.setItem('tessera-lang', code);
      const next = new URLSearchParams(location.search);
      next.set('lang', code);
      location.search = next;
    };
    return button;
  }));
  header.append(languages);
}
