import { describe, expect, it } from 'vitest'

import type { NoteSummary } from './vault-types'

import { buildVaultTree, isSpecialFolder, prefixNoteId, sanitizeFolderQuery } from './vault-tree'

function note(id: string, title = id, frontmatter: Record<string, unknown> = {}): NoteSummary {
  return {
    id,
    title,
    frontmatter,
  }
}

describe('buildVaultTree', () => {
  it('builds nested folders and root pages', () => {
    const tree = buildVaultTree([
      note('welcome', 'Welcome'),
      note('projets/roadmap', 'Roadmap'),
      note('projets/specs', 'Specs'),
      note('inbox', 'Inbox'),
    ])

    expect(tree.map(node => node.name)).toEqual(['projets', 'inbox', 'welcome'])

    const projets = tree.find(node => node.name === 'projets')
    expect(projets?.kind).toBe('folder')
    expect(projets?.children.map(child => child.name)).toEqual(['roadmap', 'specs'])
    expect(projets?.children[0]?.href).toBe('/notes/projets/roadmap')
  })

  it('links a kanban board to its note, never to /boards/ (UI-7: its redirect looped)', () => {
    const tree = buildVaultTree([
      note('boards/sprint', 'Sprint', { 'kanban-plugin': 'board' }),
    ])

    const sprint = tree.find(node => node.name === 'boards')?.children[0]
    expect(sprint?.href).toBe('/notes/boards/sprint')
    expect(sprint?.board).toBe(true)
  })

  it('includes explicit empty folders from markers', () => {
    const tree = buildVaultTree(
      [note('projets/roadmap', 'Roadmap')],
      ['projets', 'archive'],
    )

    expect(tree.map(node => node.name)).toEqual(['archive', 'projets'])
    const archive = tree.find(node => node.name === 'archive')
    expect(archive?.kind).toBe('folder')
    expect(archive?.children).toEqual([])
  })
})

describe('sanitizeFolderQuery', () => {
  it('accepts valid folder paths', () => {
    expect(sanitizeFolderQuery('projets')).toBe('projets')
    expect(sanitizeFolderQuery('/projets/docs/')).toBe('projets/docs')
  })

  it('rejects unsafe paths', () => {
    expect(sanitizeFolderQuery('../etc')).toBeNull()
    expect(sanitizeFolderQuery('projets/..')).toBeNull()
  })
})

describe('prefixNoteId', () => {
  describe('attachment files and special folders (MR2)', () => {
    const files = [
      { path: 'projects/attachments/a.png', size: 1200 },
      { path: 'attachments/b.pdf', size: 40 },
      { path: 'notes.txt.png', size: 5 },
    ]
    const names = (nodes: ReturnType<typeof buildVaultTree>) => nodes.map(n => `${n.kind}:${n.name}`)

    it('shows files with their full name and size, and folders that hold only files', () => {
      const tree = buildVaultTree([note('projects/plan'), note('intro')], [], files)
      expect(names(tree)).toEqual(['folder:attachments', 'folder:projects', 'page:intro', 'file:notes.txt.png'])
      const projects = tree.find(n => n.name === 'projects')!
      expect(names(projects.children)).toEqual(['folder:attachments', 'page:plan'])
      const a = projects.children[0]!.children[0]!
      expect(a).toMatchObject({ kind: 'file', name: 'a.png', path: 'projects/attachments/a.png', size: 1200 })
    })

    it('sorts files with the notes of their folder, by name', () => {
      const tree = buildVaultTree([note('b'), note('d')], [], [{ path: 'a.png', size: 1 }, { path: 'c.png', size: 1 }])
      expect(names(tree)).toEqual(['file:a.png', 'page:b', 'file:c.png', 'page:d'])
    })

    it('shows HTML pages as their own rows, with the files (ADR-033)', () => {
      const tree = buildVaultTree([note('site/intro')], [], [{ path: 'site/a.png', size: 1 }], { show: true }, [{ path: 'site/demo.html', size: 9 }])
      expect(names(tree[0]!.children)).toEqual(['file:a.png', 'html:demo.html', 'page:intro'])
      expect(tree[0]!.children[1]).toMatchObject({ path: 'site/demo.html', size: 9 })
    })

    it('keeps a note and a file of the same name as two rows', () => {
      const tree = buildVaultTree([note('a.png')], [], [{ path: 'a.png', size: 1 }])
      expect(tree).toHaveLength(2)
    })

    it('hides the special folders and their content, never a folder that holds one', () => {
      const tree = buildVaultTree(
        [note('projects/plan'), note('templates/daily'), note('projects/attachments/readme')],
        ['empty', 'projects/attachments', 'templates'],
        [...files, { path: 'only/attachments/c.png', size: 1 }],
        { show: false, templates: 'templates' },
      )
      expect(names(tree)).toEqual(['folder:empty', 'folder:only', 'folder:projects', 'file:notes.txt.png'])
      // `projects` and `only` stay: they take "New note here" even with nothing else in them.
      expect(names(tree.find(n => n.name === 'projects')!.children)).toEqual(['page:plan'])
      expect(tree.find(n => n.name === 'only')!.children).toEqual([])
    })

    it('shows them by default, and with no templates folder only attachments are special', () => {
      expect(names(buildVaultTree([note('templates/daily')], [], [], { show: true, templates: 'templates' }))).toEqual(['folder:templates'])
      expect(names(buildVaultTree([note('templates/daily')], [], [], { show: false }))).toEqual(['folder:templates'])
    })

    it('knows a special folder by any segment named attachments, or the templates folder', () => {
      expect(isSpecialFolder('a/attachments')).toBe(true)
      expect(isSpecialFolder('a/attachments/deep')).toBe(true)
      expect(isSpecialFolder('attachments-old')).toBe(false)
      expect(isSpecialFolder('templates')).toBe(false)
      expect(isSpecialFolder('templates', 'templates')).toBe(true)
      expect(isSpecialFolder('docs/templates', 'docs/templates')).toBe(true)
      expect(isSpecialFolder('templates-2', 'templates')).toBe(false)
    })
  })

  it('prefixes slug with folder', () => {
    expect(prefixNoteId('my-note', 'projets')).toBe('projets/my-note')
    expect(prefixNoteId('my-note', null)).toBe('my-note')
  })
})
