import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';
import tesseraTheme from '@tessera/docs-theme';

// Published at https://tessera-bricks.github.io/tessera-studio/ ; the pages come from ../docs and the READMEs (tools/sync-docs.py).
export default defineConfig({
  site: 'https://tessera-bricks.github.io',
  base: '/tessera-studio',
  integrations: [starlight({
    title: 'Tessera Studio',
    favicon: '/favicon.png',
    plugins: [tesseraTheme({ product: 'studio' })],
    social: [{ icon: 'github', label: 'GitHub', href: 'https://github.com/tessera-bricks/tessera-studio' }],
    sidebar: [{ label: 'Documentation', autogenerate: { directory: '.' } }],
  })],
});
