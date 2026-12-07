import matter from 'gray-matter'
import { remark } from 'remark'
import remarkGfm from 'remark-gfm'
import type { Root } from 'mdast'

export interface ParsedNote {
  /** Frontmatter fields (date, tags, statut, ...) — an untyped bag, the vault doesn't enforce a schema. */
  frontmatter: Record<string, unknown>
  /** Raw markdown body, frontmatter stripped. */
  content: string
  /**
   * mdast AST of `content`. Reused for both indexing (wikilink extraction, issue #11)
   * and viewer rendering (issue #17) — see the P0 plan: deliberately not a second,
   * independent markdown -> HTML renderer.
   */
  ast: Root
}

const processor = remark().use(remarkGfm)

function rejectJsFrontmatter(): never {
  throw new Error('JavaScript front matter (---js / ---javascript) is not supported')
}

/**
 * gray-matter's built-in `javascript` engine (`---js`, `---javascript`, any case) `eval`s
 * the block: a note in the vault would run code on the server. Every call passes these
 * options. YAML stays on gray-matter's js-yaml 3 `safeLoad` (no `!!js/*` tags); passing
 * options also skips gray-matter's unbounded content-keyed cache.
 */
const MATTER_OPTIONS = {
  engines: { javascript: { parse: rejectJsFrontmatter, stringify: rejectJsFrontmatter } },
}

/**
 * Parses a single note's raw file content into frontmatter + markdown AST.
 * Read-only: never touches disk, has no knowledge of file paths.
 */
export function parseNote(raw: string): ParsedNote {
  const { data, content } = matter(raw, MATTER_OPTIONS)
  const ast = processor.parse(content)
  return { frontmatter: data, content, ast }
}

/**
 * Combines markdown body with optional YAML frontmatter for disk writes.
 * Skips the frontmatter block when there are no fields to preserve.
 */
export function serializeNoteFile(content: string, frontmatter: Record<string, unknown> = {}): string {
  if (Object.keys(frontmatter).length === 0) {
    return content
  }
  // stringify re-parses `content` as a front-matter document, so it needs the options too
  return matter.stringify(content, frontmatter, MATTER_OPTIONS)
}
