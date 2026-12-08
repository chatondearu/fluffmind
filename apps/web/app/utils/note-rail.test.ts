import { describe, expect, it } from 'vitest'

import { backlinkContext, localGraphLayout, uniqueOutgoing } from './note-rail'

const resolve = (target: string) => ({ 'guides/onboarding': 'guides/onboarding', 'onboarding': 'guides/onboarding', 'roadmap': 'roadmap' } as Record<string, string>)[target] ?? null

describe('note rail', () => {
  it('shows the line of a backlink that links here', () => {
    const ada = '---\ntags: [people]\n---\n# Ada\n\nOwns [[guides/onboarding]]. Reviews [[decisions/adr-002-rust-core]].'
    expect(backlinkContext(ada, 'guides/onboarding', resolve)).toBe('Owns guides/onboarding. Reviews decisions/adr-002-rust-core.')
    // The line as written, links shown as their target (the prototype's rail).
    expect(backlinkContext('# Index\n\n- [[roadmap]]\n- [[onboarding|Start]] for new people', 'guides/onboarding', resolve)).toBe('- onboarding for new people')
    expect(backlinkContext('# Index\n\n`[[roadmap]]` only', 'guides/onboarding', resolve)).toBe('')
  })

  it('lists each outgoing link once', () => {
    const links = [
      { target: 'roadmap', resolvedId: 'roadmap' },
      { target: 'glossary', resolvedId: null },
      { target: 'Roadmap', resolvedId: 'roadmap' },
      { target: 'Glossary', resolvedId: null },
    ]
    expect(uniqueOutgoing(links).map(l => l.target)).toEqual(['roadmap', 'glossary'])
  })

  it('puts the neighbours around the note, the first on top', () => {
    const [top, right] = localGraphLayout(['a', 'b', 'c', 'd'])
    expect(top).toEqual({ id: 'a', x: 138, y: 30 })
    expect(right).toEqual({ id: 'b', x: 218, y: 100 })
  })
})
