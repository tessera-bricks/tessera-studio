import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';
import tesseraTheme from '@tessera/docs-theme';
import { createReadStream, existsSync, statSync } from 'node:fs';
import { extname, join, normalize } from 'node:path';
import { fileURLToPath } from 'node:url';

// In development the web Studio (../web/dist, built by `make app-build`) is served at /tessera-studio/app/, where the published site has it,
// so the /try/ demo works with the documentation server alone.
const APP = fileURLToPath(new URL('../web/dist/', import.meta.url));
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript', '.wasm': 'application/wasm', '.css': 'text/css', '.json': 'application/json', '.svg': 'image/svg+xml', '.png': 'image/png', '.jpg': 'image/jpeg', '.ico': 'image/x-icon', '.txt': 'text/plain', '.tsra': 'application/zip', '.mpd': 'text/plain', '.hdr': 'application/octet-stream' };
const serveApp = {
  name: 'serve-web-studio',
  hooks: {
    'astro:config:setup': ({ updateConfig }) => updateConfig({ vite: { plugins: [{
      name: 'serve-web-studio',
      // before Vite's own handling, so the base path does not turn it into a 404
      configureServer(server) {
        server.middlewares.use((req, res, next) => {
          const m = /^(?:\/tessera-studio)?\/app(\/[^?#]*)?/.exec(req.url ?? '');
          if (!m) return next();
          let file = join(APP, normalize(decodeURIComponent(m[1] ?? '/')).replace(/^(\.\.[/\\])+/, ''));
          if (existsSync(file) && statSync(file).isDirectory()) file = join(file, 'index.html');
          if (!existsSync(file)) return next();
          res.setHeader('Content-Type', TYPES[extname(file)] ?? 'application/octet-stream');
          res.setHeader('Cache-Control', 'no-cache');
          createReadStream(file).pipe(res);
        });
      },
    }] } }),
  },
};

// Published at https://tessera-bricks.github.io/tessera-studio/.
// The user documentation is written in src/content/docs (English) and src/content/docs/fr (French);
// the developer pages come from ../docs and the READMEs (tools/sync-docs.py) and are English only.
const group = (label, fr, directory, collapsed = false) => ({ label, translations: { fr }, collapsed, autogenerate: { directory } });

export default defineConfig({
  site: 'https://tessera-bricks.github.io',
  base: '/tessera-studio',
  integrations: [serveApp, starlight({
    title: 'Tessera Studio',
    head: [
      // the reader's platform (tab boxes, platform blocks) and language (first visit), before the page is drawn
      { tag: 'script', attrs: { src: '/tessera-studio/detect.js' } },
      { tag: 'script', attrs: { src: '/tessera-studio/shot.js', defer: true } },
      { tag: 'script', attrs: { src: '/tessera-studio/annot.js', defer: true } },
    ],
    customCss: ['./src/styles/site.css', './src/styles/annot.css'],
    favicon: '/favicon.png',
    logo: { src: './src/assets/logo.svg', alt: '' },
    plugins: [tesseraTheme({ product: 'studio' })],
    social: [{ icon: 'github', label: 'GitHub', href: 'https://github.com/tessera-bricks/tessera-studio' }],
    defaultLocale: 'root',
    locales: { root: { label: 'English', lang: 'en' }, fr: { label: 'Français', lang: 'fr' } },
    sidebar: [
      group('Getting started', 'Démarrer', 'getting-started'),
      // the catalogue of the settings and their parameters lives in the Engine documentation
      { label: 'Settings ↗', translations: { fr: 'Décors ↗' }, link: (process.env.PUBLIC_TESSERA_ENGINE_URL ?? 'https://tessera-bricks.github.io/tessera-engine/') + 'settings/' },
      group('Viewer', 'Viewer', 'viewer'),
      group('Model editor', 'Éditeur de modèle', 'model-editor'),
      group('Part editor', 'Éditeur de pièce', 'part-editor'),
      group('Instructions', 'Notice', 'instructions'),
      group('Reference', 'Référence', 'reference'),
      group('Developer', 'Développeur', 'developer', true),
    ],
  })],
});
