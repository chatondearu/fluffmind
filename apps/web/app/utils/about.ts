// Settings → About (card android-8), in the Android app.

/** The docs site (`apps/docs`), where the privacy policy is public (PRD-055 O23). */
const DOCS = 'https://chatondearu.github.io/fluffmind/docs'

export function privacyUrl(locale: string): string {
  return `${DOCS}/${locale === 'fr' ? 'fr/' : ''}privacy`
}

/** One part of the build, from `/licences.json` (`scripts/licences.mjs`). */
export interface LicencedPackage {
  kind: string
  name: string
  version: string
  license: string
  source: string
  /** Indices into `Licences.texts`. */
  texts: number[]
}

export interface Licences { packages: LicencedPackage[], texts: string[] }

export const LICENCE_KINDS = ['app', 'crate', 'npm', 'android', 'asset'] as const

/** `null` unless the answer is the list: a build without it answers the SPA's page instead. */
export function parseLicences(data: unknown): Licences | null {
  const list = data as Partial<Licences> | null
  return Array.isArray(list?.packages) && Array.isArray(list.texts) ? list as Licences : null
}

export function licenceGroups(list: Licences) {
  return LICENCE_KINDS
    .map(kind => ({ kind, packages: list.packages.filter(p => p.kind === kind) }))
    .filter(group => group.packages.length)
}

/** A link only to a web page: `git+https://…` and `.git` addresses are cleaned, others dropped. */
export function sourceUrl(source: string): string | null {
  const url = source.replace(/^git\+/, '').replace(/^git:\/\//, 'https://').replace(/\.git$/, '')
  return /^https?:\/\//.test(url) ? url : null
}
