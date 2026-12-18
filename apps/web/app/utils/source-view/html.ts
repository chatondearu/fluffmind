// The HTML page editor (ADR-030 amended, ADR-033, card html-pages-edit): CodeMirror 6 with the
// HTML language, in a lazy chunk loaded by `components/shell/HtmlEditor.vue` with a dynamic
// import(). The text is the file's own: `lineSeparator` is the file's ending and `text()` reads
// with `sliceDoc`, so a save writes the bytes that were read (the BOM is the server's).
import { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands'
import { html } from '@codemirror/lang-html'
import { syntaxHighlighting } from '@codemirror/language'
import { search } from '@codemirror/search'
import { Compartment, EditorState } from '@codemirror/state'
import type { Extension } from '@codemirror/state'
import { drawSelection, EditorView, highlightActiveLine, highlightActiveLineGutter, keymap, lineNumbers } from '@codemirror/view'

import { searchKeys, searchPanel } from './search-panel'
import { highlightStyle, mobileTheme, sourceTheme } from './theme'

export interface HtmlEditorOptions {
  parent: HTMLElement
  doc: string
  /** The file's own line ending (`lineEnding`): kept on every Enter and on `text()`. */
  lineSeparator: string
  /** The text area's accessible name. */
  label: string
  /** CodeMirror's `phrases` (search panel), from the app's messages. */
  phrases: Record<string, string>
  onChange: () => void
  /** ⌘/Ctrl+S. */
  onSave: () => void
}

export interface HtmlEditor {
  /** The whole text with the file's own line ending. */
  text: () => string
  /** Replaces the text (a reload, not an edit: `onChange` is not called). */
  setText: (text: string) => void
  focus: () => void
  destroy: () => void
}

/** Below 768px (DESIGN.md § Responsive): no gutter, the search panel at the bottom. */
const MOBILE = '(max-width: 47.99rem)'

const desktop: Extension = [lineNumbers(), highlightActiveLineGutter(), highlightActiveLine(), search({ createPanel: searchPanel(true) })]
const mobile: Extension = [highlightActiveLine(), search({ createPanel: searchPanel(false) }), mobileTheme]

export function createHtmlEditor(options: HtmlEditorOptions): HtmlEditor {
  const media = window.matchMedia(MOBILE)
  const layout = new Compartment()
  let silent = false

  const view = new EditorView({
    parent: options.parent,
    state: EditorState.create({
      doc: options.doc,
      extensions: [
        EditorState.lineSeparator.of(options.lineSeparator),
        layout.of(media.matches ? mobile : desktop),
        EditorView.contentAttributes.of({ 'aria-label': options.label, 'spellcheck': 'false', 'autocapitalize': 'off', 'autocorrect': 'off' }),
        EditorState.phrases.of(options.phrases),
        drawSelection(),
        history(),
        // Escape then Tab leaves the editor (CodeMirror's tab focus contract).
        keymap.of([
          { key: 'Mod-s', run: () => { options.onSave(); return true }, preventDefault: true },
          ...searchKeys,
          ...defaultKeymap,
          ...historyKeymap,
          indentWithTab,
        ]),
        html(),
        syntaxHighlighting(highlightStyle),
        EditorView.lineWrapping,
        sourceTheme,
        EditorView.updateListener.of((update) => {
          if (update.docChanged && !silent) options.onChange()
        }),
      ],
    }),
  })

  const onMedia = () => view.dispatch({ effects: layout.reconfigure(media.matches ? mobile : desktop) })
  media.addEventListener('change', onMedia)
  const text = () => view.state.sliceDoc(0, view.state.doc.length)

  return {
    text,
    setText(next) {
      silent = true
      try {
        view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: next } })
      }
      finally {
        silent = false
      }
    },
    focus: () => view.focus(),
    destroy() {
      media.removeEventListener('change', onMedia)
      view.destroy()
    },
  }
}
