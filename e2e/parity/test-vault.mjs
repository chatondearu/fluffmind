// Writes the prototype's fake data (prototypes/ui-redesign/data.js) out as a real test vault,
// so the `app` target serves the same notes as the prototype (README.md § Targets):
//
//   node e2e/parity/test-vault.mjs <out dir> [vault id]
//   fluffmind serve --data-dir <out dir>/data
//
// <out dir>/vaults/<id>/<note>.md per prototype vault (Handbook, neomind, Archive) and
// <out dir>/data/fluffmind.toml declaring them, Handbook first (a solo instance serves the
// first vault). With a vault id, that vault alone (one-vault.spec.ts). Archive is read-only in the team shape through a `read` grant (data.js
// `grants`), which instances.mjs sets through the API: fluffmind.toml has no such field.
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import vm from 'node:vm'

const here = path.dirname(fileURLToPath(import.meta.url))
const [out, only] = process.argv.slice(2)
if (!out) {
  console.error('usage: node e2e/parity/test-vault.mjs <out dir> [vault id]')
  process.exit(2)
}

const context = { window: {} }
vm.runInNewContext(readFileSync(path.join(here, '../../prototypes/ui-redesign/data.js'), 'utf8'), context)
const vaults = context.window.FM_DATA.vaults.filter(v => !only || v.id === only)
assert.ok(vaults.length, `no vault ${only} in data.js`)

const root = path.resolve(out)
rmSync(root, { recursive: true, force: true })
const toml = ['# UI parity test vault, written by e2e/parity/test-vault.mjs. Do not edit.']
for (const vault of vaults) {
  const dir = path.join(root, 'vaults', vault.id)
  for (const [id, markdown] of Object.entries(vault.notes)) {
    const file = path.join(dir, `${id}.md`)
    mkdirSync(path.dirname(file), { recursive: true })
    writeFileSync(file, markdown.endsWith('\n') ? markdown : `${markdown}\n`)
  }
  const written = readdirSync(dir, { recursive: true }).filter(f => String(f).endsWith('.md'))
  assert.equal(written.length, Object.keys(vault.notes).length, `vault ${vault.id}: every note written`)
  toml.push('', '[[vaults]]', `id = ${JSON.stringify(vault.id)}`, `name = ${JSON.stringify(vault.name)}`, `path = ${JSON.stringify(dir)}`)
  if (vault.id === 'handbook') {
    // The prototype's Handbook commits snapshots (settings.vault). Its own repository: the
    // binary never inits one inside an enclosing work tree, and this folder sits in ours.
    const init = spawnSync('git', ['init', '-q', dir], { stdio: 'inherit' })
    if (init.status === 0)
      toml.push('git = "commit"')
  }
}
mkdirSync(path.join(root, 'data'), { recursive: true })
writeFileSync(path.join(root, 'data', 'fluffmind.toml'), `${toml.join('\n')}\n`)
console.log(`test vault: ${vaults.map(v => `${v.id} (${Object.keys(v.notes).length} notes)`).join(', ')} in ${root}`)
