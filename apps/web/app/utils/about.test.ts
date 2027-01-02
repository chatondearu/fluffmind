import { describe, expect, it } from 'vitest'

import { licenceGroups, parseLicences, privacyUrl, sourceUrl } from './about'

describe('about', () => {
  it('links the policy in the app language', () => {
    expect(privacyUrl('en')).toBe('https://chatondearu.github.io/fluffmind/docs/privacy')
    expect(privacyUrl('fr')).toBe('https://chatondearu.github.io/fluffmind/docs/fr/privacy')
  })

  it('refuses an answer that is not the list, and groups it in order', () => {
    expect(parseLicences('<!DOCTYPE html>')).toBeNull()
    expect(parseLicences(null)).toBeNull()
    const pkg = (kind: string, name: string) => ({ kind, name, version: '1', license: 'MIT', source: '', texts: [] })
    const list = parseLicences({ packages: [pkg('npm', 'vue'), pkg('crate', 'axum')], texts: [] })!
    expect(licenceGroups(list).map(g => [g.kind, g.packages.length])).toEqual([['crate', 1], ['npm', 1]])
  })

  it('links web pages only', () => {
    expect(sourceUrl('git+https://github.com/vuejs/core.git')).toBe('https://github.com/vuejs/core')
    expect(sourceUrl('git://github.com/o/r')).toBe('https://github.com/o/r')
    expect(sourceUrl('vuejs/core')).toBeNull()
    expect(sourceUrl('javascript:alert(1)')).toBeNull()
  })
})
