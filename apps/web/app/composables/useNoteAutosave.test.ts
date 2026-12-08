import { createEmptyBlock } from '@fluffmind/editor-blocks/src/block-text'
import { parseMarkdownToDocument } from '@fluffmind/editor-blocks/src/document'
import { describe, expect, it } from 'vitest'
import { ref } from 'vue'

// The composable's save payload (a pure helper: the composable needs Nuxt to load).
import { resolvePayload } from '../utils/note-autosave'

describe('resolvePayload', () => {
  const empty = () => ref([createEmptyBlock('paragraph')])

  it('skips an empty note, saves a frontmatter-only one (its title there)', () => {
    expect(resolvePayload({ title: ref(''), blocks: empty() })).toBeNull()
    expect(resolvePayload({ title: ref(''), blocks: empty(), frontmatter: ref({ title: 'Plan' }) }))
      .toEqual({ content: '', frontmatter: { title: 'Plan' } })
    expect(resolvePayload({ title: ref(''), blocks: empty(), editorMode: ref('source'), sourceText: ref('---\ntitle: Plan\n---\n') }))
      .toEqual({ content: '', frontmatter: { title: 'Plan' } })
  })

  it('writes the heading only when there is one', () => {
    const blocks = ref(parseMarkdownToDocument('Body').blocks)
    expect(resolvePayload({ title: ref(''), blocks })).toEqual({ content: 'Body', frontmatter: undefined })
    expect(resolvePayload({ title: ref('Hello'), blocks })).toEqual({ content: '# Hello\n\nBody', frontmatter: undefined })
  })
})
