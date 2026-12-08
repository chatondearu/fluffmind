// The installable app's icons (apps/web/public): the brand mark of the lock page and the
// onboarding (a white "F" on --fm-primary, radius-md on a 40px tile) as PNGs, no dependency.
// Run again after a brand change: node scripts/pwa-icons.mjs
import { writeFileSync } from 'node:fs'
import { deflateSync } from 'node:zlib'

const OUT = new URL('../apps/web/public/', import.meta.url)
const BG = [0x56, 0x45, 0xD4] // --fm-primary (light)
const FG = [0xFF, 0xFF, 0xFF] // --fm-on-primary
// The "F" in unit-square rectangles: stem, top bar, middle bar.
const F = [[0.36, 0.27, 0.47, 0.73], [0.36, 0.27, 0.66, 0.37], [0.36, 0.465, 0.62, 0.555]]

const CRC = Array.from({ length: 256 }, (_, n) => {
  let c = n
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xEDB88320 ^ (c >>> 1) : c >>> 1
  return c >>> 0
})
const crc = buf => (buf.reduce((c, b) => CRC[(c ^ b) & 0xFF] ^ (c >>> 8), 0xFFFFFFFF) ^ 0xFFFFFFFF) >>> 0

function chunk(type, data) {
  const len = Buffer.alloc(4)
  len.writeUInt32BE(data.length)
  const body = Buffer.concat([Buffer.from(type), data])
  const sum = Buffer.alloc(4)
  sum.writeUInt32BE(crc(body))
  return Buffer.concat([len, body, sum])
}

/** RGBA PNG, 4×4 supersampled edges; `radius` 0.2 = 8px on the 40px tile. */
function icon(size, radius) {
  const S = 4
  const inTile = (x, y) => {
    const cx = Math.min(Math.max(x, radius), 1 - radius)
    const cy = Math.min(Math.max(y, radius), 1 - radius)
    return (x - cx) ** 2 + (y - cy) ** 2 <= radius ** 2
  }
  const inF = (x, y) => F.some(([x0, y0, x1, y1]) => x >= x0 && x < x1 && y >= y0 && y < y1)
  const row = size * 4 + 1
  const raw = Buffer.alloc(size * row) // filter byte 0 on every row
  for (let py = 0; py < size; py++) {
    for (let px = 0; px < size; px++) {
      let tile = 0
      let fg = 0
      for (let sy = 0; sy < S; sy++) {
        for (let sx = 0; sx < S; sx++) {
          const x = (px + (sx + 0.5) / S) / size
          const y = (py + (sy + 0.5) / S) / size
          if (inTile(x, y)) {
            tile++
            if (inF(x, y))
              fg++
          }
        }
      }
      const t = fg / Math.max(tile, 1)
      const o = py * row + 1 + px * 4
      for (let i = 0; i < 3; i++) raw[o + i] = Math.round(BG[i] * (1 - t) + FG[i] * t)
      raw[o + 3] = Math.round(255 * tile / (S * S))
    }
  }
  const ihdr = Buffer.alloc(13)
  ihdr.writeUInt32BE(size, 0)
  ihdr.writeUInt32BE(size, 4)
  ihdr[8] = 8 // bit depth
  ihdr[9] = 6 // RGBA
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]),
    chunk('IHDR', ihdr),
    chunk('IDAT', deflateSync(raw, { level: 9 })),
    chunk('IEND', Buffer.alloc(0)),
  ])
}

writeFileSync(new URL('icon-192.png', OUT), icon(192, 0.2))
writeFileSync(new URL('icon-512.png', OUT), icon(512, 0.2))
// Square: Apple rounds the corners itself.
writeFileSync(new URL('apple-touch-icon.png', OUT), icon(180, 0))
