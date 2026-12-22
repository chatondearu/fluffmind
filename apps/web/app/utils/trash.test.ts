import { describe, expect, it } from 'vitest'

import { encodeFilePath, firstPreview, formatSize, previewKind, syncTarget, tooLargeForTrash } from './trash'

describe('previewKind', () => {
  it('shows notes as text, images as images, other files as downloads, markers as nothing', () => {
    expect(previewKind({ path: 'a.md', kind: 'note' })).toBe('text')
    expect(previewKind({ path: 'a/x.PNG', kind: 'attachment' })).toBe('image')
    expect(previewKind({ path: 'a/x.pdf', kind: 'attachment' })).toBe('download')
    expect(previewKind({ path: 'a/x.bin', kind: 'file' })).toBe('download')
    expect(previewKind({ path: 'a/.folder', kind: 'marker' })).toBe('none')
  })
})

describe('firstPreview', () => {
  it('prefers a note, then an image, and skips markers', () => {
    const marker = { path: 'd/.keep', kind: 'marker', size: 0, note: null }
    const image = { path: 'd/a.png', kind: 'attachment', size: 3, note: null }
    const note = { path: 'd/n.md', kind: 'note', size: 3, note: 'd/n' }
    expect(firstPreview([marker, image, note])).toBe(note)
    expect(firstPreview([marker, image])).toBe(image)
    expect(firstPreview([marker])).toBeNull()
  })
})

describe('helpers', () => {
  it('encodes each segment, not the slashes', () => {
    expect(encodeFilePath('a b/c#d.md')).toBe('a%20b/c%23d.md')
  })
  it('formats sizes', () => {
    expect(formatSize(12)).toBe('12 B')
    expect(formatSize(1536)).toBe('1.5 KB')
    expect(formatSize(5 * 1024 * 1024)).toBe('5.0 MB')
  })
  it('names a sync target only', () => {
    expect(syncTarget({ origin: 'sync dav' })).toBe('dav')
    expect(syncTarget({ origin: 'app' })).toBeNull()
  })
  it('knows the too-large refusal', () => {
    expect(tooLargeForTrash({ statusCode: 413, data: { reason: 'too-large-for-trash' } })).toBe(true)
    expect(tooLargeForTrash({ statusCode: 413, data: { reason: 'too-large' } })).toBe(false)
  })
})
