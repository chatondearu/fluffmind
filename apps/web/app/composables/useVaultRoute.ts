// Vault-scoped note URLs `/v/<vault>/n/<note>` (PRD-043). The vault segment is the
// last one visited; the vault switcher (UI-3) moves between them.

/** Current vault id: the route's, else the last one visited, else `default`. */
export function useVaultId() {
  const route = useRoute()
  const last = useState('vault-id', () => 'default')
  return computed(() => {
    const vault = route.params.vault
    return typeof vault === 'string' && vault ? vault : last.value
  })
}

/** Remembers the vault of a `/v/<vault>/…` page for links built outside it. */
export function rememberVaultId(vault: string) {
  useState('vault-id', () => 'default').value = vault
}

function encodeId(id: string) {
  return id.split('/').map(encodeURIComponent).join('/')
}

/** Note ids keep their `/` as path segments; each segment is encoded (`#`, `?`, `%`, spaces). */
export function notePath(vault: string, id: string) {
  return `/v/${encodeURIComponent(vault)}/n/${encodeId(id)}`
}

/** A tag's view, `/v/<vault>/tag/<tag>` (UI-4). */
export function tagPath(vault: string, tag: string) {
  return `/v/${encodeURIComponent(vault)}/tag/${encodeURIComponent(tag)}`
}

/**
 * A UI API call on one vault: `/api/<path>?vault=<id>` (PRD-044 UI-3). Every call names its
 * vault, so a save started on one page never lands in the vault of the next one.
 */
export function vaultApi(vault: string, path: string) {
  return `/api/${path}${path.includes('?') ? '&' : '?'}vault=${encodeURIComponent(vault)}`
}

/** `vaultApi` for one note (`notes/<id>`). */
export function noteApi(vault: string, id: string) {
  return vaultApi(vault, `notes/${encodeId(id)}`)
}
