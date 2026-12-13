import { createEmptyBlock } from '@fluffmind/editor-blocks/src/block-text'
import { parseMarkdownToDocument } from '@fluffmind/editor-blocks/src/document'
import { describe, expect, it } from 'vitest'
import { ref } from 'vue'

// The composable's save payload (a pure helper: the composable needs Nuxt to load).
import { autosaveSnapshot, type EditorMode, type NotePayload, resolvePayload, saveFields } from '../utils/note-autosave'
import { takeTitleHeading } from '../utils/note-title'

describe('resolvePayload', () => {
  const empty = () => ref([createEmptyBlock('paragraph')])

  it('skips an empty note, saves a frontmatter-only one (its title there)', () => {
    expect(resolvePayload({ title: ref(''), blocks: empty() })).toBeNull()
    expect(resolvePayload({ title: ref(''), blocks: empty(), frontmatter: ref({ title: 'Plan' }) }))
      .toEqual({ content: '', frontmatter: { title: 'Plan' } })
    expect(resolvePayload({ title: ref(''), blocks: empty(), editorMode: ref('source'), sourceText: ref('---\ntitle: Plan\n---\n') }))
      .toEqual({ content: '', frontmatter: { title: 'Plan' }, frontmatterText: '---\ntitle: Plan\n---\n' })
  })

  it('saves Markdown mode\'s frontmatter as typed where the read gave one (PRD-049 D17)', () => {
    const typed = '---\ntitle: Plan # c\ntags: [a]\n---\n'
    const options = { title: ref(''), blocks: empty(), frontmatter: ref({ title: 'Old' }), editorMode: ref<EditorMode>('source'), sourceText: ref(`${typed}Body\n`) }
    const payload = resolvePayload(options) as NotePayload
    expect(saveFields(payload, { ...options, typed: true })).toEqual({ content: 'Body\n', frontmatterText: typed })
    // An older remote server reads the properties only.
    expect(saveFields(payload, options)).toEqual({ content: 'Body\n', frontmatter: { title: 'Plan', tags: ['a'] } })
    // A comment typed there is an edit to save.
    const commented = resolvePayload({ ...options, sourceText: ref(`${typed.replace('tags', '# new\ntags')}Body\n`) }) as NotePayload
    expect(autosaveSnapshot(commented)).not.toBe(autosaveSnapshot(payload))
    // Rendered mode sends the properties, as before.
    options.editorMode.value = 'blocks'
    expect(saveFields({ content: 'x' }, { ...options, typed: true })).toEqual({ content: 'x', frontmatter: { title: 'Old' } })
  })

  it('writes the heading only when there is one', () => {
    const blocks = ref(parseMarkdownToDocument('Body').blocks)
    expect(resolvePayload({ title: ref(''), blocks })).toEqual({ content: 'Body', frontmatter: undefined })
    expect(resolvePayload({ title: ref('Hello'), blocks })).toEqual({ content: '# Hello\n\nBody', frontmatter: undefined })
  })

  it('saves an unedited first-line heading as written (links, marks, HTML kept)', () => {
    const markdown = '# [[Other note]] ~~old~~ <b>x</b>\n\nBody'
    const { heading, bodyBlocks } = takeTitleHeading(parseMarkdownToDocument(markdown).blocks, markdown)
    const title = ref(heading!.text)
    const options = { title, heading: ref(heading), blocks: ref(bodyBlocks) }
    expect(resolvePayload(options)).toEqual({ content: markdown, frontmatter: undefined })
    title.value = 'Renamed'
    expect(resolvePayload(options)).toEqual({ content: '# Renamed\n\nBody', frontmatter: undefined })
  })
})
