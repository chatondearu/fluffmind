// Vault HTML pages (ADR-033). The frame's sandbox repeats the one in the response CSP, so
// forgetting either still leaves the other. Never add `allow-same-origin`: on the app origin,
// next to `allow-scripts`, it removes the sandbox.
import { rightsIn } from './tree-menu'

export const PAGE_SANDBOX = 'allow-scripts allow-forms allow-downloads'

/** The server's cap (`pages::MAX_PAGE`): over it the answer is a 413, so no frame is shown. */
export const MAX_PAGE_BYTES = 25 * 1024 * 1024

/**
 * Whether the session may edit pages of vault `id`: a writer on it, once the vault list is known
 * (`rightsIn` alone says "writable" while the list is empty). A reader never gets the editor.
 */
export function canEditPage(vaults: (Parameters<typeof rightsIn>[0][number])[], id: string): boolean {
  return vaults.length > 0 && rightsIn(vaults, id).write
}

export type LineEnding = '\n' | '\r\n' | '\r'

/**
 * The one line ending a page uses (no line break: `\n`), or `null` when it mixes several. The
 * editor keeps a file's own ending so a save writes the bytes it read; a mixed file is not edited
 * (maintainer, 2026-12-18): the editor would have to pick one and rewrite the others.
 */
export function lineEnding(text: string): LineEnding | null {
  const crlf = text.includes('\r\n')
  const rest = text.replaceAll('\r\n', '')
  const lf = rest.includes('\n')
  const cr = rest.includes('\r')
  if (Number(crlf) + Number(lf) + Number(cr) > 1) return null
  return crlf ? '\r\n' : cr ? '\r' : '\n'
}

/** The page's text from its bytes: UTF-8 only (null otherwise), the byte order mark dropped (the server keeps it). */
export function decodePage(bytes: ArrayBuffer): string | null {
  try {
    return new TextDecoder('utf-8', { fatal: true }).decode(bytes)
  }
  catch {
    return null
  }
}

/** The saved text's hash is the answer's `ETag` (sha-256 hex, quoted, maybe weak). */
export function pageHash(etag: string | null): string {
  return (etag ?? '').replace(/^W\//, '').replaceAll('"', '')
}

/** The message key (`htmlPage.edit.error.*`) of a refused save. */
export function saveRefusal(status: number | undefined, reason: unknown): string {
  if (status === 409) return reason === 'gone' ? 'gone' : 'conflict'
  if (status === 413) return 'tooLarge'
  if (status === 507) return 'treeLimit'
  if (status === 405) return 'unsupported'
  return 'failed'
}
