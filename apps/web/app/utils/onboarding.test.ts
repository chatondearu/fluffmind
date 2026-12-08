import { describe, expect, it } from 'vitest'
import { defaultVaultPath, isSshRepoUrl, vaultIdFor } from './onboarding'

describe('isSshRepoUrl', () => {
  it('tells a deploy-key URL from a public one', () => {
    expect(isSshRepoUrl(' git@github.com:o/r.git')).toBe(true)
    expect(isSshRepoUrl('ssh://git@github.com/o/r')).toBe(true)
    expect(isSshRepoUrl('https://github.com/o/r')).toBe(false)
    expect(isSshRepoUrl('')).toBe(false)
  })
})

describe('vaultIdFor', () => {
  it('slugs the name and skips taken ids', () => {
    expect(vaultIdFor('Research', [])).toBe('research')
    expect(vaultIdFor('  Équipe & Co ', [])).toBe('equipe-co')
    expect(vaultIdFor('Research', ['research', 'research-2'])).toBe('research-3')
    expect(vaultIdFor('日本', [])).toBe('vault')
  })
})

describe('defaultVaultPath', () => {
  it('goes next to the first vault', () => {
    expect(defaultVaultPath(['/srv/vaults/handbook/', '/x/y'], 'research')).toBe('/srv/vaults/research')
    expect(defaultVaultPath(['C:\\notes\\handbook'], 'research')).toBe('C:\\notes\\research')
    expect(defaultVaultPath(['handbook'], 'research')).toBe('research')
    expect(defaultVaultPath([], 'research')).toBeNull()
  })
})
