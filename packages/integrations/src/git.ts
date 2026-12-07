import { existsSync } from 'node:fs'
import { mkdir, readdir } from 'node:fs/promises'
import { join } from 'node:path'
import { simpleGit } from 'simple-git'
import type { SimpleGit } from 'simple-git'

export interface WorkingCopyConfig {
  /** Absolute path on disk where the server keeps its working copy for this workspace. */
  path: string
  /** Clean Git remote URL. Omit for local-only mode (commits happen, nothing is pushed). */
  remoteUrl?: string
  /** Runtime-only Git remote URL used for authenticated network operations (may embed a token). */
  networkRemoteUrl?: string
  /** Explicit HTTPS access token (GitHub App installation token or PAT). Preferred over embedding in URL. */
  accessToken?: string
  branch: string
}

async function isEmptyDir(path: string): Promise<boolean> {
  if (!existsSync(path)) return true
  return (await readdir(path)).length === 0
}

function hasGitDir(path: string): boolean {
  return existsSync(join(path, '.git'))
}

function createGit(basePath?: string): SimpleGit {
  // Prefer mutating the process env once over simpleGit().env({...process.env}), which
  // reintroduces PAGER/EDITOR and trips simple-git's block-unsafe-operations plugin.
  process.env.GIT_TERMINAL_PROMPT = '0'
  return basePath ? simpleGit(basePath) : simpleGit()
}

function resolveAccessToken(options: { accessToken?: string, networkRemoteUrl?: string }): string | undefined {
  if (options.accessToken)
    return options.accessToken
  if (!options.networkRemoteUrl)
    return undefined

  try {
    const password = new URL(options.networkRemoteUrl).password
    return password ? decodeURIComponent(password) : undefined
  }
  catch {
    return undefined
  }
}

/** GitHub HTTPS auth via http.extraHeader — avoids interactive credential prompts in Docker. */
function gitHttpsAuthArgs(accessToken?: string): string[] {
  if (!accessToken)
    return []

  const basic = Buffer.from(`x-access-token:${accessToken}`, 'utf8').toString('base64')
  // Do not set credential.helper via -c: simple-git blocks it unless allowUnsafeCredentialHelper.
  return ['-c', `http.extraHeader=Authorization: Basic ${basic}`]
}

export function isGitAuthErrorMessage(message: string): boolean {
  return /could not read Username|Authentication failed|Invalid username or token|terminal prompts disabled|Write access to repository not granted|HTTP Basic: Access denied/i.test(message)
}

/**
 * Sets a repo-local commit identity, idempotently. The server commits on behalf of
 * users — it can't rely on a human's global `git config` existing in whatever
 * environment it runs in (bare Docker image, CI, ...), so every working copy gets one
 * set explicitly rather than failing on "please tell me who you are".
 */
async function ensureCommitIdentity(git: SimpleGit): Promise<void> {
  await git.addConfig('user.name', 'Fluffmind', false, 'local')
  await git.addConfig('user.email', 'fluffmind@localhost', false, 'local')
}

/**
 * True when the remote exists but has no refs yet (e.g. GitHub repo created without
 * `auto_init`). `git clone --branch` fails on those; we init locally and push later.
 */
async function remoteHasRefs(remoteUrl: string, accessToken?: string): Promise<boolean> {
  try {
    const refs = await createGit().raw([
      ...gitHttpsAuthArgs(accessToken),
      'ls-remote',
      remoteUrl,
    ])
    return refs.trim().length > 0
  }
  catch {
    return false
  }
}

/**
 * Working copies whose folder sits inside another repo's work tree (e.g. `<repo>/foam`),
 * or is a non-empty plain folder without the `VAULT_GIT_INIT=1` opt-in.
 * Git is skipped for them: no nested `git init`, and the exported helpers below never
 * commit, push, pull or reset the enclosing repo — files are saved, the owner commits.
 */
const skippedGit = new WeakSet<SimpleGit>()

function skipGit(path: string, reason: string): SimpleGit {
  console.warn(`[git] ${path}: ${reason} — skipping Git for this vault.`)
  const git = createGit(path)
  skippedGit.add(git)
  return git
}

