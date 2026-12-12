// PROTOTYPE — throwaway. Option A: CodeMirror 6 (Markdown + YAML frontmatter + fenced
// languages), loaded from esm.sh so the prototype needs no build. Needs network.
// shortcut: packages are unpinned so esm.sh resolves a single @codemirror/state for every
// import (pinned URLs can load two copies and CM refuses to start); the app would pin them in
// package.json instead.
const esm = p => import(`https://esm.sh/${p}`)

window.cmReady = (async () => {
  const [view, state, commands, language, md, data, yaml, highlight] = await Promise.all([
    esm('@codemirror/view'), esm('@codemirror/state'), esm('@codemirror/commands'),
    esm('@codemirror/language'), esm('@codemirror/lang-markdown'), esm('@codemirror/language-data'),
    esm('@codemirror/lang-yaml'), esm('@lezer/highlight'),
  ])
  const { EditorView, keymap, lineNumbers, highlightActiveLine, highlightActiveLineGutter, drawSelection, ViewPlugin, Decoration, MatchDecorator } = view
  const { EditorState, Compartment } = state
  const { history, defaultKeymap, historyKeymap, indentWithTab } = commands
  const { syntaxHighlighting, HighlightStyle, syntaxTree } = language
  const t = highlight.tags

  // Colours come from the --syn-* variables (index.html), themselves mapped to DESIGN.md tokens.
  const style = HighlightStyle.define([
    { tag: t.heading, fontWeight: '700', color: 'var(--syn-heading)' },
    { tag: t.emphasis, fontStyle: 'italic' },
    { tag: t.strong, fontWeight: '700' },
    { tag: t.strikethrough, textDecoration: 'line-through' },
    { tag: t.link, color: 'var(--syn-link)' },
    { tag: t.url, color: 'var(--syn-url)' },
    { tag: [t.processingInstruction, t.contentSeparator, t.meta], color: 'var(--syn-mark)' },
    { tag: t.monospace, color: 'var(--syn-code)' },
    { tag: t.quote, color: 'var(--syn-quote)' },
    { tag: t.labelName, color: 'var(--syn-lang)' },
    { tag: [t.propertyName, t.definition(t.propertyName)], color: 'var(--syn-key)' },
    { tag: [t.string, t.special(t.string), t.attributeValue, t.content], color: 'var(--syn-string)' },
    { tag: [t.number, t.bool, t.null, t.atom], color: 'var(--syn-number)' },
    { tag: [t.keyword, t.controlKeyword, t.definitionKeyword, t.moduleKeyword, t.operatorKeyword], color: 'var(--syn-keyword)' },
    { tag: [t.comment, t.lineComment, t.blockComment], color: 'var(--syn-comment)', fontStyle: 'italic' },
    { tag: [t.function(t.variableName), t.function(t.propertyName)], color: 'var(--syn-fn)' },
    { tag: t.typeName, color: 'var(--syn-type)' },
  ])

  // Obsidian syntax the Markdown grammar does not know: wikilinks, embeds, callouts, tags.
  function marks(regexp, cls) {
    const m = new MatchDecorator({ regexp, decoration: Decoration.mark({ class: cls }) })
    return ViewPlugin.fromClass(class {
      constructor(v) { this.decorations = m.createDeco(v) }
      update(u) { this.decorations = m.updateDeco(u, this.decorations) }
    }, { decorations: v => v.decorations })
  }

  // A light background on every line of a fenced code block, as a code block reads in DESIGN.md.
  const fences = ViewPlugin.fromClass(class {
    constructor(v) { this.decorations = this.build(v) }
    update(u) {
      if (u.docChanged || u.viewportChanged || syntaxTree(u.startState) !== syntaxTree(u.state)) this.decorations = this.build(u.view)
    }
    build(v) {
      const seen = new Set()
      const out = []
      for (const { from, to } of v.visibleRanges) {
        syntaxTree(v.state).iterate({ from, to, enter: n => {
          if (n.name !== 'FencedCode') return
          for (let pos = n.from; pos <= n.to;) {
            const line = v.state.doc.lineAt(pos)
            if (!seen.has(line.from)) { seen.add(line.from); out.push(Decoration.line({ class: 'cm-fence' }).range(line.from)) }
            pos = line.to + 1
          }
          return false
        } })
      }
      return Decoration.set(out, true)
    }
  }, { decorations: v => v.decorations })

  const theme = EditorView.theme({
    '&': { height: '100%', fontSize: '14px', color: 'var(--fm-ink)', backgroundColor: 'var(--fm-canvas)' },
    '&.cm-focused': { outline: 'none' },
    '.cm-scroller': { fontFamily: 'var(--fm-font-mono)', lineHeight: '1.6' },
    '.cm-content': { caretColor: 'var(--fm-ink)', padding: 'var(--fm-space-md) 0 var(--fm-space-page)' },
    '.cm-line': { padding: '0 var(--fm-space-md) 0 var(--fm-space-xs)' },
    '.cm-cursor': { borderLeftColor: 'var(--fm-ink)' },
    '.cm-gutters': { backgroundColor: 'var(--fm-canvas)', color: 'var(--fm-stone)', border: 'none' },
    '.cm-lineNumbers .cm-gutterElement': { padding: '0 var(--fm-space-xs) 0 var(--fm-space-md)', minWidth: '3ch' },
    '.cm-activeLine, .cm-activeLineGutter': { backgroundColor: 'var(--syn-active)' },
    '.cm-activeLineGutter': { color: 'var(--fm-slate)' },
    '&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground': { background: 'var(--syn-selection)' },
  })

  return function mountCM(host, text) {
    const wrap = new Compartment()
    const numbers = new Compartment()
    const v = new EditorView({
      parent: host,
      state: EditorState.create({
        doc: text,
        extensions: [
          numbers.of(lineNumbers()), highlightActiveLine(), highlightActiveLineGutter(), drawSelection(),
          history(), keymap.of([...defaultKeymap, ...historyKeymap, indentWithTab]),
          yaml.yamlFrontmatter({ content: md.markdown({ base: md.markdownLanguage, codeLanguages: data.languages }) }),
          syntaxHighlighting(style), wrap.of(EditorView.lineWrapping), theme, fences,
          marks(/!\[\[[^\]\n]+\]\]/g, 'cm-embed'),
          marks(/(?<!!)\[\[[^\]\n]+\]\]/g, 'cm-wikilink'),
          marks(/\[![\w-]+\][+-]?/g, 'cm-callout'),
          marks(/(?<=^|\s)#[\p{L}\d_/-]*\p{L}[\p{L}\d_/-]*/gu, 'cm-tag'),
          EditorView.contentAttributes.of({ 'aria-label': 'Markdown source', spellcheck: 'false', autocapitalize: 'off' }),
          EditorView.updateListener.of(u => {
            if (!u.selectionSet && !u.docChanged) return
            const line = u.state.doc.lineAt(u.state.selection.main.head).number
            document.dispatchEvent(new CustomEvent('proto-state', { detail: { option: 'A', line, lines: u.state.doc.lines } }))
          }),
        ],
      }),
    })
    return {
      setWrap: on => v.dispatch({ effects: wrap.reconfigure(on ? EditorView.lineWrapping : []) }),
      setNumbers: on => v.dispatch({ effects: numbers.reconfigure(on ? lineNumbers() : []) }),
    }
  }
})()
