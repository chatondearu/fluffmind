import { describe, expect, it } from 'vitest'

import { availableCommands, folderPaths, groupKey, moveTarget, paletteItems, parentFolder, pushRecent, type PaletteInput } from './palette'

const notes = [
  { id: 'guides/onboarding', title: 'Onboarding', board: false },
  { id: 'guides/release-process', title: 'Release process', board: false },
  { id: 'roadmap', title: 'Roadmap', board: false },
  { id: 'tasks', title: 'tasks', board: true },
]
const commands = [
  { id: 'newNote' as const, label: 'New note', icon: 'i-lucide-plus' },
  { id: 'toggleTheme' as const, label: 'Toggle theme', icon: 'i-lucide-moon' },
]
const base: PaletteInput = {
  mode: 'all',
  query: '',
  notes,
  hits: [],
  recent: ['roadmap', 'gone', 'guides/onboarding'],
  tags: [['process', 3], ['people', 1]],
  commands,
  vaults: [{ id: 'handbook', name: 'Handbook' }, { id: 'neomind', name: 'neomind' }],
}
const items = (over: Partial<PaletteInput>) => paletteItems({ ...base, ...over })

describe('availableCommands', () => {
  const solo = { readOnly: false, lockable: false, team: false, admin: false, canAddVault: true }

  it('gives Lock now only with a lock, and Invite people only to team admins', () => {
    expect(availableCommands(solo)).not.toContain('lock')
    expect(availableCommands({ ...solo, lockable: true })).toContain('lock')
    expect(availableCommands({ ...solo, team: true, canAddVault: false })).not.toContain('invite')
    expect(availableCommands({ ...solo, team: true, canAddVault: false })).not.toContain('addVault')
    expect(availableCommands({ ...solo, team: true, admin: true })).toContain('invite')
  })

  it('has no Snapshot now on a vault without Git (a phone\'s own)', () => {
    expect(availableCommands(solo)).toContain('snapshot')
    expect(availableCommands({ ...solo, git: false })).not.toContain('snapshot')
  })

  it('has no New note on a read-only vault', () => {
    expect(availableCommands({ ...solo, readOnly: true })).not.toContain('newNote')
    expect(availableCommands(solo)[0]).toBe('newNote')
  })
})

