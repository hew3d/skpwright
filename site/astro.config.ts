// The site's response headers (public/_headers) allow no inline script, no
// inline style and no `style` attribute. The settings below keep the build
// within that. In components, do not use `style`, `define:vars` or
// `is:inline`, and do not use the <Code> component. In Markdown, do not give a
// table column an alignment: it is written as a `style` attribute.
import { defineConfig, passthroughImageService } from 'astro/config';
import { config } from './src/config';

export default defineConfig({
  site: config.siteUrl,
  trailingSlash: 'always',
  // No native image dependency: images are served as they are in public/.
  image: { service: passthroughImageService() },
  // The highlighter writes `style` attributes.
  markdown: { syntaxHighlight: false },
  build: { inlineStylesheets: 'never' },
  vite: {
    build: { assetsInlineLimit: 0 },
    // The converter's Worker is a module Worker.
    worker: { format: 'es' },
  },
});
