// @vitest-environment happy-dom
import { undo } from '@codemirror/commands'
import { EditorView, keymap, runScopeHandlers } from '@codemirror/view'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { createApp, h, nextTick, ref } from 'vue'
import type { Component } from 'vue'
import { createI18n } from 'vue-i18n'

import SourceEditor from '../../components/shell/SourceEditor.vue'
import { openSourceLink } from './matchers'
import type { LinkOpen } from './matchers'

const unmounts: (() => void)[] = []
afterEach(() => {
  unmounts.splice(0).forEach(unmount => unmount())
  vi.doUnmock('./index')
})

function mount(component: Component, text: string, readonly = false, opener?: (target: string, how: LinkOpen, kind?: 'markdown') => void, extra: Record<string, unknown> = {}) {
  const el = document.createElement('div')
  document.body.append(el)
  const value = ref(text)
  const locked = ref(readonly)
  const updates: string[] = []
  const app = createApp({
    render: () => h(component, {
      'modelValue': value.value,
      'readonly': locked.value,
      'label': 'Markdown source of Test',
      ...extra,
      'onUpdate:modelValue': (next: string) => {
        updates.push(next)
        value.value = next
      },
    }),
  })
  app.use(createI18n({ legacy: false, locale: 'en', missingWarn: false, fallbackWarn: false }))
  if (opener) app.provide(openSourceLink, opener)
  app.mount(el)
  unmounts.push(() => {
    app.unmount()
    el.remove()
  })
  return { el, value, locked, updates }
}

async function loaded(el: HTMLElement): Promise<EditorView> {
  await vi.waitFor(() => expect(el.querySelector('.cm-editor')).not.toBeNull())
  return EditorView.findFromDOM(el.querySelector<HTMLElement>('.cm-editor')!)!
}

/** Types `text` at `pos` as the browser would: through the input handlers, else inserted. */
function type(view: EditorView, pos: number, text: string) {
  const insert = () => view.state.update({ changes: { from: pos, insert: text }, selection: { anchor: pos + text.length }, userEvent: 'input.type' })
  if (!view.state.facet(EditorView.inputHandler).some(handler => handler(view, pos, pos, text, insert)))
    view.dispatch(insert())
}

