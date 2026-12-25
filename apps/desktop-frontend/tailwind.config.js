/** @type {import('tailwindcss').Config} */
// Subconjunto de los tokens semánticos de Orbiont (packages/tooling-config):
// los colores leen variables CSS según el tema; la marca de Fogat es el naranja.

import plugin from 'tailwindcss/plugin';

export default {
  content: [
    './index.html',
    './src/**/*.{vue,ts}',
    '../../packages/ui/src/**/*.{vue,ts}',
  ],
  theme: {
    extend: {
      colors: {
        surface: {
          1: 'var(--surface-1)',
          2: 'var(--surface-2)',
          3: 'var(--surface-3)',
          4: 'var(--surface-4)',
          5: 'var(--surface-5)',
        },
        primary: 'var(--color-text-default)',
        contrast: 'var(--color-text-primary)',
        secondary: 'var(--color-text-tertiary)',
        brand: 'var(--color-brand)',
        'brand-shadow': 'var(--brand-shadow)',
        red: { DEFAULT: 'var(--color-red)' },
        orange: { DEFAULT: 'var(--color-orange)' },
        green: { DEFAULT: 'var(--color-green)' },
        blue: { DEFAULT: 'var(--color-blue)' },
        purple: { DEFAULT: 'var(--color-purple)' },
        gray: { DEFAULT: 'var(--color-gray)' },
        'brand-highlight': 'var(--color-brand-highlight)',
        'highlight-orange': 'var(--color-highlight-orange)',
        'highlight-red': 'var(--color-highlight-red)',
        'button-bg': 'var(--button-bg)',
      },
      fontFamily: {
        sans: ['system-ui', '-apple-system', 'Segoe UI', 'Roboto', 'sans-serif'],
      },
    },
  },
  plugins: [
    // Less air, same content: near the minimum height or when it is chosen.
    plugin(({ addVariant }) => {
      addVariant('short', ['@media (max-height: 720px)', ':root[data-density="compact"] &']);
    }),
  ],
};
