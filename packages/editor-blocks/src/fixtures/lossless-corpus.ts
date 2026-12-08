/**
 * Note bodies a save must write back byte for byte when nothing was edited
 * (`foam/board/lossless-blocks-save.md`): what the editor does not model, and what its
 * serializer writes differently (markers, spacing, line endings).
 */
export const LOSSLESS_CORPUS: Array<[label: string, markdown: string]> = [
  ['HTML comment', 'Intro\n\n<!-- a comment -->\n\nOutro\n'],
  ['block HTML', '<div align="center">\n  <b>hi</b>\n</div>\n\nText\n'],
  ['details', '<details>\n<summary>More</summary>\n\nHidden *text*\n\n</details>\n'],
  ['inline HTML', 'Press <kbd>Ctrl</kbd> now<br>\nnext line\n'],
  ['link definitions and reference links', 'See [the docs][r], [r] and [r][].\n\n[r]: https://example.com "Title"\n[other]: <https://x.y/a b>\n'],
  ['footnotes', 'A claim.[^1] Another.[^note]\n\n[^1]: The source.\n[^note]:\n    Indented body.\n'],
  ['table with alignment', '| Left | Right |\n|:-----|------:|\n| 1    |     2 |\n'],
  ['math', '$$\nE = mc^2\n$$\n\nInline $a_1 * b_2$ math.\n'],
  ['wikilinks', 'See [[foo/bar|Bar]] and [[baz#Head]].\n\n| x | y |\n| - | - |\n| [[a\\|b]] | c |\n'],
  ['CRLF', '# Title\r\n\r\nLine one\r\n\r\n- a\r\n- b\r\n'],
  ['blank lines before the title, none after', '\n\n# Title\nBody right after\n'],
  ['star markers and indented code', '* one\n* two\n\n      indented code\n'],
  ['underscores and escapes', '_em_ and __strong__ and \\*not em\\*\n'],
  ['strikethrough', '~~gone~~ stays\n'],
  ['setext heading', 'Title\n=====\n\nText\n'],
  ['code inside a list item', '1. step\n\n   ```sh\n   run\n   ```\n2. next\n'],
  ['hard break', 'line one  \nline two\n'],
  ['callout', '> [!note] Hi\n> body\n'],
  ['quote with a list and code', '> text\n>\n> - item\n> ```\n> code\n> ```\n'],
  ['quote with multi-line inline HTML', '> a <span\n> class="x">b</span>\n'],
  ['three blank lines', 'A\n\n\n\nB\n'],
  ['no final line ending', 'Just text'],
  ['tilde fence', '~~~python\nprint(1)\n~~~\n'],
  ['autolinks and entities', '<https://example.com> &copy; &amp; &#x2014;\n'],
]
