import { GitAuthError, isGitAuthErrorMessage } from '@fluffmind/integrations'
import { ContentRootViolationError } from '../vault/content-roots'
import { CoreHttpError } from '../vault/core'
import { VaultConflictError } from '../vault/mutations'
import { VaultReadOnlyError } from '../vault/readonly'
import { PublishTargetError } from '../vault/publish'
import {
  GitConflictError,
  InvalidNoteIdError,
  InvalidWriterIdentityError,
  WorkspaceLockTimeoutError,
  WriterPrefixViolationError,
} from '../vault/write'

/**
 * Maps vault mutation errors to HTTP errors. Prefer this in note/folder write routes.
 * Passes through existing H3 errors (e.g. 409 note already exists).
 */
export function rethrowVaultMutationError(error: unknown): never {
  if (error && typeof error === 'object' && 'statusCode' in error) {
    throw error
  }
  if (error instanceof VaultReadOnlyError) {
    throw createError({
      statusCode: 403,
      statusMessage: 'Vault read-only',
      message: error.message,
    })
  }
  if (error instanceof WorkspaceLockTimeoutError) {
    throw createError({
      statusCode: 503,
      statusMessage: 'Workspace busy',
      message: error.message,
    })
  }
  if (error instanceof GitAuthError || (error instanceof Error && isGitAuthErrorMessage(error.message))) {
    throw createError({
      statusCode: 502,
      statusMessage: 'Git authentication failed',
      message: 'Could not authenticate to the GitHub remote. Check App permissions (Contents: Read and write) or re-link sync in workspace settings.',
    })
  }
  if (error instanceof GitConflictError) {
    throw createError({
      statusCode: 409,
      statusMessage: 'Conflict',
      message: error.message,
    })
  }
  if (error instanceof CoreHttpError) {
    // Core 4xx (invalid path 400, missing 404, conflict 409) pass through; the rest is a bad gateway.
    // The sidebar shows statusMessage, like VaultConflictError: core messages are fixed ASCII text.
    const clientError = error.status >= 400 && error.status < 500
    throw createError({
      statusCode: clientError ? error.status : 502,
      statusMessage: clientError ? error.message : 'Core unavailable',
      message: error.message,
    })
  }
  if (error instanceof VaultConflictError) {
    throw createError({
      statusCode: 409,
      statusMessage: error.message,
    })
  }
  if (error instanceof ContentRootViolationError) {
    throw createError({
      statusCode: 400,
      statusMessage: 'Content root violation',
      message: error.message,
    })
  }
  if (error instanceof InvalidNoteIdError) {
    throw createError({
      statusCode: 400,
      statusMessage: error.message,
    })
  }
  if (error instanceof InvalidWriterIdentityError) {
    throw createError({
      statusCode: 400,
      statusMessage: 'Invalid writer',
      message: error.message,
    })
  }
  if (error instanceof WriterPrefixViolationError) {
    throw createError({
      statusCode: 403,
      statusMessage: 'Writer prefix violation',
      message: error.message,
    })
  }
  if (error instanceof PublishTargetError) {
    throw createError({
      statusCode: 400,
      statusMessage: 'Invalid publish target',
      message: error.message,
    })
  }
  throw error
}
