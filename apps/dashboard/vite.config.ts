import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'
import path from 'path'

export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: {
      '@': path.resolve(__dirname, './src'),
    },
  },
  server: {
    port: 5174,
    allowedHosts: ['remote-config.panelo.my.id'],
    proxy: {
      '/api': {
        target: 'http://127.0.0.1:1512',
        changeOrigin: true,
      },
      '/docs': {
        target: 'http://127.0.0.1:1512',
        changeOrigin: true,
      },
    },
  },
})

