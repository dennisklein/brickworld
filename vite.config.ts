import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vitest/config';

const dir = (path: string): string => fileURLToPath(new URL(path, import.meta.url));

export default defineConfig({
  // A relative base lets the same build run on GitHub Pages and on any other static host.
  base: './',
  resolve: {
    alias: {
      '@core': dir('./src/core'),
      '@fixtures': dir('./fixtures'),
    },
  },
  build: {
    target: 'es2022',
    sourcemap: true,
    // three.js is one large file. The limit is in kB.
    chunkSizeWarningLimit: 1500,
  },
  test: {
    include: ['{src,fixtures,scripts,tools}/**/*.test.ts'],
    // A test file that needs a DOM starts with: // @vitest-environment happy-dom
    environment: 'node',
  },
});
