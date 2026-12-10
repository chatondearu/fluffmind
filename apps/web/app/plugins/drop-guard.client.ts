import { guardFileDrop } from '../utils/drop-guard'

// A file dropped outside the editor never leaves the app (PRD-048 § 6, R6).
export default defineNuxtPlugin(() => {
  window.addEventListener('dragover', guardFileDrop)
  window.addEventListener('drop', guardFileDrop)
})
