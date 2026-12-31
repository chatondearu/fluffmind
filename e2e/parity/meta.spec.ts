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
    // first-load.spec.ts, one-vault.spec.ts, github.spec.ts, remote.spec.ts, attachments.spec.ts,
    // tree-move.spec.ts, tree-long-names.spec.ts, frontmatter-save.spec.ts, source-view.spec.ts and
    // wikilinks.spec.ts, wikilink-paths.spec.ts, markdown-note-links.spec.ts, html-pages.spec.ts and
    // git-identity.spec.ts, history.spec.ts, trash.spec.ts, loopback.spec.ts, export-import.spec.ts
    // and android-ui.spec.ts hold no item: they
    // skip the prototype, which has no API, no row menu, no source view or no such links (all but
    // first-load also need PARITY_APP_BIN for their instances). sync.spec.ts also needs the WebDAV
    // container (FLUFFMIND_TEST_WEBDAV_URL).
    .filter(f => f.endsWith('.spec.ts') && !['meta.spec.ts', 'screens.spec.ts', 'first-load.spec.ts', 'one-vault.spec.ts', 'github.spec.ts', 'remote.spec.ts', 'attachments.spec.ts', 'tree-move.spec.ts', 'tree-long-names.spec.ts', 'frontmatter-save.spec.ts', 'source-view.spec.ts', 'sync.spec.ts', 'welcome.spec.ts', 'wikilinks.spec.ts', 'wikilink-paths.spec.ts', 'markdown-note-links.spec.ts', 'html-pages.spec.ts', 'git-identity.spec.ts', 'history.spec.ts', 'trash.spec.ts', 'loopback.spec.ts', 'export-import.spec.ts', 'android-ui.spec.ts'].includes(f))
    .filter(f => /test\.(?:skip|fixme|fail)\s*\(/.test(readFileSync(path.join(__dirname, f), 'utf8')))
  expect(offenders).toEqual([])
})

/** `item('id', …, { part: 'x' })` calls of the spec files: `id` or `id#part`, one per test. */
function itemTests (sources: string[]) {
  return sources.flatMap(src => [...src.matchAll(/item\('([^']+)'[^\n]*/g)].map((m) => {
    const part = /part: '([^']+)'/.exec(m[0])?.[1]
    return part ? `${m[1]}#${part}` : m[1]!
  }))
}

/** Items without exactly one test: one plain test, or two or more tests with distinct parts. */
function badItemTests (tests: string[], ids: string[]) {
  const byId = new Map<string, string[]>()
  for (const t of tests) {
    const id = t.split('#')[0]!
    byId.set(id, [...byId.get(id) ?? [], t])
  }
  const ok = (list: string[]) => list.length === 1
    ? !list[0]!.includes('#')
    : list.length > 1 && list.every(t => t.includes('#')) && new Set(list).size === list.length
  return [
    ...ids.filter(id => !ok(byId.get(id) ?? [])),
    ...[...byId.keys()].filter(id => !ids.includes(id)),
  ].sort()
}

test('meta: every status.json item has exactly one test (or one per shape part)', () => {
  test.skip(test.info().project.name !== 'prototype', 'repository check, once per run')
  const sources = readdirSync(__dirname).filter(f => f.endsWith('.spec.ts') && f !== 'meta.spec.ts')
    .map(f => readFileSync(path.join(__dirname, f), 'utf8'))
  expect(badItemTests(itemTests(sources), Object.keys(items))).toEqual([])
})

test('meta: a split item has distinct parts and no plain test next to them', () => {
  const ids = ['a.one', 'b.two']
  expect(badItemTests(['a.one', 'b.two#solo', 'b.two#team'], ids)).toEqual([])
  expect(badItemTests(['a.one', 'a.one', 'b.two'], ids)).toEqual(['a.one'])
  expect(badItemTests(['a.one', 'b.two', 'b.two#team'], ids)).toEqual(['b.two'])
  expect(badItemTests(['a.one', 'b.two#solo', 'b.two#solo'], ids)).toEqual(['b.two'])
  expect(badItemTests(['a.one'], ids)).toEqual(['b.two'])
  expect(badItemTests(['a.one', 'b.two', 'c.three'], ids)).toEqual(['c.three'])
  expect(itemTests([`test(...item('b.two', 'x', { part: 'solo' }), async () => {})\ntest(...item('a.one', 'y'), …)`]))
    .toEqual(['b.two#solo', 'a.one'])
})