describe('paletteItems', () => {
  it('opens on the recent notes that still exist, then commands', () => {
    expect(items({}).map(i => i.group)).toEqual(['recent', 'recent', 'commands', 'commands'])
    expect(items({})[1]).toMatchObject({ id: 'guides/onboarding', label: 'Onboarding' })
  })

  it('matches titles and paths at once, then adds body hits with their snippet', () => {
    expect(items({ query: 'guides/' }).filter(i => i.kind === 'note')).toHaveLength(2)
    const found = items({ query: 'pair', hits: [{ id: 'guides/onboarding', title: 'Onboarding', snippet: '…Pair with a teammate…' }] })
    expect(found[0]).toMatchObject({ kind: 'note', group: 'notes', snippet: '…Pair with a teammate…' })
    // A hit the client already has keeps one row.
    expect(items({ query: 'road', hits: [{ id: 'roadmap', title: 'Roadmap' }] }).filter(i => i.kind === 'note')).toHaveLength(1)
    // A hit for a note the list does not know (yet) is left out.
    expect(items({ query: 'zz', hits: [{ id: 'new', title: 'New' }] })).toEqual([])
  })

  it('lists tags with counts and matching commands', () => {
    expect(items({ query: '#proc' }).find(i => i.kind === 'tag')).toEqual({ kind: 'tag', group: 'tags', tag: 'process', count: 3 })
    expect(items({ query: 'theme' })).toEqual([{ kind: 'command', group: 'commands', command: 'toggleTheme', label: 'Toggle theme', icon: 'i-lucide-moon' }])
  })

  it('lists only commands after ">"', () => {
    expect(items({ query: '>' }).every(i => i.kind === 'command')).toBe(true)
    expect(items({ query: '> theme' }).map(i => i.kind === 'command' && i.command)).toEqual(['toggleTheme'])
  })

  it('offers "Create note" in the quick switcher when no title matches', () => {
    expect(items({ mode: 'notes', query: ' zzz idea ' }).at(-1)).toEqual({ kind: 'create', group: 'create', title: 'zzz idea' })
    expect(items({ mode: 'notes', query: 'roadmap' }).some(i => i.kind === 'create')).toBe(false)
    expect(items({ mode: 'link', query: 'zzz' }).some(i => i.kind === 'create')).toBe(false)
    expect(items({ mode: 'notes', query: 'theme' }).some(i => i.kind === 'command')).toBe(false)
  })

  it('falls back to every note when nothing was opened yet', () => {
    expect(items({ mode: 'link', recent: [] })).toHaveLength(4)
  })

  it('lists matching vault files under Attachments, after the notes, in the link picker only (card A3)', () => {
    const attachments = [
      { path: 'attachments/spec.pdf', size: 1 },
      { path: 'attachments/roadmap.png', size: 1 },
      { path: 'trips/photo.png', size: 1 },
      { path: 'archive/photo.png', size: 1 },
    ]
    expect(items({ mode: 'link', query: 'spe', attachments })).toEqual([
      { kind: 'attachment', group: 'attachments', path: 'attachments/spec.pdf', label: 'spec.pdf' },
    ])
    // A file named like a note: the note under Notes first, the file under Attachments only
    // (what it inserts, with its extension: `attachmentLink`).
    expect(items({ mode: 'link', query: 'roadmap', attachments }).map(i => [i.group, i.kind === 'attachment' ? i.path : i.kind === 'note' && i.id])).toEqual([
      ['notes', 'roadmap'],
      ['attachments', 'attachments/roadmap.png'],
    ])
    expect(items({ mode: 'link', query: 'photo', attachments }).map(i => i.kind === 'attachment' && i.label)).toEqual(['photo.png', 'photo.png'])
    // A note link block's picker gets no files (CommandPalette passes none): notes only.
    expect(items({ mode: 'link', query: 'roadmap' }).map(i => i.kind)).toEqual(['note'])
    expect(items({ mode: 'notes', query: 'spe', attachments })).toEqual([{ kind: 'create', group: 'create', title: 'spe' }])
    expect(items({ query: 'spe', attachments }).some(i => i.kind === 'attachment')).toBe(false)
    expect(items({ mode: 'link', attachments }).some(i => i.kind === 'attachment')).toBe(false)
  })

  it('filters vaults by name', () => {
    expect(items({ mode: 'vaults', query: 'NEO' })).toEqual([{ kind: 'vault', group: 'vaults', vault: 'neomind', label: 'neomind' }])
  })

  it('groups remote vaults under their server, after this computer\'s (RS5)', () => {
    const dedibox = { id: 'dedibox', name: 'Dedibox' }
    const vaults = [
      { id: 'handbook', name: 'Handbook' },
      { id: 'dedibox~notes', name: 'Notes', server: dedibox, status: 'offline' as const },
      { id: 'neomind', name: 'neomind' },
    ]
    const list = items({ mode: 'vaults', vaults })
    expect(list.map(i => i.kind === 'vault' && i.vault)).toEqual(['handbook', 'neomind', 'dedibox~notes'])
    expect(list.map(groupKey)).toEqual(['vaults', 'vaults', 'vaults:dedibox'])
    expect(list[2]).toMatchObject({ server: dedibox, status: 'offline' })
    // The server's name finds its vaults.
    expect(items({ mode: 'vaults', vaults, query: 'dedi' }).map(i => i.kind === 'vault' && i.vault)).toEqual(['dedibox~notes'])
  })
})

