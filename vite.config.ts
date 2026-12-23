import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vite';

export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  // The interface is read from disk by the system's own current web view, so neither
  // old browsers nor download size matter.
  build: { target: 'es2023', chunkSizeWarningLimit: 1500 },
  server: {
    host: '127.0.0.1',
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ['**/src-tauri/**'],
    },
  },
});

