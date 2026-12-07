// Vault-scoped note URLs `/v/<vault>/n/<note>` (PRD-043). The vault segment is the
// last one visited; UI-3 (vault switcher) gives it meaning beyond the URL.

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

/** Note ids keep their `/` as path segments; each segment is encoded (`#`, `?`, `%`, spaces). */
export function notePath(vault: string, id: string) {
  return `/v/${encodeURIComponent(vault)}/n/${id.split('/').map(encodeURIComponent).join('/')}`
}
