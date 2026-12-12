// @vitest-environment happy-dom
import { EditorView } from '@codemirror/view'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { createApp, h, nextTick, ref } from 'vue'
import type { Component } from 'vue'
import { createI18n } from 'vue-i18n'

import SourceEditor from '../../components/shell/SourceEditor.vue'

const unmounts: (() => void)[] = []
afterEach(() => {
  unmounts.splice(0).forEach(unmount => unmount())
  vi.doUnmock('./index')
})

function mount(component: Component, text: string, readonly = false) {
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
      'onUpdate:modelValue': (next: string) => {
        updates.push(next)
        value.value = next
      },
    }),
  })
  app.use(createI18n({ legacy: false, locale: 'en', missingWarn: false, fallbackWarn: false }))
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
