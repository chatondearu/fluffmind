// node --test scripts/licences.test.mjs
import assert from 'node:assert/strict'
import { test } from 'node:test'

import { assemble, checkGradle, crateClosure, GRADLE, packageDir } from './licences.mjs'

test('only what is linked: no dev or build dependency, none of our crates', () => {
  const dep = (pkg, kind) => ({ pkg, dep_kinds: [{ kind }] })
  const metadata = {
    resolve: {
      root: 'app',
      nodes: [
        { id: 'app', deps: [dep('server', null), dep('tempfile', 'dev')] },
        { id: 'server', deps: [dep('serde', null), dep('cc', 'build')] },
        { id: 'serde', deps: [] },
        { id: 'tempfile', deps: [] },
        { id: 'cc', deps: [] },
      ],
    },
    packages: ['app', 'server', 'serde', 'tempfile', 'cc']
      .map(id => ({ id, source: ['app', 'server'].includes(id) ? null : 'registry' })),
  }
  assert.deepEqual(crateClosure(metadata).map(p => p.id), ['serde'])
})

test('the package folder of a bundled module', () => {
  assert.equal(packageDir('/r/node_modules/.pnpm/vue@3/node_modules/vue/dist/vue.js'), '/r/node_modules/.pnpm/vue@3/node_modules/vue')
  assert.equal(packageDir('\0/r/node_modules/.pnpm/a/node_modules/@unocss/reset/tailwind.css?used'), '/r/node_modules/.pnpm/a/node_modules/@unocss/reset')
  assert.equal(packageDir('/r/packages/kanban/src/index.ts'), null)
  assert.equal(packageDir('/r/node_modules/.cache/x.js'), null)
})

test('one copy of a text, and a standard one where a package ships none', () => {
  const apache = `Apache License\n Version 2.0, January 2004\n${'x'.repeat(9000)}`
  const entry = (name, license, texts) => ({ kind: 'crate', name, version: '1', license, source: 's', texts })
  const { packages, texts } = assemble([
    entry('b', 'Apache-2.0', [apache]),
    entry('a', 'MIT OR Apache-2.0', []),
    entry('c', 'MIT', []),
    entry('b', 'Apache-2.0', [apache]),
    entry('d', 'MPL-2.0', []),
    { ...entry('e', 'MIT', []), notices: ['A notice'] },
  ])
  // A notice is no licence: the standard text still comes, the notice after it.
  const [licence, notice] = packages[4].texts.map(i => texts[i])
  assert.match(licence, /^MIT License/)
  assert.equal(notice, 'A notice')
  assert.deepEqual(packages.map(p => p.name), ['a', 'b', 'c', 'd', 'e'])
  assert.deepEqual(packages[0].texts, packages[1].texts)
  assert.match(texts[packages[2].texts[0]], /^MIT License\n\nCopyright \(c\) the c authors/)
  assert.deepEqual(packages[3].texts, [])
  assert.equal(texts.length, 4)
})

test('the Gradle list is held to the build', () => {
  const tree = GRADLE.map(g => `+--- ${g.name}:1.0`).join('\n')
  checkGradle(`releaseRuntimeClasspath\n${tree}\n|    \\--- org.jetbrains:annotations:13.0 (*)\n`)
  assert.throws(() => checkGradle(`${tree}\n\\--- com.example:tracker:1.0`), /com\.example:tracker/)
})
