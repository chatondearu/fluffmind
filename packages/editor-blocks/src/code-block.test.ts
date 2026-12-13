// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest'
import { computed, createApp, defineComponent, h, nextTick, provide, ref } from 'vue'

import { type BlockEditorContext, blockEditorContextKey } from './block-editor-context'
import { type CodeHighlight, type HighlightToken, ROLE_STYLE } from './code-highlight'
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

  it('colours a token from ROLE_STYLE', async () => {
    const { el } = mount('const a = 1', async code => tokens(code))
    await vi.waitFor(() => expect(layer(el)).not.toBeNull())
    expect(el.querySelector<HTMLElement>('.syntax-keyword')!.style.color).toBe(ROLE_STYLE.keyword.color)
  })

  it('keeps the gutter of focus time while typing, so the text does not move', async () => {
    const box = (el: HTMLElement) => el.querySelector<HTMLElement>('.code-block')!
    const textbox = (el: HTMLElement) => el.querySelector<HTMLElement>('[role="textbox"]')!
    // Typing: the editable text changes, then its `input` (blur reads the text back from it).
    // happy-dom's `innerText` drops line breaks: the browser's is stubbed.
    const type = async (el: HTMLElement, text: string) => {
      Object.defineProperty(textbox(el), 'innerText', { configurable: true, get: () => text, set: () => {} })
      textbox(el).dispatchEvent(new Event('input'))
      await nextTick()
    }

    // 1 line → 2 lines while focused: no gutter appears until focus leaves.
    const one = mount('const a = 1', async code => tokens(code))
    await vi.waitFor(() => expect(layer(one.el)).not.toBeNull())
    textbox(one.el).dispatchEvent(new FocusEvent('focus'))
    await type(one.el, 'const a = 1\nconst b = 2')
    expect(one.block.value.text).toBe('const a = 1\nconst b = 2')
    expect(box(one.el).classList.contains('is-numbered')).toBe(false)
    textbox(one.el).dispatchEvent(new FocusEvent('blur'))
    await vi.waitFor(() => expect(box(one.el).classList.contains('is-numbered')).toBe(true))

    // 9 → 10 lines while focused: the gutter keeps one digit's width.
    const nine = Array.from({ length: 9 }, (_, i) => `const n${i} = ${i}`).join('\n')
    const wide = mount(nine, async code => tokens(code))
    await vi.waitFor(() => expect(layer(wide.el)).not.toBeNull())
    textbox(wide.el).dispatchEvent(new FocusEvent('focus'))
    await type(wide.el, `${nine}\nconst n9 = 9`)
    expect(box(wide.el).style.getPropertyValue('--code-digits')).toBe('1')
    textbox(wide.el).dispatchEvent(new FocusEvent('blur'))
    await vi.waitFor(() => expect(box(wide.el).style.getPropertyValue('--code-digits')).toBe('2'))
  })

  it('renders a 2 000-line block, every line numbered', async () => {
    const code = Array.from({ length: 2000 }, (_, i) => `const n${i} = ${i}`).join('\n')
    // CPU time (user + system), not wall time: a busy host makes the process wait for a core
    // (wall time reached 15 s there). On the dev host: 1.4–2.5 s, loaded or not; 5× the lines
    // took 5.7–10 s. CI's runners are slower, so CI only guards against a gross regression.
    // The 30 s wait and 60 s timeout are only hang guards.
    const cpu = process.cpuUsage()
    const { el } = mount(code, async text => tokens(text))
    await vi.waitFor(() => expect(layer(el)).not.toBeNull(), { timeout: 30_000 })
    const { user, system } = process.cpuUsage(cpu)
    expect((user + system) / 1000).toBeLessThan(process.env.CI ? 8000 : 4000)
    expect(el.querySelectorAll('.code-number')).toHaveLength(2000)
    expect(layer(el)!.textContent).toContain('const n1999 = 1999')
  }, 60_000)
})
