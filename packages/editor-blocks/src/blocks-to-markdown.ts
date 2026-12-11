import { calloutHeadMarkdown } from './callouts'
import { inlinesToMarkdown } from './inlines'
import { isListBlock, listIndent, orderedListNumber } from './list-utils'
import type { BlockNode, TableRow } from './types'
import { wikilinkToMarkdown } from './wikilinks'

/** Serialize block tree back to markdown (#58). */
export function blocksToMarkdown(blocks: BlockNode[]): string {
  const parts: string[] = []
  let i = 0

  while (i < blocks.length) {
    const current = blocks[i]!
    if (isListBlock(current)) {
      const start = i
      while (i < blocks.length && isListBlock(blocks[i]!)) {
        i++
      }
      parts.push(serializeListRun(blocks, start, i))
      continue
    }
    parts.push(blockToMarkdown(current))
    i++
  }

  return parts.filter(part => part.length > 0).join('\n\n').trim()
}

/** Contiguous list item blocks joined by single newlines (not blank lines). */
function serializeListRun(blocks: BlockNode[], start: number, end: number): string {
  const lines: string[] = []
  for (let index = start; index < end; index++) {
    lines.push(listItemLine(blocks[index]!, blocks, index))
  }
  return lines.join('\n')
}

function listItemLine(block: BlockNode, allBlocks: BlockNode[], index: number): string {
  const indent = listIndent(block)
  const prefix = '  '.repeat(indent)
  const body = listItemBody(block)
  const lines = body.split('\n')
  let marker = '-'
  if (block.type === 'orderedList') {
    marker = `${orderedListNumber(allBlocks, index)}.`
  }
  else if (block.type === 'taskList') {
    marker = block.checked ? '- [x]' : '- [ ]'
  }
  const head = `${prefix}${marker} ${lines[0] ?? ''}`
  if (lines.length <= 1) {
    return head
  }
  const continuationIndent = `${prefix}${' '.repeat(marker.length + 1)}`
  return [head, ...lines.slice(1).map(line => `${continuationIndent}${line}`)].join('\n')
}

function listItemBody(block: BlockNode): string {
  const item = block.children?.[0]
  if (!item) return ''
  return (item.children ?? []).map(blockToMarkdown).join('\n')
}

function blockToMarkdown(block: BlockNode): string {
  switch (block.type) {
    case 'paragraph':
      return inlinesToMarkdown(block.inlines ?? [])
    case 'heading': {
      const level = block.level ?? 1
      const prefix = '#'.repeat(Math.min(6, Math.max(1, level)))
      return `${prefix} ${inlinesToMarkdown(block.inlines ?? [])}`
    }
    case 'bulletList':
    case 'orderedList':
    case 'taskList':
      return listItemLine(block, [block], 0)
    case 'listItem':
      return (block.children ?? []).map(blockToMarkdown).join('\n')
    case 'code': {
      const lang = block.lang ?? ''
      return `\`\`\`${lang}\n${block.text ?? ''}\n\`\`\``
    }
    case 'mermaid':
      return `\`\`\`mermaid\n${block.text ?? ''}\n\`\`\``
    case 'table':
      return tableToMarkdown(block.rows ?? [])
    case 'noteLink': {
      const link = block.inlines?.find(inline => inline.type === 'wikilink')
      return link ? wikilinkToMarkdown(link) : ''
    }
    case 'blockquote': {
      const body = inlinesToMarkdown(block.inlines ?? [])
      if (!body) return '>'
      return body.split('\n').map(line => `> ${line}`).join('\n')
    }
    case 'callout': {
      const children = block.children ?? []
      const body = blocksToMarkdown(children)
      const lines = body ? body.split('\n') : []
      if (block.calloutKind) {
        const head = calloutHeadMarkdown({ kind: block.calloutKind, fold: block.fold ?? '', title: (block.text ?? '').trim() })
        // A first child that is not a paragraph comes after a quote blank line, so it is never
        // read as part of the header's paragraph.
        const first = children.find(child => blockToMarkdown(child))
        lines.unshift(...(lines.length && first?.type !== 'paragraph' ? [head, ''] : [head]))
      }
      return quoteLines(lines.length ? lines.join('\n') : '')
    }
    case 'divider':
      return '---'
    case 'image': {
      if (block.uploading) return ''
      // An embed whose target or alt can no longer be written inside `![[…]]` (brackets, `|` in
      // the target, a line break) is written as a Markdown image instead of broken syntax.
      const target = block.url ?? ''
      if (block.embed && !/[[\]\n|]/.test(target) && !/[[\]\n]/.test(block.alt ?? ''))
        return `![[${[target, block.alt, block.size].filter(Boolean).join('|')}]]`
      // Escape `[`/`]` (and `\`) in alt, and wrap URLs containing spaces or parens in
      // angle brackets, so an alt/url with special chars round-trips instead of breaking
      // the `![alt](url)` syntax when reopened in Obsidian/VS Code.
      const alt = (block.alt ?? '').replace(/[\\[\]]/g, '\\$&')
      const rawUrl = block.url ?? ''
      const url = /[\s()]/.test(rawUrl) ? `<${rawUrl.replace(/[<>]/g, '\\$&')}>` : rawUrl
      const title = block.title?.trim()
      if (title) {
        return `![${alt}](${url} "${title.replace(/"/g, '\\"')}")`
      }
      return `![${alt}](${url})`
    }
    // A chip's link is written as read (its text and target are edited in Markdown mode).
    case 'file':
    case 'fallback':
      return block.raw ?? ''
    default: {
      const _exhaustive: never = block.type
      return _exhaustive
    }
  }
}

/** `markdown` in a quote: each line after `> ` (`>` alone when empty). */
export function quoteLines(markdown: string, prefix = '> '): string {
  return markdown.split('\n').map(line => line ? prefix + line : prefix.trimEnd()).join('\n')
}

function tableToMarkdown(rows: TableRow[]): string {
  if (rows.length === 0) {
    return ''
  }
  const lines = rows.map(row =>
    `| ${row.cells.map(cell => inlinesToMarkdown(cell).replace(/\|/g, '\\|')).join(' | ')} |`,
  )
  if (lines.length > 1) {
    const separator = `| ${rows[0]!.cells.map(() => '---').join(' | ')} |`
    lines.splice(1, 0, separator)
  }
  return lines.join('\n')
}
