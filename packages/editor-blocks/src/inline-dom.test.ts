// @vitest-environment happy-dom

import { describe, expect, it } from 'vitest'
import { domToInlines, sanitizeLinkUrl, writeInlinesToDom } from './inline-dom'
import { inlinesToMarkdown, parseInlineMarkdown } from './inlines'
import type { InlineNode } from './types'

describe('inline-dom', () => {
  it('round-trips nested marks and text', () => {
    const root = document.createElement('div')
    const inlines: InlineNode[] = [
      { type: 'text', value: 'a' },
      {
        type: 'strong',
        value: '',
        children: [{
          type: 'emphasis',
          value: '',
          children: [{ type: 'text', value: 'b' }],
        }],
      },
      { type: 'inlineCode', value: 'c' },
    ]

    writeInlinesToDom(root, inlines)

    expect(root.querySelector('strong em')?.textContent).toBe('b')
    expect(root.querySelector('code')?.className).toBe('rounded bg-on-surface/8 px-1 font-mono text-[0.9em]')
    expect(inlinesToMarkdown(domToInlines(root))).toBe('a***b***`c`')
  })

  it('round-trips links and wikilinks with styled DOM attributes', () => {
    const root = document.createElement('div')

    writeInlinesToDom(root, [
      {
        type: 'link',
        value: '',
        url: 'https://e.dev',
        children: [{ type: 'text', value: 'n' }],
      },
      { type: 'text', value: ' ' },
      { type: 'wikilink', value: '', target: 'foam/index', alias: 'Home' },
    ])

    const [link, wikilink] = Array.from(root.querySelectorAll('a'))
    expect(link?.className).toBe('text-primary underline decoration-primary/40 underline-offset-2 hover:decoration-primary')
    expect(link?.target).toBe('_blank')
    expect(link?.rel).toBe('noopener noreferrer')
    expect(wikilink?.dataset.wikilink).toBe('true')
    expect(wikilink?.dataset.target).toBe('foam/index')
    expect(wikilink?.dataset.alias).toBe('Home')
    expect(wikilink?.className).toBe('rounded-sm px-0.5 font-medium underline underline-offset-2 text-primary decoration-primary/40 hover:decoration-primary')

    const markdown = inlinesToMarkdown(domToInlines(root))
    expect(markdown).toContain('[n](https://e.dev)')
    expect(markdown).toContain('[[foam/index|Home]]')
  })

  it('maps browser aliases and line breaks to inline nodes', () => {
    const root = document.createElement('div')
    root.innerHTML = '<b>bold</b><i>italic</i><br>next'

    expect(inlinesToMarkdown(domToInlines(root))).toBe('**bold***italic*\nnext')
  })

  it('prefers wikilink metadata over href and omits an absent alias', () => {
    const root = document.createElement('div')
    root.innerHTML = '<a data-wikilink="true" data-target="target" href="/ignored">target</a>'

    expect(domToInlines(root)).toEqual([{
      type: 'wikilink',
      value: 'target',
      target: 'target',
    }])
  })

  it('treats anchors without href as plain text, not links', () => {
    const root = document.createElement('div')
    root.innerHTML = '<a>label</a>'

    expect(domToInlines(root)).toEqual([{ type: 'text', value: 'label' }])
    expect(inlinesToMarkdown(domToInlines(root))).toBe('label')
  })

  it('renders a safe href for allowed schemes and relative URLs', () => {
    const root = document.createElement('div')
    writeInlinesToDom(root, [
      { type: 'link', value: 'x', url: 'https://example.com', children: [{ type: 'text', value: 'x' }] },
    ])
    expect(root.querySelector('a')?.getAttribute('href')).toBe('https://example.com')
  })

  describe('sanitizeLinkUrl', () => {
    it('keeps safe schemes and relative/anchor URLs', () => {
      expect(sanitizeLinkUrl('https://example.com')).toBe('https://example.com')
      expect(sanitizeLinkUrl('http://example.com')).toBe('http://example.com')
      expect(sanitizeLinkUrl('mailto:a@b.com')).toBe('mailto:a@b.com')
      expect(sanitizeLinkUrl('/notes/foo')).toBe('/notes/foo')
      expect(sanitizeLinkUrl('#section')).toBe('#section')
      expect(sanitizeLinkUrl('foo/bar?q=1')).toBe('foo/bar?q=1')
    })

    it('drops dangerous schemes, including obfuscated ones', () => {
      expect(sanitizeLinkUrl('javascript:alert(1)')).toBe('')
      expect(sanitizeLinkUrl('JavaScript:alert(1)')).toBe('')
      expect(sanitizeLinkUrl('  javascript:alert(1)')).toBe('')
      expect(sanitizeLinkUrl('java\tscript:alert(1)')).toBe('')
      expect(sanitizeLinkUrl('data:text/html,<script>alert(1)</script>')).toBe('')
      expect(sanitizeLinkUrl('vbscript:msgbox(1)')).toBe('')
      expect(sanitizeLinkUrl(undefined)).toBe('')
    })

    it('keeps tel: and protocol-relative links in link mode', () => {
      expect(sanitizeLinkUrl('tel:+33100000000')).toBe('tel:+33100000000')
      expect(sanitizeLinkUrl('//example.com/x')).toBe('//example.com/x')
    })

    it('binds only http(s) and relative paths in image mode', () => {
      for (const url of ['https://example.com/a.png', 'http://example.com/a.png', '../attachments/a.png', 'attachments/my photo.png', 'a.png'])
        expect(sanitizeLinkUrl(url, 'image')).toBe(url)
      for (const url of [
        'javascript:alert(1)',
        'JaVaScRiPt:alert(1)',
        'java\tscript:alert(1)',
        'data:image/svg+xml,<svg onload="alert(1)"/>',
        'data:image/png;base64,iVBORw0KGgo=',
        'file:///etc/passwd',
        'mailto:a@b.com',
        'tel:+33100000000',
        'blob:https://example.com/x',
        '//evil.example/x.png',
        '\\\\evil.example/x.png',
        '/\\evil.example/x.png',
        ' //evil.example/x.png',
      ]) expect(sanitizeLinkUrl(url, 'image'), url).toBe('')
    })

    it('never binds another loopback port in image mode', () => {
      expect(sanitizeLinkUrl('http://127.0.0.1:9999/a.png', 'image')).toBe('')
      expect(sanitizeLinkUrl('http://127.0.0.1:9999/a', 'link')).toBe('http://127.0.0.1:9999/a')
    })

    it('neutralizes a javascript: link at render time', () => {
      const root = document.createElement('div')
      writeInlinesToDom(root, [
        { type: 'link', value: 'x', url: 'javascript:alert(1)', children: [{ type: 'text', value: 'x' }] },
      ])
      expect(root.querySelector('a')?.getAttribute('href')).toBe('')
    })
  })

  describe('live preview rendering', () => {
    const preview = {
      resolve: (target: string) => target === 'roadmap' ? 'roadmap' : null,
      noteHref: (id: string) => `/v/handbook/n/${id}`,
      tagHref: (tag: string) => `/v/handbook/tag/${encodeURIComponent(tag)}`,
      tagColor: () => 'blue',
    }

    it('marks resolved and unresolved wikilinks and turns #tags into chips', () => {
      const root = document.createElement('div')
      writeInlinesToDom(root, parseInlineMarkdown('See [[roadmap]] and [[glossary]] #process, not a#b. `#code`'), preview)
      const resolved = root.querySelector('[data-testid="wikilink"]')!
      expect([resolved.textContent, resolved.getAttribute('href'), resolved.className]).toEqual(['roadmap', '/v/handbook/n/roadmap', 'wikilink'])
      const unresolved = root.querySelector('[data-testid="wikilink-unresolved"]') as HTMLElement
      expect([unresolved.textContent, unresolved.dataset.target, unresolved.className]).toEqual(['glossary', 'glossary', 'wikilink unresolved'])
      const chips = Array.from(root.querySelectorAll('[data-testid="tag-chip"]'))
      expect(chips.map(c => [c.textContent, c.getAttribute('href')])).toEqual([['#process', '/v/handbook/tag/process']])
      expect(root.querySelector('code')?.textContent).toBe('#code')
      expect(root.textContent).toBe('See roadmap and glossary #process, not a#b. #code')
    })

    it('opens links to vault files in a new tab, by the attachment rules (card A3)', () => {
      const asked: Array<[string, boolean]> = []
      const files = {
        ...preview,
        resolve: (target: string) => target === 'Plan' || target === 'spec' ? target : null,
        attachment: (target: string, markdown: boolean) => {
          asked.push([target, markdown])
          if (!target.endsWith('spec.pdf') && target !== 'photo.png') return null
          const path = `attachments/${target.split('/').pop()}`
          return { href: `/api/attachments/${path}?vault=handbook`, path }
        },
      }
      const root = document.createElement('div')
      writeInlinesToDom(root, parseInlineMarkdown('[[spec.pdf]] [[photo.png|Photo]] [spec](../attachments/spec.pdf) [[Plan]] [[x.html]] [[../../etc/passwd.pdf]] [web](https://example.com/a.pdf)'), files)
      const links = Array.from(root.querySelectorAll('a')).map(a => [a.textContent, a.getAttribute('href'), a.getAttribute('target'), a.getAttribute('rel'), a.dataset.testid, a.dataset.vaultFile])
      expect(links).toEqual([
        // A resolved file link names its vault file for the host's click handler, as a chip does.
        ['spec.pdf', '/api/attachments/attachments/spec.pdf?vault=handbook', '_blank', 'noopener noreferrer', 'attachment-link', 'attachments/spec.pdf'],
        ['Photo', '/api/attachments/attachments/photo.png?vault=handbook', '_blank', 'noopener noreferrer', 'attachment-link', 'attachments/photo.png'],
        ['spec', '/api/attachments/attachments/spec.pdf?vault=handbook', '_blank', 'noopener noreferrer', 'attachment-link', 'attachments/spec.pdf'],
        ['Plan', '/v/handbook/n/Plan', null, null, 'wikilink', undefined],
        // Not an allowed type: the note rules (unresolved here: a click creates the note).
        ['x.html', '#', null, null, 'wikilink-unresolved', undefined],
        // Unresolved file: no href, so no route and no "Create note".
        ['../../etc/passwd.pdf', null, null, null, 'attachment-unresolved', undefined],
        ['web', 'https://example.com/a.pdf', '_blank', 'noopener noreferrer', undefined, undefined],
      ])
      expect(asked).toEqual([['spec.pdf', false], ['photo.png', false], ['../attachments/spec.pdf', true], ['../../etc/passwd.pdf', false]])
      // Without a resolver (a board card), a file link is unresolved, never a note to create.
      writeInlinesToDom(root, parseInlineMarkdown('[[spec.pdf]]'), preview)
      expect(root.querySelector('a')?.dataset.testid).toBe('attachment-unresolved')
    })

    it('never turns note text into markup', () => {
      const root = document.createElement('div')
      writeInlinesToDom(root, parseInlineMarkdown('<img src=x onerror="alert(1)"> [x](javascript:alert(1)) #<b>t</b>'), preview)
      expect(root.querySelector('img, b, script')).toBeNull()
      expect(root.querySelector('a.web-link')?.getAttribute('href')).toBe('')
    })
  })
})
