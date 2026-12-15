/*
 * FluffMind UI prototype (PRD-044). Throwaway: vanilla JS, no build, no backend,
 * fake data from data.js. Nothing here is production code; the real implementation
 * lives in apps/web + packages/design-system after Rust-core slice R4a.
 */
(function () {
  'use strict'

  const D = window.FM_DATA
  const $ = (s, r = document) => r.querySelector(s)
  const $$ = (s, r = document) => Array.from(r.querySelectorAll(s))
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', '\'': '&#39;' })[c])
  const TODAY = new Date().toISOString().slice(0, 10)
  const IS_MAC = /Mac|iPhone|iPad/.test(navigator.platform)
  const MOD = IS_MAC ? '⌘' : 'Ctrl+'

  // Lucide-like 24px stroke icons, inline so the page works offline.
  const ICONS = {
    search: '<circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/>',
    plus: '<path d="M12 5v14M5 12h14"/>',
    settings: '<path d="M4 6h9M17 6h3M4 12h3M11 12h9M4 18h11M19 18h1"/><circle cx="15" cy="6" r="2"/><circle cx="9" cy="12" r="2"/><circle cx="17" cy="18" r="2"/>',
    chevR: '<path d="m9 6 6 6-6 6"/>',
    chevD: '<path d="m6 9 6 6 6-6"/>',
    file: '<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5"/>',
    folder: '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>',
    graph: '<circle cx="6" cy="6" r="2.5"/><circle cx="18" cy="8" r="2.5"/><circle cx="10" cy="18" r="2.5"/><path d="M8.4 6.5 15.6 7.6M7 8.3l2.2 7.4M16.6 10 11.8 16.2"/>',
    panelR: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M15 4v16"/>',
    panelL: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M9 4v16"/>',
    split: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M12 4v16"/>',
    lock: '<rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/>',
    moon: '<path d="M20 14.5A8 8 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5z"/>',
    sun: '<circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M2 12h2M20 12h2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/>',
    tag: '<path d="M3 12V4h8l10 10-8 8z"/><circle cx="7.5" cy="8" r="1.2"/>',
    x: '<path d="M6 6l12 12M18 6 6 18"/>',
    more: '<circle cx="5" cy="12" r="1"/><circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/>',
    menu: '<path d="M4 6h16M4 12h16M4 18h16"/>',
    calendar: '<rect x="4" y="5" width="16" height="16" rx="2"/><path d="M4 10h16M9 3v4M15 3v4"/>',
    kanban: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M8 8v6M12 8v9M16 8v4"/>',
    grip: '<circle cx="9" cy="6" r="1"/><circle cx="15" cy="6" r="1"/><circle cx="9" cy="12" r="1"/><circle cx="15" cy="12" r="1"/><circle cx="9" cy="18" r="1"/><circle cx="15" cy="18" r="1"/>',
    code: '<path d="m8 8-4 4 4 4M16 8l4 4-4 4"/>',
    users: '<circle cx="9" cy="8" r="3.5"/><path d="M3 20a6 6 0 0 1 12 0M16 4.5a3.5 3.5 0 0 1 0 7M21 20a6 6 0 0 0-4-5.6"/>',
    key: '<circle cx="8" cy="15" r="4"/><path d="m11 12 9-9M17 6l3 3"/>',
    star: '<path d="m12 3 2.8 5.8 6.2.9-4.5 4.4 1 6.2L12 17.4 6.5 20.3l1-6.2L3 9.7l6.2-.9z"/>',
    check: '<path d="m5 12 5 5 9-10"/>',
    link: '<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/>',
    copy: '<rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2"/>',
    git: '<circle cx="6" cy="6" r="2"/><circle cx="6" cy="18" r="2"/><circle cx="18" cy="8" r="2"/><path d="M6 8v8M18 10c0 4-6 3-10 7"/>',
    home: '<path d="M4 11 12 4l8 7v9h-5v-6H9v6H4z"/>',
    trash: '<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/>',
    puzzle: '<path d="M10 4a2 2 0 1 1 4 0v2h4v4h-2a2 2 0 1 0 0 4h2v4h-4v-2a2 2 0 1 0-4 0v2H6v-4h2a2 2 0 1 0 0-4H6V6h4z"/>',
  }
  const icon = n => `<svg class="i" viewBox="0 0 24 24" aria-hidden="true">${ICONS[n] || ''}</svg>`

  const TAG_COLORS = ['gray', 'orange', 'yellow', 'green', 'blue', 'purple', 'pink', 'red']
  // Stable colour per tag name (a vault config could pin one instead).
  function tagColor (t) {
    let h = 0
    for (const c of t) h = (h * 31 + c.charCodeAt(0)) >>> 0
    return TAG_COLORS[h % TAG_COLORS.length]
  }

  function load (k, d) { try { return localStorage.getItem('fm-proto-' + k) || d } catch (e) { return d } }
  function store (k, v) { try { localStorage.setItem('fm-proto-' + k, v) } catch (e) {} }

  const S = {
    vaultId: 'handbook',
    mode: load('mode', 'team'), // 'solo' | 'team'
    lock: load('lock', 'none'), // 'none' | 'pin' | 'password' | 'users'
    unlocked: true,
    failures: 0,
    lockUntil: 0,
    tabs: {},
    split: null,
    view: load('view', 'rendered'),
    rail: true,
    railTab: 'backlinks',
    sidebarHidden: false,
    drawer: false,
    expanded: new Set(['guides', 'memory']),
    propsOpen: true,
    recent: [],
    lastNote: {},
    graph: { q: '', tag: '', orphans: true, color: 'tag', zoom: 1 },
    teamTab: 'members',
    grantVault: 'handbook',
    // Settings → Agents (card A4): agent access per vault, off by default; Handbook holds the tokens.
    agentAccess: { handbook: true },
    menu: null,
    palette: null,
    slash: null,
    blocks: {},
    current: { kind: 'note' },
  }

  // ---------- Vault model (Markdown in, Markdown out) ----------
  const vault = (id = S.vaultId) => D.vaults.find(v => v.id === id)
  const notes = (v = vault()) => v.notes
  const roleOf = (v = vault()) => S.mode === 'solo' ? 'owner' : v.role
  const readOnly = () => roleOf() === 'read'

  function parse (md) {
    const m = /^---\n([\s\S]*?)\n---\n?/.exec(md)
    const fm = {}
    if (m) {
      for (const line of m[1].split('\n')) {
        const i = line.indexOf(':')
        if (i < 0) continue
        let val = line.slice(i + 1).trim()
        if (/^\[.*\]$/.test(val)) val = val.slice(1, -1).split(',').map(s => s.trim()).filter(Boolean)
        fm[line.slice(0, i).trim()] = val
      }
    }
    return { fm, fmRaw: m ? m[0] : '', body: m ? md.slice(m[0].length) : md }
  }
  function titleOf (id, v = vault()) {
    const md = notes(v)[id]
    const h = md && /^# (.+)$/m.exec(parse(md).body)
    return h ? h[1] : id.split('/').pop()
  }
  function tagsOf (id, v = vault()) {
    const { fm, body } = parse(notes(v)[id])
    const t = new Set(Array.isArray(fm.tags) ? fm.tags : fm.tags ? [fm.tags] : [])
    for (const m of body.replace(/`[^`]*`/g, '').matchAll(/(^|\s)#([\w-]+)/g)) t.add(m[2])
    return [...t]
  }
  function linksOf (id, v = vault()) {
    return [...parse(notes(v)[id]).body.replace(/`[^`]*`/g, '').matchAll(/\[\[([^\]|]+)(?:\|[^\]]+)?\]\]/g)].map(m => m[1].trim())
  }
  function resolve (target, v = vault()) {
    const n = notes(v)
    if (n[target]) return target
    const t = target.toLowerCase()
    return Object.keys(n).find(id => id.split('/').pop().toLowerCase() === t || titleOf(id, v).toLowerCase() === t) || null
  }
  const backlinks = (id, v = vault()) => Object.keys(notes(v)).filter(o => o !== id && linksOf(o, v).some(l => resolve(l, v) === id))
  const isBoard = (id, v = vault()) => 'kanban-plugin' in parse(notes(v)[id]).fm
  const defaultNote = v => (v.notes[S.lastNote[v.id]] && S.lastNote[v.id]) || (v.notes.index ? 'index' : Object.keys(v.notes)[0])
  const noteHref = (id, v = S.vaultId) => `#/v/${v}/n/${id.split('/').map(encodeURIComponent).join('/')}`
  // Same hash = no hashchange event, so render directly.
  const go = h => { if (location.hash === h) render(); else location.hash = h }

  function allTags (v = vault()) {
    const count = {}
    for (const id of Object.keys(notes(v))) for (const t of tagsOf(id, v)) count[t] = (count[t] || 0) + 1
    return Object.entries(count).sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))
  }
  function tagChip (t) {
    return `<a class="tag" data-c="${tagColor(t)}" href="#/v/${S.vaultId}/tag/${encodeURIComponent(t)}" contenteditable="false" data-testid="tag-chip">#${esc(t)}</a>`
  }

  // Blocks: one Markdown line (or list item) per block, Obsidian live-preview style.
  function parseBlocks (body) {
    const out = []
    let n = 0
    for (const line of body.split('\n')) {
      if (!line.trim()) continue
      let m, b
      if ((m = /^(#{1,3}) (.*)$/.exec(line))) b = { type: 'h' + m[1].length, text: m[2] }
      else if ((m = /^- \[( |x)\] (.*)$/.exec(line))) b = { type: 'task', checked: m[1] === 'x', text: m[2] }
      else if ((m = /^[-*] (.*)$/.exec(line))) b = { type: 'ul', text: m[1] }
      else if ((m = /^\d+\. (.*)$/.exec(line))) b = { type: 'ol', text: m[1] }
      else if ((m = /^> ?(.*)$/.exec(line))) b = { type: 'quote', text: m[1] }
      else if (/^-{3,}$/.test(line.trim())) b = { type: 'hr', text: '' }
      else b = { type: 'p', text: line }
      n = b.type === 'ol' ? n + 1 : 0
      b.n = n
      out.push(b)
    }
    return out
  }
  const LISTY = t => t === 'task' || t === 'ul' || t === 'ol'
  const prefixOf = b => ({ h1: '# ', h2: '## ', h3: '### ', task: b.checked ? '- [x] ' : '- [ ] ', ul: '- ', ol: (b.n || 1) + '. ', quote: '> ', p: '' })[b.type] || ''
  function serialize (blocks) {
    let out = ''
    let prev = null
    let n = 0
    for (const b of blocks) {
      n = b.type === 'ol' ? n + 1 : 0
      b.n = n
      const line = b.type === 'hr' ? '---' : prefixOf(b) + b.text
      if (prev) out += LISTY(prev.type) && LISTY(b.type) ? '\n' : '\n\n'
      out += line
      prev = b
    }
    return out + '\n'
  }
  function splitTitle (body) {
    const m = /^\s*# (.+)\n?/.exec(body)
    return m ? { title: m[1], rest: body.slice(m[0].length) } : { title: '', rest: body }
  }
  function writeNote (id, md) {
    notes()[id] = md
    markSaving()
  }

  function inline (text) {
    let h = esc(text)
    const codes = []
    h = h.replace(/`([^`]+)`/g, (_, c) => { codes.push(c); return `\u0000${codes.length - 1}\u0000` })
    h = h.replace(/\[\[([^\]|]+)(?:\|([^\]]+))?\]\]/g, (_, tgt, label) => {
      const id = resolve(tgt.trim())
      const txt = label || tgt
      return id
        ? `<a class="wikilink" href="${noteHref(id)}" data-note="${esc(id)}" contenteditable="false" data-testid="wikilink">${txt}</a>`
        : `<a class="wikilink unresolved" data-testid="wikilink-unresolved" href="#" data-act="create-note" data-target="${tgt}" contenteditable="false" title="Create note “${tgt}”">${txt}</a>`
    })
    h = h.replace(/(^|\s)#([\w-]+)/g, (_, s, t) => s + tagChip(t))
    h = h.replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>').replace(/(^|[^*])\*([^*\s][^*]*)\*/g, '$1<em>$2</em>')
    return h.replace(/\u0000(\d+)\u0000/g, (_, i) => `<code>${codes[i]}</code>`)
  }

  // ---------- Feedback ----------
  let saveTimer
  function markSaving () {
    const el = $('#saveState')
    if (el) el.innerHTML = '<span class="dot dot-warn"></span>Saving…'
    clearTimeout(saveTimer)
    saveTimer = setTimeout(() => {
      const e = $('#saveState')
      if (e) e.innerHTML = '<span class="dot dot-ok"></span>Saved'
      refreshChrome()
    }, 600)
  }
  function toast (msg) {
    const t = document.createElement('div')
    t.className = 'toast'
    t.textContent = msg
    $('#toasts').appendChild(t)
    setTimeout(() => t.remove(), 4000)
  }
  function announce (msg) { const a = $('#announcer'); if (a) a.textContent = msg }

  // ---------- Routing ----------
  function route () { return location.hash.slice(1).split('/').filter(Boolean).map(decodeURIComponent) }

  function tabsFor () { return (S.tabs[S.vaultId] ||= { list: [], active: 0 }) }
  function ensureTab (id) {
    const T = tabsFor()
    const i = T.list.indexOf(id)
    if (i >= 0) T.active = i
    else if (S.newTab || !T.list.length) { T.list.push(id); T.active = T.list.length - 1 }
    else T.list[T.active] = id
    S.newTab = false
  }

  function render () {
    flushSource()
    closeMenus()
    closeSlash()
    if (S.lock !== 'none' && !S.unlocked) return renderLock()
    const r = route()
    if (r[0] === 'onboarding') return renderOnboarding()
    if (r[0] === 'v' && vault(r[1])) S.vaultId = r[1]
    else if (r[0] !== 'settings') return go(noteHref(defaultNote(vault())))
    let view
    if (r[0] === 'settings') view = { kind: 'settings', section: r[1] || 'appearance' }
    else if (r[2] === 'graph') view = { kind: 'graph' }
    else if (r[2] === 'tag') view = { kind: 'tag', tag: r[3] || '' }
    else if (r[2] === 'n') {
      const id = r.slice(3).join('/')
      view = { kind: notes()[id] ? (isBoard(id) ? 'board' : 'note') : 'missing', id }
    } else return go(noteHref(defaultNote(vault())))
    if (view.id && notes()[view.id]) {
      ensureTab(view.id)
      S.lastNote[S.vaultId] = view.id
      S.recent = [view.id, ...S.recent.filter(x => x !== view.id)].slice(0, 6)
      const parts = view.id.split('/')
      for (let i = 1; i < parts.length; i++) S.expanded.add(parts.slice(0, i).join('/'))
    }
    if (S.split && !notes()[S.split]) S.split = null
    S.current = view
    S.drawer = false
    renderShell()
    announce(viewTitle(view))
  }
  function viewTitle (v) {
    if (v.kind === 'note' || v.kind === 'board') return titleOf(v.id)
    if (v.kind === 'graph') return 'Graph'
    if (v.kind === 'tag') return '#' + v.tag
    if (v.kind === 'settings') return 'Settings'
    return 'Note not found'
  }

  // ---------- Shell ----------
  function renderShell () {
    const v = S.current
    const noteLike = v.kind === 'note' || v.kind === 'board'
    $('#app').innerHTML = `
      <div class="app ${S.sidebarHidden ? 'sidebar-hidden' : ''} ${S.drawer ? 'drawer-open' : ''}" id="appRoot">
        <nav class="sidebar" id="sidebar" aria-label="Vault">${sidebarHtml()}</nav>
        ${S.drawer ? '<div class="scrim only-narrow-scrim" data-act="drawer-close"></div>' : ''}
        <div class="main">
          <header class="topbar">${topbarHtml(noteLike)}</header>
          <div class="mobile-head"><span class="mobile-title" data-testid="mobile-title">${esc(viewTitle(v))}</span></div>
          <div class="workspace">
            <main id="main" class="panes" tabindex="-1">${mainHtml()}</main>
            ${noteLike && v.kind === 'note' ? `<aside class="rail" id="rail" aria-label="Linked notes" ${S.rail ? '' : 'hidden'}>${railHtml()}</aside>` : ''}
          </div>
        </div>
      </div>`
    if (v.kind === 'graph') drawGraph()
  }
  function refreshChrome () {
    const sb = $('#sidebar')
    if (sb && !sb.contains(document.activeElement)) sb.innerHTML = sidebarHtml()
    const tabs = $('.tabs')
    if (tabs) tabs.outerHTML = tabsHtml()
    const rail = $('#rail')
    if (rail && !rail.contains(document.activeElement)) rail.innerHTML = railHtml()
  }

  function avatar (v) {
    return `<span class="avatar tag" data-c="${tagColor(v.id)}" aria-hidden="true" data-testid="vault-avatar">${esc(v.name[0].toUpperCase())}</span>`
  }

  function sidebarHtml () {
    const v = vault()
    const cur = S.current
    const tags = allTags().slice(0, 8)
    const pinned = ['index', 'roadmap', 'memory/index'].filter(id => notes()[id])
    const snapDot = /off/i.test(v.snapshot) ? 'dot-off' : 'dot-ok'
    return `
      <div class="sidebar-head">
        <button class="vault-btn" data-act="vault-menu" aria-haspopup="menu" aria-expanded="false" aria-label="Vault: ${esc(v.name)}. Switch vault">
          ${avatar(v)}<span class="grow">${esc(v.name)}</span>${icon('chevD')}
        </button>
      </div>
      <div class="sidebar-scroll">
      <div class="sb-actions" data-testid="sb-actions">
        <button class="row" data-act="palette">${icon('search')}<span class="grow">Search</span><kbd>${MOD}K</kbd></button>
        ${readOnly() ? '' : `<button class="row" data-act="new-note">${icon('plus')}<span class="grow">New note</span></button>`}
        <button class="row" data-act="daily">${icon('calendar')}<span class="grow">Today’s note</span></button>
        <a class="row" href="#/v/${v.id}/graph" ${cur.kind === 'graph' ? 'aria-current="page"' : ''}>${icon('graph')}<span class="grow">Graph</span></a>
      </div>
      <div class="sb-tree">
        ${pinned.length ? `<div class="sb-section" data-testid="sb-pinned"><div class="sb-label">Pinned</div>
          ${pinned.map(id => `<a class="row" href="${noteHref(id)}" data-note="${esc(id)}">${icon('star')}<span class="grow">${esc(titleOf(id))}</span></a>`).join('')}</div>` : ''}
        <div class="sb-section" data-testid="sb-notes"><div class="sb-label"><span>Notes</span>${readOnly() ? '' : `<button class="icon-btn" data-act="new-note" aria-label="New note">${icon('plus')}</button>`}</div>
          ${treeHtml(buildTree())}</div>
        <div class="sb-section" data-testid="sb-tags"><div class="sb-label">Tags</div>
          ${tags.map(([t, c]) => `<a class="row" href="#/v/${v.id}/tag/${encodeURIComponent(t)}" ${cur.kind === 'tag' && cur.tag === t ? 'aria-current="page"' : ''}><span class="dot" style="background:var(--fm-tag-${tagColor(t)}-fg)"></span><span class="grow">${esc(t)}</span><span class="micro">${c}</span></a>`).join('')}
        </div>
      </div>
      </div>
      <div class="sidebar-foot">
        <a class="row" href="#/settings/appearance" ${cur.kind === 'settings' ? 'aria-current="page"' : ''}>${icon('settings')}<span class="grow">Settings</span></a>
        <button class="row" data-act="theme">${icon(document.documentElement.dataset.theme === 'dark' ? 'sun' : 'moon')}<span class="grow">${document.documentElement.dataset.theme === 'dark' ? 'Light' : 'Dark'} theme</span></button>
        ${S.lock !== 'none' ? `<button class="row" data-act="lock-now">${icon('lock')}<span class="grow">Lock</span></button>` : ''}
        <div class="row" style="cursor:default" title="Git snapshot status" data-testid="snapshot-status"><span class="dot ${snapDot}"></span><span class="grow caption">${esc(v.snapshot)}</span></div>
      </div>`
  }

  function buildTree () {
    const root = { dirs: {}, files: [] }
    for (const id of Object.keys(notes()).sort()) {
      const parts = id.split('/')
      let n = root
      parts.slice(0, -1).forEach((p, i) => {
        n.dirs[p] ||= { path: parts.slice(0, i + 1).join('/'), dirs: {}, files: [] }
        n = n.dirs[p]
      })
      n.files.push(id)
    }
    return root
  }
  function treeHtml (node) {
    let h = '<ul class="tree">'
    for (const name of Object.keys(node.dirs).sort()) {
      const d = node.dirs[name]
      const open = S.expanded.has(d.path)
      h += `<li><div class="tree-row"><button class="row" data-act="toggle-dir" data-path="${esc(d.path)}" aria-expanded="${open}">${icon(open ? 'chevD' : 'chevR')}${icon('folder')}<span class="grow">${esc(name)}</span></button></div>${open ? treeHtml(d) : ''}</li>`
    }
    for (const id of node.files) {
      const cur = S.current.id === id && S.current.kind !== 'settings'
      h += `<li><div class="tree-row"><span class="spacer"></span><a class="row" href="${noteHref(id)}" data-note="${esc(id)}" ${cur ? 'aria-current="page"' : ''}>${icon(isBoard(id) ? 'kanban' : 'file')}<span class="grow">${esc(titleOf(id))}</span></a><span class="row-actions"><button class="icon-btn" data-act="note-menu" data-id="${esc(id)}" aria-haspopup="menu" aria-expanded="false" aria-label="More actions for ${esc(titleOf(id))}">${icon('more')}</button></span></div></li>`
    }
    return h + '</ul>'
  }

  function tabsHtml () {
    const T = tabsFor()
    const onNote = S.current.kind === 'note' || S.current.kind === 'board'
    return `<nav class="tabs" aria-label="Open notes">${T.list.map((id, i) => {
      const active = onNote && T.active === i
      return `<div class="tab ${active ? 'active' : ''}"><a class="grow" style="color:inherit;text-decoration:none" href="${noteHref(id)}" data-note="${esc(id)}" ${active ? 'aria-current="page"' : ''}>${esc(titleOf(id))}</a><button class="close icon-btn" style="width:20px;height:20px" data-act="close-tab" data-i="${i}" aria-label="Close ${esc(titleOf(id))}">${icon('x')}</button></div>`
    }).join('')}</nav>`
  }

  function topbarHtml (noteLike) {
    const v = S.current
    const isNote = v.kind === 'note'
    return `
      <button class="icon-btn only-narrow" data-act="drawer" aria-label="Open sidebar" aria-expanded="${S.drawer}">${icon('menu')}</button>
      <button class="icon-btn hide-narrow" data-act="sidebar" aria-pressed="${!S.sidebarHidden}" aria-label="Sidebar (${MOD}\\)">${icon('panelL')}</button>
      ${tabsHtml()}
      <div class="topbar-actions">
        ${noteLike ? `<span class="save-state hide-narrow" id="saveState" data-testid="save-state"><span class="dot dot-ok"></span>Saved</span>
        <div class="segmented" role="group" aria-label="Editor mode">
          <button data-act="view" data-v="rendered" aria-pressed="${S.view === 'rendered'}">${v.kind === 'board' ? 'Board' : 'Rendered'}</button>
          <button data-act="view" data-v="markdown" aria-pressed="${S.view === 'markdown'}">${icon('code')}Markdown</button>
        </div>` : ''}
        ${isNote ? `<button class="icon-btn split-btn" data-act="split" aria-pressed="${!!S.split}" aria-label="Split view">${icon('split')}</button>
        <button class="icon-btn rail-toggle" data-act="rail" aria-pressed="${S.rail}" aria-label="Linked notes panel">${icon('panelR')}</button>` : ''}
        ${noteLike ? `<button class="icon-btn" data-act="note-menu" data-id="${esc(v.id)}" aria-haspopup="menu" aria-expanded="false" aria-label="Note actions">${icon('more')}</button>` : ''}
      </div>`
  }

  function mainHtml () {
    const v = S.current
    if (v.kind === 'settings') return settingsHtml(v.section)
    if (v.kind === 'graph') return graphPageHtml()
    // Every page sits in a .pane with a crumb header and the shared .note page container.
    if (v.kind === 'tag') return `<section class="pane" aria-label="#${esc(v.tag)}">${crumbHead(['Tags'], '#' + v.tag)}${tagPageHtml(v.tag)}</section>`
    if (v.kind === 'missing') return `<section class="pane" aria-label="Note not found">${crumbHead(v.id.split('/').slice(0, -1), v.id.split('/').pop())}<div class="note" data-testid="page"><div class="empty" data-testid="empty-state">${icon('file')}<h2>This note does not exist</h2><p>Nothing at <code>${esc(v.id)}.md</code>.</p><button class="btn btn-primary btn-lg" data-act="create-note" data-target="${esc(v.id)}">Create it</button></div></div></section>`
    if (v.kind === 'board' && S.view === 'rendered') return `<section class="pane" data-pane="0" aria-label="${esc(titleOf(v.id))}">${paneHead(v.id, 0)}${boardHtml(v.id)}</section>`
    const ids = [v.id]
    if (S.split && v.kind === 'note') ids.push(S.split)
    return ids.map((id, i) => `<section class="pane" data-pane="${i}" aria-label="${esc(titleOf(id))}">${paneHead(id, i)}${noteHtml(id, i)}</section>`).join('')
  }

  function crumbs (middle, last) {
    return `<div class="crumbs" data-testid="breadcrumb"><a href="${noteHref(defaultNote(vault()))}">${esc(vault().name)}</a>${middle.map(p => `<span aria-hidden="true">/</span><span>${esc(p)}</span>`).join('')}<span aria-hidden="true">/</span><span aria-current="page" style="color:var(--fm-ink)">${esc(last)}</span></div>`
  }
  const crumbHead = (middle, last) => `<div class="pane-head">${crumbs(middle, last)}</div>`
  function paneHead (id, i) {
    return `<div class="pane-head">${crumbs(id.split('/').slice(0, -1), titleOf(id))}
      ${readOnly() ? '<span class="badge">Read-only</span>' : ''}
      ${i === 1 ? `<button class="icon-btn" style="margin-left:auto" data-act="close-split" aria-label="Close right pane">${icon('x')}</button>` : ''}</div>`
  }

  // ---------- Note page ----------
  function noteHtml (id, pane) {
    const md = notes()[id]
    const { fm, body } = parse(md)
    const { title, rest } = splitTitle(body)
    const ro = readOnly()
    if (S.view === 'markdown') {
      return `<div class="note" data-testid="page"><label class="sr-only" for="src-${pane}">Markdown source of ${esc(titleOf(id))}</label>
        <textarea class="md-source" id="src-${pane}" data-src="${pane}" data-id="${esc(id)}" spellcheck="false" ${ro ? 'readonly' : ''}>${esc(md)}</textarea>
        <p class="caption">Editing the file as it is on disk: <code class="raw-code">${esc(id)}.md</code></p></div>`
    }
    S.blocks[pane] = { id, list: parseBlocks(rest) }
    if (!S.blocks[pane].list.length) S.blocks[pane].list.push({ type: 'p', text: '' })
    const props = Object.entries(fm).filter(([k]) => k !== 'icon')
    return `<article class="note" data-pane="${pane}" data-testid="page">
      ${fm.icon ? `<div class="page-icon" aria-hidden="true" data-testid="page-icon">${esc(fm.icon)}</div>` : '<div class="page-spacer"></div>'}
      <h1 class="page-title" data-title="${pane}" ${ro ? '' : 'contenteditable="true" spellcheck="false"'}>${esc(title || titleOf(id))}</h1>
      <button class="btn btn-ghost props-toggle" data-act="props" aria-expanded="${S.propsOpen}">${icon(S.propsOpen ? 'chevD' : 'chevR')}Properties</button>
      ${S.propsOpen ? `<dl class="props" data-testid="properties">
        ${props.map(([k, val]) => `<dt>${k === 'tags' ? icon('tag') : ''}${esc(k)}</dt><dd>${Array.isArray(val) ? val.map(t => k === 'tags' ? tagChip(t) : `<span class="badge">${esc(t)}</span>`).join('') : esc(val)}</dd>`).join('')}
        <dt>path</dt><dd><code class="raw-code" style="color:var(--fm-slate)">${esc(id)}.md</code></dd>
        </dl>
        ${ro ? '' : `<button class="btn btn-ghost" style="margin:-12px 0 16px -8px" data-act="add-prop">${icon('plus')}Add property</button>`}` : ''}
      <div class="blocks" data-blocks="${pane}" aria-label="Note content">${S.blocks[pane].list.map((b, i) => blockHtml(b, i, ro)).join('')}</div>
      ${ro ? '' : `<button class="btn btn-ghost add-block" data-act="add-block" data-pane="${pane}">${icon('plus')}Add a block <kbd>/</kbd></button>`}
    </article>`
  }

  const BLOCK_CLASS = { h1: 'b-h1', h2: 'b-h2', h3: 'b-h3', task: 'b-task', ul: 'b-ul', ol: 'b-ol', quote: 'b-quote', hr: 'b-hr', p: 'b-p' }
  const PLACEHOLDER = { h1: 'Heading 1', h2: 'Heading 2', h3: 'Heading 3', p: 'Type ‘/’ for commands', task: 'To-do', ul: 'List', ol: 'List', quote: 'Quote' }
  function blockHtml (b, i, ro) {
    const handle = ro ? '' : `<button class="icon-btn handle" data-act="block-menu" data-i="${i}" tabindex="-1" aria-label="Block actions">${icon('grip')}</button>`
    const cb = b.type === 'task' ? `<input type="checkbox" data-act="task" data-i="${i}" ${b.checked ? 'checked' : ''} ${ro ? 'disabled' : ''} aria-label="Done: ${esc(b.text)}">` : ''
    const editable = !ro && b.type !== 'hr' ? 'contenteditable="true"' : ''
    return `<div class="block ${BLOCK_CLASS[b.type]} ${b.checked ? 'done' : ''}" data-n="${b.n || ''}" data-testid="block-${b.type}">${handle}${cb}<div class="bt" data-i="${i}" data-testid="block-text" ${editable} data-ph="${PLACEHOLDER[b.type] || ''}">${b.type === 'hr' ? '' : inline(b.text)}</div></div>`
  }

  function paneOf (el) { return +el.closest('[data-pane]').dataset.pane }
  function saveBlocks (pane) {
    const B = S.blocks[pane]
    const md = notes()[B.id]
    const { fmRaw, body } = parse(md)
    const { title } = splitTitle(body)
    writeNote(B.id, fmRaw + (title ? `# ${title}\n\n` : '') + serialize(B.list))
  }
  function rerenderBlocks (pane, focusIdx, caretEnd = true) {
    const box = $(`[data-blocks="${pane}"]`)
    // Removing the focused block may fire focusout; the model is already up to date.
    S.rerendering = true
    box.innerHTML = S.blocks[pane].list.map((b, i) => blockHtml(b, i, false)).join('')
    S.rerendering = false
    if (focusIdx != null) focusBlock(pane, focusIdx, caretEnd)
  }
  function focusBlock (pane, i, end = true) {
    const el = $(`[data-blocks="${pane}"] .bt[data-i="${i}"]`)
    if (!el) return
    el.focus()
    const sel = getSelection()
    sel.selectAllChildren(el)
    if (end) sel.collapseToEnd(); else sel.collapseToStart()
  }
  // Live preview: a focused block shows its whole Markdown line; the line's prefix
  // decides the block type (removing "## " turns a heading back into text).
  function applyPrefix (b, text) {
    let m
    if ((m = /^(#{1,3}) (.*)$/s.exec(text))) { b.type = 'h' + m[1].length; return m[2] }
    if ((m = /^- \[( |x)\] (.*)$/s.exec(text))) { b.type = 'task'; b.checked = m[1] === 'x'; return m[2] }
    if ((m = /^[-*] (.*)$/s.exec(text))) { b.type = 'ul'; return m[1] }
    if ((m = /^\d+\. (.*)$/s.exec(text))) { b.type = 'ol'; return m[1] }
    if ((m = /^> (.*)$/s.exec(text))) { b.type = 'quote'; return m[1] }
    if (/^-{3,}$/.test(text)) { b.type = 'hr'; return '' }
    b.type = 'p'
    return text
  }

  // ---------- Right rail ----------
  function railHtml () {
    const id = S.current.id
    if (!id || !notes()[id]) return ''
    const back = backlinks(id)
    const out = linksOf(id)
    const heads = parseBlocks(splitTitle(parse(notes()[id]).body).rest).map((b, i) => ({ b, i })).filter(x => /^h[123]$/.test(x.b.type))
    const tab = (k, label) => `<button role="tab" id="rt-${k}" aria-selected="${S.railTab === k}" aria-controls="rail-panel" data-act="rail-tab" data-k="${k}">${label}</button>`
    let panel = ''
    if (S.railTab === 'backlinks') {
      panel = back.length
        ? back.map(o => {
          const line = parse(notes()[o]).body.split('\n').find(l => /\[\[/.test(l) && linksOf(o).some(x => resolve(x) === id) && l.includes('[[')) || ''
          return `<a class="link-item" href="${noteHref(o)}" data-note="${esc(o)}"><strong>${esc(titleOf(o))}</strong><span>${esc(line.replace(/\[\[([^\]|]+)(\|[^\]]+)?\]\]/g, '$1'))}</span></a>`
        }).join('')
        : '<p class="caption">No other note links here yet.</p>'
    } else if (S.railTab === 'outgoing') {
      panel = out.length
        ? out.map(t => { const r = resolve(t); return r ? `<a class="link-item" href="${noteHref(r)}" data-note="${esc(r)}"><strong>${esc(titleOf(r))}</strong><span>${esc(r)}.md</span></a>` : `<a class="link-item" href="#" data-act="create-note" data-target="${esc(t)}"><strong class="wikilink unresolved">${esc(t)}</strong><span>Not created yet — click to create</span></a>` }).join('')
        : '<p class="caption">This note links to nothing.</p>'
    } else {
      panel = heads.length
        ? `<nav class="outline" aria-label="Outline">${heads.map(h => `<a href="#" data-act="outline" data-i="${h.i}" style="padding-left:${(+h.b.type[1] - 1) * 12 + 8}px">${esc(h.b.text)}</a>`).join('')}</nav>`
        : '<p class="caption">No headings.</p>'
    }
    return `<div class="seg-tabs" role="tablist" aria-label="Linked notes">${tab('backlinks', `Backlinks ${back.length}`)}${tab('outgoing', `Outgoing ${out.length}`)}${tab('outline', 'Outline')}</div>
      <div id="rail-panel" role="tabpanel" aria-labelledby="rt-${S.railTab}">${panel}</div>
      <div class="sb-label" style="margin-top:20px;padding:0"><span>Local graph</span><a class="caption" href="#/v/${S.vaultId}/graph">Open graph</a></div>
      ${localGraphSvg(id)}`
  }
  function localGraphSvg (id) {
    const nb = [...new Set([...linksOf(id).map(l => resolve(l)).filter(Boolean), ...backlinks(id)])].filter(x => x !== id)
    const W = 276, H = 200, cx = W / 2, cy = H / 2
    const pos = nb.map((n, i) => { const a = i / Math.max(nb.length, 1) * Math.PI * 2 - Math.PI / 2; return { n, x: cx + Math.cos(a) * 80, y: cy + Math.sin(a) * 70 } })
    return `<svg class="graph-svg" viewBox="0 0 ${W} ${H}" role="img" aria-label="Local graph: ${esc(titleOf(id))} and ${nb.length} linked notes (listed in Backlinks and Outgoing)">
      ${pos.map(p => `<line x1="${cx}" y1="${cy}" x2="${p.x}" y2="${p.y}"/>`).join('')}
      ${pos.map(p => `<g data-gnote="${esc(p.n)}" data-testid="graph-node"><circle cx="${p.x}" cy="${p.y}" r="5" style="fill:var(--fm-tag-${tagColor(tagsOf(p.n)[0] || 'note')}-fg)"/><text x="${p.x}" y="${p.y + 17}" text-anchor="middle">${esc(titleOf(p.n).slice(0, 18))}</text></g>`).join('')}
      <g class="current"><circle cx="${cx}" cy="${cy}" r="7"/><text x="${cx}" y="${cy + 20}" text-anchor="middle">${esc(titleOf(id).slice(0, 18))}</text></g>
    </svg>`
  }

  // ---------- Board, tag page ----------
  function boardHtml (id) {
    const cols = []
    for (const line of parse(notes()[id]).body.split('\n')) {
      const h = /^## (.+)$/.exec(line)
      const c = /^- \[( |x)\] (.+)$/.exec(line)
      if (h) cols.push({ name: h[1], cards: [] })
      else if (c && cols.length) cols[cols.length - 1].cards.push({ done: c[1] === 'x', text: c[2] })
    }
    // Wide page: same container and left edge as other pages, no max width (columns need room).
    return `<div class="note note-wide" data-testid="page"><div class="page-spacer"></div><h1 class="page-title">${esc(titleOf(id))}</h1><p class="caption">A board is a Markdown file (Obsidian Kanban format). Switch to Markdown in the top bar to edit the file.</p>
      <div class="board">${cols.map(c => `<section class="col" aria-label="${esc(c.name)}"><h3>${esc(c.name)} <span class="micro">${c.cards.length}</span></h3>
        ${c.cards.map(k => `<div class="card" data-testid="board-card"><span style="${k.done ? 'text-decoration:line-through;color:var(--fm-slate)' : ''}">${inline(k.text)}</span></div>`).join('')}
        <button class="btn btn-ghost" style="width:100%;justify-content:flex-start" data-act="proto-only">${icon('plus')}Add card</button></section>`).join('')}</div></div>`
  }
  function tagPageHtml (tag) {
    const ids = Object.keys(notes()).filter(id => tagsOf(id).includes(tag))
    return `<div class="note" data-testid="page"><div class="page-spacer"></div><h1 class="page-title">#${esc(tag)}</h1>
      <p class="caption" style="margin:-4px 0 16px">${tagChip(tag)} · ${ids.length} note${ids.length === 1 ? '' : 's'} with this tag</p>
      ${ids.map(id => `<a class="link-item" href="${noteHref(id)}" data-note="${esc(id)}"><strong>${esc(titleOf(id))}</strong><span>${esc(id)}.md · ${tagsOf(id).map(t => '#' + t).join(' ')}</span></a>`).join('')}</div>`
  }

  // ---------- Graph ----------
  function graphPageHtml () {
    const g = S.graph
    return `<div class="pane"><div class="graph-wrap" id="graphWrap" style="height:calc(100vh - var(--fm-top-bar-height) - 8px)">
        <div id="graphSvg" style="height:100%"></div>
        <form class="graph-panel" aria-label="Graph filters" onsubmit="return false">
          <div class="field"><label for="gq">Filter notes</label><input class="input" id="gq" data-g="q" value="${esc(g.q)}" placeholder="Title or path"></div>
          <div class="field"><label for="gt">Tag</label><select class="select" id="gt" data-g="tag"><option value="">All tags</option>${allTags().map(([t]) => `<option ${g.tag === t ? 'selected' : ''}>${esc(t)}</option>`).join('')}</select></div>
          <div class="field"><label for="gc">Colour by</label><select class="select" id="gc" data-g="color">${['tag', 'folder', 'none'].map(c => `<option value="${c}" ${g.color === c ? 'selected' : ''}>${c[0].toUpperCase() + c.slice(1)}</option>`).join('')}</select></div>
          <label style="display:flex;gap:8px;align-items:center"><input type="checkbox" data-g="orphans" ${g.orphans ? 'checked' : ''}> Show orphans</label>
          <p class="caption" style="margin:10px 0 0">Click a node to open it. Keyboard: use the list below the graph.</p>
        </form>
        <div class="graph-zoom" role="group" aria-label="Zoom"><button class="icon-btn" data-act="zoom" data-z="0.8" aria-label="Zoom out">−</button><button class="icon-btn" data-act="zoom" data-z="1.25" aria-label="Zoom in">+</button><button class="icon-btn" data-act="zoom" data-z="0" aria-label="Fit">⤢</button></div>
      </div>
      <section class="graph-list" aria-labelledby="gl-h"><h2 id="gl-h" class="micro">Linked notes (keyboard alternative)</h2><ul id="graphList"></ul></section></div>`
  }
  function graphData () {
    // Sorted by id, as the app gets them from the core: the layout depends on the order (UI-6).
    const ids = Object.keys(notes()).sort()
    const edges = []
    for (const a of ids) {
      for (const l of linksOf(a)) {
        const b = resolve(l)
        if (b && b !== a && !edges.some(e => (e[0] === a && e[1] === b) || (e[0] === b && e[1] === a))) edges.push([a, b])
      }
    }
    return { ids, edges }
  }
  // Small deterministic force layout (no library): repulsion + springs + gravity.
  function layout (ids, edges, w, h) {
    const P = {}
    ids.forEach((id, i) => { const a = i / ids.length * Math.PI * 2; P[id] = { x: w / 2 + Math.cos(a) * w / 3, y: h / 2 + Math.sin(a) * h / 3 } })
    for (let it = 0; it < 300; it++) {
      const F = {}
      ids.forEach(id => { F[id] = { x: 0, y: 0 } })
      for (let i = 0; i < ids.length; i++) {
        for (let j = i + 1; j < ids.length; j++) {
          const a = P[ids[i]], b = P[ids[j]]
          const dx = a.x - b.x, dy = a.y - b.y
          const d2 = dx * dx + dy * dy || 0.01, d = Math.sqrt(d2), f = 6000 / d2
          F[ids[i]].x += dx / d * f; F[ids[i]].y += dy / d * f
          F[ids[j]].x -= dx / d * f; F[ids[j]].y -= dy / d * f
        }
      }
      for (const [s, t] of edges) {
        const a = P[s], b = P[t]
        const dx = b.x - a.x, dy = b.y - a.y, d = Math.sqrt(dx * dx + dy * dy) || 0.01, f = (d - 110) * 0.05
        F[s].x += dx / d * f; F[s].y += dy / d * f
        F[t].x -= dx / d * f; F[t].y -= dy / d * f
      }
      const cool = 1 - it / 300
      ids.forEach(id => {
        F[id].x += (w / 2 - P[id].x) * 0.02; F[id].y += (h / 2 - P[id].y) * 0.02
        P[id].x += Math.max(-12, Math.min(12, F[id].x)) * cool
        P[id].y += Math.max(-12, Math.min(12, F[id].y)) * cool
      })
    }
    return P
  }
  function drawGraph () {
    const g = S.graph
    const { ids, edges } = graphData()
    const deg = {}
    ids.forEach(id => { deg[id] = 0 })
    edges.forEach(([a, b]) => { deg[a]++; deg[b]++ })
    const shown = ids.filter(id => (g.orphans || deg[id]) && (!g.tag || tagsOf(id).includes(g.tag)))
    const match = id => !g.q || (titleOf(id) + ' ' + id).toLowerCase().includes(g.q.toLowerCase())
    const es = edges.filter(([a, b]) => shown.includes(a) && shown.includes(b))
    const P = layout(shown, es, 800, 600)
    const xs = shown.map(id => P[id].x), ys = shown.map(id => P[id].y)
    const pad = 80
    let minX = Math.min(...xs, 0) - pad, minY = Math.min(...ys, 0) - pad
    let w = Math.max(...xs, 800) - minX + pad, h = Math.max(...ys, 600) - minY + pad
    const z = g.zoom
    minX += w * (1 - 1 / z) / 2; minY += h * (1 - 1 / z) / 2; w /= z; h /= z
    const color = id => {
      if (g.color === 'none') return 'var(--fm-slate)'
      const key = g.color === 'folder' ? (id.includes('/') ? id.split('/')[0] : 'root') : (tagsOf(id)[0] || 'untagged')
      return `var(--fm-tag-${tagColor(key)}-fg)`
    }
    const cur = S.lastNote[S.vaultId]
    $('#graphSvg').innerHTML = `<svg class="graph-svg" viewBox="${minX} ${minY} ${w} ${h}" role="img" aria-label="Graph of ${shown.length} notes and ${es.length} links. The same notes are listed below for keyboard use.">
      ${es.map(([a, b]) => `<line data-a="${esc(a)}" data-b="${esc(b)}" x1="${P[a].x}" y1="${P[a].y}" x2="${P[b].x}" y2="${P[b].y}"/>`).join('')}
      ${shown.map(id => `<g data-gnote="${esc(id)}" data-testid="graph-node" class="${id === cur ? 'current' : ''} ${match(id) ? '' : 'dim'}"><circle cx="${P[id].x}" cy="${P[id].y}" r="${5 + Math.min(deg[id], 5)}" style="${id === cur ? '' : `fill:${color(id)}`}"><title>${esc(titleOf(id))}</title></circle><text x="${P[id].x}" y="${P[id].y + 22}" text-anchor="middle">${esc(titleOf(id))}</text></g>`).join('')}
    </svg>`
    $('#graphList').innerHTML = shown.map(id => `<li><a href="${noteHref(id)}" data-note="${esc(id)}">${esc(titleOf(id))}</a> <span class="caption">— ${deg[id]} link${deg[id] === 1 ? '' : 's'}</span></li>`).join('')
  }

  // ---------- Settings (Obsidian layout: section list + pane) ----------
  function settingsHtml (section) {
    // Modules (owner decision 2026-12-14): listed for admins and the solo owner, even with none.
    const sections = [['appearance', 'Appearance', 'sun'], ['vault', 'Vault', 'folder'], ['agents', 'Agents', 'key'], ['security', 'Security', 'lock'], ['modules', 'Modules', 'puzzle']]
    if (S.mode === 'team') sections.push(['team', 'Team', 'users'])
    if (!sections.some(s => s[0] === section)) section = 'appearance'
    const nav = `<nav class="settings-nav" aria-label="Settings sections">${sections.map(([k, l, i]) => `<a class="row" href="#/settings/${k}" ${k === section ? 'aria-current="page"' : ''}>${icon(i)}<span class="grow">${l}</span></a>`).join('')}</nav>`
    const pane = { appearance: appearanceHtml, vault: vaultSettingsHtml, agents: agentsHtml, security: securityHtml, modules: modulesHtml, team: teamHtml }[section]()
    // One content container for every section: same width rule everywhere.
    return `<div class="settings">${nav}<div class="settings-pane"><div class="settings-content" data-testid="settings-content">${pane}</div></div></div>`
  }
  const RADIO_LABELS = { theme: 'Theme', defaultView: 'Open notes in', width: 'Note width', git: 'Git snapshots', lockmode: 'Lock', osnap: 'Snapshots', scope: 'Scope' }
  function radios (name, opts, cur) {
    return `<div class="radio-row" role="radiogroup" aria-label="${esc(RADIO_LABELS[name] || name)}">${opts.map(([v, l]) => `<label><input type="radio" name="${esc(name)}" value="${v}" ${v === cur ? 'checked' : ''}> ${l}</label>`).join('')}</div>`
  }
  function appearanceHtml () {
    return `<h1>Appearance</h1>
      <div class="setting"><div><div class="t">Theme</div><div class="help">System follows your OS setting.</div></div>${radios('theme', [['system', 'System'], ['light', 'Light'], ['dark', 'Dark']], load('theme', 'system'))}</div>
      <div class="setting"><div><div class="t">Open notes in</div><div class="help">You can switch per note from the top bar (${MOD}⇧M).</div></div>${radios('defaultView', [['rendered', 'Rendered'], ['markdown', 'Markdown']], S.view)}</div>
      <div class="setting"><div><div class="t">Note width</div><div class="help">Readable 720px column, or full width.</div></div>${radios('width', [['readable', 'Readable'], ['full', 'Full width']], 'readable')}</div>`
  }
  function vaultSettingsHtml () {
    const v = vault()
    const owner = roleOf(v) === 'owner'
    return `<h1>Vault · ${esc(v.name)}</h1>
      ${owner ? '' : '<p class="help">Only a vault owner or an admin can change these settings.</p>'}
      <div class="field"><label for="vn">Name</label><input class="input" id="vn" value="${esc(v.name)}" ${owner ? '' : 'disabled'}></div>
      <div class="field"><label for="vp">Folder</label><input class="input" id="vp" value="${S.mode === 'solo' ? '~/notes/' + v.id : '/data/vaults/' + v.id}" disabled aria-describedby="vp-h"><span class="help" id="vp-h">Set in fluffmind.toml or when adding the vault. The folder is never deleted by FluffMind.</span></div>
      <div class="field"><label for="vr">Content roots</label><input class="input" id="vr" placeholder="Whole vault" ${owner ? '' : 'disabled'} aria-describedby="vr-h"><span class="help" id="vr-h">Only these sub-folders are indexed (comma-separated). Empty = whole vault.</span></div>
      <h2>Git snapshots</h2>
      <p class="help">A save writes the file only. Snapshots commit (and optionally push) after 2 minutes without edits.</p>
      ${radios('git', [['off', 'Off'], ['commit', 'Commit locally'], ['sync', 'Commit and push']], /off/i.test(v.snapshot) ? 'off' : 'commit')}
      <div style="display:flex;gap:8px;align-items:center;margin-top:12px"><span class="dot ${/off/i.test(v.snapshot) ? 'dot-off' : 'dot-ok'}"></span><span>${esc(v.snapshot)}</span><button class="btn btn-secondary" data-act="snapshot" ${owner ? '' : 'disabled'}>${icon('git')}Snapshot now</button></div>
      ${owner ? `<h2>Danger zone</h2><div class="setting"><div><div class="t">Remove this vault from FluffMind</div><div class="help">The entry leaves fluffmind.toml. The folder and its files stay on disk.</div></div><button class="btn btn-danger" data-act="remove-vault">Remove vault…</button></div>` : ''}`
  }
  function modulesHtml () {
    return `<h1>Modules</h1>
      <div class="empty" data-testid="empty-state">${icon('puzzle')}<h2>No modules available</h2><p>Features you can turn on one by one, such as sync with a WebDAV or S3 store, will be listed here.</p></div>`
  }
  // App-wide (PRD-052 § 5, card A4): every vault the viewer owns (admins own every vault on the
  // binary), each with its agent-access switch; an "on" vault shows its endpoint and tokens.
  function agentsHtml () {
    const tokens = v => {
      const url = `http://127.0.0.1:4321/api/mcp?vault=${esc(v.id)}`
      const rows = v.id === 'handbook' ? D.tokens : []
      return `<div class="agent-tokens"><div class="field"><span class="label">MCP endpoint</span><div class="secret" data-testid="secret"><span style="flex:1">${url}</span><button class="icon-btn" data-act="copy" data-copy="${url}" aria-label="Copy MCP endpoint">${icon('copy')}</button></div></div>
      <div class="action-list"><div class="toolbar"><h2 style="margin:0">Tokens · ${esc(v.name)}</h2><button class="btn btn-primary" data-act="new-token">${icon('plus')}Create token</button></div>
      <table class="table"><thead><tr><th>Name</th><th>Scope</th><th>Created</th><th>Last used</th><th><span class="sr-only">Actions</span></th></tr></thead><tbody>
      ${rows.map((t, i) => `<tr><td>${esc(t.name)}</td><td><span class="tag" data-c="${t.scope === 'write' ? 'orange' : 'blue'}">${t.scope}</span></td><td>${t.created}</td><td>${t.lastUsed}</td><td style="text-align:right"><button class="btn btn-danger" data-act="revoke-token" data-i="${i}">Revoke</button></td></tr>`).join('') || '<tr><td colspan="5" class="help">No tokens yet.</td></tr>'}
      </tbody></table></div></div>`
    }
    return `<h1>Agents</h1>
      <p class="help">Agents (Claude Code, Cursor, the fluffmind CLI) read and write a vault through MCP or the agent API, with a token. Agent access is off for every vault until its owner turns it on. Tokens are shown once and stored hashed.</p>
      ${D.vaults.map(v => {
        const on = !!S.agentAccess[v.id]
        return `<section aria-label="${esc(v.name)}"><div class="setting"><div class="check-field"><label><input type="checkbox" data-act="agent-access" data-id="${esc(v.id)}" ${on ? 'checked' : ''}> Allow agents on ${esc(v.name)}</label>
          <p class="help">${on ? 'On: agents use this vault with its tokens.' : 'Off: every token of this vault is refused.'}</p></div></div>
          ${on ? tokens(v) : ''}</section>`
      }).join('')}`
  }
  function securityHtml () {
    if (S.mode === 'team') {
      return `<h1>Security</h1><h2>Your sessions</h2>
        <table class="table"><thead><tr><th>Device</th><th>Last active</th><th><span class="sr-only">Actions</span></th></tr></thead><tbody>
        <tr><td>This browser <span class="badge">current</span></td><td>now</td><td></td></tr>
        <tr><td>Firefox on Linux</td><td>2 d ago</td><td style="text-align:right"><button class="btn btn-danger" data-act="proto-only">Sign out</button></td></tr></tbody></table>
        <div style="margin-top:16px"><button class="btn btn-secondary" data-act="proto-only">Sign out everywhere</button></div>
        <h2>Password</h2><button class="btn btn-secondary" data-act="set-secret" data-k="password">Change password…</button>`
    }
    return `<h1>Security</h1>
      <p class="help">FluffMind on this computer has no account. You can lock it so other people using this computer cannot open your notes.</p>
      <div class="setting"><div><div class="t">Lock</div><div class="help">A PIN only works when FluffMind listens on this computer (loopback). On a network or a server, use a password.</div></div>
      ${radios('lockmode', [['none', 'No lock'], ['pin', 'PIN'], ['password', 'Master password']], S.lock === 'users' ? 'none' : S.lock)}</div>
      ${S.lock === 'pin' || S.lock === 'password' ? `<div class="setting"><div class="t">${S.lock === 'pin' ? 'PIN' : 'Master password'}</div><div style="display:flex;gap:8px"><button class="btn btn-secondary" data-act="set-secret" data-k="${S.lock}">Change…</button><button class="btn btn-secondary" data-act="lock-now">${icon('lock')}Lock now</button></div></div>` : ''}`
  }
  function teamHtml () {
    const tab = (k, l) => `<button role="tab" id="tt-${k}" aria-selected="${S.teamTab === k}" aria-controls="team-panel" data-act="team-tab" data-k="${k}">${l}</button>`
    let panel = ''
    if (S.teamTab === 'members') {
      panel = `<div class="toolbar"><input class="input" placeholder="Filter people" aria-label="Filter people"><button class="btn btn-primary" data-act="invite">${icon('plus')}Invite people</button></div>
        <table class="table"><thead><tr><th>Name</th><th>Email</th><th>Teams</th><th>Role</th><th><span class="sr-only">Actions</span></th></tr></thead><tbody>
        ${D.users.map((u, i) => `<tr class="${u.disabled ? 'disabled' : ''}"><td>${u.disabled ? '<span class="badge">disabled</span> ' : ''}${esc(u.name)}</td><td>${esc(u.email)}</td><td>${u.teams.map(t => `<span class="tag" data-c="${tagColor(t)}">${esc(t)}</span>`).join(' ') || '—'}</td>
        <td><select class="select" aria-label="Role of ${esc(u.name)}"><option ${u.role === 'Admin' ? 'selected' : ''}>Admin</option><option ${u.role === 'Member' ? 'selected' : ''}>Member</option></select></td>
        <td style="text-align:right"><button class="icon-btn" data-act="user-menu" data-i="${i}" aria-haspopup="menu" aria-expanded="false" aria-label="More actions for ${esc(u.name)}">${icon('more')}</button></td></tr>`).join('')}
        </tbody></table>`
    } else if (S.teamTab === 'teams') {
      panel = `<div class="toolbar"><span class="help">Teams group people. Give a team access to a vault in “Vault access”.</span><button class="btn btn-primary" data-act="proto-only">${icon('plus')}New team</button></div>
        <table class="table"><thead><tr><th>Team</th><th>Members</th><th>Vaults</th></tr></thead><tbody>
        ${D.teams.map(t => `<tr><td><span class="tag" data-c="${tagColor(t.name)}">${esc(t.name)}</span></td><td>${t.members}</td><td>${Object.entries(D.grants).filter(([, g]) => g.some(x => x.who === t.name)).map(([v]) => esc(vault(v).name)).join(', ') || '—'}</td></tr>`).join('')}</tbody></table>`
    } else if (S.teamTab === 'access') {
      const g = D.grants[S.grantVault] || []
      panel = `<div class="field"><label for="gv">Vault</label><select class="select" id="gv" data-act="grant-vault">${D.vaults.map(v => `<option value="${v.id}" ${v.id === S.grantVault ? 'selected' : ''}>${esc(v.name)}</option>`).join('')}</select></div>
        <table class="table"><thead><tr><th>Who</th><th>Access</th><th><span class="sr-only">Actions</span></th></tr></thead><tbody>
        ${g.map(x => `<tr><td>${x.kind === 'team' ? `<span class="tag" data-c="${tagColor(x.who)}">${esc(x.who)}</span> team` : esc(x.who)}</td><td><select class="select" aria-label="Access for ${esc(x.who)}">${['read', 'write', 'owner'].map(r => `<option ${r === x.role ? 'selected' : ''}>${r}</option>`).join('')}</select></td><td style="text-align:right"><button class="btn btn-danger" data-act="proto-only">Remove</button></td></tr>`).join('')}
        </tbody></table><button class="btn btn-ghost" style="margin-top:8px" data-act="proto-only">${icon('plus')}Add team or person</button>
        <p class="help">read: browse, search, MCP read · write: + edit notes and folders · owner: + vault settings, access and agent tokens. Admins see every vault.</p>`
    } else {
      panel = `<div class="toolbar"><span class="help">Invitations are links. Nothing is emailed: copy the link and send it yourself.</span><button class="btn btn-primary" data-act="invite">${icon('plus')}Invite people</button></div>
        <table class="table"><thead><tr><th>Grants</th><th>Expires</th><th>Uses</th><th><span class="sr-only">Actions</span></th></tr></thead><tbody>
        <tr><td>team core · Handbook write</td><td>in 6 d</td><td>0 / 1</td><td style="text-align:right"><button class="btn btn-secondary" data-act="copy" data-copy="https://fluffmind.example.org/invite/7Hq2">Copy link</button> <button class="btn btn-danger" data-act="proto-only">Revoke</button></td></tr></tbody></table>`
    }
    // .action-list: on mobile the panel's primary button moves under the table (CSS only).
    return `<div class="team"><h1>Team</h1><div class="seg-tabs team-tabs" role="tablist" aria-label="Team">${tab('members', 'Members')}${tab('teams', 'Teams')}${tab('access', 'Vault access')}${tab('invites', 'Invitations')}</div><div id="team-panel" class="${S.teamTab === 'access' ? '' : 'action-list'}" role="tabpanel" aria-labelledby="tt-${S.teamTab}">${panel}</div></div>`
  }

  // ---------- Lock screen / sign-in ----------
  let lockTimer
  function renderLock () {
    const mode = S.lock
    const wait = Math.ceil((S.lockUntil - Date.now()) / 1000)
    const locked = wait > 0
    let field
    if (mode === 'pin') {
      field = `<fieldset class="pin"><legend class="sr-only">6-digit PIN</legend>${[0, 1, 2, 3, 4, 5].map(i => `<input inputmode="numeric" autocomplete="off" maxlength="1" aria-label="PIN digit ${i + 1} of 6" data-pin="${i}" ${locked ? 'disabled' : ''}>`).join('')}</fieldset>`
    } else if (mode === 'password') {
      field = `<div class="field" style="text-align:left;margin-top:24px"><label for="pw">Master password</label><div style="display:flex;gap:8px"><input id="pw" class="input" type="password" autocomplete="current-password" ${locked ? 'disabled' : ''}><button type="button" class="btn btn-secondary btn-lg" data-act="show-pw" aria-pressed="false">Show</button></div></div>`
    } else {
      field = `<div style="text-align:left;margin-top:24px"><div class="field"><label for="em">Email</label><input id="em" class="input" type="email" autocomplete="username" value="ada@example.org"></div>
        <div class="field"><label for="pw">Password</label><input id="pw" class="input" type="password" autocomplete="current-password" ${locked ? 'disabled' : ''}></div></div>`
    }
    const msg = locked ? `Too many attempts. Try again in ${wait} s.` : S.lockErr || ''
    $('#app').innerHTML = `<main id="main" class="center-screen"><form class="lock-card" id="lockForm" novalidate>
      <span class="logo" aria-hidden="true">F</span>
      <h1 class="display">${mode === 'users' ? 'Sign in to FluffMind' : 'Unlock FluffMind'}</h1>
      <p class="muted" style="margin:0">${mode === 'users' ? 'fluffmind.example.org' : '~/notes · on this computer'}</p>
      ${field}
      <button class="btn btn-primary btn-lg" style="width:100%;margin-top:8px" ${locked ? 'disabled' : ''}>${mode === 'users' ? 'Sign in' : 'Unlock'}</button>
      <p class="lock-msg ${msg ? 'err' : ''}" id="lockMsg" aria-live="polite">${esc(msg)}</p>
      <p class="caption">${mode === 'users' ? 'No account? Ask an admin for an invitation link.' : 'Prototype: PIN 123456 · password fluffmind'}</p>
    </form></main>`
    const first = $('#lockForm input:not([disabled])')
    if (first) first.focus()
    clearInterval(lockTimer)
    if (locked) {
      lockTimer = setInterval(() => {
        const left = Math.ceil((S.lockUntil - Date.now()) / 1000)
        if (left <= 0) { clearInterval(lockTimer); S.lockErr = ''; renderLock() } else $('#lockMsg').textContent = `Too many attempts. Try again in ${left} s.`
      }, 1000)
    }
  }
  function submitLock () {
    const val = S.lock === 'pin' ? $$('[data-pin]').map(i => i.value).join('') : ($('#pw') || {}).value
    const ok = S.lock === 'pin' ? val === '123456' : val === 'fluffmind'
    if (ok) {
      S.unlocked = true; S.failures = 0; S.lockErr = ''
      return render()
    }
    S.failures++
    if (S.failures >= 5) {
      // As the binary (R4b): 30 s after 5 failures, then each further failure doubles it.
      S.lockUntil = Date.now() + 30000 * 2 ** (S.failures - 5)
      S.lockErr = ''
    } else {
      S.lockErr = `Wrong ${S.lock === 'pin' ? 'PIN' : 'password'}. ${5 - S.failures} attempt${5 - S.failures === 1 ? '' : 's'} left.`
    }
    renderLock()
  }

  // ---------- Onboarding ----------
  function renderOnboarding () {
    $('#app').innerHTML = `<main id="main" class="center-screen"><form class="onb" id="onbForm" novalidate>
      <span class="logo" aria-hidden="true">F</span>
      <h1 class="display">Welcome to FluffMind</h1>
      <p class="muted" style="margin:0">Your notes stay plain Markdown files, in folders you choose.</p>
      <p class="step">Step 1 of 2 · Add a vault</p>
      <fieldset class="choice-grid"><legend class="sr-only">Where are your notes?</legend>
        <label class="choice"><input type="radio" name="src" value="folder" checked><strong>${icon('folder')}Existing folder</strong><span class="caption">A Foam or Obsidian vault, any folder of .md files</span></label>
        <label class="choice"><input type="radio" name="src" value="new"><strong>${icon('plus')}New empty folder</strong><span class="caption">Start from scratch</span></label>
        <label class="choice"><input type="radio" name="src" value="git"><strong>${icon('git')}Git remote</strong><span class="caption">Clone a repository, then snapshot and push</span></label>
      </fieldset>
      <div class="field"><label for="on">Name</label><input class="input" id="on" autocomplete="off" placeholder="Handbook" aria-describedby="on-err"><span class="help" id="on-err" style="color:var(--fm-error)"></span></div>
      <div class="field"><label for="op" id="op-l">Folder path</label><input class="input" id="op" placeholder="${S.mode === 'solo' ? '~/notes' : '/data/vaults/handbook'}" aria-describedby="op-h"><span class="help" id="op-h">${S.mode === 'solo' ? 'A folder on this computer.' : 'A folder on the server. FluffMind never deletes it.'}</span></div>
      <p class="step">Step 2 of 2 · Snapshots</p>
      <p class="help" style="margin:0 0 8px">Every save writes the file. Snapshots add Git history on top.</p>
      ${radios('osnap', [['off', 'Off'], ['commit', 'Commit locally'], ['sync', 'Commit and push']], 'commit')}
      <p class="help">If this machine has no <code class="raw-code">git</code>, snapshots show “unavailable” and saves keep working.</p>
      <div style="display:flex;justify-content:flex-end;gap:8px;margin-top:24px">
        <button type="button" class="btn btn-secondary btn-lg" data-act="back">Back</button>
        <button class="btn btn-primary btn-lg">Open vault</button>
      </div></form></main>`
    $('#on').focus()
  }

  // ---------- Menus ----------
  function openMenu (anchor, items, label) {
    closeMenus()
    const m = document.createElement('div')
    m.className = 'menu'
    m.setAttribute('role', 'menu')
    m.setAttribute('aria-label', label)
    m.innerHTML = items.map((it, i) => it.sep
      ? '<div class="menu-sep" role="separator"></div>'
      : it.heading
        ? `<div class="menu-label" role="presentation">${esc(it.heading)}</div>`
        : `<button class="menu-item" role="menuitem" data-i="${i}" tabindex="-1" ${it.danger ? 'style="color:var(--fm-error)"' : ''}>${it.icon || ''}<span class="grow">${esc(it.label)}</span>${it.hint ? `<span class="desc">${esc(it.hint)}</span>` : ''}</button>`).join('')
    document.body.appendChild(m)
    const r = anchor.getBoundingClientRect()
    const top = r.bottom + 4 + m.offsetHeight > innerHeight ? Math.max(8, r.top - m.offsetHeight - 4) : r.bottom + 4
    m.style.top = top + 'px'
    m.style.left = Math.max(8, Math.min(r.left, innerWidth - m.offsetWidth - 8)) + 'px'
    anchor.setAttribute('aria-expanded', 'true')
    S.menu = { el: m, anchor }
    m.addEventListener('click', e => {
      const b = e.target.closest('[data-i]')
      if (!b) return
      closeMenus(true)
      items[+b.dataset.i].run()
    })
    m.addEventListener('keydown', e => {
      const btns = $$('.menu-item', m)
      const i = btns.indexOf(document.activeElement)
      if (e.key === 'ArrowDown') { e.preventDefault(); btns[(i + 1) % btns.length].focus() } else if (e.key === 'ArrowUp') { e.preventDefault(); btns[(i - 1 + btns.length) % btns.length].focus() } else if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); closeMenus(true) } else if (e.key === 'Tab') closeMenus(false)
    })
    const first = $('.menu-item', m)
    if (first) first.focus()
  }
  function closeMenus (restore) {
    if (!S.menu) return
    S.menu.el.remove()
    S.menu.anchor.setAttribute('aria-expanded', 'false')
    if (restore && document.contains(S.menu.anchor)) S.menu.anchor.focus()
    S.menu = null
  }
  function vaultMenu (anchor) {
    const items = [{ heading: 'Vaults' }]
    for (const v of D.vaults) {
      const badge = S.mode === 'team' && v.role !== 'owner' ? v.role === 'read' ? 'read-only' : v.role : v.note || ''
      items.push({ label: v.name + (v.id === S.vaultId ? '  ✓' : ''), hint: badge, icon: avatar(v), run: () => go(noteHref(defaultNote(v), v.id)) })
    }
    items.push({ sep: true })
    if (S.mode === 'solo' || D.users[0].role === 'Admin') items.push({ label: 'Add vault…', icon: icon('plus'), run: () => go('#/onboarding') })
    items.push({ label: 'Vault settings', icon: icon('settings'), run: () => go('#/settings/vault') })
    openMenu(anchor, items, 'Switch vault')
  }
  function noteMenu (anchor, id) {
    const ro = readOnly()
    const items = [
      { label: 'Open in new tab', icon: icon('plus'), hint: `${MOD}click`, run: () => { S.newTab = true; go(noteHref(id)) } },
      { label: 'Open to the right', icon: icon('split'), hint: 'Alt+click', run: () => openSplit(id) },
      { label: 'Copy link', icon: icon('link'), run: () => copy(`[[${id}]]`) },
      { label: 'Show Markdown', icon: icon('code'), run: () => { S.view = 'markdown'; go(noteHref(id)); render() } },
    ]
    if (!ro) {
      items.push({ sep: true })
      items.push({ label: 'Rename…', run: () => renameDialog(id) })
      items.push({ label: 'Delete…', icon: icon('trash'), danger: true, run: () => deleteDialog(id) })
    }
    openMenu(anchor, items, `Actions for ${titleOf(id)}`)
  }

  // Slash menu: a listbox; focus stays in the block (aria-activedescendant).
  const SLASH = [
    { type: 'p', label: 'Text', hint: 'plain paragraph' },
    { type: 'h1', label: 'Heading 1', hint: '#' },
    { type: 'h2', label: 'Heading 2', hint: '##' },
    { type: 'h3', label: 'Heading 3', hint: '###' },
    { type: 'ul', label: 'Bulleted list', hint: '-' },
    { type: 'ol', label: 'Numbered list', hint: '1.' },
    { type: 'task', label: 'To-do', hint: '- [ ]' },
    { type: 'quote', label: 'Quote', hint: '>' },
    { type: 'hr', label: 'Divider', hint: '---' },
    { type: 'link', label: 'Link to note', hint: '[[ ]]' },
    { type: 'date', label: 'Today’s date', hint: TODAY },
  ]
  function openSlash (el, filter, mode = 'slash') {
    const items = SLASH.filter(s => (mode === 'block' ? !['link', 'date'].includes(s.type) : true) && (s.label + ' ' + s.type).toLowerCase().includes(filter.toLowerCase()))
    if (!items.length) return closeSlash()
    let m = $('#slashMenu')
    if (!m) {
      m = document.createElement('div')
      m.className = 'menu'
      m.id = 'slashMenu'
      m.setAttribute('role', 'listbox')
      m.setAttribute('aria-label', mode === 'block' ? 'Turn into' : 'Insert block')
      document.body.appendChild(m)
    }
    const sel = S.slash && S.slash.el === el ? Math.min(S.slash.sel, items.length - 1) : 0
    S.slash = { el, items, sel, mode }
    m.innerHTML = `<div class="menu-label" role="presentation">${mode === 'block' ? 'Turn into' : 'Blocks'}</div>` + items.map((s, i) => `<div class="menu-item" role="option" id="sl-${i}" data-sl="${i}" aria-selected="${i === sel}"><span class="grow">${esc(s.label)}</span><span class="desc">${esc(s.hint)}</span></div>`).join('') + (mode === 'block' ? '<div class="menu-sep"></div><div class="menu-item" role="option" id="sl-del" data-sl="del" style="color:var(--fm-error)">Delete block</div>' : '')
    const r = el.getBoundingClientRect()
    m.style.top = Math.min(r.bottom + 4, innerHeight - m.offsetHeight - 8) + 'px'
    m.style.left = Math.min(r.left, innerWidth - m.offsetWidth - 8) + 'px'
    el.setAttribute('aria-controls', 'slashMenu')
    el.setAttribute('aria-activedescendant', 'sl-' + sel)
  }
  function closeSlash () {
    const m = $('#slashMenu')
    if (m) m.remove()
    if (S.slash && S.slash.el) { S.slash.el.removeAttribute('aria-activedescendant'); S.slash.el.removeAttribute('aria-controls') }
    S.slash = null
  }
  function pickSlash (which) {
    const { el, items, sel } = S.slash
    const pane = paneOf(el)
    const i = +el.dataset.i
    const b = S.blocks[pane].list[i]
    closeSlash()
    if (which === 'del') {
      S.blocks[pane].list.splice(i, 1)
      if (!S.blocks[pane].list.length) S.blocks[pane].list.push({ type: 'p', text: '' })
      saveBlocks(pane)
      return rerenderBlocks(pane, Math.max(0, i - 1))
    }
    const it = items[which == null ? sel : which]
    b.text = b.text.replace(/^\/\S*\s?/, '')
    if (it.type === 'date') b.text += TODAY
    else if (it.type === 'link') {
      saveBlocks(pane)
      rerenderBlocks(pane)
      return openPalette('link', { onPick: id => { b.text += `[[${id}]]`; saveBlocks(pane); rerenderBlocks(pane, i) } })
    } else b.type = it.type
    saveBlocks(pane)
    rerenderBlocks(pane, i)
  }

  // ---------- Command palette / quick switcher ----------
  function commands () {
    const c = [
      { label: 'New note', icon: 'plus', run: newNote },
      { label: 'Open today’s daily note', icon: 'calendar', run: daily },
      { label: 'Toggle Markdown / Rendered', icon: 'code', hint: `${MOD}⇧M`, run: toggleView },
      { label: 'Open graph view', icon: 'graph', run: () => go(`#/v/${S.vaultId}/graph`) },
      { label: 'Switch vault…', icon: 'folder', run: () => openPalette('vaults') },
      { label: 'Toggle theme', icon: 'moon', run: toggleTheme },
      { label: 'Toggle linked notes panel', icon: 'panelR', run: () => { S.rail = !S.rail; render() } },
      { label: 'Open a note to the right…', icon: 'split', run: () => openPalette('notes', { onPick: openSplit }) },
      { label: 'Snapshot now', icon: 'git', run: snapshot },
      { label: 'Open settings', icon: 'settings', run: () => go('#/settings/appearance') },
      { label: 'Add vault…', icon: 'plus', run: () => go('#/onboarding') },
    ]
    if (S.lock !== 'none') c.push({ label: 'Lock now', icon: 'lock', run: lockNow })
    if (S.mode === 'team') c.push({ label: 'Invite people…', icon: 'users', run: () => { S.teamTab = 'members'; go('#/settings/team'); setTimeout(inviteDialog, 0) } })
    return c
  }
  function paletteItems () {
    const P = S.palette
    const q = P.q.trim().toLowerCase()
    const items = []
    const add = (group, list) => list.forEach(x => items.push({ group, ...x }))
    const noteItem = id => {
      const body = parse(notes()[id]).body
      const idx = q ? body.toLowerCase().indexOf(q) : -1
      return { label: titleOf(id), hint: idx >= 0 && !titleOf(id).toLowerCase().includes(q) ? '…' + body.slice(Math.max(0, idx - 20), idx + 40).replace(/\n/g, ' ') + '…' : id + '.md', icon: isBoard(id) ? 'kanban' : 'file', id }
    }
    if (P.mode === 'vaults') {
      add('Vaults', D.vaults.filter(v => v.name.toLowerCase().includes(q)).map(v => ({ label: v.name, hint: v.id === S.vaultId ? 'current' : '', icon: 'folder', run: () => go(noteHref(defaultNote(v), v.id)) })))
      return items
    }
    const all = Object.keys(notes())
    const noteHits = q ? all.filter(id => (titleOf(id) + ' ' + id + ' ' + notes()[id]).toLowerCase().includes(q)) : S.recent.filter(id => notes()[id])
    if (P.mode === 'notes' || P.mode === 'link') {
      add(q ? 'Notes' : 'Recent', (q ? noteHits : (noteHits.length ? noteHits : all)).slice(0, 10).map(noteItem))
      if (q && P.mode === 'notes' && !all.some(id => titleOf(id).toLowerCase() === q)) add('Create', [{ label: `Create note “${P.q.trim()}”`, icon: 'plus', create: P.q.trim() }])
      return items
    }
    if (q.startsWith('>')) {
      const cq = q.slice(1).trim()
      add('Commands', commands().filter(c => c.label.toLowerCase().includes(cq)))
      return items
    }
    add(q ? 'Notes' : 'Recent', noteHits.slice(0, q ? 8 : 5).map(noteItem))
    if (q) add('Tags', allTags().filter(([t]) => t.includes(q.replace(/^#/, ''))).slice(0, 4).map(([t, n]) => ({ label: '#' + t, hint: `${n} notes`, icon: 'tag', tag: t })))
    add('Commands', commands().filter(c => !q || c.label.toLowerCase().includes(q)).slice(0, q ? 5 : 6))
    return items
  }
  function openPalette (mode = 'all', opts = {}) {
    closeMenus()
    S.palette = { mode, q: opts.q || '', sel: 0, onPick: opts.onPick, prev: document.activeElement }
    const ph = { all: 'Search notes, tags, or type > for commands', notes: 'Jump to a note', link: 'Link to which note?', vaults: 'Switch to vault' }[mode]
    $('#overlay').innerHTML = `<div class="scrim" data-act="palette-close"></div>
      <div class="palette" role="dialog" aria-modal="true" aria-label="${mode === 'all' ? 'Command palette' : ph}">
        <div class="palette-input">${icon('search')}<input id="pq" role="combobox" aria-expanded="true" aria-controls="pl" aria-autocomplete="list" autocomplete="off" spellcheck="false" placeholder="${ph}" aria-label="${ph}" value="${esc(S.palette.q)}"><kbd>Esc</kbd></div>
        <ul class="palette-list" id="pl" role="listbox" aria-label="Results"></ul>
        <div class="palette-foot"><span><kbd>↑</kbd><kbd>↓</kbd> navigate</span><span><kbd>↵</kbd> open</span>${mode === 'all' || mode === 'notes' ? `<span><kbd>${MOD}↵</kbd> open to the right</span>` : ''}</div>
      </div>`
    renderPaletteList()
    $('#pq').focus()
    fitPalette()
  }
  // Keeps the mobile bottom sheet above the on-screen keyboard: iOS Safari ignores
  // interactive-widget=resizes-content, so lift the sheet by the part the keyboard hides.
  function fitPalette () {
    const p = $('.palette')
    const vv = window.visualViewport
    if (p && vv) p.style.setProperty('--keyboard-inset', Math.max(0, innerHeight - vv.height - vv.offsetTop) + 'px')
  }
  if (window.visualViewport) {
    visualViewport.addEventListener('resize', fitPalette)
    visualViewport.addEventListener('scroll', fitPalette)
  }
  function renderPaletteList () {
    const P = S.palette
    P.items = paletteItems()
    P.sel = Math.min(P.sel, Math.max(0, P.items.length - 1))
    let last = ''
    $('#pl').innerHTML = P.items.map((it, i) => {
      const head = it.group !== last ? `<li class="group" role="presentation">${esc(it.group)}</li>` : ''
      last = it.group
      return head + `<li role="option" id="po-${i}" data-po="${i}" aria-selected="${i === P.sel}">${icon(it.icon || 'file')}<span class="grow">${esc(it.label)}</span><span class="caption" style="max-width:50%;overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(it.hint || '')}</span></li>`
    }).join('') || '<li class="group" role="presentation">No results</li>'
    $('#pq').setAttribute('aria-activedescendant', P.items.length ? 'po-' + P.sel : '')
    const selEl = $('#po-' + P.sel)
    if (selEl) selEl.scrollIntoView({ block: 'nearest' })
  }
  function closePalette (restore = true) {
    if (!S.palette) return
    const prev = S.palette.prev
    S.palette = null
    $('#overlay').innerHTML = ''
    if (restore && prev && document.contains(prev)) prev.focus()
  }
  function pickPalette (i, toSplit) {
    const P = S.palette
    const it = P.items[i]
    if (!it) return
    const onPick = P.onPick
    closePalette(!it.run && !it.id)
    if (it.id && onPick) return onPick(it.id)
    if (it.id) return toSplit ? openSplit(it.id) : go(noteHref(it.id))
    if (it.create) return createNote(it.create)
    if (it.tag) return go(`#/v/${S.vaultId}/tag/${encodeURIComponent(it.tag)}`)
    if (it.run) it.run()
  }

  // ---------- Actions ----------
  function slug (s) { return s.trim().toLowerCase().replace(/[^\w/-]+/g, '-').replace(/^-+|-+$/g, '') || 'untitled' }
  function createNote (target, focusTitle) {
    if (readOnly()) return toast('This vault is read-only for you.')
    let id = target.includes('/') ? target : slug(target)
    while (notes()[id] && focusTitle) id = id.replace(/(-\d+)?$/, m => '-' + ((+m.slice(1) || 1) + 1))
    if (!notes()[id]) notes()[id] = `# ${target.split('/').pop()}\n\n`
    go(noteHref(id))
    if (focusTitle) setTimeout(() => { const t = $('[data-title="0"]'); if (t) { t.focus(); getSelection().selectAllChildren(t) } }, 0)
  }
  function newNote () { createNote('Untitled', true) }
  function daily () {
    const id = 'journal/' + TODAY
    if (!notes()[id]) notes()[id] = `---\ntags: [journal]\n---\n# ${TODAY}\n\n- \n`
    go(noteHref(id))
  }
  function toggleView () { S.view = S.view === 'rendered' ? 'markdown' : 'rendered'; store('view', S.view); render() }
  function toggleTheme () { setTheme(document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark') }
  function setTheme (t) {
    store('theme', t)
    document.documentElement.dataset.theme = t === 'system' ? (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light') : t
    if (S.lock === 'none' || S.unlocked) render()
    renderProto()
  }
  function openSplit (id) {
    // Two editors on one note would overwrite each other; the prototype forbids it.
    if (S.current.kind === 'note' && id === S.current.id) return toast('Already open on the left. Pick another note to open to the right.')
    S.split = id
    if (S.current.kind !== 'note') go(noteHref(id)); else render()
  }
  function snapshot () { vault().snapshot = 'Snapshot just now'; toast('Snapshot committed (prototype).'); render() }
  function lockNow () { if (S.lock === 'none') { S.lock = 'pin'; store('lock', 'pin') } S.unlocked = false; render(); renderProto() }
  function copy (text) {
    try { navigator.clipboard.writeText(text) } catch (e) {}
    toast('Copied: ' + text)
  }

  // ---------- Dialogs (native <dialog>) ----------
  function openDialog (title, body, actions) {
    const d = $('#dialog')
    const prev = document.activeElement
    d.innerHTML = `<form method="dialog" novalidate><div class="dialog-body"><h2 id="dialog-title">${esc(title)}</h2>${body}</div>
      <div class="dialog-actions">${actions.map((a, i) => `<button class="btn btn-lg ${a.cls || 'btn-secondary'}" data-i="${i}" ${a.primary ? 'type="submit"' : 'type="button"'}>${esc(a.label)}</button>`).join('')}</div></form>`
    const run = a => { if (!(a.run && a.run(d))) d.close() }
    d.onclick = e => { const b = e.target.closest('button[data-i]'); if (b && b.type === 'button') run(actions[+b.dataset.i]) }
    $('form', d).onsubmit = e => { e.preventDefault(); const a = actions.find(x => x.primary); if (a) run(a) }
    d.onclose = () => { if (prev && document.contains(prev)) prev.focus() }
    d.showModal()
  }
  function renameDialog (id) {
    openDialog('Rename note', `<div class="field"><label for="rn">File path</label><input class="input" id="rn" value="${esc(id)}" aria-describedby="rn-h"><span class="help" id="rn-h">Moves ${esc(id)}.md. Links in other notes are updated.</span></div>`, [
      { label: 'Cancel' },
      { label: 'Rename', cls: 'btn-primary', primary: true, run: d => {
        const nid = $('#rn', d).value.trim()
        if (!nid || nid === id) return
        if (notes()[nid]) { $('#rn-h', d).textContent = `${nid}.md already exists. Pick another path.`; $('#rn', d).setAttribute('aria-invalid', 'true'); return true }
        notes()[nid] = notes()[id]
        delete notes()[id]
        const T = tabsFor()
        T.list = T.list.map(x => x === id ? nid : x)
        toast(`Renamed to ${nid}.md (prototype: links not rewritten).`)
        go(noteHref(nid))
      } },
    ])
  }
  function deleteDialog (id) {
    openDialog(`Delete “${titleOf(id)}”?`, `<p>This deletes <code class="raw-code">${esc(id)}.md</code> from the vault folder. With Git snapshots on, the last snapshot still has it.</p>`, [
      { label: 'Cancel' },
      { label: 'Delete', cls: 'btn-danger-fill', primary: true, run: () => {
        delete notes()[id]
        const T = tabsFor()
        T.list = T.list.filter(x => x !== id)
        T.active = Math.max(0, Math.min(T.active, T.list.length - 1))
        toast('Deleted ' + id + '.md')
        go(noteHref(T.list[T.active] || defaultNote(vault())))
      } },
    ])
  }
  function inviteDialog () {
    openDialog('Invite people', `
      <div class="field"><label for="it">Add to team</label><select class="select" id="it"><option value="">No team</option>${D.teams.map(t => `<option>${esc(t.name)}</option>`).join('')}</select></div>
      <div class="field"><label for="iv">Give access to a vault</label><div style="display:flex;gap:8px"><select class="select" id="iv"><option value="">No vault</option>${D.vaults.map(v => `<option>${esc(v.name)}</option>`).join('')}</select><select class="select" style="width:auto" aria-label="Access level"><option>read</option><option selected>write</option><option>owner</option></select></div></div>
      <div class="field"><label for="ie">Link expires</label><select class="select" id="ie"><option>in 24 hours</option><option selected>in 7 days</option></select></div>
      <label style="display:flex;gap:8px;align-items:center"><input type="checkbox" checked> Single use</label>
      <div id="inviteOut"></div>`, [
      { label: 'Close' },
      { label: 'Create link', cls: 'btn-primary', primary: true, run: d => {
        const url = 'https://fluffmind.example.org/invite/' + Math.random().toString(36).slice(2, 8)
        $('#inviteOut', d).innerHTML = `<p class="help" style="margin-top:16px">Copy this link and send it yourself. No email is sent.</p><div class="secret" data-testid="secret"><span style="flex:1">${url}</span><button type="button" class="icon-btn" data-act="copy" data-copy="${url}" aria-label="Copy invitation link">${icon('copy')}</button></div>`
        return true
      } },
    ])
  }
  function tokenDialog () {
    openDialog('Create agent token', `<div class="field"><label for="tn">Name</label><input class="input" id="tn" placeholder="claude-code (laptop)"></div>
      <div class="field"><span class="label" id="ts-l">Scope</span>${radios('scope', [['read', 'Read'], ['write', 'Read and write']], 'read')}</div><div id="tokOut"></div>`, [
      { label: 'Close' },
      { label: 'Create', cls: 'btn-primary', primary: true, run: d => {
        const name = $('#tn', d).value.trim() || 'token'
        const secret = 'fm_agent_' + Math.random().toString(36).slice(2, 14)
        D.tokens.push({ name, scope: $('input[name="scope"]:checked', d).value, created: TODAY, lastUsed: 'never' })
        $('#tokOut', d).innerHTML = `<p class="help">Shown once. Store it in your agent’s config now.</p><div class="secret" data-testid="secret"><span style="flex:1">${secret}</span><button type="button" class="icon-btn" data-act="copy" data-copy="${secret}" aria-label="Copy token">${icon('copy')}</button></div>`
        render()
        return true
      } },
    ])
  }
  function secretDialog (k) {
    openDialog(k === 'pin' ? 'Set a PIN' : 'Set a password', k === 'pin'
      ? '<div class="field"><label for="s1">New PIN (6+ digits)</label><input class="input" id="s1" inputmode="numeric" autocomplete="new-password" type="password"></div><div class="field"><label for="s2">Repeat PIN</label><input class="input" id="s2" inputmode="numeric" autocomplete="new-password" type="password"></div>'
      : '<div class="field"><label for="s1">New password</label><input class="input" id="s1" type="password" autocomplete="new-password"></div><div class="field"><label for="s2">Repeat password</label><input class="input" id="s2" type="password" autocomplete="new-password"></div>', [
      { label: 'Cancel' },
      { label: 'Save', cls: 'btn-primary', primary: true, run: () => toast('Saved (prototype: PIN stays 123456, password stays fluffmind).') },
    ])
  }

  // ---------- Prototype controls (not part of the design) ----------
  function renderProto () {
    const open = load('proto-open', '1') === '1'
    const seg = (key, opts, cur) => `<div class="segmented" role="group" aria-label="${key}">${opts.map(([v, l]) => `<button data-proto="${key}" data-v="${v}" aria-pressed="${v === cur}">${l}</button>`).join('')}</div>`
    $('#proto').innerHTML = `<button class="proto-toggle" data-proto="toggle" aria-expanded="${open}">Prototype controls</button>
      ${open ? `<div class="proto-panel">
        <div class="micro">Not part of the design. Data is fake and resets on reload.</div>
        <div><div class="micro">Instance</div>${seg('mode', [['solo', 'Solo laptop'], ['team', 'VPS team']], S.mode)}</div>
        <div><div class="micro">Lock / sign-in</div>${seg('lock', [['none', 'None'], ['pin', 'PIN'], ['password', 'Password'], ['users', 'Team login']], S.lock)}</div>
        <div><div class="micro">Theme</div>${seg('theme', [['light', 'Light'], ['dark', 'Dark']], document.documentElement.dataset.theme)}</div>
        <div class="micro">Screens</div>
        <div class="proto-links">
          <a href="#/v/handbook/n/guides/onboarding">Note</a>
          <a href="#/v/handbook/graph">Graph</a>
          <a href="#" data-proto="palette">Palette ${MOD}K</a>
          <a href="#" data-proto="switcher">Quick switcher ${MOD}O</a>
          <a href="#" data-proto="vaults">Vault switcher</a>
          <a href="#/v/handbook/n/sprint-board">Board</a>
          <a href="#/v/neomind/n/memory/index">Agent memory</a>
          <a href="#/v/archive/n/index">Read-only vault</a>
          <a href="#/settings/team">Team settings</a>
          <a href="#/settings/agents">Agent tokens</a>
          <a href="#/onboarding">Onboarding</a>
          <a href="#" data-proto="lockscreen">Lock screen</a>
        </div>
        <div class="caption">Editor: click a line to see its Markdown, type <kbd>/</kbd> for blocks. Resize to 375px for mobile.</div>
      </div>` : ''}`
  }
  document.addEventListener('click', e => {
    const p = e.target.closest('[data-proto]')
    if (!p) return
    e.preventDefault()
    const k = p.dataset.proto
    if (k === 'toggle') store('proto-open', load('proto-open', '1') === '1' ? '0' : '1')
    else if (k === 'mode') { S.mode = p.dataset.v; store('mode', S.mode); render() }
    else if (k === 'lock') { S.lock = p.dataset.v; store('lock', S.lock); S.unlocked = S.lock === 'none'; S.failures = 0; S.lockErr = ''; render() }
    else if (k === 'theme') setTheme(p.dataset.v)
    else if (k === 'palette') openPalette('all')
    else if (k === 'switcher') openPalette('notes')
    else if (k === 'vaults') { const b = $('.vault-btn'); if (b) vaultMenu(b) }
    else if (k === 'lockscreen') lockNow()
    renderProto()
  }, true)

  // ---------- Event wiring ----------
  document.addEventListener('click', e => {
    if (e.target.closest('[data-proto]')) return
    const a = e.target.closest('[data-note]')
    if (a && !e.target.closest('.bt.raw')) {
      e.preventDefault()
      const id = a.dataset.note
      if (e.altKey || e.target.closest('[data-pane="1"]')) return openSplit(id)
      if (e.metaKey || e.ctrlKey) S.newTab = true
      if (location.hash === noteHref(id)) render(); else go(noteHref(id))
      return
    }
    const g = e.target.closest('[data-gnote]')
    if (g) return go(noteHref(g.dataset.gnote))
    const po = e.target.closest('[data-po]')
    if (po) return pickPalette(+po.dataset.po, e.metaKey || e.ctrlKey)
    const sl = e.target.closest('[data-sl]')
    if (sl && S.slash) { e.preventDefault(); return pickSlash(sl.dataset.sl === 'del' ? 'del' : +sl.dataset.sl) }
    const t = e.target.closest('[data-act]')
    if (!t) return
    const act = t.dataset.act
    const handlers = {
      'palette': () => openPalette('all'),
      'palette-close': () => closePalette(),
      'new-note': newNote,
      'daily': daily,
      'theme': toggleTheme,
      'lock-now': lockNow,
      'vault-menu': () => vaultMenu(t),
      'note-menu': () => noteMenu(t, t.dataset.id),
      'user-menu': () => openMenu(t, [{ label: 'Reset password link…', run: () => copy('https://fluffmind.example.org/reset/9Kp') }, { label: 'Sign out everywhere', run: () => toast('Sessions revoked (prototype).') }, { sep: true }, { label: 'Disable user', danger: true, run: () => toast('User disabled (prototype).') }], 'User actions'),
      'toggle-dir': () => { const p = t.dataset.path; S.expanded.has(p) ? S.expanded.delete(p) : S.expanded.add(p); $('#sidebar').innerHTML = sidebarHtml(); const again = $(`[data-act="toggle-dir"][data-path="${CSS.escape(p)}"]`); if (again) again.focus() },
      'close-tab': () => {
        const T = tabsFor(); const i = +t.dataset.i
        T.list.splice(i, 1)
        if (T.active >= i) T.active = Math.max(0, T.active - 1)
        const next = noteHref(T.list[T.active] || defaultNote(vault()))
        if (location.hash === next) render(); else go(next)
      },
      'sidebar': () => { S.sidebarHidden = !S.sidebarHidden; render() },
      'drawer': () => { S.drawer = true; renderShell(); const f = $('#sidebar button, #sidebar a'); if (f) f.focus() },
      'drawer-close': () => { S.drawer = false; renderShell(); const b = $('[data-act="drawer"]'); if (b) b.focus() },
      'view': () => { S.view = t.dataset.v; store('view', S.view); render() },
      'split': () => {
        if (S.split) { S.split = null; return render() }
        openSplit(tabsFor().list.find(x => x !== S.current.id) || Object.keys(notes()).find(x => x !== S.current.id))
      },
      'close-split': () => { S.split = null; render() },
      'rail': () => { S.rail = !S.rail; render() },
      'rail-tab': () => { S.railTab = t.dataset.k; $('#rail').innerHTML = railHtml(); $('#rt-' + S.railTab).focus() },
      'outline': () => { e.preventDefault(); focusBlock(0, +t.dataset.i) },
      'props': () => { S.propsOpen = !S.propsOpen; render() },
      'add-prop': () => toast('Prototype: adds a key to the YAML frontmatter.'),
      'add-block': () => { const p = +t.dataset.pane; S.blocks[p].list.push({ type: 'p', text: '' }); saveBlocks(p); rerenderBlocks(p, S.blocks[p].list.length - 1) },
      'block-menu': () => { const bt = t.parentElement.querySelector('.bt'); if (bt) { bt.focus(); openSlash(bt, '', 'block') } },
      'task': () => { const p = paneOf(t); const b = S.blocks[p].list[+t.dataset.i]; b.checked = t.checked; t.closest('.block').classList.toggle('done', b.checked); saveBlocks(p) },
      'create-note': () => { e.preventDefault(); createNote(t.dataset.target) },
      'zoom': () => { const z = +t.dataset.z; S.graph.zoom = z ? Math.max(0.4, Math.min(3, S.graph.zoom * z)) : 1; drawGraph() },
      'team-tab': () => { S.teamTab = t.dataset.k; render(); $('#tt-' + S.teamTab).focus() },
      'invite': inviteDialog,
      'new-token': tokenDialog,
      'agent-access': () => { S.agentAccess[t.dataset.id] = t.checked; render() },
      'revoke-token': () => openDialog('Revoke token?', `<p>Agents using “${esc(D.tokens[+t.dataset.i].name)}” lose access at once.</p>`, [{ label: 'Cancel' }, { label: 'Revoke', cls: 'btn-danger-fill', primary: true, run: () => { D.tokens.splice(+t.dataset.i, 1); render() } }]),
      'remove-vault': () => openDialog(`Remove “${vault().name}”?`, '<p>FluffMind stops serving this vault. The folder and every file in it stay on disk; you can add it again later.</p>', [{ label: 'Cancel' }, { label: 'Remove vault', cls: 'btn-danger-fill', primary: true, run: () => toast('Removed from fluffmind.toml (prototype).') }]),
      'set-secret': () => secretDialog(t.dataset.k),
      'snapshot': snapshot,
      'copy': () => copy(t.dataset.copy),
      'show-pw': () => { const pw = $('#pw'); const show = pw.type === 'password'; pw.type = show ? 'text' : 'password'; t.setAttribute('aria-pressed', String(show)); t.textContent = show ? 'Hide' : 'Show' },
      'back': () => history.back(),
      'proto-only': () => toast('Not wired in the prototype.'),
    }
    if (handlers[act]) { if (t.tagName === 'A') e.preventDefault(); handlers[act]() }
  })

  document.addEventListener('mousedown', e => {
    // Links inside a block open instead of putting the block in edit mode.
    if (e.target.closest('.bt:not(.raw) [data-note], .bt:not(.raw) .tag, .bt:not(.raw) .unresolved')) e.preventDefault()
    // Keep focus (and the caret) in the block while picking from the slash menu.
    if (e.target.closest('#slashMenu')) e.preventDefault()
    if (S.menu && !S.menu.el.contains(e.target) && !S.menu.anchor.contains(e.target)) closeMenus(false)
    if (S.slash && !e.target.closest('#slashMenu') && e.target !== S.slash.el) closeSlash()
  })

  document.addEventListener('change', e => {
    const t = e.target
    if (t.name === 'theme') { setTheme(t.value); const r = $(`input[name="theme"][value="${t.value}"]`); if (r) r.focus() }
    if (t.name === 'defaultView') { S.view = t.value; store('view', S.view) }
    if (t.name === 'lockmode') { S.lock = t.value; store('lock', S.lock); render(); renderProto() }
    if (t.dataset.act === 'grant-vault') { S.grantVault = t.value; render(); $('#gv').focus() }
    if (t.dataset.g) { S.graph[t.dataset.g] = t.type === 'checkbox' ? t.checked : t.value; drawGraph() }
  })

  let srcTimer, srcPending
  // Write a pending Markdown-textarea edit before any re-render reads the note.
  function flushSource () {
    clearTimeout(srcTimer)
    if (srcPending) { srcPending(); srcPending = null }
  }
  document.addEventListener('input', e => {
    const t = e.target
    if (t.id === 'pq') { S.palette.q = t.value; S.palette.sel = 0; return renderPaletteList() }
    if (t.dataset.g === 'q') { S.graph.q = t.value; return drawGraph() }
    if (t.dataset.src != null) {
      clearTimeout(srcTimer)
      const id = t.dataset.id
      const value = t.value
      srcPending = () => writeNote(id, value)
      srcTimer = setTimeout(flushSource, 300)
      return markSaving()
    }
    if (t.dataset.pin != null) {
      t.value = t.value.replace(/\D/g, '').slice(-1)
      const ins = $$('[data-pin]')
      if (t.value && ins[+t.dataset.pin + 1]) ins[+t.dataset.pin + 1].focus()
      if (ins.every(i => i.value)) submitLock()
      return
    }
    if (t.dataset.title != null) {
      const pane = +t.dataset.title
      const id = pane === 0 ? S.current.id : S.split
      const { fmRaw, body } = parse(notes()[id])
      writeNote(id, fmRaw + `# ${t.textContent.trim()}\n\n` + splitTitle(body).rest)
      return
    }
    if (t.classList && t.classList.contains('bt')) {
      const pane = paneOf(t)
      const b = S.blocks[pane].list[+t.dataset.i]
      b.text = applyPrefix(b, t.textContent)
      if (b.text.startsWith('/')) openSlash(t, b.text.slice(1).split(' ')[0])
      else if (S.slash && S.slash.mode === 'slash') closeSlash()
      saveBlocks(pane)
    }
  })

  document.addEventListener('paste', e => {
    const t = e.target
    if (t.dataset && t.dataset.pin != null) {
      const digits = (e.clipboardData.getData('text') || '').replace(/\D/g, '').slice(0, 6)
      if (digits.length < 2) return
      e.preventDefault()
      $$('[data-pin]').forEach((inp, i) => { inp.value = digits[i] || '' })
      if (digits.length === 6) submitLock()
    }
    // Paste plain text only into blocks.
    if (t.classList && t.classList.contains('bt')) {
      e.preventDefault()
      document.execCommand('insertText', false, e.clipboardData.getData('text/plain'))
    }
  })

  document.addEventListener('focusin', e => {
    const t = e.target
    if (t.classList && t.classList.contains('bt') && t.isContentEditable && !t.classList.contains('raw')) {
      const b = S.blocks[paneOf(t)].list[+t.dataset.i]
      t.textContent = prefixOf(b) + b.text
      t.classList.add('raw')
      const sel = getSelection()
      sel.selectAllChildren(t)
      sel.collapseToEnd()
    }
  })
  document.addEventListener('focusout', e => {
    const t = e.target
    if (!(t.classList && t.classList.contains('bt') && t.classList.contains('raw'))) return
    if (S.rerendering || !t.isConnected || (S.slash && S.slash.el === t)) return
    const pane = paneOf(t)
    const i = +t.dataset.i
    const B = S.blocks[pane]
    if (!B || B.id !== (pane === 0 ? S.current.id : S.split)) return
    const b = B.list[i]
    b.text = applyPrefix(b, t.textContent)
    saveBlocks(pane)
    // Update this block in place: replacing the wrapper would swallow a click on its
    // checkbox or handle that caused this focusout. A type change re-renders the list.
    const wrap = t.closest('.block')
    if (!wrap.classList.contains(BLOCK_CLASS[b.type])) {
      return setTimeout(() => {
        const a = document.activeElement
        const keep = a && a.classList.contains('bt') && a.closest(`[data-blocks="${pane}"]`) ? +a.dataset.i : null
        rerenderBlocks(pane, keep)
      }, 0)
    }
    t.classList.remove('raw')
    t.innerHTML = inline(b.text)
  })

  document.addEventListener('submit', e => {
    if (e.target.id === 'lockForm') { e.preventDefault(); submitLock() }
    if (e.target.id === 'onbForm') {
      e.preventDefault()
      const name = $('#on').value.trim()
      if (!name) {
        $('#on').setAttribute('aria-invalid', 'true')
        $('#on-err').textContent = 'Give the vault a name.'
        return $('#on').focus()
      }
      const id = slug(name).replace(/\//g, '-')
      if (!vault(id)) D.vaults.push({ id, name, role: 'owner', snapshot: 'Snapshot pending', notes: { index: `# ${name}\n\nYour first note. Type / for blocks, or switch to Markdown in the top bar.\n` } })
      toast(`Vault “${name}” added.`)
      go(noteHref('index', id))
    }
  })

  document.addEventListener('keydown', e => {
    const mod = e.metaKey || e.ctrlKey
    const t = e.target
    // Palette navigation
    if (S.palette && t.id === 'pq') {
      const P = S.palette
      if (e.key === 'ArrowDown') { e.preventDefault(); P.sel = Math.min(P.sel + 1, P.items.length - 1); return renderPaletteList() }
      if (e.key === 'ArrowUp') { e.preventDefault(); P.sel = Math.max(P.sel - 1, 0); return renderPaletteList() }
      if (e.key === 'Enter') { e.preventDefault(); return pickPalette(P.sel, mod) }
      if (e.key === 'Escape') { e.preventDefault(); return closePalette() }
      if (e.key === 'Tab') { e.preventDefault(); return }
    }
    // Slash menu navigation (focus stays in the block)
    if (S.slash && t === S.slash.el) {
      const n = S.slash.items.length
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault()
        S.slash.sel = (S.slash.sel + (e.key === 'ArrowDown' ? 1 : n - 1)) % n
        $$('#slashMenu [data-sl]').forEach(o => o.setAttribute('aria-selected', String(o.dataset.sl === String(S.slash.sel))))
        t.setAttribute('aria-activedescendant', 'sl-' + S.slash.sel)
        return
      }
      if (e.key === 'Enter') { e.preventDefault(); return pickSlash() }
      if (e.key === 'Escape') { e.preventDefault(); return closeSlash() }
      if (e.key === 'Tab') closeSlash()
    }
    // Block editing keys
    if (t.classList && t.classList.contains('bt') && t.isContentEditable) {
      const pane = paneOf(t)
      const B = S.blocks[pane]
      const i = +t.dataset.i
      const b = B.list[i]
      if (mod && e.key === '/') { e.preventDefault(); return openSlash(t, '', 'block') }
      if (e.key === 'Enter' && !e.shiftKey) {
        e.preventDefault()
        b.text = applyPrefix(b, t.textContent)
        if (LISTY(b.type) && !b.text) { b.type = 'p'; saveBlocks(pane); return rerenderBlocks(pane, i) }
        const nb = { type: LISTY(b.type) ? b.type : 'p', text: '', checked: false }
        B.list.splice(i + 1, 0, nb)
        saveBlocks(pane)
        return rerenderBlocks(pane, i + 1)
      }
      if (e.key === 'Backspace' && t.textContent === '') {
        e.preventDefault()
        if (b.type !== 'p') { b.type = 'p'; saveBlocks(pane); return rerenderBlocks(pane, i) }
        if (B.list.length > 1) { B.list.splice(i, 1); saveBlocks(pane); return rerenderBlocks(pane, Math.max(0, i - 1)) }
        return
      }
      const sel = getSelection()
      if (e.key === 'ArrowUp' && sel.anchorOffset === 0 && i > 0) { e.preventDefault(); return focusBlock(pane, i - 1) }
      if (e.key === 'ArrowDown' && sel.anchorOffset === t.textContent.length && i < B.list.length - 1) { e.preventDefault(); return focusBlock(pane, i + 1, false) }
    }
    if (t.dataset && t.dataset.title != null && e.key === 'Enter') { e.preventDefault(); return focusBlock(+t.dataset.title, 0, false) }
    if (t.dataset && t.dataset.pin != null && e.key === 'Backspace' && !t.value) { const prev = $$('[data-pin]')[+t.dataset.pin - 1]; if (prev) { prev.focus(); prev.value = '' } return }
    // Global shortcuts
    if (S.lock !== 'none' && !S.unlocked) return
    if (mod && e.key.toLowerCase() === 'k') { e.preventDefault(); return S.palette ? closePalette() : openPalette('all') }
    if (mod && e.key.toLowerCase() === 'o') { e.preventDefault(); return openPalette('notes') }
    if (mod && e.key === '\\') { e.preventDefault(); S.sidebarHidden = !S.sidebarHidden; return render() }
    if (mod && e.shiftKey && e.key.toLowerCase() === 'm') { e.preventDefault(); return toggleView() }
    if (e.key === 'Escape') {
      if (S.palette) return closePalette()
      if (S.drawer) { S.drawer = false; renderShell(); const b = $('[data-act="drawer"]'); if (b) b.focus() }
    }
  })

  document.addEventListener('mouseover', e => {
    const g = e.target.closest('#graphSvg [data-gnote]')
    $$('#graphSvg line.hl').forEach(l => l.classList.remove('hl'))
    if (g) $$('#graphSvg line').filter(l => l.dataset.a === g.dataset.gnote || l.dataset.b === g.dataset.gnote).forEach(l => l.classList.add('hl'))
  })

  window.addEventListener('hashchange', () => { if (S.palette) closePalette(false); render() })
  matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => { if (load('theme', 'system') === 'system') setTheme('system') })

  // Boot
  const ann = document.createElement('div')
  ann.id = 'announcer'
  ann.className = 'sr-only'
  ann.setAttribute('aria-live', 'polite')
  document.body.appendChild(ann)
  S.unlocked = S.lock === 'none'
  renderProto()
  render()
})()
