import type { BlockType } from './types'

/**
 * One entry of the slash menu (`/`) or the "Turn into" menu (block handle, ⌘/). `key` names
 * its label in the host app's messages (`slash.<key>`, see editor-i18n.ts); `hint` is the
 * Markdown it stands for, shown as is.
 */
export interface SlashCommand {
  key: string
  /** `file`: the file picker (an upload) · `embed`: a vault file shown in the page · `template`: a template's body. */
  type: BlockType | 'link' | 'date' | 'file' | 'embed' | 'template'
  /** Heading level when type is `heading`. */
  level?: number
  /** An upload of images only (the picker's `accept`). */
  images?: boolean
  hint: string
  /** Extra words that find it, besides its label and type. */
  keywords: string[]
  /** Listed only when the query names it (blocks the prototype's menu does not show). */
  more?: boolean
}

// The prototype's slash menu (PRD-044 UI-5), then the editor's other blocks.
export const SLASH_COMMANDS: SlashCommand[] = [
  { key: 'text', type: 'paragraph', hint: '', keywords: ['paragraph', 'p'] },
  { key: 'heading1', type: 'heading', level: 1, hint: '#', keywords: ['h1', 'title'] },
  { key: 'heading2', type: 'heading', level: 2, hint: '##', keywords: ['h2'] },
  { key: 'heading3', type: 'heading', level: 3, hint: '###', keywords: ['h3'] },
  { key: 'bulleted', type: 'bulletList', hint: '-', keywords: ['bullet', 'ul'] },
  { key: 'numbered', type: 'orderedList', hint: '1.', keywords: ['ordered', 'ol'] },
  { key: 'todo', type: 'taskList', hint: '- [ ]', keywords: ['task', 'checkbox'] },
  { key: 'quote', type: 'blockquote', hint: '>', keywords: ['blockquote'] },
  { key: 'divider', type: 'divider', hint: '---', keywords: ['hr', 'separator'] },
  { key: 'link', type: 'link', hint: '[[ ]]', keywords: ['wikilink'] },
  { key: 'date', type: 'date', hint: '', keywords: ['today'] },
  { key: 'callout', type: 'callout', hint: '> [!note]', keywords: ['admonition'], more: true },
  { key: 'code', type: 'code', hint: '```', keywords: ['snippet', 'pre'], more: true },
  // The file picker (PRD-048 § 6): images only, or any vault file type (an image is shown, any
  // other file a chip); only offered when the host can upload.
  { key: 'image', type: 'file', images: true, hint: '![]()', keywords: ['img', 'picture', 'photo', 'upload'], more: true },
  { key: 'media', type: 'file', hint: '', keywords: ['media', 'image', 'upload', 'attach', 'attachment', 'picture', 'photo', 'pdf', 'file'], more: true },
  // A vault file in the page: converts a file link line, else picks the file (the host's palette).
  { key: 'embed', type: 'embed', hint: '![]()', keywords: ['file', 'attachment', 'pdf', 'image', 'show'], more: true },
  // A vault template's body under the line, its frontmatter merged (PRD-049): writers only.
  { key: 'template', type: 'template', hint: '', keywords: ['snippet', 'insert'], more: true },
  { key: 'table', type: 'table', hint: '| |', keywords: ['grid'], more: true },
  { key: 'mermaid', type: 'mermaid', hint: '```mermaid', keywords: ['diagram', 'flowchart'], more: true },
]

/**
 * The slash menu's entries for `query` (`label` translates a key): the base list when empty,
 * else every entry whose label starts a word with it or whose type or keyword starts with it.
 * `block` is the "Turn into" menu: block types only. Uploads need `can.upload` (a writer on a
 * local vault), `/embed` needs `can.embed` (a host that picks vault files), `/template`
 * `can.template` (a writer whose host picks templates).
 */
export function filterSlashCommands(query: string, label: (key: string) => string = k => k, mode: 'slash' | 'block' = 'slash', can: { upload?: boolean, embed?: boolean, template?: boolean } = {}): SlashCommand[] {
  const q = query.trim().toLowerCase()
  return SLASH_COMMANDS.filter((command) => {
    if (command.type === 'file' && !can.upload) return false
    if (command.type === 'embed' && !can.embed) return false
    if (command.type === 'template' && !can.template) return false
    if (mode === 'block' && (command.type === 'link' || command.type === 'date' || command.type === 'file' || command.type === 'embed' || command.type === 'template' || command.more)) return false
    if (!q) return !command.more
    const words = [label(command.key), command.type, ...command.keywords].join(' ').toLowerCase().split(/[\s-]+/)
    return words.some(word => word.startsWith(q)) || label(command.key).toLowerCase().startsWith(q)
  })
}

export type BlockMenuCommand = SlashCommand | 'edit' | 'toEmbed' | 'toLink' | 'deleteFile' | 'delete'

/**
 * The block menu (handle, ⌘/): "Edit" first (an image block's or a chip's fields), then the
 * "Turn into" `list` when the block keeps its content (on a file line, only the one that changes
 * it: `toggle`, decision 5), "Delete file", "Delete block".
 */
export function blockMenuCommands(list: SlashCommand[], opts: { edit: boolean, convertible: boolean, deleteFile: boolean, toggle?: 'toEmbed' | 'toLink' }): BlockMenuCommand[] {
  return [
    ...(opts.edit ? ['edit' as const] : []),
    ...(opts.toggle ? [opts.toggle] : []),
    ...(opts.convertible ? list : []),
    ...(opts.deleteFile ? ['deleteFile' as const] : []),
    'delete',
  ]
}

/** A line starting with `/` opens the slash menu; its query runs to the first space. */
export function matchSlashQuery(text: string): { active: boolean, query: string } {
  if (!text.startsWith('/')) {
    return { active: false, query: '' }
  }
  return { active: true, query: text.slice(1).split(' ')[0] ?? '' }
}
