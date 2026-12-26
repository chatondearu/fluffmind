// Theme toggle: follows the system until the visitor picks one (kept in this browser only).
(() => {
  const root = document.documentElement
  const system = matchMedia('(prefers-color-scheme: dark)')
  // Storage can throw on file:// or in private windows; the toggle still works without it.
  const stored = () => { try { return localStorage.getItem('fm-theme') } catch { return null } }
  const saved = stored()
  if (saved === 'light' || saved === 'dark') root.dataset.theme = saved

  const isDark = () => root.dataset.theme ? root.dataset.theme === 'dark' : system.matches

  document.addEventListener('DOMContentLoaded', () => {
    const buttons = document.querySelectorAll('[data-theme-toggle]')
    const label = () => buttons.forEach(b => { b.textContent = isDark() ? 'Light theme' : 'Dark theme' })
    buttons.forEach(b => b.addEventListener('click', () => {
      root.dataset.theme = isDark() ? 'light' : 'dark'
      try { localStorage.setItem('fm-theme', root.dataset.theme) } catch {}
      label()
    }))
    system.addEventListener('change', label)
    label()
  })
})()
