import { describe, expect, it } from 'vitest'

import { CALLOUT, EMBED, frontmatterEnd, linkAt, markdownDestAt, TAG, WIKILINK } from './matchers'

// The prototype's sample note (prototypes/markdown-source-view/sample.js, PR #270).
const SAMPLE = `---
title: Release checklist
tags: [release, ops]
status: in-progress
owner: "[[People/Camille]]"
due: 2026-12-20
---

# Release checklist

Before tagging \`v1.4.0\`, walk through every step below. See [[Runbooks/Release|the release runbook]] and the **CHANGELOG** for context; ask in #ops if anything is *unclear*.

> [!warning] Freeze
> No merge to \`main\` after Thursday 18:00 unless it fixes a **release blocker**.

## Steps

1. Bump the version in \`crates/fluffmind-server/Cargo.toml\` and \`package.json\`.
2. Run the smoke tests:
   - [x] \`portable-smoke.mjs\` on Linux
   - [ ] same on macOS
3. Write the release notes ([template](templates/release-notes.md)).

![[attachments/release-flow.png]]

\`\`\`bash
# Tag and push; CI publishes the binaries and the image.
VERSION=1.4.0
\`\`\`

Related: [[Runbooks/Rollback]], [[2026-12-05]] · #release/1.4
`

const all = (regexp: RegExp, text = SAMPLE) => [...text.matchAll(regexp)].map(m => m[0])
const lines = (text: string) => (n: number) => text.split('\n')[n - 1]

describe('source view matchers', () => {
  it('finds wikilinks, not embeds', () => {
    expect(all(WIKILINK)).toEqual(['[[People/Camille]]', '[[Runbooks/Release|the release runbook]]', '[[Runbooks/Rollback]]', '[[2026-12-05]]'])
  })

  it('finds embeds', () => {
    expect(all(EMBED)).toEqual(['![[attachments/release-flow.png]]'])
  })

  it('finds callout markers', () => {
    expect(all(CALLOUT)).toEqual(['[!warning]'])
    expect(all(CALLOUT, '> [!note]- Folded')).toEqual(['[!note]-'])
  })

  it('finds tags after a space or at a line start, a bare number included', () => {
    // A tag stops at a character a tag cannot hold (`.`).
    expect(all(TAG)).toEqual(['#ops', '#release/1'])
    expect(all(TAG, '#start and # heading and #42 and a#b')).toEqual(['#start', '#42'])
  })
})

describe('linkAt', () => {
  const line = 'See [[Runbooks/Release|the runbook]] and ![[a/flow.png]] or [[ b ]].'
  it('gives the target of the wikilink or embed under the offset, both ends included', () => {
    expect(linkAt(line, 4)).toBe('Runbooks/Release')
    expect(linkAt(line, 20)).toBe('Runbooks/Release')
    expect(linkAt(line, 36)).toBe('Runbooks/Release')
    expect(linkAt(line, 41)).toBe('a/flow.png')
    expect(linkAt(line, line.indexOf(' b '))).toBe('b')
  })

  it('is null between links and for an empty target', () => {
    expect(linkAt(line, 2)).toBeNull()
    expect(linkAt(line, 38)).toBeNull()
    expect(linkAt('[[ |x]]', 2)).toBeNull()
    expect(linkAt('[[open', 2)).toBeNull()
  })

  it('keeps the character after ]] on the first of two adjacent wikilinks', () => {
    // `linkAt` includes both ends (a caret just after `]]`). Clicks step one character into the mark.
    const line = '[[a]][[b]]'
    expect(linkAt(line, '[[a]]'.length)).toBe('a')
    expect(linkAt(line, '[[a]]'.length + 1)).toBe('b')
  })
})

describe('markdownDestAt', () => {
  const line = 'See [Index](../index.md) and [Vision](<../product/vision.md#H>) plus [y](old/n.md#top "T").'
  it('gives the destination, angles and a title included in the click, an image left out', () => {
    expect(markdownDestAt(line, line.indexOf('Index'))).toBe('../index.md')
    expect(markdownDestAt(line, line.indexOf('../index.md'))).toBe('../index.md')
    expect(markdownDestAt(line, line.indexOf('Vision'))).toBe('<../product/vision.md#H>')
    expect(markdownDestAt(line, line.indexOf('"T"'))).toBe('old/n.md#top')
    const image = '![pic](a.png) [n](n.md)'
    expect(markdownDestAt(image, 2)).toBeNull()
    expect(markdownDestAt(image, image.indexOf('[n]'))).toBe('n.md')
  })

  it('gives the next link when two are adjacent', () => {
    const line = '[a](a.md)[b](b.md)'
    expect(markdownDestAt(line, line.indexOf(')[b]'))).toBe('a.md')
    expect(markdownDestAt(line, line.indexOf('[b]'))).toBe('b.md')
    expect(markdownDestAt(line, line.length)).toBeNull()
  })
})

describe('frontmatterEnd', () => {
  it('gives the closing line of the block', () => {
    expect(frontmatterEnd(lines(SAMPLE))).toBe(7)
  })

  it('is null without a block or when it never closes', () => {
    expect(frontmatterEnd(lines('# Title\n\n---\n'))).toBeNull()
    expect(frontmatterEnd(lines('---\ntitle: open\n'))).toBeNull()
    expect(frontmatterEnd(lines(''))).toBeNull()
  })

  it('closes at the first `---`, not one inside a later fence', () => {
    expect(frontmatterEnd(lines('---\na: 1\n---\n```\n---\n```\n'))).toBe(3)
    // A note opening with a fence holding `---` has no frontmatter.
    expect(frontmatterEnd(lines('```yaml\n---\na: 1\n---\n```\n'))).toBeNull()
  })
})
