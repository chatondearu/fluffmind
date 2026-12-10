// The image block's keyboard (PRD-048 § 6, R5): its root is focusable, its fields show only
// while focus is in the block.

/** What a key does in a focused image block: on its root, or in one of its fields. */
export type ImageKeyAction = 'menu' | 'enter' | 'delete' | 'up' | 'down' | null

type Key = Pick<KeyboardEvent, 'key' | 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey'>

/**
 * ⌘/ (the block menu) and Enter (a line below) from anywhere in the block; on the root only,
 * ↑ / ↓ go to the neighbouring block and Backspace / Delete delete the block. A field keeps its
 * own arrows and deletion.
 */
export function imageBlockKey(event: Key, onRoot: boolean): ImageKeyAction {
  const mod = event.metaKey || event.ctrlKey
  if (mod && !event.altKey && event.key === '/') return 'menu'
  if (event.key === 'Enter' && !event.shiftKey) return 'enter'
  if (!onRoot || mod || event.altKey || event.shiftKey) return null
  if (event.key === 'Backspace' || event.key === 'Delete') return 'delete'
  if (event.key === 'ArrowUp') return 'up'
  if (event.key === 'ArrowDown') return 'down'
  return null
}

/** The block's accessible name: its alt text, else its file name (`''` when it has neither). */
export function imageBlockName(url: string, alt: string): string {
  if (alt.trim()) return alt.trim()
  // `photo.png|300` (an Obsidian size), a query or a fragment are not part of the name.
  const name = url.trim().split('|')[0]!.split(/[?#]/)[0]!.split('/').pop() ?? ''
  try {
    return decodeURIComponent(name)
  }
  catch {
    return name
  }
}
