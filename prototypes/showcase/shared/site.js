// Loaded in <head>: theme first (no flash), then the few controls. The pages read fine without it.
(() => {
  const root = document.documentElement
  root.classList.add('js')
  const system = matchMedia('(prefers-color-scheme: dark)')
  // Storage can throw on file:// or in a sandboxed frame; the toggle still works without it.
  try {
    const saved = localStorage.getItem('fm-theme')
    if (saved === 'light' || saved === 'dark') root.dataset.theme = saved
  } catch {}
  const isDark = () => root.dataset.theme ? root.dataset.theme === 'dark' : system.matches

  document.addEventListener('DOMContentLoaded', () => {
    const toggles = document.querySelectorAll('[data-theme-toggle]')
    const paint = () => toggles.forEach((b) => {
      b.setAttribute('aria-label', isDark() ? 'Use light theme' : 'Use dark theme')
      b.querySelector('use').setAttribute('href', isDark() ? '#i-sun' : '#i-moon')
    })
    toggles.forEach(b => b.addEventListener('click', () => {
      root.dataset.theme = isDark() ? 'light' : 'dark'
      try { localStorage.setItem('fm-theme', root.dataset.theme) } catch {}
      paint()
    }))
    system.addEventListener('change', paint)
    paint()

    // Rendered | Markdown, as in the app's top bar.
    document.querySelectorAll('[data-view]').forEach(b => b.addEventListener('click', () => {
      const frame = b.closest('[data-views]')
      frame.querySelectorAll('[data-view]').forEach(o => o.setAttribute('aria-pressed', String(o === b)))
      frame.querySelectorAll('[data-pane]').forEach((p) => { p.hidden = p.dataset.pane !== b.dataset.view })
    }))

    document.querySelectorAll('[data-copy]').forEach(b => b.addEventListener('click', async () => {
      const code = document.getElementById(b.dataset.copy)
      const label = b.querySelector('span')
      try {
        await navigator.clipboard.writeText(code.textContent.trim())
        label.textContent = 'Copied'
      } catch {
        // No clipboard here (file://, a sandboxed frame): select the text instead.
        getSelection().selectAllChildren(code)
        label.textContent = 'Selected'
      }
      setTimeout(() => { label.textContent = 'Copy' }, 2000)
    }))
  })
})()