describe('SourceEditor', () => {
  it('shows the text, then the editor with the same text and label in place of the textarea', async () => {
    const { el } = mount(SourceEditor, '---\ntitle: A\n---\n# A\n')
    const view = await loaded(el)
    await nextTick()
    expect(el.querySelector('textarea')).toBeNull()
    expect(view.state.doc.toString()).toBe('---\ntitle: A\n---\n# A\n')
    expect(el.querySelector('.cm-content')!.getAttribute('aria-label')).toBe('Markdown source of Test')
  })

  it('emits each edit once, and an outside change replaces the text without an echo', async () => {
    const { el, value, updates } = mount(SourceEditor, 'one')
    const view = await loaded(el)
    view.dispatch({ changes: { from: 3, insert: ' two' } })
    expect(updates).toEqual(['one two'])
    await nextTick()
    expect(view.state.doc.toString()).toBe('one two')

    value.value = 'reloaded'
    await nextTick()
    expect(view.state.doc.toString()).toBe('reloaded')
    expect(updates).toEqual(['one two'])
  })

  it('binds ⌘F search only: no go-to-line, select-next or select-all-matches keys', async () => {
    const { el } = mount(SourceEditor, 'text')
    const view = await loaded(el)
    const keys = view.state.facet(keymap).flat().flatMap(b => [b.key, b.mac, b.win, b.linux])
    expect(keys).toContain('Mod-f')
    for (const banned of ['Mod-Alt-g', 'Mod-d', 'Mod-Shift-l'])
      expect(keys).not.toContain(banned)
  })

  it('names the frontmatter fold marker, and colours wikilink brackets apart', async () => {
    const { el } = mount(SourceEditor, '---\ntitle: A\n---\nsee [[b]]\n')
    await loaded(el)
    const marker = el.querySelector<HTMLButtonElement>('button.cm-fold-button, button.cm-fold-inline')!
    expect(marker.getAttribute('aria-label')).toBe('shell.sourceView.fold') // the i18n key: no messages here
    expect([...el.querySelectorAll('.cm-wikilink-bracket')].map(n => n.textContent)).toEqual(['[[', ']]'])
  })

  it('opens a wikilink or embed on a modifier click, never on a plain one', async () => {
    const opened: [string, LinkOpen][] = []
    const { el } = mount(SourceEditor, 'see [[b|Bee]] and ![[c.png]]\n', true, (target, how) => opened.push([target, how]))
    await loaded(el)
    const click = (selector: string, init: MouseEventInit) =>
      el.querySelector(selector)!.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true, button: 0, ...init }))
    click('.cm-wikilink:not(.cm-wikilink-bracket)', {})
    click('.cm-wikilink:not(.cm-wikilink-bracket)', { metaKey: true })
    click('.cm-wikilink-bracket', { ctrlKey: true, shiftKey: true })
    click('.cm-embed', { altKey: true })
    expect(opened).toEqual([['b', 'here'], ['b', 'tab'], ['c.png', 'right']])
  })

  it('opens the link under the caret on ⌘/Ctrl+Enter, and keeps the key elsewhere', async () => {
    const opened: [string, LinkOpen][] = []
    const { el } = mount(SourceEditor, 'one [[b]]\ntwo', false, (target, how) => opened.push([target, how]))
    const view = await loaded(el)
    const mod = /Mac/.test(navigator.platform) ? { metaKey: true } : { ctrlKey: true }
    const press = (init: KeyboardEventInit) => runScopeHandlers(view, new KeyboardEvent('keydown', { key: 'Enter', ...mod, ...init }), 'editor')
    view.dispatch({ selection: { anchor: 6 } })
    expect([press({}), press({ shiftKey: true }), press({ altKey: true })]).toEqual([true, true, true])
    expect(opened).toEqual([['b', 'here'], ['b', 'tab'], ['b', 'right']])
    view.dispatch({ selection: { anchor: 12 } })
    press({})
    expect(opened).toHaveLength(3)
  })

  it('opens a Markdown note link under the caret on ⌘/Ctrl+Enter', async () => {
    const opened: [string, LinkOpen, string | undefined][] = []
    const text = 'see [Index](../index.md)\n'
    const { el } = mount(SourceEditor, text, false, (target, how, kind) => opened.push([target, how, kind]))
    const view = await loaded(el)
    const mod = /Mac/.test(navigator.platform) ? { metaKey: true } : { ctrlKey: true }
    view.dispatch({ selection: { anchor: text.indexOf('Index') } })
    expect(runScopeHandlers(view, new KeyboardEvent('keydown', { key: 'Enter', ...mod }), 'editor')).toBe(true)
    expect(opened).toEqual([['../index.md', 'here', 'markdown']])
    view.dispatch({ selection: { anchor: text.indexOf('see') } })
    runScopeHandlers(view, new KeyboardEvent('keydown', { key: 'Enter', ...mod }), 'editor')
    expect(opened).toHaveLength(1)
  })

  it('leaves an external Markdown link to the editor', async () => {
    const opened: string[] = []
    const text = 'see [Web](https://example.com/a.md)\n'
    const { el } = mount(SourceEditor, text, false, target => opened.push(target))
    const view = await loaded(el)
    const mod = /Mac/.test(navigator.platform) ? { metaKey: true } : { ctrlKey: true }
    view.dispatch({ selection: { anchor: text.indexOf('Web') } })
    expect(runScopeHandlers(view, new KeyboardEvent('keydown', { key: 'Enter', ...mod }), 'editor')).toBe(true)
    expect(opened).toEqual([])
    expect(view.state.doc.toString()).toBe(`${text}\n`)
  })

  it('opens the clicked one of two adjacent links, by either bracket', async () => {
    const opened: string[] = []
    const { el } = mount(SourceEditor, '[[a]][[b]]\n', true, target => opened.push(target))
    await loaded(el)
    const brackets = el.querySelectorAll('.cm-wikilink-bracket')
    for (const i of [1, 2]) // a's `]]`, then b's `[[`
      brackets[i]!.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true, button: 0, ctrlKey: true }))
    expect(opened).toEqual(['a', 'b'])
  })

  it('never opens a `[[…]]` in code: a fence, an indented block, inline code', async () => {
    const opened: string[] = []
    const text = '```bash\nif [[ -f x ]]; then :; fi\n```\n\n    [[indented]]\n\nUse `[[inline]]` here.\n'
    // Read-only: ⌘Enter's fallback (a new line) changes nothing.
    const { el } = mount(SourceEditor, text, true, target => opened.push(target))
    const view = await loaded(el)
    const mod = /Mac/.test(navigator.platform) ? { metaKey: true } : { ctrlKey: true }
    for (const word of ['-f x', 'indented', 'inline']) {
      view.dispatch({ selection: { anchor: text.indexOf(word) + 1 } })
      runScopeHandlers(view, new KeyboardEvent('keydown', { key: 'Enter', ...mod }), 'editor')
    }
    // A click goes through the same check (`openAt`); its fallback, CodeMirror's own selection,
    // does not run in happy-dom: the e2e clicks one in a fence.
    expect(opened).toEqual([])
  })

  it('asks for a link on `[[` typed, writes the answer in its place with the caret after it', async () => {
    const answers: ((link: string | null) => void)[] = []
    const pickLink = () => new Promise<string | null>(resolve => answers.push(resolve))
    const { el, updates } = mount(SourceEditor, 'see ', false, undefined, { pickLink })
    const view = await loaded(el)
    type(view, 4, '[')
    expect(answers).toHaveLength(0)
    type(view, 5, '[')
    expect(answers).toHaveLength(1)
    expect(view.state.doc.toString()).toBe('see [[')
    answers[0]!('[[notes/b]]')
    await vi.waitFor(() => expect(view.state.doc.toString()).toBe('see [[notes/b]]'))
    expect(view.state.selection.main.head).toBe(15)
    expect(updates.at(-1)).toBe('see [[notes/b]]')
  })

  it('keeps `[[` as typed on no answer, and never asks in code or on a third `[`', async () => {
    const answers: ((link: string | null) => void)[] = []
    const pickLink = () => new Promise<string | null>(resolve => answers.push(resolve))
    const { el } = mount(SourceEditor, '`code [` and ', false, undefined, { pickLink })
    const view = await loaded(el)
    type(view, 7, '[') // inside inline code
    expect(answers).toHaveLength(0)
    const end = view.state.doc.length
    type(view, end, '[')
    type(view, end + 1, '[')
    expect(answers).toHaveLength(1)
    answers[0]!(null)
    await Promise.resolve()
    expect(view.state.doc.toString().endsWith(' and [[')).toBe(true)
    type(view, end + 2, '[') // `[[[`
    expect(answers).toHaveLength(1)
  })

  it('never asks during a composition, in the frontmatter, or before a `]]`', async () => {
    const pickLink = vi.fn(() => new Promise<string | null>(() => {}))
    const text = '---\nup: [\nalias: x\n---\n\n[]]\n\n['
    const { el } = mount(SourceEditor, text, false, undefined, { pickLink })
    const view = await loaded(el)
    type(view, text.indexOf('up: [') + 5, '[') // frontmatter value
    type(view, view.state.doc.toString().indexOf('[]]') + 1, '[') // `]]` follows
    Object.defineProperty(view, 'composing', { configurable: true, get: () => true })
    type(view, view.state.doc.length, '[')
    expect(pickLink).not.toHaveBeenCalled()
    Object.defineProperty(view, 'composing', { configurable: true, get: () => false })
    type(view, view.state.doc.length, ' [')
    type(view, view.state.doc.length, '[')
    expect(pickLink).toHaveBeenCalledOnce()
  })

  it('follows the `[[` through later changes, and undoes the link with it in one step', async () => {
    const answers: ((link: string | null) => void)[] = []
    const pickLink = () => new Promise<string | null>(resolve => answers.push(resolve))
    const { el } = mount(SourceEditor, 'see ', false, undefined, { pickLink })
    const view = await loaded(el)
    type(view, 4, '[')
    type(view, 5, '[')
    answers[0]!('[[b]]')
    await vi.waitFor(() => expect(view.state.doc.toString()).toBe('see [[b]]'))
    undo(view)
    expect(view.state.doc.toString()).toBe('see ')

    type(view, 4, '[')
    type(view, 5, '[')
    view.dispatch({ changes: { from: 0, insert: '> ' } })
    answers[1]!('[[b]]')
    await vi.waitFor(() => expect(view.state.doc.toString()).toBe('> see [[b]]'))
  })

  it('is read-only when asked, and follows the prop', async () => {
    const { el, locked } = mount(SourceEditor, 'text', true)
    const view = await loaded(el)
    expect(view.state.readOnly).toBe(true)
    locked.value = false
    await nextTick()
    expect(view.state.readOnly).toBe(false)
  })

  it('keeps the textarea, with the text and its edits, when the editor cannot load', async () => {
    vi.resetModules()
    vi.doMock('./index', () => {
      throw new Error('chunk gone')
    })
    const { default: Fallback } = await import('../../components/shell/SourceEditor.vue')
    const { el, updates } = mount(Fallback, 'kept')
    await new Promise(resolve => setTimeout(resolve, 50))
    expect(el.querySelector('.cm-editor')).toBeNull()
    const textarea = el.querySelector('textarea')!
    expect(textarea.value).toBe('kept')
    expect(textarea.getAttribute('aria-label')).toBe('Markdown source of Test')
    textarea.value = 'kept!'
    textarea.dispatchEvent(new Event('input'))
    expect(updates).toEqual(['kept!'])
  })
})
