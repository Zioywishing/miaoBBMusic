import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'
import { fileURLToPath } from 'node:url'

export default defineConfig({
  base: './',
  plugins: [vue()],
  build: {
    target: 'chrome83',
  },
  resolve: {
    alias: {
      '@': fileURLToPath(new URL('src', import.meta.url)),
      '@contracts': fileURLToPath(new URL('../../packages/contracts/src', import.meta.url)),
      '@test': fileURLToPath(new URL('test-support', import.meta.url)),
    },
  },
})