/** Fails closed: only Git's own "not a git repository" answer means "outside". */
async function isInsideWorkTree(path: string): Promise<boolean> {
  try {
    return (await createGit(path).raw(['rev-parse', '--is-inside-work-tree'])).trim() === 'true'
  }
  catch (error) {
    const message = asErrorMessage(error)
    if (/not a git repository/i.test(message)) return false
    // Missing binary, permissions, dubious ownership...: a nested `git init` is worse than no Git.
    console.warn(`[git] ${path}: work-tree probe failed (${message.trim()})`)
    return true
  }
}

/** `git init` the folder, unless it already belongs to an enclosing work tree. */
async function initUnlessNested(path: string, branch: string): Promise<SimpleGit> {
  await mkdir(path, { recursive: true })
  if (await isInsideWorkTree(path))
    return skipGit(path, 'inside an existing Git work tree, or the probe failed (no nested repo)')
  const git = createGit(path)
  await git.init(['--initial-branch', branch])
  return git
}

async function ensureOriginRemote(git: SimpleGit, remoteUrl: string): Promise<void> {
  const remotes = await git.getRemotes(true)
  if (remotes.some(remote => remote.name === 'origin'))
    await git.remote(['set-url', 'origin', remoteUrl])
  else
    await git.addRemote('origin', remoteUrl)
}

/**
 * Prepares the server-side working copy for a workspace:
 * - empty/missing path + remote with commits: clone.
 * - empty/missing path + empty remote (no branches): `git init` + `remote add origin`.
 * - empty/missing path, no remote: `git init` a fresh local repo.
 * - existing files but not yet a repo: Git skipped, unless the operator opts in with
 *   `VAULT_GIT_INIT=1` — then `git init` in place, adopting the existing files. The
 *   folder may sit inside a repo the server cannot see (e.g. a compose bind mount of
 *   `<repo>/foam`), so adopting it is never automatic. Attaching a remote to a
 *   non-empty not-yet-a-repo directory isn't supported here.
 * - already a repo: fetch/checkout the target branch if a remote is configured.
 * - any "init" case where the folder is inside another work tree, or the work-tree
 *   probe fails: no init, Git skipped (see `skippedGit`).
 */
export async function ensureWorkingCopy(config: WorkingCopyConfig): Promise<SimpleGit> {
  const { path, remoteUrl, networkRemoteUrl, accessToken: explicitToken, branch } = config
  const accessToken = resolveAccessToken({ accessToken: explicitToken, networkRemoteUrl })
  let git: SimpleGit

  if (await isEmptyDir(path)) {
    if (remoteUrl && await remoteHasRefs(remoteUrl, accessToken)) {
      await createGit().raw([
        ...gitHttpsAuthArgs(accessToken),
        'clone',
        '--branch',
        branch,
        '--single-branch',
        remoteUrl,
        path,
      ])
      git = createGit(path)
      await git.remote(['set-url', 'origin', remoteUrl])
    }
    else {
      git = await initUnlessNested(path, branch)
      // Never touch the enclosing repo's remotes or identity.
      if (skippedGit.has(git)) return git
      if (remoteUrl) await git.addRemote('origin', remoteUrl)
    }
  }
  else if (!hasGitDir(path)) {
    if (process.env.VAULT_GIT_INIT !== '1')
      return skipGit(path, 'has files but is not a Git repository (set VAULT_GIT_INIT=1 to git init it)')
    git = await initUnlessNested(path, branch)
    if (skippedGit.has(git)) return git
  }
  else {
    git = createGit(path)
    if (remoteUrl) {
      await ensureOriginRemote(git, remoteUrl)
      if (await remoteHasRefs(remoteUrl, accessToken)) {
        await fetchRemote(git, branch, { accessToken })
        const localBranches = await git.branchLocal()
        if (localBranches.all.includes(branch)) {
          await git.checkout(branch)
        }
        else {
          await git.checkoutBranch(branch, `origin/${branch}`)
        }
      }
    }
  }

  await ensureCommitIdentity(git)
  return git
}

async function fetchRemote(
  git: SimpleGit,
  branch: string,
  options: { accessToken?: string, networkRemoteUrl?: string } = {},
): Promise<void> {
  const accessToken = resolveAccessToken(options)
  await git.raw([...gitHttpsAuthArgs(accessToken), 'fetch', 'origin', branch])
}

async function pushRemote(
  git: SimpleGit,
  branch: string,
  options: { accessToken?: string, networkRemoteUrl?: string } = {},
): Promise<void> {
  const accessToken = resolveAccessToken(options)
  // -u sets upstream on first push to an empty GitHub repo (no auto_init).
  await git.raw([...gitHttpsAuthArgs(accessToken), 'push', '-u', 'origin', branch])
}

