import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'

export default defineConfig({
  plugins: [vue()],
  server: {
    port: 5173,
    // Dev proxy: API + parity web routes hit the Rust backend.
    proxy: {
      '/api': 'http://127.0.0.1:3000',
      '/login': 'http://127.0.0.1:3000',
      '/signup': 'http://127.0.0.1:3000',
      '/logout': 'http://127.0.0.1:3000',
      '/settings': 'http://127.0.0.1:3000',
      '/setup': 'http://127.0.0.1:3000',
      '/captcha': 'http://127.0.0.1:3000'
    }
  },
  build: {
    outDir: 'dist',
    emptyOutDir: true
  }
})
