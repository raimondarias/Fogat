import vue from '@vitejs/plugin-vue';
import { defineConfig } from 'vite';

export default defineConfig({
  plugins: [vue()],
  build: {
    target: 'es2022',
    // The page's rules (CSP) only allow its own files.
    assetsInlineLimit: 0,
    modulePreload: { polyfill: false },
  },
  // For trying it against a relay on this computer.
  server: { proxy: { '/relay': { target: 'ws://127.0.0.1:7490', ws: true } } },
  preview: { proxy: { '/relay': { target: 'ws://127.0.0.1:7490', ws: true } } },
});
