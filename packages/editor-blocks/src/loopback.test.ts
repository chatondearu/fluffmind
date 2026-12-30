import { describe, expect, it } from 'vitest'

import { isOtherLoopback } from './loopback'

const PAGE = 'http://127.0.0.1:8788/v/notes'

describe('isOtherLoopback', () => {
  it('catches every way of writing another loopback port', () => {
    for (const url of [
      'http://127.0.0.1:9999/a.png',
      'https://127.0.0.1:8788/a.png',
      'http://127.0.0.1/a.png',
      'HTTP://127.0.0.2:9999/a.png',
      'http://127.1:9999/a.png',
      'http://2130706433:9999/a.png',
      'http://0x7f.0.0.1:9999/a.png',
      'http://0177.0.0.1:9999/a.png',
      'http://%31%32%37.0.0.1:9999/a.png',
      'http://１２７.０.０.１:9999/a.png',
      'http://127.0.0.1.:9999/a.png',
      'http://[::1]:9999/a.png',
      'http://[0:0:0:0:0:0:0:1]:9999/a.png',
      'http://[::ffff:127.0.0.1]:9999/a.png',
      'http://[::]:9999/a.png',
      'http://0.0.0.0:9999/a.png',
      'http://0:9999/a.png',
      'http://localhost:8788/a.png',
      'http://LocalHost.:9999/a.png',
      'http://any.localhost:9999/a.png',
      'http://user:pass@127.0.0.1:9999/a.png',
      'http:\\\\127.0.0.1:9999\\a.png',
    ]) expect(isOtherLoopback(url, PAGE), url).toBe(true)
  })

  it('leaves the app\'s own origin and other hosts alone', () => {
    for (const url of [
      'a.png',
      '/api/attachments/a.png',
      '../attachments/a.png',
      'http:a.png',
      'http://127.0.0.1:8788/api/attachments/a.png',
      'https://example.com/a.png',
      'http://192.168.1.10:9999/a.png',
      'http://128.0.0.1/a.png',
      'http://localhost.example.com/a.png',
      'http://127.example.com/a.png',
    ]) expect(isOtherLoopback(url, PAGE), url).toBe(false)
  })
})
