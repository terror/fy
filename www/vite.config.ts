import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import path from 'path';
import { defineConfig } from 'vite';

import { docs } from './docs.ts';

export default defineConfig({
  base: process.env.BASE_PATH ?? '/',
  build: {
    rolldownOptions: {
      input: [
        path.resolve(import.meta.dirname, 'index.html'),
        path.resolve(import.meta.dirname, 'changelog/index.html'),
        path.resolve(import.meta.dirname, 'docs/index.html'),
        path.resolve(import.meta.dirname, 'playground/index.html'),
      ],
    },
  },
  plugins: [react(), tailwindcss(), docs()],
  resolve: {
    alias: {
      '@': path.resolve(import.meta.dirname, './src'),
      'fy-wasm': path.resolve(import.meta.dirname, './wasm/fy_wasm.js'),
    },
  },
  worker: {
    format: 'es',
  },
  server: {
    fs: {
      allow: ['..'],
    },
  },
});
