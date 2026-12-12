// PROTOTYPE — throwaway. Option B: a native <textarea> over a highlighted mirror.
// The textarea keeps every native behaviour (IME, undo, selection, mobile keyboard);
// its text is transparent and the mirror below draws colours, line numbers and the
// current line. The highlighter is line-based with two states: frontmatter and fences.

;(function () {
  const esc = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
  const span = (cls, s) => (s ? `<span class="tk-${cls}">${esc(s)}</span>` : '')

  // Inline Markdown: wikilinks, embeds, code, links, strong, emphasis, tags, URLs.
  const INLINE = /(!\[\[[^\]\n]+\]\])|(\[\[[^\]\n]+\]\])|(`[^`\n]+`)|(!?\[[^\]\n]*\]\([^)\n]*\))|(\*\*[^*\n]+\*\*|__[^_\n]+__)|(\*[^*\s][^*\n]*\*|_[^_\s][^_\n]*_)|((?<=^|\s)#[\p{L}\d_/-]+)|(https?:\/\/[^\s)]+)/gu
  function inline(text) {
    let out = ''
    let last = 0
    for (const m of text.matchAll(INLINE)) {
      out += esc(text.slice(last, m.index))
      const [s] = m
      if (m[1]) out += span('mark', '![[') + span('embed', s.slice(3, -2)) + span('mark', ']]')
      else if (m[2]) out += span('mark', '[[') + span('wikilink', s.slice(2, -2)) + span('mark', ']]')
      else if (m[3]) out += span('code', s)
      else if (m[4]) {
        const cut = s.indexOf('](')
        out += span('mark', s.slice(0, s.startsWith('!') ? 2 : 1)) + span('linktext', s.slice(s.startsWith('!') ? 2 : 1, cut))
          + span('mark', '](') + span('url', s.slice(cut + 2, -1)) + span('mark', ')')
      }
      else if (m[5]) out += span('mark', s.slice(0, 2)) + `<span class="tk-strong">${inline(s.slice(2, -2))}</span>` + span('mark', s.slice(-2))
      else if (m[6]) out += span('mark', s[0]) + `<span class="tk-em">${inline(s.slice(1, -1))}</span>` + span('mark', s.slice(-1))
      else if (m[7]) out += span('tag', s)
      else if (m[8]) out += span('url', s)
      last = m.index + s.length
    }
    return out + esc(text.slice(last))
  }

  function yamlValue(v) {
    if (/^\s*#/.test(v)) return span('comment', v)
    if (/\[\[/.test(v)) return inline(v)
    if (/^\s*(true|false|null|~|-?\d[\d.:-]*)\s*$/.test(v)) return span('number', v)
    if (/^\s*["']/.test(v)) return span('string', v)
    if (/^\s*\[/.test(v)) return v.replace(/[^,[\]]+|[,[\]]/g, p => /[,[\]]/.test(p) ? span('mark', p) : span('string', p))
    return span('string', v)
  }
  function yamlLine(line) {
    const m = /^(\s*)(- )?([\w.-]+)(:)(.*)$/.exec(line)
    if (m) return esc(m[1]) + span('mark', m[2] || '') + span('key', m[3]) + span('mark', m[4]) + yamlValue(m[5])
    const item = /^(\s*- )(.*)$/.exec(line)
    if (item) return span('mark', item[1]) + yamlValue(item[2])
    return /^\s*#/.test(line) ? span('comment', line) : esc(line)
  }

  // Code inside a fence: a tiny language-agnostic tokenizer (comments, strings, numbers, keywords).
  const KEYWORDS = /^(const|let|var|function|return|export|import|from|if|else|for|while|type|interface|fn|pub|use|impl|struct|enum|match|def|class|async|await|new)$/
  function codeLine(line, lang) {
    const hash = /^(bash|sh|shell|zsh|python|py|yaml|yml|toml)$/.test(lang)
    const re = hash ? /(#.*$)|("(?:\\.|[^"])*"|'(?:\\.|[^'])*')|(\b\d+(?:\.\d+)?\b)|([A-Za-z_]\w*)/g
      : /(\/\/.*$)|("(?:\\.|[^"])*"|'(?:\\.|[^'])*'|`(?:\\.|[^`])*`)|(\b\d+(?:\.\d+)?\b)|([A-Za-z_]\w*)/g
    let out = ''
    let last = 0
    for (const m of line.matchAll(re)) {
      out += esc(line.slice(last, m.index))
      if (m[1]) out += span('comment', m[1])
      else if (m[2]) out += span('string', m[2])
      else if (m[3]) out += span('number', m[3])
      else out += KEYWORDS.test(m[4]) ? span('keyword', m[4]) : esc(m[4])
      last = m.index + m[0].length
    }
    return out + esc(line.slice(last))
  }

  function mdLine(line) {
    let m
    if ((m = /^(#{1,6})(\s.*)?$/.exec(line))) return `<span class="tk-heading tk-h${m[1].length}">${span('mark', m[1])}${inline(m[2] || '')}</span>`
    if (/^\s*([-*_])(\s*\1){2,}\s*$/.test(line)) return span('mark', line)
    if ((m = /^(\s*(?:>\s?)+)(\[![\w-]+\][+-]?)?(.*)$/.exec(line)))
      return span('quote-mark', m[1]) + span('callout', m[2] || '') + `<span class="tk-quote">${inline(m[3])}</span>`
    if ((m = /^(\s*)([-*+]|\d+[.)])(\s+)(\[[ xX]\]\s)?(.*)$/.exec(line)))
      return esc(m[1]) + span('list', m[2]) + m[3] + span('task', m[4] || '') + inline(m[5])
    return inline(line)
  }

  /** Returns one HTML string per source line. */
  function highlight(text) {
    const lines = text.split('\n')
    let fm = lines[0] === '---'
    let fence = null
    return lines.map((line, i) => {
      if (i === 0 && fm) return span('fm-mark', line)
      if (fm) {
        if (line === '---' || line === '...') { fm = false; return span('fm-mark', line) }
        return `<span class="tk-fm">${yamlLine(line)}</span>`
      }
      if (fence) {
        if (line.trim().startsWith(fence.marker)) { fence = null; return span('fence', line) }
        return codeLine(line, fence.lang)
      }
      const open = /^(\s*)(`{3,}|~{3,})\s*([\w+-]*)(.*)$/.exec(line)
      if (open) {
        fence = { marker: open[2], lang: open[3].toLowerCase() }
        return esc(open[1]) + span('fence', open[2]) + span('lang', open[3]) + esc(open[4])
      }
      return mdLine(line)
    })
  }

  /** Mounts option B in `host`; returns { setWrap, setNumbers }. */
  function mountOverlay(host, text) {
    host.innerHTML = '<div class="ov-layer"><div class="ov-rows" aria-hidden="true"></div>'
      + '<textarea class="ov-input" spellcheck="false" autocapitalize="off" autocomplete="off" aria-label="Markdown source"></textarea></div>'
    const rows = host.querySelector('.ov-rows')
    const input = host.querySelector('.ov-input')
    input.value = text
    let active = -1

    function render() {
      rows.innerHTML = highlight(input.value).map((html, i) =>
        `<div class="ov-row" data-fence=""><span class="ov-ln">${i + 1}</span><span class="ov-tx">${html || '​'}</span></div>`).join('')
      // Fence background: rows between an opening and closing fence.
      let inFence = false
      for (const row of rows.children) {
        const isFence = !!row.querySelector('.tk-fence')
        if (isFence || inFence) row.classList.add('ov-code')
        if (isFence) inFence = !inFence
      }
      active = -1
      caret()
    }
    function caret() {
      const n = input.value.slice(0, input.selectionStart).split('\n').length - 1
      if (n === active) return
      rows.children[active]?.classList.remove('ov-active')
      rows.children[n]?.classList.add('ov-active')
      active = n
      document.dispatchEvent(new CustomEvent('proto-state', { detail: { option: 'B', line: n + 1, lines: rows.children.length } }))
    }
    input.addEventListener('input', render)
    document.addEventListener('selectionchange', () => { if (document.activeElement === input) caret() })
    render()
    return {
      setWrap: on => { host.classList.toggle('ov-nowrap', !on); input.wrap = on ? 'soft' : 'off' },
      setNumbers: on => host.classList.toggle('ov-nonumbers', !on),
    }
  }

  window.mountOverlay = mountOverlay
  window.highlightOverlay = highlight
})()
