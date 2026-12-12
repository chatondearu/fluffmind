import vue from '@vitejs/plugin-vue'
import { defineConfig } from 'vitest/config'

// The Vue plugin lets a test mount a single-file component (utils/source-view/source-editor.test.ts).
export default defineConfig({ plugins: [vue()] })
