// With PARITY_APP_BIN (a `fluffmind` binary), starts one instance per `app*` project on its
// baseURL port (instances.mjs) and returns the teardown that stops them all, so no server
// outlives the run. If one instance fails to start, the others are stopped before the error.
import path from 'node:path'
import type { FullConfig } from '@playwright/test'

export default async function globalSetup (config: FullConfig) {
  const bin = process.env.PARITY_APP_BIN
  if (!bin)
    return
  const { startInstance } = await import('./instances.mjs')
  const target = path.join(__dirname, '../../target')
  // async: a refused shape rejects like a failed start, after the others have started.
  const started = await Promise.allSettled(config.projects.filter(p => p.metadata.mode).map(async (p) => {
    const { mode, lock } = p.metadata
    if (!(mode === 'solo' && lock === 'none') && !(mode === 'team' && lock === 'users'))
      throw new Error(`PARITY_APP_BIN starts solo/none and team/users instances only; ${p.name} is ${mode}/${lock}`)
    const port = Number(new URL(p.use.baseURL!).port)
    return startInstance({ bin, out: path.join(target, `parity-${p.name}`), port, team: mode === 'team' })
  }))
  const stops = started.flatMap(s => s.status === 'fulfilled' ? [s.value.stop] : [])
  const teardown = async () => { await Promise.all(stops.map(stop => stop())) }
  const failed = started.find(s => s.status === 'rejected')
  if (failed) {
    await teardown()
    throw failed.reason
  }
  return teardown
}
