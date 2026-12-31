// What the Android app hides (PRD-055 O11): `/api/session` says `android`, and the SPA offers
// nothing that cannot work on a phone. "Cannot work" is about the phone: a remote server's
// vault (`server` set) keeps what its server does.

/** Git of a vault: none on the phone itself (it has no `git`); a remote server's stays. */
export function showsGit(session: { android?: boolean } | undefined, vault: { server?: unknown } | undefined): boolean {
  return !session?.android || !!vault?.server
}

/**
 * The Settings sections with nothing to do on a phone: agents (with the CLI and its service),
 * lock and devices, and the account's Git identity.
 */
export const PHONE_HIDDEN_SECTIONS = ['agents', 'security', 'account']
