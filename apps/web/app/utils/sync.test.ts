import { describe, expect, it } from 'vitest'

import en from '../../i18n/en.json'
import fr from '../../i18n/fr.json'
import type { ModuleField, ModuleInfo } from './modules'
import type { RunStatus, SyncTarget } from './sync'
import { keyReady, newTargetId, snapshotTone, syncNowOn, syncRights, syncSummary, targetBody, targetKinds, targetTone, targetValues, twoWaySource, vaultFileLink } from './sync'

function target(id: string, status: RunStatus, extra: Partial<SyncTarget> = {}, conflicts = 0): SyncTarget {
  return { id, kind: 'webdav', mode: 'backup', interval: 5, encrypt: false, settings: {}, secrets: {}, status: { status, summary: { conflicts } }, ...extra }
}

describe('status summary', () => {
  it('gives each run status a tone', () => {
    expect(targetTone(target('a', 'never').status)).toBe('off')
    expect(targetTone(target('a', 'ok').status)).toBe('ok')
    expect(targetTone(target('a', 'ok', {}, 2).status)).toBe('warn')
    expect(targetTone(target('a', 'dry-run').status)).toBe('warn')
    expect(targetTone(target('a', 'paused').status)).toBe('warn')
    for (const s of ['error', 'signed-out', 'forbidden'] as const)
      expect(targetTone(target('a', s).status)).toBe('error')
  })

  it('keeps the Git snapshot tones the sidebar always had', () => {
    expect(snapshotTone(undefined)).toBe('off')
    expect(snapshotTone({ mode: 'off', status: 'clean' })).toBe('off')
    expect(snapshotTone({ mode: 'commit', status: 'unavailable' })).toBe('off')
    expect(snapshotTone({ mode: 'commit', status: 'clean' })).toBe('ok')
    expect(snapshotTone({ mode: 'commit', status: 'pending' })).toBe('warn')
    expect(snapshotTone({ mode: 'sync', status: 'diverged' })).toBe('error')
    expect(snapshotTone({ mode: 'sync', status: 'foreign-writer' })).toBe('warn')
  })

  it('says Git alone without a target, else what needs a person first', () => {
    expect(syncSummary('warn', [])).toEqual({ tone: 'warn', label: 'git', conflicts: 0 })
    expect(syncSummary('ok', [target('a', 'ok')])).toEqual({ tone: 'ok', label: 'synced', conflicts: 0 })
    expect(syncSummary('off', [target('a', 'ok', {}, 3), target('b', 'ok', {}, 1)])).toEqual({ tone: 'warn', label: 'conflicts', conflicts: 4 })
    expect(syncSummary('ok', [target('a', 'ok', {}, 3), target('b', 'paused')]).label).toBe('waiting')
    expect(syncSummary('ok', [target('a', 'paused'), target('b', 'signed-out')])).toMatchObject({ tone: 'error', label: 'attention' })
    // Conflicts count whatever the last run's status.
    expect(syncSummary('ok', [target('a', 'error', {}, 2)]).conflicts).toBe(2)
    // Targets fine but Git failing: Git's words, its tone.
    expect(syncSummary('error', [target('a', 'ok')])).toEqual({ tone: 'error', label: 'git', conflicts: 0 })
  })
})

describe('one two-way source (B3a)', () => {
  it('finds GitHub, Git sync, or another sync target', () => {
    const sync = target('nas', 'ok', { mode: 'sync' })
    const backup = target('b2', 'ok')
    expect(twoWaySource({ github: true, git: 'commit' }, [])).toEqual({ kind: 'github' })
    expect(twoWaySource({ github: false, git: 'sync' }, [])).toEqual({ kind: 'git' })
    expect(twoWaySource({ github: false, git: 'commit' }, [backup, sync])).toEqual({ kind: 'target', id: 'nas' })
    // A target is not its own other source; backups never count.
    expect(twoWaySource({ github: false, git: 'commit' }, [backup, sync], 'nas')).toBeNull()
    expect(twoWaySource({ github: false, git: 'off' }, [backup])).toBeNull()
  })

  it('offers the sync modules on for the vault only', () => {
    const base = { network: true, schema: [], i18nPrefix: 'x', scope: 'vault' as const, instance: true }
    const modules: ModuleInfo[] = [
      { ...base, id: 'webdav', sync: true, vaults: { notes: true } },
      { ...base, id: 's3', sync: true, vaults: { notes: false } },
      { ...base, id: 'other', sync: false, vaults: { notes: true } },
      { ...base, id: 'off', sync: true, instance: false, vaults: { notes: true } },
    ]
    expect(targetKinds(modules, 'notes').map(m => m.id)).toEqual(['webdav'])
  })
})

