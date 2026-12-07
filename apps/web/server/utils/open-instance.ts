function isLoopbackHost(host: string): boolean {
  const bare = host.replace(/^\[|\]$/g, '')
  return bare === 'localhost' || bare === '::1' || /^127(?:\.\d{1,3}){3}$/.test(bare)
}

/**
 * Why an auth-off server would be reachable by other people, or null when it is not.
 * Callers only ask when auth is off; `FLUFFMIND_ALLOW_OPEN=1` opts out on purpose.
 * `dev`: `nuxi dev` binds localhost when no host is set, a built server binds every interface.
 */
export function openInstanceReason(env: Record<string, string | undefined>, dev: boolean): string | null {
  if (env.FLUFFMIND_ALLOW_OPEN === '1')
    return null

  const host = env.NITRO_HOST || env.HOST || env.NUXT_HOST
  if (host ? !isLoopbackHost(host) : !dev)
    return `it binds a non-loopback host (${host || 'all interfaces'})`

  const publicKey = Object.keys(env).find(key => /^SERVICE_(?:FQDN|URL)_/.test(key) && env[key])
  if (publicKey)
    return `it has a public URL (${publicKey})`

  const authUrl = env.BETTER_AUTH_URL
  if (authUrl && URL.canParse(authUrl) && !isLoopbackHost(new URL(authUrl).hostname))
    return `it has a public URL (BETTER_AUTH_URL=${authUrl})`
  return null
}

export function openInstanceMessage(reason: string): string {
  return [
    `[fluffmind] Refusing to start: authentication is off and ${reason}, so anyone who reaches this server can read and write the vault.`,
    'Enable auth: set AUTH_DISABLED=false with DATABASE_URL, BETTER_AUTH_SECRET and BETTER_AUTH_URL (README § Deploying (Coolify)).',
    'Or listen on loopback only (HOST=127.0.0.1). To run an open instance on purpose, set FLUFFMIND_ALLOW_OPEN=1.',
  ].join('\n')
}
