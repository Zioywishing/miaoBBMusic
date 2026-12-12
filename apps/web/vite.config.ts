import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'
import { fileURLToPath } from 'node:url'

export default defineConfig({
  base: './',
  plugins: [vue()],
  worker: { format: 'es' },
  build: {
    target: 'chrome121',
  },
  resolve: {
    alias: {
      '@ui': fileURLToPath(new URL('../../packages/ui/src', import.meta.url)),
      '@plugin-dsp': fileURLToPath(new URL('../../packages/plugin-sdk/src/resample.ts', import.meta.url)),
      '@plugin-sdk': fileURLToPath(new URL('../../packages/plugin-sdk/src/index.ts', import.meta.url)),
      '@': fileURLToPath(new URL('src', import.meta.url)),
      '@contracts': fileURLToPath(new URL('../../packages/contracts/src', import.meta.url)),
      '@test': fileURLToPath(new URL('test-support', import.meta.url)),
    },
  },
})
