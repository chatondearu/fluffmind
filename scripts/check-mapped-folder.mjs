#!/usr/bin/env node
/**
 * PR check `mapped-folder` (PRD-052 § 3, ADR-034, card agents-9). Once the base branch maps a
 * folder to a Fluffmind vault (`.fluffmind.toml`), the files under it move through Fluffmind
 * (`fluffmind note …`), never in a pull request: a PR whose net diff touches that folder fails.
 *
 * - The mapping is the **base** commit's, never the PR's: a PR cannot move or drop `folder` to let
 *   itself through. No mapping file on the base: pass. A `folder` the CLI refuses fails.
 * - The net diff is `<merge-base>..<head>` (a change then its revert is no change); renames count
 *   on both sides. Only the path `.fluffmind.toml` itself is exempt.
 * - The label `docs-through-pr` lets a PR through only when its latest `labeled` event was made by
 *   the repository owner (read from the issue events API with the workflow's read-only token).
 *   It covers the PR while it stays on, later commits included.
 *
 * Usage: node scripts/check-mapped-folder.mjs <base commit or ref> [<head>]
 * (CI passes `origin/<base branch>`: the event's base sha is stale on a `labeled` or `reopened`.)
 * Env (only read when the label is needed): GITHUB_REPOSITORY, PR_NUMBER, REPO_OWNER,
 * GITHUB_TOKEN, GITHUB_API_URL.
 */
import { execFileSync } from 'node:child_process'
import process from 'node:process'
import { pathToFileURL } from 'node:url'

export const MAPPING_FILE = '.fluffmind.toml'
export const LABEL = 'docs-through-pr'

const git = (cwd, args) => execFileSync('git', args, { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] })

/** A TOML string value (basic or literal, an optional trailing comment); throws on anything else. */
function tomlString(value) {
  const basic = /^"((?:[^"\\]|\\.)*)"\s*(?:#.*)?$/.exec(value)
  if (basic)
    return JSON.parse(`"${basic[1]}"`)
  const literal = /^'([^']*)'\s*(?:#.*)?$/.exec(value)
  if (literal)
    return literal[1]
  throw new Error('`folder` must be a string')
}

/** The mapped folder of a `.fluffmind.toml`, no trailing `/` (`''`: the vault root, as the CLI). */
export function mappedFolder(text) {
  let folder
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim()
    // A table header ends the top-level keys, where `folder` lives.
    if (line.startsWith('['))
      break
    const key = /^(?:folder|"folder"|'folder')\s*=\s*(.*)$/.exec(line)
    if (!key)
      continue
    if (folder !== undefined)
      throw new Error('`folder` is set twice')
    folder = tomlString(key[1])
  }
  folder = (folder ?? '').replace(/\/+$/, '')
  // The CLI's `check_id`: a folder it refuses would match nothing here and let every PR through.
  if (folder !== '' && (folder.startsWith('/') || /[\\\0]/.test(folder) || folder.split('/').some(s => s === '' || s.startsWith('.'))))
    throw new Error(`\`folder\` ${JSON.stringify(folder)} must be a vault-relative path: no leading /, no backslash, no segment starting with a dot`)
  return folder
}

/** The base commit's mapping file text, or `null` when it has none. */
export function baseMapping(cwd, base) {
  git(cwd, ['rev-parse', '--verify', '--quiet', `${base}^{commit}`])
  const entry = git(cwd, ['ls-tree', base, '--', MAPPING_FILE]).trim()
  if (!entry)
    return null
  const [mode, type, sha] = entry.split(/\s+/)
  if (type !== 'blob' || mode === '120000')
    throw new Error(`${MAPPING_FILE} on the base is not a regular file`)
  return git(cwd, ['cat-file', 'blob', sha])
}

/** Paths the PR changes, from the merge base: renames as a delete plus an add. */
export function changedFiles(cwd, base, head) {
  const mergeBase = git(cwd, ['merge-base', base, head]).trim()
  return git(cwd, ['diff', '--name-only', '--no-renames', '-z', mergeBase, head]).split('\0').filter(Boolean)
}