describe('syncNowOn', () => {
  const git = { mode: 'commit', status: 'pending' }
  it('is a button for a writer with Git snapshots on', () => {
    expect(syncNowOn('git', git, true)).toBe(true)
  })
  it('keeps the link for a reader', () => {
    expect(syncNowOn('git', git, false)).toBe(false)
  })
  it('keeps the link when Git is off or unavailable', () => {
    expect(syncNowOn('git', { mode: 'off', status: 'off' }, true)).toBe(false)
    expect(syncNowOn('git', { mode: 'commit', status: 'unavailable' }, true)).toBe(false)
    expect(syncNowOn('git', undefined, true)).toBe(false)
  })
  it('keeps the link while the row shows a sync-target summary', () => {
    const summary = syncSummary('ok', [target('a', 'ok', {}, 1)])
    expect(summary.label).toBe('conflicts')
    expect(syncNowOn(summary.label, git, true)).toBe(false)
  })
})

describe('role gating (Q6a)', () => {
  it('shows status to writers and up, the form to owners, nothing on a remote vault', () => {
    expect(syncRights('read', false)).toEqual({ see: false, run: false, configure: false, confirm: false })
    expect(syncRights('write', false)).toEqual({ see: true, run: true, configure: false, confirm: true })
    expect(syncRights('owner', false)).toEqual({ see: true, run: true, configure: true, confirm: true })
    expect(syncRights('owner', true).see).toBe(false)
    expect(syncRights(undefined, false).see).toBe(false)
  })
})

describe('target form', () => {
  const schema: ModuleField[] = [
    { name: 'url', type: 'url', required: true, label: 'u' },
    { name: 'folder', type: 'string', required: false, label: 'f' },
    { name: 'port', type: 'int', required: false, label: 'p' },
    { name: 'pathStyle', type: 'bool', required: false, label: 'b' },
    { name: 'password', type: 'secret', required: true, label: 's' },
  ]

  it('types settings by the schema and sends only typed secrets', () => {
    expect(targetBody(schema, { url: ' https://dav.example/ ', folder: '', port: '8443', password: 'pw' })).toEqual({
      settings: { url: 'https://dav.example/', port: 8443, pathStyle: false },
      secrets: { password: 'pw' },
    })
    // An emptied field that was saved is removed; an empty secret keeps the stored one.
    // Untouched fields of a saved target are left out (no default sneaks in).
    expect(targetBody(schema, { url: 'https://x/', folder: '', password: '' }, { url: 'https://x/', folder: 'Notes' })).toEqual({
      settings: { url: 'https://x/', folder: null },
      secrets: {},
    })
  })

  it('reads a saved target back into the form, never a secret', () => {
    expect(targetValues(schema, { url: 'https://x/', port: 80, pathStyle: true, password: 'leak' })).toEqual({ url: 'https://x/', port: '80', pathStyle: true })
  })

  it('names a new target after its kind', () => {
    expect(newTargetId('webdav', [])).toBe('webdav')
    expect(newTargetId('webdav', ['webdav', 'webdav-2'])).toBe('webdav-3')
  })

  it('opens a conflict copy as a note or a file', () => {
    expect(vaultFileLink('notes', 'ideas.conflict-nas-20261214-101500.md')).toBe('/v/notes/n/ideas.conflict-nas-20261214-101500')
    expect(vaultFileLink('notes', 'a b/photo.conflict-nas-1.png')).toBe('/v/notes/f/a%20b/photo.conflict-nas-1.png')
  })

  it('has every sync string in English and French', () => {
    const keys = (o: object, prefix = ''): string[] => Object.entries(o).flatMap(([k, v]) =>
      typeof v === 'object' ? keys(v, `${prefix}${k}.`) : [`${prefix}${k}`])
    const pick = (m: Record<string, Record<string, object>>) => [...keys(m.settings!.sync!), ...keys(m.sync!.summary!, 'summary.')].sort()
    expect(pick(fr as never)).toEqual(pick(en as never))
  })
})

describe('keyReady', () => {
  const key = { recipient: 'age1x', secret: '', saved: false, imported: false, held: false }
  it('needs a key', () => {
    expect(keyReady({ ...key, recipient: null, held: true })).toBe(false)
  })
  it('needs "I saved this key" for a key just created', () => {
    expect(keyReady({ ...key, secret: 'AGE-SECRET-KEY-1x' })).toBe(false)
    expect(keyReady({ ...key, secret: 'AGE-SECRET-KEY-1x', held: true })).toBe(false)
    expect(keyReady({ ...key, secret: 'AGE-SECRET-KEY-1x', saved: true })).toBe(true)
  })
  it('takes an imported key at once', () => {
    expect(keyReady({ ...key, imported: true })).toBe(true)
  })
  it('asks again for a key this form neither created nor imported (a reload, a remount)', () => {
    expect(keyReady(key)).toBe(false)
    expect(keyReady({ ...key, held: true })).toBe(true)
  })
})
