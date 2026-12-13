import { describe, expect, it } from 'vitest'

import {
  attachmentLink,
  attachmentLinkText,
  encodeLinkPath,
  fileOpen,
  isImageAttachment,
  isPdfAttachment,
  relativeLink,
  resolveAttachment,
  safeVaultPath,
  uploadError,
  uploadName,
  uploadPath,
  uploadPrecheck,
  type AttachmentEntry,
} from './attachments'
import attachmentTable from './fixtures/attachment-resolution.json'
import encodingTable from './fixtures/link-encoding.json'

const files = (...paths: string[]): AttachmentEntry[] => paths.map(path => ({ path, size: 1 }))

// The binary's link rewrite (`relink.rs`, ADR-028 § 2–3) runs the same tables with its ports.
describe('shared tables with the binary', () => {
  it.each(attachmentTable.cases)('resolveAttachment: $case', ({ note, target, embed, path }) => {
    const found = resolveAttachment(note, target, embed, files(...attachmentTable.attachments))
    expect('path' in found ? found.path : null).toBe(path)
  })

  it.each(encodingTable)('encodeLinkPath($path)', ({ path, encoded }) => {
    expect(encodeLinkPath(path)).toBe(encoded)
    expect(decodeURIComponent(encoded)).toBe(path)
  })
})

describe('resolveAttachment (PRD-046 § 6)', () => {
  const vault = files('attachments/a.png', 'projects/assets/y.png', 'trips/photo.png', 'archive/photo.png', 'docs/My Photo.PNG', 'attachments/two words.png')

  it('resolves a Markdown path relative to the note, with `..`', () => {
    expect(resolveAttachment('projects/plan', 'assets/y.png', false, vault)).toEqual({ path: 'projects/assets/y.png' })
    expect(resolveAttachment('projects/plan', '../attachments/a.png', false, vault)).toEqual({ path: 'attachments/a.png' })
    expect(resolveAttachment('projects/plan', './assets/./y.png', false, vault)).toEqual({ path: 'projects/assets/y.png' })
  })

  it('refuses `..` above the vault root, with no fallback', () => {
    expect(resolveAttachment('projects/plan', '../../attachments/a.png', false, vault)).toEqual({ missing: true })
    expect(resolveAttachment('index', '../a.png', false, vault)).toEqual({ missing: true })
  })

  it('falls back to the vault root, then to the only file with that name', () => {
    expect(resolveAttachment('projects/plan', 'attachments/a.png', false, vault)).toEqual({ path: 'attachments/a.png' })
    expect(resolveAttachment('projects/plan', 'old/place/y.png', false, vault)).toEqual({ path: 'projects/assets/y.png' })
    expect(resolveAttachment('index', 'photo.png', false, vault)).toEqual({ ambiguous: 2 })
    expect(resolveAttachment('index', 'nope.png', false, vault)).toEqual({ missing: true })
  })

  it('percent-decodes a Markdown path and drops its query and fragment', () => {
    expect(resolveAttachment('index', 'attachments/two%20words.png', false, vault)).toEqual({ path: 'attachments/two words.png' })
    expect(resolveAttachment('index', 'attachments/a.png#page=2', false, vault)).toEqual({ path: 'attachments/a.png' })
    expect(resolveAttachment('index', 'attachments/100%.png', false, vault)).toEqual({ missing: true })
  })

  it('resolves an Obsidian target by exact path, else by unique name in any case', () => {
    expect(resolveAttachment('projects/plan', 'attachments/a.png', true, vault)).toEqual({ path: 'attachments/a.png' })
    expect(resolveAttachment('projects/plan', 'y.png', true, vault)).toEqual({ path: 'projects/assets/y.png' })
    expect(resolveAttachment('index', 'my photo.png', true, vault)).toEqual({ path: 'docs/My Photo.PNG' })
    expect(resolveAttachment('index', 'photo.png', true, vault)).toEqual({ ambiguous: 2 })
    expect(resolveAttachment('index', 'trips/photo.png', true, vault)).toEqual({ path: 'trips/photo.png' })
  })

  it('never resolves an Obsidian target that climbs above the vault root (card A3)', () => {
    const withPasswd = files(...vault.map(a => a.path), 'etc/passwd.pdf')
    expect(resolveAttachment('index', '../../etc/passwd.pdf', true, withPasswd)).toEqual({ missing: true })
    expect(resolveAttachment('projects/plan', '../etc/passwd.pdf', true, withPasswd)).toEqual({ missing: true })
    expect(resolveAttachment('index', 'etc/passwd.pdf', true, withPasswd)).toEqual({ path: 'etc/passwd.pdf' })
  })

  it('ignores an `|alt` and a `#heading` suffix', () => {
    expect(resolveAttachment('index', 'y.png|A view', true, vault)).toEqual({ path: 'projects/assets/y.png' })
    expect(resolveAttachment('index', 'a.png#section', true, vault)).toEqual({ path: 'attachments/a.png' })
    expect(resolveAttachment('index', '|alt', true, vault)).toEqual({ missing: true })
  })
})

