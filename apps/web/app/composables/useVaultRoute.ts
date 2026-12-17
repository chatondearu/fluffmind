// Vault-scoped note URLs `/v/<vault>/n/<note>` (PRD-043). The vault segment is the
// last one visited; the vault switcher (UI-3) moves between them.

/**
 * Current vault id: the route's, else the last one visited, else the session's first vault
 * (`loadVaults`); empty until that list is known. No fixed fallback: a vault-less page
 * (`/`, `/settings/…`) must never call a vault the session does not have.
 */
export function useVaultId() {
  const route = useRoute()
  const last = useState('vault-id', () => '')
  return computed(() => {
    const vault = route.params.vault
    return typeof vault === 'string' && vault ? vault : last.value || firstVaultId()
  })
}

/** Remembers the vault of a `/v/<vault>/…` page for links built outside it. */
export function rememberVaultId(vault: string) {
  useState('vault-id', () => '').value = vault
}

function encodeId(id: string) {
  return id.split('/').map(encodeURIComponent).join('/')
}

/** Note ids keep their `/` as path segments; each segment is encoded (`#`, `?`, `%`, spaces). */
export function notePath(vault: string, id: string) {
  return `/v/${encodeURIComponent(vault)}/n/${encodeId(id)}`
}

/** An attachment shown in the app, `/v/<vault>/f/<path>` (card media-5), encoded as a note id. */
export function filePath(vault: string, path: string) {
  return `/v/${encodeURIComponent(vault)}/f/${encodeId(path)}`
}

/** An HTML page shown in its sandboxed frame, `/v/<vault>/p/<path>` (ADR-033). */
export function htmlPagePath(vault: string, path: string) {
  return `/v/${encodeURIComponent(vault)}/p/${encodeId(path)}`
}

/** The raw HTML page, the frame's `src` (`GET /api/pages/<path>`). */
export function htmlPageApi(vault: string, path: string) {
  return vaultApi(vault, `pages/${encodeId(path)}`)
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

/** `vaultApi` for one folder (`folders/<path>`): `PATCH` moves it, `DELETE` removes it. */
export function folderApi(vault: string, path: string) {
  return vaultApi(vault, `folders/${encodeId(path)}`)
}

/** The templates of a vault (PRD-049 D12), or the text of one; these name it in the path. */
export function templatesApi(vault: string, path?: string) {
  const list = `/api/vaults/${encodeURIComponent(vault)}/templates/files`
  return path === undefined ? list : `${list}/${encodeId(path)}`
}

/**
 * `vaultApi` for one attachment (ADR-026): `GET` serves it, `DELETE` (with `body: {}`) removes
 * it for a writer. An upload is `POST vaultApi(vault, 'attachments?name=…')` with the raw bytes
 * as `application/octet-stream`.
 */
export function attachmentApi(vault: string, path: string) {
  return vaultApi(vault, `attachments/${encodeId(path)}`)
}
