import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig } from 'vitest/config';

export default defineConfig({
  plugins: [svelte(), tailwindcss()],
  clearScreen: false,
  // Icons and fonts are shared with the rest of the repository.
  server: { port: 5183, strictPort: true, fs: { allow: ['../..'] } },
  // WebView2 preloads modules itself, so Vite's own code for that is not needed.
  // The CSS minifier fails on scrollbars.css, and nothing here is downloaded.
  build: { target: 'chrome120', modulePreload: { polyfill: false }, cssMinify: false },
  test: { include: ['src/**/*.test.ts'] },
});
