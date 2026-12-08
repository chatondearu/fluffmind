import { describe, expect, it } from 'vitest'

import { closeTab, defaultNoteId, noteTags, noteTitle, openTab, otherPaneInVault, renameTab, resolveWikilink, tagColor, vaultTags } from './shell'

describe('otherPaneInVault', () => {
  it('looks at the split from the left pane and at the route from the right one', () => {
    expect(otherPaneInVault('a', 0, 'a', 'a', 'x')).toBe(true)
    expect(otherPaneInVault('a', 0, 'a', 'b', 'x')).toBe(false)
    expect(otherPaneInVault('a', 0, 'a', 'a', null)).toBe(false)
    expect(otherPaneInVault('a', 1, 'a', 'a', 'x')).toBe(true)
    expect(otherPaneInVault('a', 1, 'b', 'a', 'x')).toBe(false)
  })
})

describe('tags', () => {
  it('reads a list or one value, counts and ranks them', () => {
    expect(noteTags({ frontmatter: { tags: ['a', 'b', 'a'] } })).toEqual(['a', 'b'])
    expect(noteTags({ frontmatter: { tags: 'solo' } })).toEqual(['solo'])
    expect(noteTags({ frontmatter: {} })).toEqual([])
    const notes = [{ frontmatter: { tags: ['process', 'people'] } }, { frontmatter: { tags: ['process'] } }, { frontmatter: { tags: ['decision'] } }]
    expect(vaultTags(notes)).toEqual([['process', 2], ['decision', 1], ['people', 1]])
  })

  it('gives a name the same colour every time (the prototype hash)', () => {
    expect(tagColor('process')).toBe(tagColor('process'))
    expect(['gray', 'orange', 'yellow', 'green', 'blue', 'purple', 'pink', 'red']).toContain(tagColor('handbook'))
  })
})

describe('noteTitle', () => {
  it('names a board after its file, other notes after their heading', () => {
    expect(noteTitle({ id: 'boards/sprint-board', title: 'Todo', frontmatter: { 'kanban-plugin': 'basic' } })).toBe('sprint-board')
    expect(noteTitle({ id: 'roadmap', title: 'Roadmap', frontmatter: {} })).toBe('Roadmap')
  })
})

describe('defaultNoteId', () => {
  it('prefers the last note, then index, then the shallowest folder index, then the first', () => {
    expect(defaultNoteId(['index', 'roadmap'], 'roadmap')).toBe('roadmap')
    expect(defaultNoteId(['index', 'roadmap'], 'gone')).toBe('index')
    expect(defaultNoteId(['memory/decisions-log', 'memory/index', 'a/b/index'])).toBe('memory/index')
    expect(defaultNoteId(['b', 'a'])).toBe('a')
    expect(defaultNoteId([])).toBeNull()
  })
})

describe('resolveWikilink', () => {
  const notes = [{ id: 'guides/onboarding', title: 'Onboarding' }, { id: 'roadmap', title: 'Roadmap' }]
  it('matches an id, a file name or a title, else nothing', () => {
    expect(resolveWikilink('guides/onboarding', notes)).toBe('guides/onboarding')
    expect(resolveWikilink('Onboarding', notes)).toBe('guides/onboarding')
    expect(resolveWikilink('roadmap.md', notes)).toBe('roadmap')
    expect(resolveWikilink('glossary', notes)).toBeNull()
  })
})

describe('tabs', () => {
  it('opens, replaces, focuses and closes tabs', () => {
    let tabs = openTab({ list: [], active: 0 }, 'a', false)
    expect(tabs).toEqual({ list: ['a'], active: 0 })
    tabs = openTab(tabs, 'b', true)
    expect(tabs).toEqual({ list: ['a', 'b'], active: 1 })
    tabs = openTab(tabs, 'c', false)
    expect(tabs).toEqual({ list: ['a', 'c'], active: 1 })
    tabs = openTab(tabs, 'a', false)
    expect(tabs).toEqual({ list: ['a', 'c'], active: 0 })
    expect(closeTab({ list: ['a', 'c'], active: 1 }, 1)).toEqual({ list: ['a'], active: 0 })
    expect(closeTab({ list: ['a', 'b', 'c'], active: 0 }, 2)).toEqual({ list: ['a', 'b'], active: 0 })
    expect(renameTab({ list: ['a', 'b'], active: 1 }, 'a', 'x')).toEqual({ list: ['x', 'b'], active: 1 })
    expect(renameTab({ list: ['a', 'b'], active: 1 }, 'b', null)).toEqual({ list: ['a'], active: 0 })
  })
})
