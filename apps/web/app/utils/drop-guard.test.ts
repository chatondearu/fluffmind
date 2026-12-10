import { describe, expect, it } from 'vitest'

import { guardFileDrop } from './drop-guard'

function drag(type: 'dragover' | 'drop', types: string[], taken = false) {
  const dataTransfer = { types, dropEffect: 'copy' }
  const event = {
    type,
    dataTransfer,
    defaultPrevented: taken,
    preventDefault() {
      event.defaultPrevented = true
    },
  }
  guardFileDrop(event as unknown as DragEvent)
  return { prevented: event.defaultPrevented, dropEffect: dataTransfer.dropEffect }
}

describe('guardFileDrop', () => {
  it('takes a file nobody took: no drop, a "no drop" cursor on dragover', () => {
    expect(drag('dragover', ['Files'])).toEqual({ prevented: true, dropEffect: 'none' })
    expect(drag('drop', ['Files'])).toEqual({ prevented: true, dropEffect: 'copy' })
  })

  it('leaves a drop a handler took (the editor\'s upload) as it is', () => {
    expect(drag('dragover', ['Files'], true)).toEqual({ prevented: true, dropEffect: 'copy' })
  })

  it('leaves drags without a file to their handlers (a tree row, a board card, text)', () => {
    expect(drag('dragover', ['application/x-fluffmind-tree'])).toEqual({ prevented: false, dropEffect: 'copy' })
    expect(drag('drop', ['text/plain'])).toEqual({ prevented: false, dropEffect: 'copy' })
  })
})
