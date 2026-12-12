// PROTOTYPE — throwaway. Prototype controls: option, theme, device, wrap, line numbers.
// State lives in the URL (?option=a&dark=1&mobile=0&wrap=1&numbers=1) and resets the text.
;(function () {
  const params = new URLSearchParams(location.search)
  const s = {
    option: params.get('option') || 'compare',
    dark: params.get('dark') === '1' || (!params.has('dark') && matchMedia('(prefers-color-scheme: dark)').matches),
    mobile: params.get('mobile') === '1',
    wrap: params.get('wrap') !== '0',
    numbers: params.get('numbers') !== '0',
  }
  const panes = document.getElementById('panes')
  const frame = document.getElementById('frame')
  const out = document.getElementById('state')
  let editors = []
  let caret = '–'

  function show() {
    out.textContent = `option=${s.option} theme=${s.dark ? 'dark' : 'light'} device=${s.mobile ? 'mobile' : 'desktop'} wrap=${s.wrap ? 'on' : 'off'} numbers=${s.numbers ? 'on' : 'off'} · ${caret}`
    for (const b of document.querySelectorAll('[data-option]')) b.setAttribute('aria-pressed', String(b.dataset.option === s.option))
    for (const b of document.querySelectorAll('[data-toggle]')) b.setAttribute('aria-pressed', String(s[b.dataset.toggle]))
    const q = new URLSearchParams({ option: s.option, dark: +s.dark, mobile: +s.mobile, wrap: +s.wrap, numbers: +s.numbers })
    history.replaceState(null, '', `?${q}`)
  }

  function pane(label) {
    const p = document.createElement('section')
    p.className = 'pane'
    p.innerHTML = `<div class="pane-label">${label}</div><div class="editor"></div>`
    panes.append(p)
    return p.querySelector('.editor')
  }

  async function mountA(host) {
    host.classList.add('cm-host')
    try {
      const mount = await window.cmReady
      return mount(host, window.SAMPLE)
    }
    catch (e) {
      host.innerHTML = `<p class="cm-failed">CodeMirror did not load (it comes from esm.sh: needs network).<br><code>${String(e)}</code></p>`
      return null
    }
  }

  async function render() {
    panes.textContent = ''
    editors = []
    const want = s.option === 'compare' ? ['a', 'b'] : [s.option]
    for (const o of want) {
      if (o === 'a') editors.push(await mountA(pane('A · CodeMirror 6 — Markdown + YAML + fenced languages')))
      if (o === 'b') editors.push(window.mountOverlay(pane('B · native textarea over a highlighted mirror'), window.SAMPLE))
      if (o === 'today') {
        const host = pane('Today — plain textarea (apps/web NoteEditor.vue)')
        host.innerHTML = '<textarea class="today" spellcheck="false" aria-label="Markdown source"></textarea>'
        host.firstChild.value = window.SAMPLE
      }
    }
    apply()
  }

  function apply() {
    document.documentElement.dataset.theme = s.dark ? 'dark' : 'light'
    frame.dataset.device = s.mobile ? 'mobile' : 'desktop'
    for (const e of editors) { e?.setWrap(s.wrap); e?.setNumbers(s.numbers) }
    show()
  }

  document.addEventListener('proto-state', e => { caret = `${e.detail.option}: line ${e.detail.line}/${e.detail.lines}`; show() })
  document.addEventListener('click', e => {
    const b = e.target.closest('.controls button')
    if (!b) return
    if (b.dataset.option) { s.option = b.dataset.option; render() }
    else { s[b.dataset.toggle] = !s[b.dataset.toggle]; apply() }
  })
  render()
})()
