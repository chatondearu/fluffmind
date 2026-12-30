/** `127.0.0.0/8`, `[::1]`, IPv4-mapped loopback, `localhost` and the unspecified address. */
const LOOPBACK_HOST = /^(?:127(?:\.\d+){3}|0\.0\.0\.0|\[::1?\]|\[::ffff:7f[0-9a-f]{2}:[0-9a-f]{1,4}\]|(?:.*\.)?localhost\.?)$/

/**
 * An address on this machine that is not the app's own origin (card android-12): cookies ignore
 * the port, so loading it would hand the session to whatever listens there. The host is read
 * after the URL parser, so every way of writing it (`127.1`, `0x7f000001`, `%31%32%37…`) counts.
 */
export function isOtherLoopback(url: string, page: string): boolean {
  let target: URL
  try {
    target = new URL(url, page)
  }
  catch {
    return false
  }
  return LOOPBACK_HOST.test(target.hostname) && target.origin !== new URL(page).origin
}
