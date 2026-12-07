/**
 * Optional Rust core (PLAN-043 R1, R2b): when `FLUFFMIND_CORE_URL` is set, note and folder
 * mutations write through `fluffmind serve` and no Git call runs on the save path; the
 * graph, backlinks and note search are read from it too. The
 * workspace id is the core's vault id (auth-off `default` = `fluffmind serve --vault`);
 * the core must serve the same folder this server reads. Unset = today's behavior.
 */

/** Non-2xx core answer (or no answer: 502); `message` is the core's `{ error }`. */
export class CoreHttpError extends Error {
  readonly status: number

  constructor(status: number, message: string) {
    super(message)
    this.name = 'CoreHttpError'
    this.status = status
  }
}

function coreUrl(): string | undefined {
  return process.env.FLUFFMIND_CORE_URL?.trim().replace(/\/+$/, '') || undefined
}

export function isCoreEnabled(): boolean {
  return coreUrl() !== undefined
}

/** Encode each segment of a vault-relative path for a `/notes/*` or `/folders/*` route. */
export function encodeVaultPath(path: string): string {
  return path.split('/').map(encodeURIComponent).join('/')
}

/** A vault's Git snapshot (PLAN-043 R3): `GET|POST …/snapshot`; `off` never runs Git. */
export interface CoreSnapshotStatus {
  mode: 'off' | 'commit' | 'sync'
  status: 'off' | 'unavailable' | 'clean' | 'pending' | 'diverged' | 'error'
  message?: string
}

/** A backlink as the core returns it: `NoteSummary` without the private `filePath`. */
export interface CoreNoteSummary {
  id: string
  title: string
  frontmatter: Record<string, unknown>
}

/**
 * Notes linking to `id`, sorted by title (PLAN-043 R2b), or `null` when the core does not
 * index that note (missing, unparsable or an invalid id).
 */
export async function coreBacklinks(workspaceId: string, id: string): Promise<CoreNoteSummary[] | null> {
  try {
    const read = await coreRequest<{ backlinks: CoreNoteSummary[] }>('GET', workspaceId, `notes/${encodeVaultPath(id)}`)
    return read.backlinks
  }
  catch (error) {
    if (error instanceof CoreHttpError && (error.status === 400 || error.status === 404))
      return null
    throw error
  }
}

/** `route` is relative to `/core/v1/vaults/:workspaceId/` and already encoded. */
export async function coreRequest<T>(
  method: string,
  workspaceId: string,
  route: string,
  body?: unknown,
): Promise<T> {
  const token = process.env.FLUFFMIND_CORE_TOKEN?.trim()
  const url = `${coreUrl()}/core/v1/vaults/${encodeURIComponent(workspaceId)}/${route}`
  let response: Response
  try {
    // Callers hold the workspace write lock: a hung core must not block writes forever.
    response = await fetch(url, {
      method,
      // The core requires JSON on every write, DELETE included.
      headers: { 'content-type': 'application/json', ...(token ? { authorization: `Bearer ${token}` } : {}) },
      body: body === undefined ? undefined : JSON.stringify(body),
      signal: AbortSignal.timeout(30_000),
    })
  }
  catch (error) {
    throw new CoreHttpError(502, `Fluffmind core unreachable: ${(error as Error).message}`)
  }
  const parsed = await response.json().catch(() => undefined) as { error?: unknown } | undefined
  if (!response.ok) {
    const message = typeof parsed?.error === 'string' ? parsed.error : `core ${method} ${route} failed (${response.status})`
    throw new CoreHttpError(response.status, message)
  }
  return parsed as T
}
