import { attachmentLinkTarget } from './files'
import { isOtherLoopback } from './loopback'
import type { InlineNode } from './types'

/** Schemes safe to render as a clickable link href. */
const SAFE_LINK_SCHEME = /^(?:https?|mailto|tel):/i
// Control chars + whitespace that can smuggle a scheme past detection (e.g. `java\tscript:`).
const URL_STRIP = /[\u0000-\u001F\u007F-\u009F\s]/g

/**
 * Neutralize dangerous link URLs before they reach a rendered `href`. Relative URLs,
 * fragments and query strings (no scheme) pass through untouched; absolute URLs are
 * only allowed for http(s)/mailto/tel. `javascript:`, `data:`, `vbscript:`, … collapse
 * to an empty href so a note synced from disk or a pasted link can't execute script.
 *
 * `image` mode (an `<img src>`, ADR-026 § 2): http(s) and relative paths only, so neither
 * `mailto:`/`tel:` nor a protocol-relative `//host/x.png` (another origin) gets through.
 */
export function sanitizeLinkUrl(url: string | undefined, mode: 'link' | 'image' = 'link'): string {
  const raw = (url ?? '').trim()
  if (!raw) return ''
  const stripped = raw.replace(URL_STRIP, '')
  if (mode === 'image' && /^[/\\]{2}/.test(stripped)) return ''
  // Another port of this machine would receive the session cookie (card android-12).
  if (mode === 'image' && globalThis.location && isOtherLoopback(raw, globalThis.location.href)) return ''
  // No leading scheme → relative/anchor/query, safe.
  if (!/^[a-z][a-z0-9+.-]*:/i.test(stripped)) return raw
  return (mode === 'image' ? /^https?:/i : SAFE_LINK_SCHEME).test(stripped) ? raw : ''
}

const INLINE_CODE_CLASS = 'rounded bg-on-surface/8 px-1 font-mono text-[0.9em]'
const LINK_CLASS = 'text-primary underline decoration-primary/40 underline-offset-2 hover:decoration-primary'
const WIKILINK_CLASS = 'rounded-sm px-0.5 font-medium underline underline-offset-2 text-primary decoration-primary/40 hover:decoration-primary'

function domChildrenToInlines(parent: ParentNode): InlineNode[] {
  const inlines: InlineNode[] = []

  for (const child of Array.from(parent.childNodes)) {
    if (child.nodeType === 3) {
      inlines.push({ type: 'text', value: child.nodeValue ?? '' })
      continue
    }

    if (child.nodeType !== 1) continue

    const element = child as HTMLElement
    const tagName = element.tagName

    if (tagName === 'BR') {
      inlines.push({ type: 'text', value: '\n' })
    }
    else if (tagName === 'STRONG' || tagName === 'B') {
      inlines.push({ type: 'strong', value: '', children: domChildrenToInlines(element) })
    }
    else if (tagName === 'EM' || tagName === 'I') {
      inlines.push({ type: 'emphasis', value: '', children: domChildrenToInlines(element) })
    }
    else if (tagName === 'CODE') {
      inlines.push({ type: 'inlineCode', value: element.textContent ?? '' })
    }
    else if (tagName === 'A' && element.dataset.wikilink === 'true') {
      const alias = element.dataset.alias
      const target = element.dataset.target ?? ''
      inlines.push({
        type: 'wikilink',
        value: alias ?? element.textContent ?? target,
        target,
        ...(alias === undefined ? {} : { alias }),
      })
    }
    else if (tagName === 'A' && element.hasAttribute('href')) {
      inlines.push({
        type: 'link',
        value: '',
        url: element.getAttribute('href') ?? '',
        children: domChildrenToInlines(element),
      })
    }
    else if (tagName === 'A') {
      inlines.push(...domChildrenToInlines(element))
    }
    else {
      inlines.push(...domChildrenToInlines(element))
    }
  }

  return inlines
}

/** Parse a contenteditable root into inline nodes. */
export function domToInlines(root: HTMLElement): InlineNode[] {
  return domChildrenToInlines(root)
}

/**
 * The rendered (not focused) look of a live-preview block (PRD-044 UI-5): wikilinks resolved
 * against the vault (an unresolved one is dashed and creates its note), `#tags` as chips
 * linking to the tag view. Text only goes through text nodes and checked attributes: note
 * content never becomes markup.
 */
export interface PreviewLinks {
  /** A wikilink target → its note id, or null when no note has it. */
  resolve: (target: string) => string | null
  noteHref: (id: string) => string
  tagHref: (tag: string) => string
  /** The tag's tint name (`data-c`, the shell's tag colours). */
  tagColor: (tag: string) => string
  /**
   * A link to a vault file (`attachmentLinkTarget`) → the file's URL and vault path, or null when
   * no vault file matches (`markdown`: a Markdown link's path rules, else a wikilink's). Absent:
   * unresolved.
   */
  attachment?: (target: string, markdown: boolean) => { href: string, path: string } | null
  /** No `#tag` chips: headings and link text hold no tag (`linePreview`). */
  noTags?: boolean
}

