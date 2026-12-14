import { describe, expect, it } from 'vitest'

import wikilinkTable from './fixtures/wikilink-resolution.json'
import { closeTab, defaultNoteId, movedTo, moveTabs, movesWith, noteTags, openTab, otherPaneInVault, renameTab, resolveWikilink, tagColor, vaultTags } from './shell'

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

  it('adds the body tags after the frontmatter ones, case kept, once each', () => {
    expect(noteTags({ frontmatter: { tags: ['b', 'a'] }, tags: ['home', 'a', 'Home'] })).toEqual(['b', 'a', 'home', 'Home'])
    expect(noteTags({ frontmatter: {}, tags: ['ui'] })).toEqual(['ui'])
    expect(vaultTags([{ frontmatter: { tags: 'x' }, tags: ['x', 'y'] }, { frontmatter: {}, tags: ['y'] }])).toEqual([['y', 2], ['x', 1]])
  })

  it('gives a name the same colour every time (the prototype hash)', () => {
    expect(tagColor('process')).toBe(tagColor('process'))
    expect(['gray', 'orange', 'yellow', 'green', 'blue', 'purple', 'pink', 'red']).toContain(tagColor('handbook'))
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

  // The binary's link rewrite (`relink.rs`) runs the same table with its port of this rule and
  // the index's (ADR-028 § 2): the drift between them is pinned there.
  it.each(wikilinkTable.cases)('$case', (row) => {
    const from = 'from' in row ? row.from : undefined
    expect(resolveWikilink(row.target, wikilinkTable.notes, from)).toBe(row.spa)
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

  it('moves the tabs of a note or of every note under a folder (ADR-028 § 7)', () => {
    const tabs = { list: ['guides/a', 'guides-old/b', 'guides/sub/c', 'guides'], active: 2 }
    expect(moveTabs(tabs, 'guides', 'archive/guides', true)).toEqual({ list: ['archive/guides/a', 'guides-old/b', 'archive/guides/sub/c', 'guides'], active: 2 })
    // A note named like the folder moves alone.
    expect(moveTabs(tabs, 'guides', 'g', false)).toEqual({ list: ['guides/a', 'guides-old/b', 'guides/sub/c', 'g'], active: 2 })
    // A case-only rename (a case-insensitive file system) still follows.
    expect(moveTabs(tabs, 'guides', 'Guides', true).list).toEqual(['Guides/a', 'guides-old/b', 'Guides/sub/c', 'guides'])
    // A deleted folder closes its notes' tabs.
    expect(moveTabs(tabs, 'guides', null, true)).toEqual({ list: ['guides-old/b', 'guides'], active: 0 })
    expect(moveTabs(tabs, 'nothing', 'x', true)).toBe(tabs)
    expect(movesWith('guides/a', 'guides', true)).toBe(true)
    expect(movesWith('guides', 'guides', true)).toBe(false)
    expect(movedTo('guides/sub/c', 'guides', 'x/y')).toBe('x/y/sub/c')
  })
})