describe('template mode (PRD-049)', () => {
  const templates = [{ path: 'templates/Meeting.md', name: 'Meeting' }, { path: 'templates/work/Bug.md', name: 'Bug' }]

  it('lists the templates by file name, filtered on their path as typed', () => {
    expect(items({ mode: 'template', templates })).toEqual([
      { kind: 'template', group: 'templates', path: 'templates/Meeting.md', label: 'Meeting' },
      { kind: 'template', group: 'templates', path: 'templates/work/Bug.md', label: 'Bug' },
    ])
    expect(items({ mode: 'template', templates, query: 'WORK/' }).map(i => i.kind === 'template' && i.label)).toEqual(['Bug'])
  })

  it('has no row without a match or a template, and never a note or a command', () => {
    expect(items({ mode: 'template', templates, query: 'roadmap' })).toEqual([])
    expect(items({ mode: 'template' })).toEqual([])
  })
})

describe('file mode (/embed, PRD-048 decision 6)', () => {
  const attachments = [
    { path: 'assets/diagram.png', size: 1 },
    { path: 'attachments/root.pdf', size: 1 },
    { path: 'projects/attachments/plan-diagram.png', size: 1 },
    { path: 'projects/cover.png', size: 1 },
    { path: 'projects/deep/attachments/x.png', size: 1 },
  ]
  const paths = (over: Partial<PaletteInput>) => items({ mode: 'file', attachments, ...over }).map(i => i.kind === 'attachment' && i.path)

  it('lists the note\'s folder and its attachments/ first, then the rest by path', () => {
    expect(paths({ near: 'projects' })).toEqual([
      'projects/attachments/plan-diagram.png',
      'projects/cover.png',
      'assets/diagram.png',
      'attachments/root.pdf',
      'projects/deep/attachments/x.png',
    ])
    // A root note: the vault's `attachments/` first.
    expect(paths({ near: '' })[0]).toBe('attachments/root.pdf')
  })

  it('matches fuzzily on the name and the path, as typed in any case', () => {
    expect(paths({ near: 'projects', query: 'DIAG' })).toEqual(['projects/attachments/plan-diagram.png', 'assets/diagram.png'])
    expect(paths({ near: 'notes', query: 'diag' })).toEqual(['assets/diagram.png', 'projects/attachments/plan-diagram.png'])
    expect(paths({ query: 'prjcvr' })).toEqual(['projects/cover.png'])
    expect(paths({ query: 'zzz' })).toEqual([])
  })

  it('names a file by its name, with its path', () => {
    expect(items({ mode: 'file', attachments, query: 'cover' })).toEqual([{ kind: 'attachment', group: 'attachments', path: 'projects/cover.png', label: 'cover.png' }])
  })
})

