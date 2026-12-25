import { fileURLToPath, URL } from 'node:url';

import vue from '@vitejs/plugin-vue';
import { defineConfig } from 'vite';
import svgLoader from 'vite-svg-loader';

const desdeAqui = (ruta: string) => fileURLToPath(new URL(ruta, import.meta.url));

export default defineConfig({
  // Without SVGO: it removes the viewBox and icons are cropped when resized.
  plugins: [vue(), svgLoader({ svgo: false })],
  resolve: {
    alias: {
      '@': desdeAqui('./src'),
      // Componentes copiados de Orbiont: importan '@orbiont/assets'.
      '@orbiont/assets': desdeAqui('../../packages/assets/index.ts'),
      '@fogat/ui': desdeAqui('../../packages/ui/src'),
      '@fogat/assets': desdeAqui('../../packages/assets/index.ts'),
    },
  },
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
  },
});
