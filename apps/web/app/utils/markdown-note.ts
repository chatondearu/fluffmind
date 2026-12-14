// A Markdown link to a note, as the move rewrite reads it (`relink.rs` `note_link`, ADR-028 § 2).
// The SPA click (Rendered and the source view) uses this so the two agree. `markdown-note-links.json`.

/** A relative `.md` destination the click opens, or leaves alone when this is null. */
export interface MarkdownNote {
  /** Percent-decoded, `?query` and `#fragment` removed, `<angle>` unwrapped. */
  path: string
  /** The note, or null when none matches (a miss, or `..` above the vault root). */
  id: string | null
}

/** `decodeURIComponent`, or the text as is when a `%` does not decode (`relink.rs`). */
function percentDecode(text: string): string {
  const bytes = new TextEncoder().encode(text)
  const out: number[] = []
  for (let i = 0; i < bytes.length; i++) {
    if (bytes[i] === 0x25) {
      if (i + 2 >= bytes.length) return text
      const hex = String.fromCharCode(bytes[i + 1]!, bytes[i + 2]!)
      if (!/^[0-9a-fA-F]{2}$/.test(hex)) return text
      out.push(Number.parseInt(hex, 16))
      i += 2
      continue
    }
    out.push(bytes[i]!)
  }
  try {
    return new TextDecoder('utf-8', { fatal: true }).decode(Uint8Array.from(out))
  }
  catch {
    return text
  }
}

/** `a/./b/../c` → `a/c`; null when `..` climbs above the vault root. */
function normalize(path: string): string | null {
  const out: string[] = []
  for (const segment of path.split('/')) {
    if (segment === '' || segment === '.') continue
    if (segment !== '..') out.push(segment)
    else if (!out.pop()) return null
  }
  return out.join('/')
}

/** `<index.md>` → `index.md` (the parser unwraps this before `note_link` sees a destination). */
function unwrapAngle(url: string): string {
  const trimmed = url.trim()
  if (trimmed.startsWith('<') && trimmed.endsWith('>') && trimmed.length >= 2) {
    const inner = trimmed.slice(1, -1).trim()
    if (inner) return inner
  }
  return trimmed
}

/** A scheme, as `relink.rs` `in_scope` refuses one (`https:`, `mailto:`). */
function hasScheme(url: string): boolean {
  const at = url.indexOf(':')
  if (at <= 0) return false
  return /^[A-Za-z][A-Za-z0-9+.-]*$/.test(url.slice(0, at))
}

/**
 * The path of a relative `.md` destination, or null when the click must leave the link alone
 * (an external URL, a `/…` path, a `#…` fragment, anything that is not a `.md` file).
 */
export function markdownNotePath(url: string): string | null {
  const raw = unwrapAngle(url)
  if (!raw || raw.startsWith('/') || raw.startsWith('#') || hasScheme(raw)) return null
  const path = percentDecode((raw.split(/[?#]/)[0] ?? '').trim())
  return path.endsWith('.md') ? path : null
}

/**
 * The note `url` names from the linking note `from`, or null when `markdownNotePath` is null.
 * Relative to `from`'s folder first, else from the vault root. `..` above the root matches nothing
 * and does not fall through. The `.md` suffix is case-sensitive, as `note_link` drops it.
 */
export function resolveMarkdownNote(from: string, url: string, ids: readonly string[]): MarkdownNote | null {
  const path = markdownNotePath(url)
  if (path == null) return null
  const known = new Set(ids)
  const idOf = (candidate: string): string | null => {
    if (!candidate.endsWith('.md')) return null
    const id = candidate.slice(0, -3)
    return known.has(id) ? id : null
  }
  const slash = from.lastIndexOf('/')
  const folder = slash === -1 ? '' : from.slice(0, slash)
  const relative = normalize(`${folder}/${path}`)
  if (relative == null) return { path, id: null }
  const near = idOf(relative)
  if (near) return { path, id: near }
  const root = normalize(path)
  if (root == null) return { path, id: null }
  return { path, id: idOf(root) }
}
