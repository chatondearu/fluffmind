// The Markdown source view (ADR-030): CodeMirror 6 for the Markdown mode of notes and boards.
// Loaded by `components/shell/SourceEditor.vue` with a dynamic import(): nothing here is in the
// entry bundle. Only this folder and SourceEditor.vue may import @codemirror/* (lint rule).
import { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands'
import { yamlFrontmatter } from '@codemirror/lang-yaml'
import { codeFolding, defineLanguageFacet, Language, LanguageDescription, languageDataProp, ParseContext, syntaxHighlighting, syntaxTree } from '@codemirror/language'
import { languages } from '@codemirror/language-data'
import { search } from '@codemirror/search'
import { Annotation, Compartment, EditorState, MapMode, Transaction } from '@codemirror/state'
import type { Extension, Range } from '@codemirror/state'
import { Decoration, drawSelection, EditorView, highlightActiveLine, highlightActiveLineGutter, keymap, lineNumbers, MatchDecorator, ViewPlugin } from '@codemirror/view'
import type { DecorationSet, ViewUpdate } from '@codemirror/view'
import { styleTags, tags } from '@lezer/highlight'
import { GFM, parseCode, parser } from '@lezer/markdown'

import { markdownNotePath } from '../markdown-note'
import { frontmatterKeymap, frontmatterMarker } from './frontmatter'
import { CALLOUT, EMBED, linkAt, markdownDestAt, TAG, WIKILINK } from './matchers'
import type { LinkOpen } from './matchers'
import { searchKeys, searchPanel } from './search-panel'
import { listMark } from './syntax'
import { highlightStyle, mobileTheme, sourceTheme } from './theme'

export interface SourceViewOptions {
  parent: HTMLElement
  doc: string
  readonly: boolean
  /** The text area's accessible name. */
  label: string
  /** CodeMirror's `phrases`, from the app's messages. */
  phrases: Record<string, string>
  onChange: (text: string) => void
  /** Opens a wikilink's or embed's target (⌘/Ctrl-click, ⌘Enter); absent: links stay text. */
  onOpenLink?: (target: string, how: LinkOpen, kind?: 'markdown') => void
  /**
   * Typing `[[` asks for a link (the palette's link mode): the text to write in place of the
   * `[[`, or null to keep it as typed. Answering null synchronously (no picker) never opens one.
   */
  onPickLink?: () => Promise<string | null> | null
}

export interface SourceView {
  /** Replaces the text without calling `onChange` (a reload, not an edit). */
  setText: (text: string) => void
  setReadonly: (readonly: boolean) => void
  setLabel: (label: string) => void
  focus: () => void
  destroy: () => void
}

/** Below 768px (DESIGN.md § Responsive): no gutter, the search panel at the bottom. */
const MOBILE = '(max-width: 47.99rem)'

const external = Annotation.define<boolean>()

/** A fence's language by its info string; each language-data language is its own lazy chunk. */
function codeParser(info: string) {
  const found = LanguageDescription.matchLanguageName(languages, /\S*/.exec(info)![0]!, true)
  if (!found) return null
  return found.support ? found.support.language.parser : ParseContext.getSkippingParser(found.load())
}

// GFM straight from @lezer/markdown, not @codemirror/lang-markdown: language-data loads that
// package for a `md` fence, and its `markdown()` would then pull the HTML, CSS and JavaScript
// languages into this chunk (ADR-030 § 4 budget). No heading folds either: only the frontmatter
// folds. A fence's own text is plain (`code` is inline code only).
const markdownData = defineLanguageFacet({ commentTokens: { block: { open: '<!--', close: '-->' } } })
const markdownSource = new Language(
  markdownData,
  parser.configure([
    GFM,
    parseCode({ codeParser }),
    { props: [languageDataProp.add({ Document: markdownData }), styleTags({ 'ListMark TaskMarker': listMark, 'CodeText': tags.content })] },
  ]),
  [],
  'markdown',
)

/**
 * A class on every match of `regexp` (Obsidian syntax the grammar does not know). `brackets`:
 * the match's two first and two last characters (`[[` `]]`) also get `<cls>-bracket` (DESIGN.md
 * `syntax.mark`); three ranges side by side, never nested.
 */
function marks(regexp: RegExp, cls: string, brackets = false, skip?: (state: EditorState, from: number) => boolean) {
  const decoration = Decoration.mark({ class: cls })
  const bracket = Decoration.mark({ class: `${cls} ${cls}-bracket` })
  const matcher = new MatchDecorator({
    regexp,
    decorate: (add, from, to, _match, view) => {
      if (skip?.(view.state, from)) return
      if (!brackets) return add(from, to, decoration)
      add(from, from + 2, bracket)
      add(from + 2, to - 2, decoration)
      add(to - 2, to, bracket)
    },
  })
  return ViewPlugin.fromClass(class {
    decorations: DecorationSet
    constructor(view: EditorView) {
      this.decorations = matcher.createDeco(view)
    }

    update(update: ViewUpdate) {
      // `skip` reads the syntax tree, which may finish parsing after the text change.
      this.decorations = skip && syntaxTree(update.startState) !== syntaxTree(update.state)
        ? matcher.createDeco(update.view)
        : matcher.updateDeco(update, this.decorations)
    }
  }, { decorations: v => v.decorations })
}

/** A `#` in code, a heading, a link, an image or a wikilink is no tag (the server's rule). */
function untagged(state: EditorState, from: number): boolean {
  const line = state.doc.lineAt(from)
  const at = from - line.from
  if ([WIKILINK, EMBED].some(re => [...line.text.matchAll(re)].some(m => at > m.index && at < m.index + m[0].length))) return true
  for (let node: ReturnType<typeof syntaxTree>['topNode'] | null = syntaxTree(state).resolveInner(from, 1); node; node = node.parent) {
    if (/^(?:FencedCode|CodeBlock|InlineCode|ATXHeading\d|SetextHeading\d|Image)$/.test(node.name)) return true
    // Brackets alone (`[see #x]`) are text, not a link.
    if (node.name === 'Link' && (node.getChild('URL') || node.getChild('LinkLabel'))) return true
  }
  return false
}

/** A `fence-bg` fill on every line of a fenced code block. */
const fences = ViewPlugin.fromClass(class {
  decorations: DecorationSet
  constructor(view: EditorView) {
    this.decorations = this.build(view)
  }

  update(update: ViewUpdate) {
    if (update.docChanged || update.viewportChanged || syntaxTree(update.startState) !== syntaxTree(update.state))
      this.decorations = this.build(update.view)
  }

  build(view: EditorView) {
    const lines: Range<Decoration>[] = []
    let last = -1
    for (const { from, to } of view.visibleRanges) {
      syntaxTree(view.state).iterate({
        from,
        to,
        enter: (node) => {
          if (node.name !== 'FencedCode') return
          for (let pos = node.from; pos <= node.to;) {
            const line = view.state.doc.lineAt(pos)
            if (line.from > last) lines.push(Decoration.line({ class: 'cm-fence' }).range(line.from))
            last = line.from
            pos = line.to + 1
          }
          return false
        },
      })
    }
    return Decoration.set(lines, true)
  }
}, { decorations: v => v.decorations })

const desktop: Extension = [lineNumbers(), highlightActiveLineGutter(), frontmatterMarker('gutter'), search({ createPanel: searchPanel(true) })]
const mobile: Extension = [frontmatterMarker('inline'), search({ createPanel: searchPanel(false) }), mobileTheme]

function editable(readonly: boolean): Extension {
  // Read-only: the same view, no current-line fill (DESIGN.md `source-view`).
  return readonly ? [EditorState.readOnly.of(true)] : [highlightActiveLine()]
}

function attributes(label: string): Extension {
  return EditorView.contentAttributes.of({ 'aria-label': label, 'spellcheck': 'false', 'autocapitalize': 'off', 'autocorrect': 'off' })
}

const CODE = new Set(['InlineCode', 'FencedCode', 'CodeBlock', 'CodeText'])

/** Whether `pos` is in code (a fence, an indented block, inline code): `[[ -f x ]]` there is no link. */
function inCode(state: EditorState, pos: number): boolean {
  const inner = syntaxTree(state).resolveInner(pos, 1)
  for (let node: typeof inner | null = inner; node; node = node.parent) {
    if (CODE.has(node.name)) return true
  }
  return false
}

/** Opens the link at `pos` with `open`; false when no wikilink, embed or Markdown link is there (or it is code). */
function openAt(view: EditorView, pos: number, how: LinkOpen, open: (target: string, how: LinkOpen, kind?: 'markdown') => void): boolean {
  if (inCode(view.state, pos)) return false
  const line = view.state.doc.lineAt(pos)
  const at = pos - line.from
  const target = linkAt(line.text, at)
  if (target !== null) {
    open(target, how)
    return true
  }
  const dest = markdownDestAt(line.text, at)
  // An external URL, a `/…` path or a non-`.md` file keeps the editor's own click.
  if (dest === null || markdownNotePath(dest) == null) return false
  open(dest, how, 'markdown')
  return true
}

/**
 * Links open from the source view (card markdown-source-wikilink-click): ⌘/Ctrl-click in place,
 * with ⇧ in a new tab, Alt-click in the right pane; ⌘/Ctrl+Enter (+ ⇧ / Alt) on the link under the
 * caret. A Markdown `[text](note.md)` opens the same way (the pane resolves it). A plain click
 * only places the caret; ⌘Enter off a link keeps its default (a new line).
 */
function linkOpening(open: (target: string, how: LinkOpen, kind?: 'markdown') => void): Extension {
  const caret = (how: LinkOpen) => (view: EditorView) => openAt(view, view.state.selection.main.head, how, open)
  return [
    EditorView.domEventHandlers({
      mousedown(event, view) {
        if (event.button !== 0 || !(event.metaKey || event.ctrlKey || event.altKey)) return false
        const how: LinkOpen = event.altKey ? 'right' : event.shiftKey ? 'tab' : 'here'
        // The mark's own element: a click past the end of a line never reads as on its last link.
        const mark = (event.target as Element).closest('.cm-wikilink, .cm-embed')
        // One character into the mark: its start is also the end of a link right before it (`[[a]][[b]]`).
        // A Markdown link has no mark: the click position, which `markdownDestAt` reads.
        const pos = mark ? view.posAtDOM(mark) + 1 : view.posAtCoords({ x: event.clientX, y: event.clientY })
        if (pos == null || !openAt(view, pos, how, open)) return false
        event.preventDefault()
        return true
      },
    }),
    keymap.of([
      { key: 'Mod-Enter', run: caret('here') },
      { key: 'Mod-Shift-Enter', run: caret('tab') },
      { key: 'Mod-Alt-Enter', run: caret('right') },
    ]),
  ]
}

/** Whether `pos` is in the YAML frontmatter (Blocks never offers the picker in properties). */
function inFrontmatter(state: EditorState, pos: number): boolean {
  for (let node: ReturnType<ReturnType<typeof syntaxTree>['resolveInner']> | null = syntaxTree(state).resolveInner(pos, 1); node; node = node.parent) {
    if (node.name === 'Frontmatter' || node.name === 'FrontmatterContent') return true
  }
  return false
}

/**
 * `[[` typed outside code and frontmatter opens the link picker (card
 * markdown-source-wikilink-autocomplete): its answer replaces the `[[` and the caret lands after
 * it, one undo step with the `[[`; no answer (Escape) leaves `[[` as typed. Not on a third `[`
 * (`[[[`), before a `]]`, or during an IME composition.
 */
function linkPicking(pick: () => Promise<string | null> | null, alive: () => boolean): Extension {
  /** The `[[` of each open picker, followed through later changes; `null` once deleted. */
  const waiting = new Set<{ start: number | null }>()
  return [
    EditorView.updateListener.of((update) => {
      for (const entry of waiting) {
        if (entry.start !== null) entry.start = update.changes.mapPos(entry.start, 1, MapMode.TrackAfter)
      }
    }),
    EditorView.inputHandler.of((view, from, to, text, insert) => {
      const { doc } = view.state
      if (view.composing || text !== '[' || from !== to || doc.sliceString(from - 1, from) !== '[' || doc.sliceString(from - 2, from - 1) === '[' || doc.sliceString(from, from + 2) === ']]' || inCode(view.state, from) || inFrontmatter(view.state, from)) return false
      const picked = pick()
      if (!picked) return false
      const typed = insert()
      view.dispatch(typed)
      const entry: { start: number | null } = { start: from - 1 }
      waiting.add(entry)
      void picked.then((link) => {
        waiting.delete(entry)
        if (!alive()) return
        const { start } = entry
        if (link && start !== null && view.state.doc.sliceString(start, start + 2) === '[[') {
          view.dispatch({
            changes: { from: start, to: start + 2, insert: link },
            selection: { anchor: start + link.length },
            // The `[[`'s own time and a typing event: the history joins both into one undo step.
            annotations: Transaction.time.of(typed.annotation(Transaction.time)!),
            userEvent: 'input.type',
          })
        }
        view.focus()
      })
      return true
    }),
  ]
}

export function createSourceView(options: SourceViewOptions): SourceView {
  let alive = true
  const media = window.matchMedia(MOBILE)
  const layout = new Compartment()
  const access = new Compartment()
  const label = new Compartment()

  const view = new EditorView({
    parent: options.parent,
    state: EditorState.create({
      doc: options.doc,
      extensions: [
        layout.of(media.matches ? mobile : desktop),
        access.of(editable(options.readonly)),
        label.of(attributes(options.label)),
        EditorState.phrases.of(options.phrases),
        drawSelection(),
        history(),
        codeFolding(),
        options.onOpenLink ? linkOpening(options.onOpenLink) : [],
        options.onPickLink ? linkPicking(options.onPickLink, () => alive) : [],
        // Escape then Tab leaves the editor (CodeMirror's tab focus contract), as `note.editing-keys`.
        keymap.of([...frontmatterKeymap, ...searchKeys, ...defaultKeymap, ...historyKeymap, indentWithTab]),
        yamlFrontmatter({ content: markdownSource }),
        syntaxHighlighting(highlightStyle),
        EditorView.lineWrapping,
        sourceTheme,
        fences,
        marks(EMBED, 'cm-embed'),
        marks(WIKILINK, 'cm-wikilink', true),
        marks(CALLOUT, 'cm-callout'),
        marks(TAG, 'cm-tag', false, untagged),
        EditorView.updateListener.of((update) => {
          if (update.docChanged && !update.transactions.some(tr => tr.annotation(external)))
            options.onChange(update.state.doc.toString())
        }),
      ],
    }),
  })

  const onMedia = () => view.dispatch({ effects: layout.reconfigure(media.matches ? mobile : desktop) })
  media.addEventListener('change', onMedia)

  return {
    setText(text) {
      if (text === view.state.doc.toString()) return
      view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: text }, annotations: external.of(true) })
    },
    setReadonly: readonly => view.dispatch({ effects: access.reconfigure(editable(readonly)) }),
    setLabel: text => view.dispatch({ effects: label.reconfigure(attributes(text)) }),
    focus: () => view.focus(),
    destroy() {
      alive = false
      media.removeEventListener('change', onMedia)
      view.destroy()
    },
  }
}
