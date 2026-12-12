// The search panel (DESIGN.md `source-view`): a text field and Previous / Next / Close, at the
// top of the view (at the bottom below 768px). `Esc` closes it and puts the focus back in the text.
import { closeSearchPanel, findNext, findPrevious, getSearchQuery, openSearchPanel, SearchQuery, setSearchQuery } from '@codemirror/search'
import { runScopeHandlers } from '@codemirror/view'
import type { EditorView, KeyBinding, Panel } from '@codemirror/view'

/**
 * ⌘F search only (owner decision 9a), not `searchKeymap`: open the panel, next / previous match,
 * `Esc` closes it. No go-to-line, select-next-occurrence or select-all-matches keys.
 */
export const searchKeys: KeyBinding[] = [
  { key: 'Mod-f', run: openSearchPanel, scope: 'editor search-panel' },
  { key: 'F3', run: findNext, shift: findPrevious, scope: 'editor search-panel', preventDefault: true },
  { key: 'Mod-g', run: findNext, shift: findPrevious, scope: 'editor search-panel', preventDefault: true },
  { key: 'Escape', run: closeSearchPanel, scope: 'editor search-panel' },
]

function iconButton(view: EditorView, phrase: string, icon: string, run: () => void): HTMLButtonElement {
  const button = document.createElement('button')
  button.type = 'button'
  button.className = 'cm-search-button'
  button.setAttribute('aria-label', view.state.phrase(phrase))
  button.title = view.state.phrase(phrase)
  const glyph = document.createElement('span')
  glyph.className = icon
  glyph.setAttribute('aria-hidden', 'true')
  button.append(glyph)
  button.addEventListener('click', run)
  return button
}

/** `createPanel` for `search()`: `top` places it above the text, else below. */
export function searchPanel(top: boolean) {
  return (view: EditorView): Panel => {
    const input = document.createElement('input')
    input.type = 'text'
    input.className = 'cm-search-input'
    // openSearchPanel focuses the field marked `main-field`.
    input.setAttribute('main-field', 'true')
    input.setAttribute('aria-label', view.state.phrase('Find'))
    input.placeholder = view.state.phrase('Find')
    input.value = getSearchQuery(view.state).search
    input.addEventListener('input', () => {
      const query = new SearchQuery({ search: input.value })
      if (!query.eq(getSearchQuery(view.state))) view.dispatch({ effects: setSearchQuery.of(query) })
    })

    const dom = document.createElement('div')
    dom.className = 'cm-search-panel'
    dom.setAttribute('role', 'search')
    dom.addEventListener('keydown', (event) => {
      // Escape, ⌘G / F3 (the search keymap's panel scope).
      if (runScopeHandlers(view, event, 'search-panel')) {
        event.preventDefault()
      }
      else if (event.key === 'Enter' && event.target === input) {
        event.preventDefault()
        if (event.shiftKey) findPrevious(view)
        else findNext(view)
      }
    })
    dom.append(
      input,
      iconButton(view, 'Previous match', 'i-lucide-chevron-up', () => findPrevious(view)),
      iconButton(view, 'Next match', 'i-lucide-chevron-down', () => findNext(view)),
      iconButton(view, 'close', 'i-lucide-x', () => closeSearchPanel(view)),
    )

    return {
      dom,
      top,
      mount: () => input.select(),
      update(update) {
        const search = getSearchQuery(update.state).search
        if (search !== input.value && document.activeElement !== input) input.value = search
      },
    }
  }
}
