import vue from '@vitejs/plugin-vue'
import { fileURLToPath } from 'node:url'
import { defineConfig } from 'vitest/config'

export default defineConfig({
  plugins: [vue() as never],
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
  test: {
    environment: 'jsdom',
    exclude: ['e2e/**', 'scripts/**', 'node_modules/**'],
    setupFiles: [fileURLToPath(new URL('src/test-support/setup.ts', import.meta.url))],
    coverage: {
      provider: 'v8',
      reporter: ['text', 'json-summary'],
      include: [
        'src/hybrid/**/*.ts',
        'src/services/**/*.ts',
        'src/stores/**/*.ts',
        'src/pages/**/hooks/**/*.ts',
      ],
      exclude: [
        'src/**/*.spec.ts',
        'src/**/__tests__/**',
        'src/hybrid/NativeTransport.ts',
      ],
      thresholds: {
        statements: 100,
        branches: 100,
        functions: 100,
        lines: 100,
      },
    },
  },
})
