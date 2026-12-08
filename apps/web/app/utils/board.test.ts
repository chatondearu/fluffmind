import { describe, expect, it, vi } from 'vitest'

import { addCard, addColumn, boardBody, boardFromBody, deleteColumn, editCard, moveCard, moveColumn, renameColumn } from './board'

// The prototype's sprint-board body (the API gives the frontmatter apart).
const BODY = '## Todo\n- [ ] Token management UI #ui\n- [ ] Invitation links #team\n\n## Doing\n- [ ] Command palette #ui\n\n## Done\n- [x] Lock screen #security\n'
const titles = (b: ReturnType<typeof boardFromBody>) => b.columns.map(c => `${c.title}: ${c.cards.map(k => k.text.split(' #')[0]).join(', ')}`)

describe('board edits', () => {
  it('reads a body and writes it back with no frontmatter, without Node\'s Buffer (the browser has none)', () => {
    vi.stubGlobal('Buffer', undefined)
    try {
      const board = boardFromBody(BODY)
      expect(titles(board)).toEqual(['Todo: Token management UI, Invitation links', 'Doing: Command palette', 'Done: Lock screen'])
      expect(boardBody(board).trim()).toBe(BODY.trim())
      expect(boardBody(board)).not.toContain('---')
    }
    finally {
      vi.unstubAllGlobals()
    }
  })

  it('moves a card to another column (end, or before a card) and within its column', () => {
    const board = boardFromBody(BODY)
    expect(titles(moveCard(board, 0, 0, 2))[2]).toBe('Done: Lock screen, Token management UI')
    expect(titles(moveCard(board, 0, 1, 1, 0))[1]).toBe('Doing: Invitation links, Command palette')
    // Before a later card of its own column: the index is read before the card leaves.
    expect(titles(moveCard(board, 0, 0, 0, 2))[0]).toBe('Todo: Invitation links, Token management UI')
    expect(titles(moveCard(board, 0, 1, 0, 0))[0]).toBe('Todo: Invitation links, Token management UI')
    expect(moveCard(board, 0, 9, 1)).toBe(board)
    expect(titles(board)[0]).toBe('Todo: Token management UI, Invitation links')
  })

  it('edits, adds and removes cards; an empty text removes or adds nothing', () => {
    const board = boardFromBody(BODY)
    expect(editCard(board, 2, 0, { checked: false }).columns[2]!.cards[0]!.checked).toBe(false)
    expect(editCard(board, 0, 0, { text: '  ' }).columns[0]!.cards).toHaveLength(1)
    expect(titles(addCard(board, 1, ' Graph ')))
      .toContain('Doing: Command palette, Graph')
    expect(addCard(board, 1, ' ')).toBe(board)
  })

  it('adds, renames, moves and deletes columns; a blank title keeps the old one', () => {
    const board = boardFromBody(BODY)
    expect(addColumn(board, 'Later').columns.map(c => c.title)).toEqual(['Todo', 'Doing', 'Done', 'Later'])
    expect(renameColumn(board, 1, '  In  progress ').columns[1]!.title).toBe('In progress')
    expect(renameColumn(board, 1, ' ')).toBe(board)
    expect(moveColumn(board, 2, 0).columns.map(c => c.title)).toEqual(['Done', 'Todo', 'Doing'])
    expect(deleteColumn(board, 0).columns.map(c => c.title)).toEqual(['Doing', 'Done'])
  })
})