async function pullRemote(
  git: SimpleGit,
  branch: string,
  options: { accessToken?: string, networkRemoteUrl?: string } = {},
): Promise<void> {
  const accessToken = resolveAccessToken(options)
  // Always rebase: matches commitAndPush and avoids Git's "divergent branches"
  // prompt when pull.rebase is unset (common in Alpine/Docker images).
  // --no-autostash: uncommitted saves (FLUFFMIND_CORE_URL writes files only) make Git
  // refuse the pull instead of a `rebase.autoStash` config stashing and conflicting them.
  await git.raw([...gitHttpsAuthArgs(accessToken), 'pull', '--rebase', '--no-autostash', 'origin', branch])
}

/** Thrown when a rebase-on-push-rejected hits a real conflict. The local commit is
 * always left intact (rebase is aborted, not left half-applied) — this only means the
 * workspace is out of sync with the remote, never that a write was lost. */
export class GitConflictError extends Error {
  constructor(message: string) {
    super(message)
    this.name = 'GitConflictError'
  }
}

/** Thrown when git cannot authenticate to the remote (missing/invalid token). */
export class GitAuthError extends Error {
  constructor(message: string) {
    super(message)
    this.name = 'GitAuthError'
  }
}

export interface CommitPushOptions {
  branch: string
  message: string
  /** Whether this working copy has a remote configured at all — skips push entirely
   * for local-only self-hosting (no GitHub). */
  remoteConfigured: boolean
  /** Runtime-only Git remote URL used for authenticated push and rebase fetches. */
  networkRemoteUrl?: string
  /** Explicit HTTPS access token (preferred). */
  accessToken?: string
}

export interface CommitPushResult {
  /** False if the working tree had no changes to commit. */
  committed: boolean
  pushed: boolean
}

export interface SyncStatus {
  remoteConfigured: boolean
  branch: string
  /** Local commits not on the remote tracking branch. */
  ahead: number
  /** Remote commits not merged locally. */
  behind: number
  /** True when there are unpushed local commits (e.g. after a rejected push / conflict abort). */
  diverged: boolean
}

/**
 * Compares the current branch to its remote tracking ref. Local-only workspaces
 * (no remote configured) always report zero ahead/behind.
 */
export async function getSyncStatus(
  git: SimpleGit,
  options: { branch: string, remoteConfigured: boolean },
): Promise<SyncStatus> {
  const { branch, remoteConfigured } = options

  if (!remoteConfigured || skippedGit.has(git)) {
    return { remoteConfigured: false, branch, ahead: 0, behind: 0, diverged: false }
  }

  let ahead = 0
  let behind = 0

  try {
    const output = await git.raw(['rev-list', '--left-right', '--count', `${branch}...origin/${branch}`])
    const [aheadStr, behindStr] = output.trim().split(/\s+/)
    ahead = Number(aheadStr) || 0
    behind = Number(behindStr) || 0
  }
  catch {
    const status = await git.status()
    ahead = status.ahead ?? 0
    behind = status.behind ?? 0
  }

  return {
    remoteConfigured: true,
    branch,
    ahead,
    behind,
    diverged: ahead > 0,
  }
}

export interface PullFromRemoteResult {
  updated: boolean
  behindBefore: number
}

/**
 * Fetches and rebases the local branch onto origin when the remote is ahead.
 * No-op when already up to date or when no remote is configured.
 * On rebase conflict (or unrelated histories), aborts cleanly and throws GitConflictError.
 */
export async function pullFromRemote(
  git: SimpleGit,
  options: { branch: string, remoteConfigured: boolean, networkRemoteUrl?: string, accessToken?: string },
): Promise<PullFromRemoteResult> {
  const { branch, remoteConfigured, networkRemoteUrl, accessToken } = options
  if (!remoteConfigured || skippedGit.has(git)) {
    return { updated: false, behindBefore: 0 }
  }

  await fetchRemote(git, branch, { networkRemoteUrl, accessToken })
  const before = await getSyncStatus(git, { branch, remoteConfigured })
  if (before.behind === 0) {
    return { updated: false, behindBefore: 0 }
  }

  try {
    await pullRemote(git, branch, { networkRemoteUrl, accessToken })
  }
  catch (error) {
    rethrowIfGitAuthError(error)
    await abortRebaseQuietly(git, branch)
    const message = asErrorMessage(error)
    if (/unrelated histories/i.test(message)) {
      throw new GitConflictError(
        `Cannot pull branch "${branch}": local and remote have unrelated histories. Relink after resetting the workspace working copy, or push with an explicit history strategy.`,
      )
    }
    throw new GitConflictError(
      `Pull rebase conflict on branch "${branch}" — local commits are intact but the workspace is not synced with origin.`,
    )
  }

  return { updated: true, behindBefore: before.behind }
}

