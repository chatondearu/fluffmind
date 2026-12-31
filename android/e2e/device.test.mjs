// The far sides must tell "no such file" from a failure: "nothing was uploaded" and "nothing is
// there in clear" would pass on any error otherwise. Usage: node --test android/e2e/device.test.mjs
import assert from 'node:assert/strict'
import http from 'node:http'
import { test } from 'node:test'

import { s3Folder, webdavFolder } from './device.mjs'

test('a WebDAV read answers null for a 404 alone', async () => {
  const server = http.createServer((request, response) => {
    if (request.method === 'MKCOL') return void response.writeHead(201).end()
    response.writeHead(Number(request.url.split('/').at(-1))).end('body')
  })
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve))
  try {
    const far = await webdavFolder({ url: `http://127.0.0.1:${server.address().port}/`, user: 'u', password: 'p' }, 'f')
    assert.equal(String(await far.read('200')), 'body')
    assert.equal(await far.read('404'), null)
    for (const status of ['401', '500']) await assert.rejects(far.read(status), new RegExp(status))
  }
  finally {
    server.closeAllConnections()
    server.close()
  }
})

test('an S3 read that cannot reach the store throws', async () => {
  process.env.AWS_MAX_ATTEMPTS = '1'
  // Nothing listens on port 1. Needs `aws`, as sync.mjs does.
  const far = s3Folder({ endpoint: 'http://127.0.0.1:1', bucket: 'b', key: 'k', secret: 's' }, 'p')
  await assert.rejects(far.read('note.md'), /Could not connect/)
})
