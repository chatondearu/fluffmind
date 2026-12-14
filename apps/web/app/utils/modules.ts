/** A built-in module's settings field (ADR-031 § 1; `label` and `help` are i18n keys). */
export interface ModuleField {
  name: string
  type: 'string' | 'url' | 'int' | 'enum' | 'bool' | 'secret'
  required: boolean
  default?: string
  options?: string[]
  label: string
  help?: string
}

/** A module as `GET /api/modules` answers it: `vaults` maps each vault the caller reads to on/off. */
export interface ModuleInfo {
  id: string
  scope: 'instance' | 'vault'
  network: boolean
  schema: ModuleField[]
  i18nPrefix: string
  instance: boolean
  vaults: Record<string, boolean>
  /** A sync backend: a target kind of the Synchronisation tab (absent from an older binary). */
  sync?: boolean
}

/** A settings value as the form edits it; a secret's is only what is typed, never the stored one. */
export type ModuleValue = string | boolean

/** The `<input type>` of a text field. */
export function inputType(field: ModuleField): string {
  return { url: 'url', int: 'number', secret: 'password' }[field.type as string] ?? 'text'
}

/** Why module switches are read-only for an admin or owner (an i18n key under `settings.modules`). */
export type ModulesRefusal = 'notEditable' | 'openInstance' | null

/**
 * The refusal read from `GET /api/admin/vaults` (its answer, or the error it threw): an open
 * instance (`FLUFFMIND_ALLOW_OPEN`) answers 403 to every config edit, a `--vault` server
 * `editable: false` (409 on a switch). Any other failure leaves the switches on: the server
 * still answers each one.
 */
export function modulesRefusal(answer: { editable: boolean } | null, error?: unknown): ModulesRefusal {
  if ((error as { statusCode?: number } | undefined)?.statusCode === 403) return 'openInstance'
  return answer?.editable === false ? 'notEditable' : null
}

/** The modules a vault's Modules tab lists: vault modules the instance allows, on that vault. */
export function vaultModules(modules: ModuleInfo[], vault: string): ModuleInfo[] {
  return modules.filter(m => m.scope === 'vault' && m.instance && vault in m.vaults)
}