/**
 * Fetches origin and hard-resets the local branch to match origin/<branch>.
 * Discards unpushed local commits and uncommitted changes.
 */
export async function resetHardToRemote(
  git: SimpleGit,
  options: { branch: string, accessToken?: string, networkRemoteUrl?: string },
): Promise<void> {
  const { branch } = options
  // A hard reset here would wipe the enclosing repo's work.
  if (skippedGit.has(git))
    throw new GitConflictError('Git is skipped for this vault: it sits inside another Git work tree.')
  try {
    await fetchRemote(git, branch, options)
    await git.raw(['reset', '--hard', `origin/${branch}`])
  }
  catch (error) {
    rethrowIfGitAuthError(error)
    throw new GitConflictError(
      `Failed to reset branch "${branch}" to origin/${branch}: ${asErrorMessage(error)}`,
    )
  }
}

function asErrorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}

/**
 * Abort an in-progress rebase, logging (rather than swallowing) a failed abort. A failed
 * abort leaves the working copy mid-rebase, so the "local commit is intact" guarantee no
 * longer holds — the next write starts from an inconsistent state. Surfacing it in logs
 * makes that recoverable instead of silent.
 */
async function abortRebaseQuietly(git: SimpleGit, branch: string): Promise<void> {
  try {
    await git.rebase(['--abort'])
  }
  catch (abortError) {
    console.warn(
      `[git] Failed to abort rebase on branch "${branch}" — working copy may be left mid-rebase and need a manual reset: ${asErrorMessage(abortError)}`,
    )
  }
}

function rethrowIfGitAuthError(error: unknown): void {
  const message = asErrorMessage(error)
  if (isGitAuthErrorMessage(message))
    throw new GitAuthError(message)
}

function isMissingRemoteRefError(error: unknown): boolean {
  return /couldn'?t find remote ref|fatal: couldn'?t find remote ref|no such ref|unknown revision/i.test(asErrorMessage(error))
}

/**
 * Commits whatever is currently in the working copy, then pushes. On a rejected push
 * (remote has diverged), fetches and rebases on top of the remote branch and retries
 * the push once. A real rebase conflict aborts cleanly and throws GitConflictError —
 * the commit made here is never lost, only left unpushed.
 */
export async function commitAndPush(git: SimpleGit, options: CommitPushOptions): Promise<CommitPushResult> {
  const { branch, message, remoteConfigured, networkRemoteUrl, accessToken } = options
  const auth = { networkRemoteUrl, accessToken }

  if (skippedGit.has(git)) return { committed: false, pushed: false }

  await git.add(['-A'])
  const status = await git.status()
  const committed = status.files.length > 0
  if (committed) await git.commit(message)

  if (!remoteConfigured) return { committed, pushed: false }

  try {
    await pushRemote(git, branch, auth)
    return { committed, pushed: true }
  }
  catch (pushError) {
    rethrowIfGitAuthError(pushError)

    try {
      await fetchRemote(git, branch, auth)
    }
    catch (fetchError) {
      rethrowIfGitAuthError(fetchError)
      // Empty remote (no branches yet): first push should have created it. Surface the
      // original push error instead of a confusing "missing remote ref" from fetch.
      if (isMissingRemoteRefError(fetchError))
        throw pushError
      throw fetchError
    }

    try {
      await git.rebase([`origin/${branch}`])
    }
    catch {
      await abortRebaseQuietly(git, branch)
      throw new GitConflictError(
        `Rebase conflict syncing branch "${branch}" — local commit is intact but not pushed.`,
      )
    }

    try {
      await pushRemote(git, branch, auth)
      return { committed, pushed: true }
    }
    catch (retryError) {
      rethrowIfGitAuthError(retryError)
      throw retryError
    }
  }
}
