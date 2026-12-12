import vue from '@vitejs/plugin-vue'
import { defineConfig } from 'vitest/config'

// The Vue plugin lets a test mount a single-file component (code-block.test.ts).
export default defineConfig({ plugins: [vue()] })
