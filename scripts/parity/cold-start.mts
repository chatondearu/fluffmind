/**
 * Cold start (PLAN-043 R2a): generates a vault of N notes, then times
 * - the Rust core from process spawn to the first `GET …/notes` answer;
 * - the Node index (`buildVaultIndex`) on the same vault, in-process.
 *
 * Usage (after `cargo build --release -p fluffmind-server`):
 *   pnpm --filter @fluffmind/web exec tsx ../../scripts/parity/cold-start.mts [binary] [notes]
 */
import { spawn } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { buildVaultIndex } from '../../apps/web/server/vault/index.ts'

const repo = resolve(dirname(fileURLToPath(import.meta.url)), '../..')
const binary = resolve(process.argv[2] ?? join(repo, 'target/release/fluffmind'))
const count = Number(process.argv[3] ?? 5000)
const port = 18_788

const vault = mkdtempSync(join(tmpdir(), 'fluffmind-cold-'))
try {
  for (let i = 0; i < count; i++) {
    const dir = join(vault, `folder-${i % 50}`)
    mkdirSync(dir, { recursive: true })
    writeFileSync(
      join(dir, `note-${i}.md`),
      `---\ntags: [t${i % 7}, generated]\ndate: 2024-01-${String((i % 28) + 1).padStart(2, '0')}\n---\n`
      + `# Note ${i}\n\nSee [[note-${(i + 1) % count}]], [[note-${(i * 7) % count}|seven]] and [[missing-${i}]].\n\n`
      + 'Lorem ipsum dolor sit amet, consectetur adipiscing elit. '.repeat(10),
    )
  }

  const started = performance.now()
  const child = spawn(binary, ['serve', '--vault', vault, '--port', String(port)], { stdio: 'ignore' })
  let notes = 0
  try {
    for (;;) {
      const response = await fetch(`http://127.0.0.1:${port}/core/v1/vaults/default/notes`).catch(() => undefined)
      if (response?.ok) {
        notes = ((await response.json()) as { notes: unknown[] }).notes.length
        break
      }
      if (child.exitCode !== null) throw new Error(`${binary} exited with ${child.exitCode}`)
      await new Promise(r => setTimeout(r, 5))
    }
  }
  finally {
    child.kill()
  }
  console.log(`rust: ${notes} notes, spawn → first list ${Math.round(performance.now() - started)} ms`)

  const nodeStarted = performance.now()
  const index = await buildVaultIndex(vault)
  console.log(`node: ${index.notes.size} notes, buildVaultIndex ${Math.round(performance.now() - nodeStarted)} ms`)
}
finally {
  rmSync(vault, { recursive: true, force: true })
}