/** Changed paths under the folder (any case: a case-insensitive clone sees one folder). */
export function offending(files, folder) {
  const dir = folder.toLowerCase()
  return files.filter((file) => {
    if (file === MAPPING_FILE)
      return false
    const path = file.toLowerCase()
    return dir === '' || path === dir || path.startsWith(`${dir}/`)
  })
}

/** The label's state from the PR's issue events (oldest first): `absent`, `owner` or `other`. */
export function labelState(events, owner) {
  const last = events
    .filter(e => (e.event === 'labeled' || e.event === 'unlabeled') && e.label?.name === LABEL)
    .at(-1)
  if (!last || last.event === 'unlabeled')
    return { state: 'absent' }
  const actor = last.actor?.login ?? ''
  return { state: actor.toLowerCase() === owner.toLowerCase() ? 'owner' : 'other', actor }
}

/** Every issue event of the PR, oldest first. */
export async function fetchEvents({ api, repo, pr, token }) {
  const events = []
  for (let page = 1; ; page++) {
    const res = await fetch(`${api}/repos/${repo}/issues/${pr}/events?per_page=100&page=${page}`, {
      headers: { 'accept': 'application/vnd.github+json', 'authorization': `Bearer ${token}`, 'x-github-api-version': '2022-11-28' },
      signal: AbortSignal.timeout(20_000),
    })
    if (!res.ok)
      throw new Error(`issue events: HTTP ${res.status}`)
    const batch = await res.json()
    events.push(...batch)
    if (batch.length < 100)
      return events
  }
}

/**
 * The check: `{ ok, lines }`. `labelEvents` is called only when the PR touches the folder.
 */
export async function check({ cwd, base, head, owner, labelEvents }) {
  const text = baseMapping(cwd, base)
  if (text === null)
    return { ok: true, lines: [`mapped-folder: the base has no ${MAPPING_FILE}: nothing to check.`] }
  const folder = mappedFolder(text)
  const where = folder === '' ? 'the repository (folder = "", the vault root)' : `\`${folder}/\``
  const bad = offending(changedFiles(cwd, base, head), folder)
  if (bad.length === 0)
    return { ok: true, lines: [`mapped-folder: no change under ${where}.`] }
  const lines = [
    `mapped-folder: this PR changes files under ${where}, which the base branch maps to a Fluffmind vault (${MAPPING_FILE}):`,
    ...bad.map(f => `  ${f}`),
    'Cards and docs there move through Fluffmind (`fluffmind note …`), never in a PR: drop these changes from the PR.',
  ]
  let label
  try {
    label = labelState(await labelEvents(), owner)
  }
  catch (error) {
    return { ok: false, lines: [...lines, `Label ${LABEL} not checked: ${error.message}.`] }
  }
  if (label.state === 'owner')
    return { ok: true, lines: [...lines, `Label ${LABEL} added by the repository owner (${label.actor}): let through.`] }
  if (label.state === 'other')
    return { ok: false, lines: [...lines, `${LABEL}: label ignored: not added by the owner (added by ${label.actor}).`] }
  return { ok: false, lines: [...lines, `Only the repository owner can let one PR through, with the label ${LABEL}.`] }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [base, head = 'HEAD'] = process.argv.slice(2)
  const env = process.env
  try {
    if (!base)
      throw new Error('usage: node scripts/check-mapped-folder.mjs <base commit or ref> [<head>]')
    const result = await check({
      cwd: process.cwd(),
      base,
      head,
      owner: env.REPO_OWNER ?? '',
      labelEvents: () => {
        if (!env.GITHUB_REPOSITORY || !env.PR_NUMBER || !env.GITHUB_TOKEN || !env.REPO_OWNER)
          throw new Error('it needs GITHUB_REPOSITORY, PR_NUMBER, REPO_OWNER and GITHUB_TOKEN')
        return fetchEvents({ api: env.GITHUB_API_URL ?? 'https://api.github.com', repo: env.GITHUB_REPOSITORY, pr: env.PR_NUMBER, token: env.GITHUB_TOKEN })
      },
    })
    console.log(result.lines.join('\n'))
    process.exitCode = result.ok ? 0 : 1
  }
  catch (error) {
    console.log(`mapped-folder: ${error.message}`)
    process.exitCode = 1
  }
}
