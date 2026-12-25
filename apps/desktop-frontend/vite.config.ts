import { fileURLToPath, URL } from 'node:url';

import vue from '@vitejs/plugin-vue';
import { defineConfig } from 'vite';
import svgLoader from 'vite-svg-loader';

const desdeAqui = (ruta: string) => fileURLToPath(new URL(ruta, import.meta.url));

export default defineConfig({
  // Sin SVGO: borra el viewBox y los iconos salen recortados al cambiar de tamaño.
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