/**
 * A link to a vault file: its href is the raw file (new tab), and `data-vault-file` names it for
 * the host's click handler, as on a file chip; unresolved, it has no href (no "Create note").
 */
function renderAttachmentLink(link: HTMLAnchorElement, file: { href: string, path: string } | null | undefined) {
  link.contentEditable = 'false'
  link.dataset.attachment = 'true'
  if (file) {
    link.href = file.href
    link.target = '_blank'
    link.rel = 'noopener noreferrer'
    link.className = 'wikilink'
    link.dataset.testid = 'attachment-link'
    link.dataset.vaultFile = file.path
  }
  else {
    link.className = 'wikilink unresolved'
    link.dataset.testid = 'attachment-unresolved'
  }
}

// `#tag` after a space or at the start. The same classes as the server's `extract_tags`
// (Rust `is_whitespace`, `is_alphabetic`, `is_numeric`); table `fixtures/inline-tags.json`.
const TAG_RE = /(^|\p{White_Space})#([\p{Alphabetic}\p{N}_/-]+)/gu

function renderText(document: Document, value: string, preview?: PreviewLinks): Node[] {
  if (!preview || preview.noTags) return [document.createTextNode(value)]
  const nodes: Node[] = []
  let last = 0
  for (const m of value.matchAll(TAG_RE)) {
    const start = m.index + m[1]!.length
    if (start > last) nodes.push(document.createTextNode(value.slice(last, start)))
    const tag = m[2]!
    const chip = document.createElement('a')
    chip.className = 'tag'
    chip.href = preview.tagHref(tag)
    chip.dataset.c = preview.tagColor(tag)
    chip.dataset.tag = tag
    chip.dataset.testid = 'tag-chip'
    chip.contentEditable = 'false'
    chip.textContent = `#${tag}`
    nodes.push(chip)
    last = start + tag.length + 1
  }
  if (last < value.length || !nodes.length) nodes.push(document.createTextNode(value.slice(last)))
  return nodes
}

function renderWikilink(document: Document, inline: InlineNode, preview?: PreviewLinks): Node {
  const link = document.createElement('a')
  const target = inline.target ?? ''
  link.dataset.wikilink = 'true'
  link.dataset.target = target
  if (inline.alias !== undefined) link.dataset.alias = inline.alias
  link.textContent = inline.alias ?? (inline.value || target)
  // `[[doc.pdf]]`: the attachment rules, never a note's (ADR-026 § 2).
  if (preview && attachmentLinkTarget(target, false)) {
    renderAttachmentLink(link, preview.attachment?.(target, false))
    return link
  }
  const id = preview ? preview.resolve(target) : target
  if (!preview) {
    link.href = `/notes/${encodeURI(target)}`
    link.className = WIKILINK_CLASS
    // The parity suite's name for a wikilink (e2e/parity/README.md); the shell opens it.
    link.dataset.testid = 'wikilink'
    link.title = target
    return link
  }
  link.contentEditable = 'false'
  if (id) {
    link.href = preview.noteHref(id)
    link.className = 'wikilink'
    link.dataset.testid = 'wikilink'
    link.title = target
  }
  else {
    // A click creates the note (the shell's handler), so no href to follow.
    link.href = '#'
    link.className = 'wikilink unresolved'
    link.dataset.testid = 'wikilink-unresolved'
  }
  return link
}

function renderInline(document: Document, inline: InlineNode, preview?: PreviewLinks): Node[] {
  if (inline.type === 'text') {
    return renderText(document, inline.value, preview)
  }

  if (inline.type === 'inlineCode') {
    const code = document.createElement('code')
    if (!preview) code.className = INLINE_CODE_CLASS
    code.textContent = inline.value
    return [code]
  }

  if (inline.type === 'wikilink') {
    return [renderWikilink(document, inline, preview)]
  }

  const element = document.createElement(inline.type === 'strong' ? 'strong' : inline.type === 'emphasis' ? 'em' : 'a')
  const inner = inline.type === 'link' && preview ? { ...preview, noTags: true } : preview
  const children = inline.children?.length
    ? inline.children.flatMap(child => renderInline(document, child, inner))
    : [document.createTextNode(inline.value || inline.url || '')]
  element.append(...children)

  const file = inline.type === 'link' && preview ? attachmentLinkTarget(inline.url ?? '', true) : null
  if (file !== null) {
    renderAttachmentLink(element as HTMLAnchorElement, preview!.attachment?.(file, true))
  }
  else if (inline.type === 'link') {
    element.setAttribute('href', sanitizeLinkUrl(inline.url))
    element.className = preview ? 'web-link' : LINK_CLASS
    element.setAttribute('target', '_blank')
    element.setAttribute('rel', 'noopener noreferrer')
    if (preview) element.contentEditable = 'false'
  }

  return [element]
}

/** Replace root children with a DOM render of inlines (no Vue); `preview`: live preview's look. */
export function writeInlinesToDom(root: HTMLElement, inlines: InlineNode[], preview?: PreviewLinks): void {
  const document = root.ownerDocument
  root.replaceChildren(...inlines.flatMap(inline => renderInline(document, inline, preview)))
}
