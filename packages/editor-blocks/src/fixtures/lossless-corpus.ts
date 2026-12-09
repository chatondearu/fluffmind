/**
 * Note bodies a save must write back byte for byte when nothing was edited
 * (`foam/board/lossless-blocks-save.md`): what the editor does not model, and what its
 * serializer writes differently (markers, spacing, line endings).
 */
/** Obsidian's callout types and their aliases. */
export const CALLOUT_KINDS = [
  'note', 'abstract', 'summary', 'tldr', 'info', 'todo', 'tip', 'hint', 'important', 'success', 'check', 'done',
  'question', 'help', 'faq', 'warning', 'caution', 'attention', 'failure', 'fail', 'missing', 'danger', 'error',
  'bug', 'example', 'quote', 'cite',
]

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
  // Callouts and quotes with more than paragraphs (foam/board/editor-callouts.md).
  ['every callout type and alias', `${CALLOUT_KINDS.map(kind => `> [!${kind}] ${kind} title\n> ${kind} body`).join('\n\n')}\n`],
  ['callout fold markers', '> [!faq]- Closed\n> hidden\n\n> [!tip]+ Open\n> shown\n\n> [!note]-\n> no title\n'],
  ['callout title with inline Markdown', '> [!info] **Bold** _em_ [[note|alias]] `code` [x](https://x.y)\n> body *em*\n'],
  ['nested callouts', '> [!note] Outer\n> text\n>\n> > [!warning]- Inner\n> > - a\n> > - b\n>\n> after\n'],
  ['code fence inside a callout', '> [!example]\n> ```js\n> const a = 1\n>\n> ```\n'],
  ['lists inside a callout', '> [!todo] Tasks\n> - [ ] one\n> - [x] two\n>   continued\n> 1. first\n'],
  ['empty callout', '> [!note]\n'],
  ['callout with lazy lines and no space', '> [!note] T\nlazy line\n>a\n>\n>- item\nlazy item\n'],
  ['callout with CRLF', '> [!tip] T\r\n> body\r\n>\r\n> - a\r\n'],
  ['callout in a list item', '- item\n\n  > [!note] In list\n  > - x\n'],
  ['uppercase and custom callout types', '> [!NOTE] GitHub style\n> x\n\n> [!my-type] Mine\n> y\n'],
  ['callout with HTML and a table', '> [!info]\n> <div>\n> x\n> </div>\n>\n> | a | b |\n> | - | - |\n> | 1 | 2 |\n'],
  ['callout ending with a blank quote line', '> [!note]\n> a\n>\n'],
  ['callout header with a hard break', '> [!note] Title  \n> body\n'],
  ['nested plain quote', '> a\n> > b\n> > c\n>\n> d\n'],
  ['callouts on one line markers', '>> [!tip] Deep\n>> x\n'],
]