describe('attachmentLinkText (the `[[` picker, card A3)', () => {
  const vault = files('attachments/spec.pdf', 'trips/photo.png', 'archive/Photo.PNG')

  it('inserts the file name when unique, else the vault path', () => {
    expect(attachmentLinkText('attachments/spec.pdf', vault)).toBe('spec.pdf')
    expect(attachmentLinkText('trips/photo.png', vault)).toBe('trips/photo.png')
    expect(attachmentLinkText('archive/Photo.PNG', vault)).toBe('archive/Photo.PNG')
  })

  it('inserts what resolves back to the same file', () => {
    for (const { path } of vault)
      expect(resolveAttachment('index', attachmentLinkText(path, vault), true, vault)).toEqual({ path })
  })

  it('writes a wikilink, or a Markdown link when the name holds wikilink syntax (# | [ ] ^)', () => {
    const odd = files(...vault.map(a => a.path), 'attachments/Invoice #12.pdf', 'attachments/a [b] (c).png', 'attachments/x|y^z.png')
    expect(attachmentLink('projects/plan', 'attachments/spec.pdf', odd)).toBe('[[spec.pdf]]')
    expect(attachmentLink('projects/plan', 'trips/photo.png', odd)).toBe('[[trips/photo.png]]')
    expect(attachmentLink('projects/plan', 'attachments/Invoice #12.pdf', odd)).toBe('[Invoice #12.pdf](../attachments/Invoice%20%2312.pdf)')
    expect(attachmentLink('index', 'attachments/a [b] (c).png', odd)).toBe('[a \\[b\\] (c).png](attachments/a%20%5Bb%5D%20%28c%29.png)')
    // Each link resolves back to its file, never to a note.
    for (const path of ['attachments/Invoice #12.pdf', 'attachments/a [b] (c).png', 'attachments/x|y^z.png']) {
      const href = /\]\(([^)]+)\)$/.exec(attachmentLink('projects/plan', path, odd))![1]!
      expect(resolveAttachment('projects/plan', href, false, odd), path).toEqual({ path })
    }
  })

  it('tells a PDF from an image', () => {
    expect([isPdfAttachment('a/Doc.PDF'), isPdfAttachment('a.png'), isImageAttachment('a.pdf')]).toEqual([true, false, false])
  })
})

describe('safeVaultPath (the media page, card media-5)', () => {
  it('takes plain vault paths, refuses empty, dot and dot-dot segments', () => {
    expect(safeVaultPath('a/attachments/b c#1.png')).toBe(true)
    expect(safeVaultPath('x/../y.png')).toBe(false)
    expect(safeVaultPath('./y.png')).toBe(false)
    expect(safeVaultPath('a//y.png')).toBe(false)
    expect(safeVaultPath('.git/config.png')).toBe(false)
    expect(safeVaultPath('')).toBe(false)
  })
})

describe('fileOpen (card inline-file-link-alt-click)', () => {
  it('opens the media page, the right pane or the raw file', () => {
    expect(fileOpen('here', 0)).toBe('page')
    expect(fileOpen('right', 0)).toBe('right')
    expect(fileOpen('tab', 0)).toBe('raw')
    // From the right pane, a plain open stays there; a new tab is still the raw file.
    expect(fileOpen('here', 1)).toBe('right')
    expect(fileOpen('tab', 1)).toBe('raw')
  })
})

describe('uploadPath (ADR-029 § 1)', () => {
  it('names the note\'s folder; a note at the root names none', () => {
    expect(uploadPath('photo.png', 'index')).toBe('attachments?name=photo.png')
    expect(uploadPath('Quote #1.pdf', 'clients/acme')).toBe('attachments?name=Quote%20%231.pdf&folder=clients')
    expect(uploadPath('a.png', 'a b/c&d/note')).toBe('attachments?name=a.png&folder=a%20b%2Fc%26d')
  })
})

describe('relativeLink (ADR-026 § 2)', () => {
  it('writes a path relative to the note\'s folder', () => {
    expect(relativeLink('index', 'attachments/a.png')).toBe('attachments/a.png')
    expect(relativeLink('projects/plan', 'attachments/a.png')).toBe('../attachments/a.png')
    expect(relativeLink('a/b/c', 'attachments/a.png')).toBe('../../attachments/a.png')
    expect(relativeLink('docs/guide', 'docs/attachments/a.png')).toBe('attachments/a.png')
    expect(relativeLink('attachments/x', 'attachments/a.png')).toBe('a.png')
  })

  it('resolves back to the same file', () => {
    for (const [note, path] of [['projects/plan', 'attachments/a.png'], ['docs/guide', 'docs/attachments/a.png'], ['a/b/c', 'attachments/a.png']] as const)
      expect(resolveAttachment(note, relativeLink(note, path), false, files(path))).toEqual({ path })
  })
})

describe('uploads', () => {
  it('names a pasted `image.png` after the time, and keeps other names', () => {
    const now = new Date(2026, 11, 9, 8, 5, 3)
    expect(uploadName('image.png', true, now)).toBe('pasted-20261209-080503.png')
    expect(uploadName('image.JPEG', true, now)).toBe('pasted-20261209-080503.jpeg')
    expect(uploadName('image.png', false, now)).toBe('image.png')
    expect(uploadName('holiday.png', true, now)).toBe('holiday.png')
  })

  it('checks the type and the 25 MiB cap before sending', () => {
    expect(uploadPrecheck({ name: 'a.PNG', size: 25 * 1024 * 1024 })).toBeNull()
    expect(uploadPrecheck({ name: 'a.png', size: 25 * 1024 * 1024 + 1 })).toBe('tooLarge')
    expect(uploadPrecheck({ name: 'a.docx', size: 1 })).toBe('type')
    expect(uploadPrecheck({ name: 'noextension', size: 1 })).toBe('type')
  })

  it('names the reason of a refused upload', () => {
    expect([413, 415, 403, 507, undefined, 500].map(uploadError)).toEqual(['tooLarge', 'type', 'permission', 'vaultFull', 'network', 'failed'])
  })
})
