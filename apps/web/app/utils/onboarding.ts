// Onboarding (PRD-044 UI-8): the new vault's id and its default folder.

/** A vault id for `name` (`a-z`, `0-9`, `-`), not one of `taken`: `research`, `research-2`, … */
export function vaultIdFor(name: string, taken: string[]): string {
  const base = name
    .normalize('NFKD')
    .replace(/[̀-ͯ]/g, '')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 60) || 'vault'
  const used = new Set(taken)
  let id = base
  for (let i = 2; used.has(id); i++) id = `${base}-${i}`
  return id
}

/**
 * The welcome banner's folder (PRD-044 decision 9): the vault's path when the banner shows, else
 * null. Only for whoever may add vaults (D2.3), until dismissed in this browser (D2.2), and only
 * for a vault `GET /api/admin/vaults` lists (`entries` null: refused, e.g. an open instance).
 */
export function welcomeFolder(o: { canAddVault: boolean, dismissed: boolean, vault: string, entries: { id: string, path: string }[] | null }): string | null {
  if (!o.canAddVault || o.dismissed) return null
  return o.entries?.find(e => e.id === o.vault)?.path ?? null
}

/** A repository URL reached over SSH (a deploy key), not a public `https://` one. */
export function isSshRepoUrl(url: string): boolean {
  return /^(?:git@|ssh:\/\/)/.test(url.trim())
}

/**
 * Where a new vault goes when no folder is typed: next to the first vault's folder (paths as
 * `fluffmind.toml` writes them, `/` or `\`). Null without a vault to go next to.
 */
export function defaultVaultPath(paths: string[], id: string): string | null {
  const first = paths[0]?.replace(/[\\/]+$/, '')
  if (!first) return null
  const cut = Math.max(first.lastIndexOf('/'), first.lastIndexOf('\\'))
  if (cut < 0) return id
  return `${first.slice(0, cut + 1)}${id}`
}
