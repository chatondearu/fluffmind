// Keeps the epic checklist, status.json and the tests in step (no silent deferral).
import { readdirSync, readFileSync } from 'node:fs'
import path from 'node:path'
import { expect, items, shapeGate, test } from './parity'

const EPIC = path.join(__dirname, '../../foam/board/epic-ui-redesign.md')

function checklist () {
  const md = readFileSync(EPIC, 'utf8')
  const section = md.split('## Definition of done = prototype parity')[1].split('\n## ')[0]
  return section.split('\n').filter(l => /^- \[[ x]\]/.test(l)).map(l => ({
    line: l,
    id: /^- \[[ x]\] `([a-z]+\.[a-z0-9-]+)`/.exec(l)?.[1],
    ticked: l.startsWith('- [x]'),
    // The first `→ UI-N` names the owning card (later ones, e.g. "components: UI-2", do not).
    slice: /→ UI-(\d+)/.exec(l)?.[1],
  }))
}

test('meta: every parity checklist item names its test id, and every id is in status.json', () => {
  test.skip(test.info().project.name !== 'prototype', 'repository check, once per run')
  const rows = checklist()
  expect(rows.filter(r => !r.id).map(r => r.line)).toEqual([])
  expect(rows.map(r => r.id).sort()).toEqual(Object.keys(items).sort())
})

test('meta: a ticked checklist item is done in status.json, and the other way round', () => {
  test.skip(test.info().project.name !== 'prototype', 'repository check, once per run')
  const mismatch = checklist().filter(r => r.ticked !== items[r.id!]?.done).map(r => r.id)
  expect(mismatch).toEqual([])
})

test('meta: each checklist item\'s card in status.json is the slice its line names (→ UI-N)', () => {
  test.skip(test.info().project.name !== 'prototype', 'repository check, once per run')
  const rows = checklist()
  expect(rows.filter(r => !r.slice).map(r => r.line)).toEqual([])
  const mismatch = rows.filter(r => !items[r.id!]?.card.startsWith(`ui-redesign-${r.slice}-`))
    .map(r => `${r.id}: → UI-${r.slice}, status.json ${items[r.id!]?.card}`)
  expect(mismatch).toEqual([])
})

test('meta: on the app, a done item whose instance shape does not match fails, only a not-done one skips', () => {
  const solo = { name: 'app', mode: 'solo', lock: 'none' } as const
  expect(() => shapeGate({ mode: 'team' }, true, solo)).toThrow(/done in status\.json/)
  expect(() => shapeGate({ mode: 'solo', lock: 'pin' }, true, solo)).toThrow(/needs lock "pin"/)
  expect(shapeGate({ mode: 'team' }, false, solo)).toMatch(/needs a team instance/)
  expect(shapeGate({ mode: 'solo' }, true, solo)).toBeNull()
  expect(shapeGate({}, true, solo)).toBeNull()
})

test('meta: with a team instance in the run, team tests run there (signed in) and nowhere else', () => {
  const solo = { name: 'app', mode: 'solo', lock: 'none' } as const
  const team = { name: 'app-team', mode: 'team', lock: 'users' } as const
  const run = [solo, team]
  // A team test with no lock is a signed-in member of the team instance.
  expect(shapeGate({ mode: 'team' }, true, team, run)).toBeNull()
  expect(shapeGate({ mode: 'team', lock: 'users' }, true, team, run)).toBeNull()
  // On the other instance it skips, done or not: the team instance runs it.
  expect(shapeGate({ mode: 'team' }, true, solo, run)).toBe('runs on the app-team instance')
  // Solo and shape-less tests stay on the solo instance.
  expect(shapeGate({}, true, team, run)).toBe('runs on the app instance')
  expect(shapeGate({ mode: 'solo' }, true, solo, run)).toBeNull()
  // A shape no instance of the run has still fails once done.
  expect(() => shapeGate({ mode: 'solo', lock: 'pin' }, true, team, run)).toThrow(/no app instance of this run/)
  expect(shapeGate({ mode: 'solo', lock: 'pin' }, false, team, run)).toMatch(/needs a solo instance/)
})

test('meta: item tests never skip on their own (the shape gate is the only way out)', () => {
  test.skip(test.info().project.name !== 'prototype', 'repository check, once per run')
  const offenders = readdirSync(__dirname)
    .filter(f => f.endsWith('.spec.ts') && f !== 'meta.spec.ts' && f !== 'screens.spec.ts')
    .filter(f => /test\.(?:skip|fixme|fail)\s*\(/.test(readFileSync(path.join(__dirname, f), 'utf8')))
  expect(offenders).toEqual([])
})

test('meta: every status.json item has exactly one test', () => {
  test.skip(test.info().project.name !== 'prototype', 'repository check, once per run')
  const ids = readdirSync(__dirname).filter(f => f.endsWith('.spec.ts'))
    .flatMap(f => [...readFileSync(path.join(__dirname, f), 'utf8').matchAll(/item\('([^']+)'/g)].map(m => m[1]))
  expect(ids.sort()).toEqual(Object.keys(items).sort())
})
