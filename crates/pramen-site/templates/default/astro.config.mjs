import { defineConfig, passthroughImageService } from 'astro/config';
import settings from './settings.json' with { type: 'json' };

// Building a family's website is nobody else's business.
process.env.ASTRO_TELEMETRY_DISABLED ??= '1';

export default defineConfig({
  base: settings.base,
  trailingSlash: 'always',
  devToolbar: { enabled: false },
  // pramen has already made the pictures in the sizes needed.
  image: { service: passthroughImageService() },
});
