import { describe, expect, it } from 'vitest'

import { colourKey, graphModel, layout, layoutTicks, nextZoom, SMALL_GRAPH, viewBox } from './graph-layout'

describe('graphModel', () => {
  it('sorts notes, keeps one link per pair, drops self-links and unknown ends', () => {
    const { ids, edges, degree } = graphModel(['b', 'a', 'c'], [
      { source: 'a', target: 'b' },
      { source: 'b', target: 'a' },
      { source: 'a', target: 'a' },
      { source: 'a', target: 'gone' },
      { source: 'c', target: 'b' },
    ])
    expect(ids).toEqual(['a', 'b', 'c'])
    expect(edges).toEqual([['a', 'b'], ['c', 'b']])
    expect(degree).toEqual({ a: 1, b: 2, c: 1 })
  })
})

describe('layout', () => {
  it('is the same for the same notes in any input order', () => {
    const links = [{ source: 'x/a', target: 'b' }, { source: 'b', target: 'c' }]
    const one = graphModel(['c', 'x/a', 'b'], links)
    const two = graphModel(['b', 'c', 'x/a'], links)
    expect(layout(one.ids, one.edges)).toEqual(layout(two.ids, two.edges))
  })

  it('gives the prototype\'s positions for its Handbook vault (screen parity)', () => {
    const links: [string, string[]][] = [
      ['index', ['guides/onboarding', 'decisions/adr-001-markdown', 'roadmap']],
      ['roadmap', ['guides/onboarding', 'decisions/adr-002-rust-core']],
      ['guides/onboarding', ['roadmap']],
      ['guides/release-process', ['guides/onboarding', 'decisions/adr-002-rust-core']],
      ['guides/writing-style', ['guides/onboarding']],
      ['decisions/adr-001-markdown', ['decisions/adr-002-rust-core', 'index']],
      ['decisions/adr-002-rust-core', ['roadmap']],
      ['journal/2026-12-06', ['roadmap', 'guides/writing-style']],
      ['people/ada', ['guides/onboarding', 'decisions/adr-002-rust-core']],
      ['sprint-board', []],
    ]
    const { ids, edges } = graphModel(links.map(([id]) => id), links.flatMap(([source, ts]) => ts.map(target => ({ source, target }))))
    const P = layout(ids, edges)
    // prototypes/ui-redesign/app.js drawGraph on the same notes (rounded).
    expect([P.index!.x, P.index!.y].map(Math.round)).toEqual([332, 291])
    expect([P.roadmap!.x, P.roadmap!.y].map(Math.round)).toEqual([425, 223])
    expect([P['sprint-board']!.x, P['sprint-board']!.y].map(Math.round)).toEqual([526, 239])
  })

  it('bounds the work for large vaults: fewer steps as notes grow', () => {
    expect(layoutTicks(SMALL_GRAPH)).toBe(300)
    expect(layoutTicks(1000)).toBe(90)
    expect(layoutTicks(5000)).toBe(18)
    expect(layoutTicks(5000) * 5000).toBeLessThanOrEqual(300 * SMALL_GRAPH)
  })

  it('lays out 5000 notes with d3-force in under 3.5 s of CPU time (7 s on CI)', () => {
    const ids = Array.from({ length: 5000 }, (_, i) => `n${String(i).padStart(4, '0')}`)
    // About two links per note, as in a real vault.
    const edges = ids.flatMap((id, i): [string, string][] => [[id, ids[(i * 7 + 1) % ids.length]!], [id, ids[(i * 13 + 5) % ids.length]!]])
    // CPU time (user + system), not wall time: a busy host makes the process wait for a core,
    // which wall time counts and CPU time does not. In the full suite on the dev host: 1.6–2.2 s,
    // also under heavy load (wall time up to 18 s there); 5× the steps took 4.3–6.5 s. CI's
    // runners are slower, so CI only guards against a gross regression; the step count above is
    // the exact check. The 60 s timeout is only a hang guard.
    const cpu = process.cpuUsage()
    const P = layout(ids, edges)
    const { user, system } = process.cpuUsage(cpu)
    expect((user + system) / 1000).toBeLessThan(process.env.CI ? 7000 : 3500)
    expect(Object.keys(P)).toHaveLength(ids.length)
    const points = Object.values(P)
    expect(points.every(p => Number.isFinite(p.x) && Number.isFinite(p.y))).toBe(true)
    // Spread, not piled up: almost every note on a pixel of its own, over a wide area.
    expect(new Set(points.map(p => `${Math.round(p.x)},${Math.round(p.y)}`)).size).toBeGreaterThan(ids.length * 0.95)
    const span = (axis: 'x' | 'y') => Math.max(...points.map(p => p[axis])) - Math.min(...points.map(p => p[axis]))
    expect(span('x')).toBeGreaterThan(500)
    expect(span('y')).toBeGreaterThan(500)
  }, 60_000)
})

describe('viewBox and zoom', () => {
  it('pads the 800×600 box and zooms around its centre', () => {
    expect(viewBox([{ x: 400, y: 300 }])).toBe('-80 -80 960 760')
    expect(viewBox([{ x: 400, y: 300 }], 2)).toBe('160 110 480 380')
  })

  it('zooms in and out within 0.4–3, Fit is 1', () => {
    expect(nextZoom(1, 1.25)).toBe(1.25)
    expect(nextZoom(2.8, 1.25)).toBe(3)
    expect(nextZoom(0.45, 0.8)).toBe(0.4)
    expect(nextZoom(2, 0)).toBe(1)
  })
})

describe('colourKey', () => {
  it('groups by first tag, top folder or nothing', () => {
    expect(colourKey('tag', 'guides/a', ['process', 'docs'])).toBe('process')
    expect(colourKey('tag', 'a', [])).toBe('untagged')
    expect(colourKey('folder', 'guides/a', [])).toBe('guides')
    expect(colourKey('folder', 'a', [])).toBe('root')
    expect(colourKey('none', 'a', ['x'])).toBeNull()
  })
})
