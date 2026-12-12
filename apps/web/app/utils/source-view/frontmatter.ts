// The frontmatter fold (DESIGN.md `source-view`, owner 5b): the `---` … `---` block only, open on
// load; a chevron in the gutter (≥ 768px) or at the start of line 1 (below), and the fold keys.
import { foldedRanges, foldEffect, unfoldEffect } from '@codemirror/language'
import type { EditorState, Extension } from '@codemirror/state'
import { Decoration, EditorView, gutter, GutterMarker, ViewPlugin, WidgetType } from '@codemirror/view'
import type { DecorationSet, KeyBinding, ViewUpdate } from '@codemirror/view'

import { frontmatterEnd } from './matchers'

/** From the end of the opening `---` line to the end of the closing one, or `null`. */
export function frontmatterRange(state: EditorState): { from: number, to: number } | null {
  const { doc } = state
  const end = frontmatterEnd(n => n <= doc.lines ? doc.line(n).text : undefined)
  return end === null ? null : { from: doc.line(1).to, to: doc.line(end).to }
}

function foldedAt(state: EditorState, pos: number): { from: number, to: number } | null {
  let found: { from: number, to: number } | null = null
  foldedRanges(state).between(pos, pos, (from, to) => {
    if (from !== pos) return
    found = { from, to }
    return false
  })
  return found
}

/** Folds (`true`), unfolds (`false`) or toggles (`null`) the frontmatter; `false` when nothing to do. */
function setFold(view: EditorView, fold: boolean | null): boolean {
  const range = frontmatterRange(view.state)
  if (!range) return false
  const folded = foldedAt(view.state, range.from)
  if ((fold === true && folded) || (fold === false && !folded)) return false
  const head = view.state.selection.main.head
  view.dispatch({
    effects: [
      folded ? unfoldEffect.of(folded) : foldEffect.of(range),
      EditorView.announce.of(view.state.phrase(folded ? 'Properties unfolded' : 'Properties folded')),
    ],
    // A caret inside the block would be hidden by the fold: it goes to the end of line 1.
    selection: !folded && head > range.from && head <= range.to ? { anchor: range.from } : undefined,
  })
  return true
}

/** CodeMirror's fold keys, for the frontmatter only (headings and lists do not fold). */
export const frontmatterKeymap: KeyBinding[] = [
  { key: 'Ctrl-Shift-[', mac: 'Cmd-Alt-[', run: view => setFold(view, true) },
  { key: 'Ctrl-Shift-]', mac: 'Cmd-Alt-]', run: view => setFold(view, false) },
]

/**
 * The marker: a `button` named "Fold properties" / "Unfold properties" around the chevron.
 * CodeMirror marks its whole gutter `aria-hidden`, so the gutter's button stays out of the Tab
 * order (`tabindex=-1`: no focusable control in a hidden subtree); keyboard users fold with the
 * fold keys above (⌘⌥[ / ⌘⌥], Ctrl+Shift+[ / ]), announced in a live region.
 */
function foldButton(view: EditorView, folded: boolean, cls: string, focusable: boolean): HTMLButtonElement {
  const button = document.createElement('button')
  button.type = 'button'
  button.className = cls
  const name = view.state.phrase(folded ? 'Unfold properties' : 'Fold properties')
  button.setAttribute('aria-label', name)
  button.setAttribute('aria-expanded', String(!folded))
  button.title = name
  if (!focusable) button.tabIndex = -1
  const icon = document.createElement('span')
  // Icons in uno.config's safelist (Uno does not scan .ts files).
  icon.className = `cm-fold-marker ${folded ? 'i-lucide-chevron-right' : 'i-lucide-chevron-down'}`
  icon.setAttribute('aria-hidden', 'true')
  button.append(icon)
  return button
}

class GutterChevron extends GutterMarker {
  constructor(readonly folded: boolean) {
    super()
  }

  override eq(other: GutterChevron) {
    return other.folded === this.folded
  }

  override toDOM(view: EditorView) {
    return foldButton(view, this.folded, 'cm-fold-button', false)
  }
}

class InlineChevron extends WidgetType {
  constructor(readonly folded: boolean) {
    super()
  }

  override eq(other: InlineChevron) {
    return other.folded === this.folded
  }

  override toDOM(view: EditorView) {
    // A 44px target around the 16px chevron.
    const el = foldButton(view, this.folded, 'cm-fold-inline', true)
    // No caret move, no on-screen keyboard: a tap only folds or unfolds.
    el.addEventListener('mousedown', event => event.preventDefault())
    el.addEventListener('click', () => setFold(view, null))
    return el
  }

  override ignoreEvent() {
    return true
  }
}

const foldsChanged = (update: ViewUpdate) => update.docChanged || foldedRanges(update.startState) !== foldedRanges(update.state)

const inGutter = gutter({
  class: 'cm-fold-gutter',
  lineMarker(view, line) {
    if (line.from !== 0) return null
    const range = frontmatterRange(view.state)
    return range ? new GutterChevron(!!foldedAt(view.state, range.from)) : null
  },
  lineMarkerChange: foldsChanged,
  initialSpacer: () => new GutterChevron(false),
  domEventHandlers: {
    click: (view, line) => line.from === 0 && setFold(view, null),
  },
})

function inlineMarker(state: EditorState): DecorationSet {
  const range = frontmatterRange(state)
  if (!range) return Decoration.none
  return Decoration.set([Decoration.widget({ widget: new InlineChevron(!!foldedAt(state, range.from)), side: -1 }).range(0)])
}

const inLine = ViewPlugin.fromClass(class {
  decorations: DecorationSet
  constructor(view: EditorView) {
    this.decorations = inlineMarker(view.state)
  }

  update(update: ViewUpdate) {
    if (foldsChanged(update)) this.decorations = inlineMarker(update.state)
  }
}, { decorations: v => v.decorations })

/** The fold marker: in the gutter (≥ 768px), or at the start of line 1 (below, 44px target). */
export function frontmatterMarker(where: 'gutter' | 'inline'): Extension {
  return where === 'gutter' ? inGutter : inLine
}
