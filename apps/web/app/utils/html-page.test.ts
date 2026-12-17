import { describe, expect, it } from 'vitest'

import { PAGE_SANDBOX } from './html-page'

describe('PAGE_SANDBOX', () => {
  it('is ADR-033\'s sandbox, without the app origin', () => {
    expect(PAGE_SANDBOX.split(' ')).toEqual(['allow-scripts', 'allow-forms', 'allow-downloads'])
  })
})
