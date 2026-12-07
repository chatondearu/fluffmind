// Keeps the epic checklist, status.json and the tests in step (no silent deferral).
import { readdirSync, readFileSync } from 'node:fs'
import path from 'node:path'
import { expect, items, test } from './parity'

const EPIC = path.join(__dirname, '../../foam/board/epic-ui-redesign.md')

function checklist () {
  const md = readFileSync(EPIC, 'utf8')
  const section = md.split('## Definition of done = prototype parity')[1].split('\n## ')[0]
  return section.split('\n').filter(l => /^- \[[ x]\]/.test(l)).map(l => ({
    line: l,
    id: /^- \[[ x]\] `([a-z]+\.[a-z0-9-]+)`/.exec(l)?.[1],
    ticked: l.startsWith('- [x]'),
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

test('meta: every status.json item has exactly one test', () => {
  test.skip(test.info().project.name !== 'prototype', 'repository check, once per run')
  const ids = readdirSync(__dirname).filter(f => f.endsWith('.spec.ts'))
    .flatMap(f => [...readFileSync(path.join(__dirname, f), 'utf8').matchAll(/item\('([^']+)'/g)].map(m => m[1]))
  expect(ids.sort()).toEqual(Object.keys(items).sort())
})
