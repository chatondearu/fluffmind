// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest'
import { computed, createApp, defineComponent, h, nextTick, provide, ref } from 'vue'

import { type BlockEditorContext, blockEditorContextKey } from './block-editor-context'
import type { CodeHighlight, HighlightToken } from './code-highlight'
import CodeBlock from './components/blocks/CodeBlock.vue'
import type { BlockNode } from './types'

const unmounts: (() => void)[] = []
afterEach(() => unmounts.splice(0).forEach(unmount => unmount()))

/** A fake host: one token per word or space run, `const` a keyword. */
function tokens(code: string): HighlightToken[][] {
  return code.split('\n').map(line => (line.match(/\s+|\S+/g) ?? []).map(text => ({ text, role: text === 'const' ? 'keyword' : '' })))
}

function mount(text: string, highlight?: CodeHighlight) {
  const el = document.createElement('div')
  document.body.append(el)
  const block = ref<BlockNode>({ id: 'b1', type: 'code', lang: 'ts', text })
  const context = {
    readonly: ref(false),
    highlight: computed(() => highlight),
    registerSurface: () => {},
    unregisterSurface: () => {},
    menuKeydown: () => false,
  } as unknown as BlockEditorContext
  const app = createApp(defineComponent({
    setup() {
      provide(blockEditorContextKey, context)
      return () => h(CodeBlock, { block: block.value, index: 0, onUpdate: (next: BlockNode) => { block.value = next } })
    },
  }))
  app.mount(el)
  unmounts.push(() => {
    app.unmount()
    el.remove()
  })
  return { el, block }
}

const layer = (el: HTMLElement) => el.querySelector('.code-layer')

describe('CodeBlock highlighting', () => {
  it('renders the host\'s tokens as text, an HTML-looking code included', async () => {
    const { el } = mount('const a = "<img src=x onerror=alert(1)>"', async code => tokens(code))
    await vi.waitFor(() => expect(layer(el)).not.toBeNull())
    expect(el.querySelector('.code-layer img')).toBeNull()
    expect(layer(el)!.textContent).toBe('const a = "<img src=x onerror=alert(1)>"')
    expect(el.querySelector('.syntax-keyword')!.textContent).toBe('const')
    // The editable text stays the one selected and copied: no line numbers in it.
    expect(el.querySelector('[role="textbox"]')!.textContent).toBe('const a = "<img src=x onerror=alert(1)>"')
  })

  it('numbers the lines only from 2 lines up', async () => {
    const one = mount('const a = 1', async code => tokens(code))
    await vi.waitFor(() => expect(layer(one.el)).not.toBeNull())
    expect(one.el.querySelectorAll('.code-number')).toHaveLength(0)

    const three = mount('const a = 1\nconst b = 2\nconst c = 3', async code => tokens(code))
    await vi.waitFor(() => expect(layer(three.el)).not.toBeNull())
    expect(Array.from(three.el.querySelectorAll('.code-number'), n => n.textContent)).toEqual(['1', '2', '3'])
  })

  it('stays plain without a host and on a null answer', async () => {
    const none = mount('const a = 1')
    const nulled = mount('const a = 1', async () => null)
    await new Promise(resolve => setTimeout(resolve, 10))
    expect(layer(none.el)).toBeNull()
    expect(layer(nulled.el)).toBeNull()
    expect(nulled.el.querySelector('.code-block')!.classList.contains('is-numbered')).toBe(false)
  })

  it('ignores an answer for an older text', async () => {
    const answers: Array<(lines: HighlightToken[][]) => void> = []
    const asked: string[] = []
    const { el, block } = mount('old', (code) => {
      asked.push(code)
      return new Promise(resolve => answers.push(resolve))
    })
    await nextTick()
    block.value = { ...block.value, text: 'new' }
    await vi.waitFor(() => expect(asked).toEqual(['old', 'new']))
    answers[1]!(tokens('new'))
    await vi.waitFor(() => expect(layer(el)?.textContent).toBe('new'))
    answers[0]!(tokens('old'))
    await new Promise(resolve => setTimeout(resolve, 10))
    expect(layer(el)!.textContent).toBe('new')
  })

  it('shows today\'s plain editing while focused', async () => {
    const { el } = mount('const a = 1', async code => tokens(code))
    await vi.waitFor(() => expect(layer(el)).not.toBeNull())
    el.querySelector<HTMLElement>('[role="textbox"]')!.dispatchEvent(new FocusEvent('focus'))
    await nextTick()
    expect(layer(el)).toBeNull()
  })
})
