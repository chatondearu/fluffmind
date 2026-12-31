import { describe, expect, it } from 'vitest'

import en from '../../i18n/en.json'
import fr from '../../i18n/fr.json'
import { showsGit } from './platform'

describe('showsGit', () => {
  it('keeps Git everywhere outside the Android app', () => {
    expect(showsGit(undefined, {})).toBe(true)
    expect(showsGit({}, {})).toBe(true)
  })
  it('hides it for the phone\'s own vaults, not for a remote server\'s', () => {
    expect(showsGit({ android: true }, {})).toBe(false)
    expect(showsGit({ android: true }, undefined)).toBe(false)
    expect(showsGit({ android: true }, { server: { id: 's' } })).toBe(true)
  })
})

/** Every message path under `tree`. */
function paths(tree: object, prefix = ''): string[] {
  return Object.entries(tree).flatMap(([key, value]) =>
    typeof value === 'object' ? paths(value as object, `${prefix}${key}.`) : [`${prefix}${key}`])
}

/** Every message under `tree`, without its keys (`thisComputer` names one). */
function texts(tree: object): string[] {
  return Object.values(tree).flatMap(value =>
    typeof value === 'object' ? texts(value as object) : [String(value)])
}

describe('phone messages', () => {
  it('each replaces a message of the app, in both languages, without naming a computer or Git', () => {
    const all = new Set(paths(en))
    const phone = paths(en.phone)
    expect(phone.filter(key => !all.has(key))).toEqual([])
    expect(paths(fr.phone).sort()).toEqual([...phone].sort())
    for (const [messages, words] of [[en.phone, /computer|\bGit\b/i], [fr.phone, /ordinateur|\bGit\b/i]] as const)
      expect(texts(messages).filter(text => words.test(text))).toEqual([])
  })
})