describe('folder mode (Move to…, PRD-047)', () => {
  const folders = folderPaths(['guides/onboarding', 'guides/deep/x', 'roadmap', 'archive/2026/a'], ['empty', 'guides'])
  const paths = (over: Partial<PaletteInput>) => items({ mode: 'folder', folders, rootLabel: 'Vault root', ...over })
    .map(i => i.kind === 'folder' && (i.root ? '/' : i.path))

  it('lists every folder once, by path', () => {
    expect(folders).toEqual(['archive', 'archive/2026', 'empty', 'guides', 'guides/deep'])
    expect(parentFolder('guides/deep/x')).toBe('guides/deep')
    expect(parentFolder('roadmap')).toBe('')
  })

  it('offers the vault root first, never where the item already is', () => {
    expect(paths({ moving: { path: 'guides/onboarding', folder: false } })).toEqual(['/', 'archive', 'archive/2026', 'empty', 'guides/deep'])
    expect(paths({ moving: { path: 'roadmap', folder: false } })).toEqual(['archive', 'archive/2026', 'empty', 'guides', 'guides/deep'])
  })

  it('leaves out a folder itself and everything inside it', () => {
    expect(paths({ moving: { path: 'guides', folder: true } })).toEqual(['archive', 'archive/2026', 'empty'])
    expect(paths({ moving: { path: 'archive/2026', folder: true } })).toEqual(['/', 'empty', 'guides', 'guides/deep'])
    // `guides` is not inside `guide` (segments, not a prefix).
    expect(items({ mode: 'folder', folders: ['guide', 'guides'], rootLabel: 'Vault root', moving: { path: 'guide', folder: true } })
      .map(i => i.kind === 'folder' && i.path)).toEqual(['guides'])
  })

  it('filters on the path as typed, the root on its label', () => {
    expect(paths({ query: 'DEEP', moving: { path: 'roadmap', folder: false } })).toEqual(['guides/deep'])
    expect(paths({ query: 'root', moving: { path: 'guides/onboarding', folder: false } })).toEqual(['/'])
  })

  it('makes the first content root the vault root, and offers nothing outside it (Q4)', () => {
    const folders = folderPaths(['docs/a', 'docs/sub/b', 'src/c'])
    const list = items({ mode: 'folder', folders, roots: ['docs'], rootLabel: 'Vault root', moving: { path: 'docs/sub/b', folder: false } })
    expect(list).toEqual([
      { kind: 'folder', group: 'folders', path: 'docs', label: 'Vault root', root: true },
    ])
    expect(items({ mode: 'folder', folders, roots: ['docs'], rootLabel: 'Vault root', moving: { path: 'docs/a', folder: false } })
      .map(i => i.kind === 'folder' && i.path)).toEqual(['docs/sub'])
  })

  it('offers the folders of every content root, the others by their own path', () => {
    const folders = folderPaths(['docs/a', 'docs/sub/b', 'notes/c', 'notes/deep/d', 'src/e', 'notes-old/f'])
    const list = items({ mode: 'folder', folders, roots: ['docs', 'notes'], rootLabel: 'Vault root', moving: { path: 'docs/sub/b', folder: false } })
    expect(list.map(i => i.kind === 'folder' && (i.root ? `/${i.path}` : i.path))).toEqual(['/docs', 'notes', 'notes/deep'])
    // A note at the top of the second root: that root is where it is, the first one is not.
    expect(items({ mode: 'folder', folders, roots: ['docs', 'notes'], rootLabel: 'Vault root', moving: { path: 'notes/c', folder: false } })
      .map(i => i.kind === 'folder' && i.path)).toEqual(['docs', 'docs/sub', 'notes/deep'])
  })
})

describe('moveTarget (Move to… and the tree drop, PRD-047 M3)', () => {
  const folder = { path: 'guides', folder: true }
  it('refuses the item itself, its folder and a folder inside it, on segments', () => {
    expect(moveTarget('guides', folder)).toBe(false)
    expect(moveTarget('guides/deep', folder)).toBe(false)
    expect(moveTarget('', folder)).toBe(false)
    expect(moveTarget('guides-old', folder)).toBe(true)
    expect(moveTarget('archive', folder)).toBe(true)
  })

  it('refuses a note\'s own folder only', () => {
    expect(moveTarget('guides', { path: 'guides/a', folder: false })).toBe(false)
    expect(moveTarget('', { path: 'guides/a', folder: false })).toBe(true)
    expect(moveTarget('guides/deep', { path: 'guides/a', folder: false })).toBe(true)
  })

  it('keeps to the content roots when the vault has some', () => {
    expect(moveTarget('docs/sub', { path: 'docs/a', folder: false }, ['docs'])).toBe(true)
    expect(moveTarget('src', { path: 'docs/a', folder: false }, ['docs'])).toBe(false)
    expect(moveTarget('', { path: 'docs/sub/a', folder: false }, ['docs'])).toBe(false)
  })
})

describe('pushRecent', () => {
  it('moves a note to the front once, keeping 20', () => {
    expect(pushRecent(['a', 'b', 'c'], 'b')).toEqual(['b', 'a', 'c'])
    expect(pushRecent(Array.from({ length: 20 }, (_, i) => `n${i}`), 'x')).toHaveLength(20)
  })
})
