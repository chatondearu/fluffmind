// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest'

import { createHtmlEditor } from './html'

const editors: { destroy: () => void }[] = []
afterEach(() => editors.splice(0).forEach(e => e.destroy()))

function open(doc: string, lineSeparator: string) {
  const onChange = vi.fn()
  const editor = createHtmlEditor({ parent: document.body, doc, lineSeparator, label: 'HTML', phrases: {}, onChange, onSave: () => {} })
  editors.push(editor)
  return { editor, onChange }
}

describe('the HTML page editor', () => {
  it.each(['\n', '\r\n', '\r'])('gives back the file\'s own line ending %j', (eol) => {
    const text = `<p>a</p>${eol}<p>é</p>${eol}`
    expect(open(text, eol).editor.text()).toBe(text)
  })

  it('does not call onChange for a reload, and keeps the ending', () => {
    const { editor, onChange } = open('<p>a</p>\r\n', '\r\n')
    editor.setText('<p>b</p>\r\n<p>c</p>')
    expect(onChange).not.toHaveBeenCalled()
    expect(editor.text()).toBe('<p>b</p>\r\n<p>c</p>')
  })
})
