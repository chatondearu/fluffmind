// Pure edits of a Kanban board (PRD-044 UI-7): each returns a new board, the old one untouched.
// The body helpers only: gray-matter (the full-file ones) needs Node's Buffer.
import { parseKanbanBody, serializeKanbanBody } from '@fluffmind/kanban'
import type { KanbanBoard, KanbanCard } from '@fluffmind/kanban'

/** A board from a note's body (the API gives the frontmatter apart). */
export function boardFromBody(body: string): KanbanBoard {
  return { ...parseKanbanBody(body), frontmatter: {} }
}

/** The note body of a board: no frontmatter (it is saved apart, as for notes). */
export function boardBody(board: KanbanBoard): string {
  return serializeKanbanBody(board)
}

// Copies the columns and cards (not structuredClone: a Vue proxy cannot be cloned).
function copy(board: KanbanBoard): KanbanBoard {
  return { ...board, columns: board.columns.map(c => ({ ...c, cards: c.cards.map(k => ({ ...k })) })) }
}

/**
 * Moves a card to `toIndex` of column `toCol` (its end when omitted), the index read before
 * the card leaves its place (a drop on a card goes before it).
 */
export function moveCard(board: KanbanBoard, fromCol: number, fromCard: number, toCol: number, toIndex?: number): KanbanBoard {
  if (!board.columns[fromCol]?.cards[fromCard] || !board.columns[toCol]) return board
  const next = copy(board)
  const target = next.columns[toCol]!
  const [card] = next.columns[fromCol]!.cards.splice(fromCard, 1)
  let at = toIndex ?? target.cards.length
  if (fromCol === toCol && toIndex !== undefined && fromCard < toIndex) at -= 1
  target.cards.splice(Math.min(at, target.cards.length), 0, card!)
  return next
}

export function moveColumn(board: KanbanBoard, from: number, to: number): KanbanBoard {
  if (from === to || !board.columns[from] || !board.columns[to]) return board
  const next = copy(board)
  next.columns.splice(to, 0, ...next.columns.splice(from, 1))
  return next
}

/** Sets a card's fields; an empty text removes the card. */
export function editCard(board: KanbanBoard, col: number, index: number, patch: Partial<KanbanCard>): KanbanBoard {
  if (!board.columns[col]?.cards[index]) return board
  const next = copy(board)
  const cards = next.columns[col]!.cards
  const card = { ...cards[index]!, ...patch }
  if (card.text.trim()) cards[index] = card
  else cards.splice(index, 1)
  return next
}

/** Adds a card at the end of a column; an empty text adds nothing. */
export function addCard(board: KanbanBoard, col: number, text: string): KanbanBoard {
  if (!board.columns[col] || !text.trim()) return board
  const next = copy(board)
  next.columns[col]!.cards.push({ text: text.trim(), checked: false })
  return next
}

export function addColumn(board: KanbanBoard, title: string): KanbanBoard {
  const next = copy(board)
  next.columns.push({ title, cards: [] })
  return next
}

/** Renames a column; a blank title keeps the old one (a `## ` heading needs text). */
export function renameColumn(board: KanbanBoard, col: number, title: string): KanbanBoard {
  const name = title.replace(/\s+/g, ' ').trim()
  if (!board.columns[col] || !name || name === board.columns[col]!.title) return board
  const next = copy(board)
  next.columns[col]!.title = name
  return next
}

export function deleteColumn(board: KanbanBoard, col: number): KanbanBoard {
  if (!board.columns[col]) return board
  const next = copy(board)
  next.columns.splice(col, 1)
  return next
}
