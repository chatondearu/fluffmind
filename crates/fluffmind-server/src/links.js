// Injected in the desktop window's top frame (desktop::LINKS_JS, ADR-027): a click on a link
// off the app, to a file its API serves (`/api/…`: the window has no back button) or to a public
// page link (`/s/…`, ADR-033), goes through `window.open`, which the window hands to the browser.
// It listens on `window` in the bubble phase, so the app's own handlers run first: a click they
// took (`preventDefault`: a sidebar file shown in the app) never also opens the browser.
if (window.top === window) window.addEventListener('click', (e) => {
  const a = e.target instanceof Element && e.target.closest('a[href]')
  if (!a || e.button !== 0 || e.defaultPrevented) return
  const u = new URL(a.href, location.href)
  if (u.origin === location.origin && !u.pathname.startsWith('/api/') && !u.pathname.startsWith('/s/')) return
  e.preventDefault()
  window.open(u.href, '_blank')
})
