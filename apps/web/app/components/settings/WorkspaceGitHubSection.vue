<script setup lang="ts">
import {
  FluffmindButton,
  FluffmindCard,
  FluffmindCheckbox,
  FluffmindChip,
  FluffmindSelect,
  FluffmindTextArea,
  FluffmindTextField,
} from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

type GitHubSyncMode = 'app' | 'pat' | 'local'

interface GitHubSyncState {
  linked: boolean
  syncMode: GitHubSyncMode
  owner: string | null
  repo: string | null
  authMode: 'app' | 'pat' | null
  appConfigured: boolean
  lastSyncedAt: string | null
  localOverrides: Record<string, boolean>
}

interface GitHubAppInstallation {
  installationId: string
  accountLogin: string
  accountType: string
}

interface GitHubInstallationRepository {
  fullName: string
}

interface WorkspaceMember {
  id: string
  name: string
  email: string
  role: string
}

const props = withDefaults(defineProps<{
  workspaceId: string
  canManage?: boolean
  workspaceSlug?: string
  contentRoots?: string[]
}>(), {
  canManage: true,
  workspaceSlug: '',
  contentRoots: () => [],
})

const emit = defineEmits<{
  'members-changed': []
}>()

const { t, locale } = useI18n()

const githubRepository = ref('')
const githubToken = ref('')
const githubLinked = ref(false)
const githubSyncMode = ref<GitHubSyncMode>('local')
const githubAuthMode = ref<GitHubSyncState['authMode']>(null)
const githubSetupChoice = ref<'app' | 'pat' | 'local' | null>(null)
const unlinkingGitHub = ref(false)
const githubAppConfigured = ref(false)
const githubAppInstallUrl = ref<string | null>(null)
const githubInstallations = ref<GitHubAppInstallation[]>([])
const githubInstallationId = ref('')
const githubInstallationRepositories = ref<GitHubInstallationRepository[]>([])
const githubAppRepository = ref('')
const githubLastSyncedAt = ref<string | null>(null)
const githubLinkError = ref<string | null>(null)
const githubLinkSuccess = ref<string | null>(null)
const createRepoName = ref('')
const createRepoPrivate = ref(true)
const githubSyncError = ref<string | null>(null)
const githubSyncSuccess = ref<string | null>(null)
const linkingGitHub = ref(false)
const creatingGithubRepo = ref(false)
const loadingGitHubInstallations = ref(false)
const loadingGitHubRepositories = ref(false)
const syncingGitHub = ref(false)
const localOverrides = ref<Record<string, boolean>>({})
const workspaceContentRoots = ref<string[]>([...props.contentRoots])
const contentRootsText = ref('')
const members = ref<WorkspaceMember[]>([])

const isLocalSync = computed(() => githubSyncMode.value === 'local')
const githubModeLabel = computed(() => {
  if (githubSyncMode.value === 'app')
    return t('settings.github.modeApp')
  if (githubSyncMode.value === 'pat')
    return t('settings.github.modePat')
  return t('settings.github.modeLocal')
})
const showCreateGithubRepo = computed(() =>
  githubAppConfigured.value
  && props.canManage
  && isLocalSync.value
  && githubSetupChoice.value === 'app'
  && githubInstallations.value.length > 0,
)
const linkedRepositoryLabel = computed(() => {
  if (githubAuthMode.value && githubRepository.value)
    return githubRepository.value
  return '—'
})
const githubInstallationOptions = computed(() => githubInstallations.value.map(installation => ({
  value: installation.installationId,
  label: t('settings.github.installationOption', {
    login: installation.accountLogin,
    type: installation.accountType === 'Organization'
      ? t('settings.github.accountOrganization')
      : t('settings.github.accountPersonal'),
  }),
})))
const githubRepositoryOptions = computed(() => githubInstallationRepositories.value.map(repository => ({
  value: repository.fullName,
  label: repository.fullName,
})))

watch(showCreateGithubRepo, (show) => {
  if (show && !createRepoName.value)
    createRepoName.value = `fluff-${props.workspaceSlug || 'workspace'}`
})

watch(() => props.contentRoots, (roots) => {
  workspaceContentRoots.value = Array.isArray(roots) ? [...roots] : []
}, { deep: true })

function formatDate(value: string | null): string {
  if (!value)
    return t('settings.github.unknownDate')
  const date = new Date(value)
  if (Number.isNaN(date.getTime()))
    return t('settings.github.unknownDate')
  return new Intl.DateTimeFormat(locale.value, { dateStyle: 'medium', timeStyle: 'short' }).format(date)
}

function asString(value: unknown, fallback = ''): string {
  return typeof value === 'string' ? value : fallback
}

function asRecord(value: unknown): Record<string, unknown> {
  return value && typeof value === 'object' ? value as Record<string, unknown> : {}
}

function parseContentRoots(value: string): string[] {
  return value
    .split(/[\n,]/)
    .map(root => root.trim())
    .filter(Boolean)
}

function normalizeMembers(input: unknown): WorkspaceMember[] {
  if (!Array.isArray(input))
    return []
  return input.map((item, index) => {
    const member = asRecord(item)
    return {
      id: asString(member.memberId, asString(member.id, `member-${index}`)),
      role: asString(member.role, 'read'),
      name: asString(member.name, t('settings.github.memberFallback')),
      email: asString(member.email, '—'),
    }
  })
}

function syncLocalOverrideModel(): void {
  const next: Record<string, boolean> = {}
  for (const workspaceMember of members.value)
    next[workspaceMember.id] = Boolean(localOverrides.value[workspaceMember.id])
  localOverrides.value = next
}

function applyGitHubState(state: Partial<GitHubSyncState> | null): void {
  if (!state)
    return

  githubLinked.value = Boolean(state.linked)
  githubSyncMode.value = state.syncMode
    ?? (state.authMode === 'app' || state.authMode === 'pat' ? state.authMode : 'local')
  githubAuthMode.value = state.authMode ?? null
  githubAppConfigured.value = Boolean(state.appConfigured)
  githubLastSyncedAt.value = typeof state.lastSyncedAt === 'string' ? state.lastSyncedAt : null

  if (githubSyncMode.value !== 'local')
    githubSetupChoice.value = null

  if (typeof state.owner === 'string' && typeof state.repo === 'string') {
    githubRepository.value = `${state.owner}/${state.repo}`
    githubAppRepository.value = `${state.owner}/${state.repo}`
  }
  else if (githubSyncMode.value === 'local') {
    githubRepository.value = ''
    githubAppRepository.value = ''
  }

  if (state.localOverrides && typeof state.localOverrides === 'object') {
    localOverrides.value = {
      ...localOverrides.value,
      ...state.localOverrides,
    }
    syncLocalOverrideModel()
  }
}

function selectSyncSetup(choice: 'app' | 'pat' | 'local'): void {
  if (!props.canManage || !isLocalSync.value)
    return
  githubSetupChoice.value = choice
  githubLinkError.value = null
  githubLinkSuccess.value = null
  if (choice === 'app' && githubAppConfigured.value)
    void loadGitHubInstallations()
}

function setLocalOverride(memberId: string, value: boolean): void {
  localOverrides.value = {
    ...localOverrides.value,
    [memberId]: value,
  }
}

function openGitHubAppInstallUrl(): void {
  if (!props.canManage || !githubAppInstallUrl.value)
    return
  window.open(githubAppInstallUrl.value, '_blank', 'noopener,noreferrer')
}

async function loadMembersForOverrides(): Promise<void> {
  if (!props.canManage)
    return
  try {
    const response = await $fetch<{ members: unknown[] }>('/api/workspaces/members', {
      query: { workspaceId: props.workspaceId },
    })
    members.value = normalizeMembers(response.members)
    syncLocalOverrideModel()
  }
  catch {
    // Overrides are optional; sync still works without the member list.
  }
}

async function unlinkGitHubSync(): Promise<void> {
  if (!props.canManage) {
    githubLinkError.value = t('settings.github.unlinkOwnerOnly')
    githubLinkSuccess.value = null
    return
  }

  githubLinkError.value = null
  githubLinkSuccess.value = null
  unlinkingGitHub.value = true
  try {
    const response = await $fetch<GitHubSyncState>('/api/workspaces/github/link', {
      method: 'DELETE',
      query: { workspaceId: props.workspaceId },
    })
    applyGitHubState(response)
    githubSetupChoice.value = null
    githubToken.value = ''
    githubLinkSuccess.value = t('settings.github.unlinked')
  }
  catch (error) {
    const asRecordError = error as { data?: { message?: string }, message?: string }
    githubLinkError.value = asRecordError.data?.message || asRecordError.message || t('settings.github.unlinkError')
  }
  finally {
    unlinkingGitHub.value = false
  }
}

async function loadGitHubInstallations(): Promise<void> {
  if (!githubAppConfigured.value || !props.canManage)
    return

  loadingGitHubInstallations.value = true
  try {
    const [response, installUrl] = await Promise.all([
      $fetch<{ installations: GitHubAppInstallation[] }>('/api/github/installations'),
      $fetch<{ url: string }>('/api/github/app/install-url'),
    ])
    githubInstallations.value = Array.isArray(response.installations) ? response.installations : []
    githubAppInstallUrl.value = installUrl.url
  }
  catch (error) {
    const asRecordError = error as { data?: { message?: string }, message?: string }
    githubLinkError.value = asRecordError.data?.message || asRecordError.message || t('settings.github.installationsLoadError')
  }
  finally {
    loadingGitHubInstallations.value = false
  }
}

async function loadGitHubState(): Promise<void> {
  githubLinkError.value = null
  try {
    const [syncState, appStatus] = await Promise.all([
      $fetch<GitHubSyncState>('/api/workspaces/github/sync', {
        method: 'POST',
        body: { run: false, workspaceId: props.workspaceId },
      }),
      $fetch<{ configured: boolean }>('/api/github/app/status'),
    ])
    applyGitHubState(syncState)
    githubAppConfigured.value = appStatus.configured

    if (githubAppConfigured.value && props.canManage)
      await loadGitHubInstallations()

    await loadMembersForOverrides()
  }
  catch (error) {
    const asRecordError = error as { data?: { message?: string }, message?: string }
    githubLinkError.value = asRecordError.data?.message || asRecordError.message || t('settings.github.stateLoadError')
  }
}

async function selectGitHubInstallation(installationId: string): Promise<void> {
  githubInstallationId.value = installationId
  githubInstallationRepositories.value = []
  githubAppRepository.value = ''

  if (!installationId)
    return

  loadingGitHubRepositories.value = true
  githubLinkError.value = null
  try {
    const response = await $fetch<{ repositories: GitHubInstallationRepository[] }>(`/api/github/installations/${installationId}/repos`)
    githubInstallationRepositories.value = Array.isArray(response.repositories) ? response.repositories : []
  }
  catch (error) {
    const asRecordError = error as { data?: { message?: string }, message?: string }
    githubLinkError.value = asRecordError.data?.message || asRecordError.message || t('settings.github.reposLoadError')
  }
  finally {
    loadingGitHubRepositories.value = false
  }
}

async function linkGitHubAppRepository(): Promise<void> {
  if (!props.canManage) {
    githubLinkError.value = t('settings.github.linkOwnerOnly')
    githubLinkSuccess.value = null
    return
  }

  const repository = githubAppRepository.value.trim()
  const installationId = githubInstallationId.value

  if (!installationId || !repository) {
    githubLinkError.value = t('settings.github.chooseInstallationAndRepo')
    githubLinkSuccess.value = null
    return
  }

  githubLinkError.value = null
  githubLinkSuccess.value = null
  linkingGitHub.value = true
  try {
    const contentRoots = parseContentRoots(contentRootsText.value)
    const response = await $fetch<GitHubSyncState>('/api/workspaces/github/link', {
      method: 'POST',
      body: {
        workspaceId: props.workspaceId,
        mode: 'app',
        repository,
        installationId,
        ...(contentRoots.length ? { contentRoots } : {}),
      },
    })
    applyGitHubState(response)
    if (contentRoots.length)
      workspaceContentRoots.value = contentRoots
    githubLinkSuccess.value = t('settings.github.linkedViaApp')
  }
  catch (error) {
    const asRecordError = error as { data?: { message?: string }, message?: string }
    githubLinkError.value = asRecordError.data?.message || asRecordError.message || t('settings.github.linkAppError')
  }
  finally {
    linkingGitHub.value = false
  }
}

async function linkGitHubRepository(): Promise<void> {
  if (!props.canManage) {
    githubLinkError.value = t('settings.github.linkOwnerOnly')
    githubLinkSuccess.value = null
    return
  }

  const repository = githubRepository.value.trim()
  const syncToken = githubToken.value.trim()

  if (!repository || !syncToken) {
    githubLinkError.value = t('settings.github.repoAndTokenRequired')
    githubLinkSuccess.value = null
    return
  }

  githubLinkError.value = null
  githubLinkSuccess.value = null
  linkingGitHub.value = true
  try {
    const contentRoots = parseContentRoots(contentRootsText.value)
    const response = await $fetch<GitHubSyncState>('/api/workspaces/github/link', {
      method: 'POST',
      body: {
        workspaceId: props.workspaceId,
        mode: 'pat',
        repository,
        syncToken,
        ...(contentRoots.length ? { contentRoots } : {}),
      },
    })
    applyGitHubState(response)
    githubToken.value = ''
    if (contentRoots.length)
      workspaceContentRoots.value = contentRoots
    githubLinkSuccess.value = t('settings.github.linkedViaPat')
  }
  catch (error) {
    const asRecordError = error as { data?: { message?: string }, message?: string }
    githubLinkError.value = asRecordError.data?.message || asRecordError.message || t('settings.github.linkPatError')
  }
  finally {
    linkingGitHub.value = false
  }
}

async function createGithubRepositoryForWorkspace(): Promise<void> {
  creatingGithubRepo.value = true
  githubLinkError.value = null
  githubLinkSuccess.value = null

  try {
    const response = await $fetch<{
      github?: { ok: true, owner: string, repo: string, htmlUrl: string } | { ok: false, message: string }
      authMode?: string | null
    }>('/api/workspaces/github/create-and-link', {
      method: 'POST',
      body: {
        workspaceId: props.workspaceId,
        installationId: githubInstallationId.value,
        name: createRepoName.value.trim() || undefined,
        private: createRepoPrivate.value,
      },
    })

    if (response.github && !response.github.ok) {
      githubLinkError.value = response.github.message
      return
    }

    await loadGitHubState()
    githubLinkSuccess.value = t('settings.github.createdAndLinked')
  }
  catch (error) {
    const asRecordError = error as { data?: { message?: string }, message?: string }
    githubLinkError.value = asRecordError.data?.message || asRecordError.message || t('settings.github.createRepoError')
  }
  finally {
    creatingGithubRepo.value = false
  }
}

async function syncNowFromGitHub(): Promise<void> {
  if (!props.canManage) {
    githubSyncError.value = t('settings.github.syncOwnerOnly')
    githubSyncSuccess.value = null
    return
  }

  githubSyncError.value = null
  githubSyncSuccess.value = null
  syncingGitHub.value = true
  try {
    const response = await $fetch<GitHubSyncState & { result: Record<string, number> }>('/api/workspaces/github/sync', {
      method: 'POST',
      body: {
        workspaceId: props.workspaceId,
        run: true,
        localOverrides: Object.entries(localOverrides.value).map(([memberId, localOverride]) => ({
          memberId,
          localOverride,
        })),
      },
    })
    applyGitHubState(response)
    const result = response.result
    githubSyncSuccess.value = t('settings.github.syncResult', {
      created: result.created,
      updated: result.updated,
      deleted: result.deleted,
    })
    await loadMembersForOverrides()
    emit('members-changed')
  }
  catch (error) {
    const asRecordError = error as { data?: { message?: string }, message?: string }
    githubSyncError.value = asRecordError.data?.message || asRecordError.message || t('settings.github.syncError')
  }
  finally {
    syncingGitHub.value = false
  }
}

watch(() => props.workspaceId, () => {
  void loadGitHubState()
}, { immediate: true })
</script>

<template>
  <FluffmindCard padding="lg" class="mb-6">
    <div class="mb-4 flex flex-wrap items-center justify-between gap-2">
      <h2 class="md3-title-md">
        {{ t('settings.github.title') }}
      </h2>
      <FluffmindChip variant="outlined">
        {{ t('settings.github.modeChip', { mode: githubModeLabel }) }}
      </FluffmindChip>
    </div>

    <p class="mb-4 md3-body-md text-on-surface-variant">
      {{ t('settings.github.intro') }}
    </p>
    <section v-if="workspaceContentRoots.length > 0" class="mb-4">
      <h3 class="md3-title-sm">
        {{ t('settings.github.vaultFolders') }}
      </h3>
      <div class="mt-2 flex flex-wrap gap-2">
        <FluffmindChip v-for="root in workspaceContentRoots" :key="root" variant="outlined">
          <code>{{ root }}</code>
        </FluffmindChip>
      </div>
    </section>

    <!-- Active linked mode -->
    <template v-if="!isLocalSync">
      <section class="rounded-xl bg-surface-container-low p-4">
        <h3 class="md3-title-sm">
          {{ t('settings.github.activeMode', { mode: githubModeLabel }) }}
        </h3>
        <i18n-t keypath="settings.github.repository" tag="p" class="mt-2 md3-body-md">
          <template #repo>
            <code class="text-primary">{{ linkedRepositoryLabel }}</code>
          </template>
        </i18n-t>
        <p class="mt-2 md3-body-md text-on-surface-variant">
          {{ t('settings.github.lastSync', { date: githubLastSyncedAt ? formatDate(githubLastSyncedAt) : t('settings.github.never') }) }}
        </p>
        <div class="mt-4 flex flex-wrap gap-2">
          <FluffmindButton
            variant="secondary"
            :disabled="syncingGitHub || !githubLinked || !canManage"
            @click="syncNowFromGitHub"
          >
            {{ syncingGitHub ? t('settings.github.syncing') : t('settings.github.syncNow') }}
          </FluffmindButton>
          <FluffmindButton
            variant="secondary"
            :disabled="unlinkingGitHub || !canManage"
            @click="unlinkGitHubSync"
          >
            {{ unlinkingGitHub ? t('settings.github.unlinking') : t('settings.github.unlink') }}
          </FluffmindButton>
        </div>

        <ul v-if="canManage && members.length > 0" class="mt-6 divide-y divide-outline-variant border-t border-outline-variant pt-4">
          <li
            v-for="workspaceMember in members"
            :key="workspaceMember.id"
            class="flex flex-wrap items-center justify-between gap-2 py-3"
          >
            <div>
              <p class="md3-title-sm">
                {{ workspaceMember.name }}
              </p>
              <p class="md3-body-md text-on-surface-variant">
                {{ workspaceMember.email }} · {{ workspaceMember.role }}
              </p>
            </div>
            <FluffmindCheckbox
              :model-value="localOverrides[workspaceMember.id] ?? false"
              @update:model-value="setLocalOverride(workspaceMember.id, $event)"
            >
              {{ t('settings.github.localOverride') }}
            </FluffmindCheckbox>
          </li>
        </ul>
      </section>
    </template>

    <!-- Chooser when local -->
    <template v-else>
      <div class="mb-4 flex flex-wrap gap-2">
        <FluffmindButton
          v-if="githubAppConfigured"
          :variant="githubSetupChoice === 'app' ? 'primary' : 'secondary'"
          size="sm"
          :disabled="!canManage"
          @click="selectSyncSetup('app')"
        >
          {{ t('settings.github.modeApp') }}
        </FluffmindButton>
        <FluffmindButton
          :variant="githubSetupChoice === 'pat' ? 'primary' : 'secondary'"
          size="sm"
          :disabled="!canManage"
          @click="selectSyncSetup('pat')"
        >
          {{ t('settings.github.modePat') }}
        </FluffmindButton>
        <FluffmindButton
          :variant="githubSetupChoice === 'local' ? 'primary' : 'secondary'"
          size="sm"
          :disabled="!canManage"
          @click="selectSyncSetup('local')"
        >
          {{ t('settings.github.modeLocal') }}
        </FluffmindButton>
      </div>

      <p v-if="!githubSetupChoice" class="md3-body-md text-on-surface-variant">
        {{ t('settings.github.chooseMode') }}
      </p>

      <section v-else-if="githubSetupChoice === 'local'" class="rounded-xl bg-surface-container-low p-4">
        <h3 class="md3-title-sm">
          {{ t('settings.github.modeLocal') }}
        </h3>
        <p class="mt-1 md3-body-md text-on-surface-variant">
          {{ t('settings.github.localDescription') }}
        </p>
      </section>

      <section
        v-else-if="githubSetupChoice === 'app' && githubAppConfigured"
        class="rounded-xl bg-surface-container-low p-4"
      >
        <div class="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h3 class="md3-title-sm">
              {{ t('settings.github.linkAppTitle') }}
            </h3>
            <p class="mt-1 md3-body-md text-on-surface-variant">
              {{ t('settings.github.linkAppIntro') }}
            </p>
          </div>
          <div class="flex flex-wrap gap-2">
            <FluffmindButton
              variant="secondary"
              size="sm"
              :disabled="!canManage || !githubAppInstallUrl"
              @click="openGitHubAppInstallUrl"
            >
              {{ t('settings.github.installApp') }}
            </FluffmindButton>
            <FluffmindButton
              variant="secondary"
              size="sm"
              :disabled="loadingGitHubInstallations || !canManage"
              @click="loadGitHubInstallations"
            >
              {{ loadingGitHubInstallations ? t('settings.github.loading') : t('settings.github.refreshInstallations') }}
            </FluffmindButton>
          </div>
        </div>

        <div class="mt-4 grid gap-4 md:grid-cols-2">
          <label class="block">
            <span class="mb-2 block md3-label-lg">{{ t('settings.github.installationLabel') }}</span>
            <FluffmindSelect
              :model-value="githubInstallationId"
              :options="githubInstallationOptions"
              :placeholder="t('settings.github.chooseInstallation')"
              :disabled="loadingGitHubInstallations || !canManage"
              @update:model-value="selectGitHubInstallation"
            />
          </label>
          <label class="block">
            <span class="mb-2 block md3-label-lg">{{ t('settings.github.repositoryLabel') }}</span>
            <FluffmindSelect
              v-model="githubAppRepository"
              :options="githubRepositoryOptions"
              :placeholder="t('settings.github.chooseRepository')"
              :disabled="!githubInstallationId || loadingGitHubRepositories || !canManage"
            />
          </label>
        </div>
        <label v-if="workspaceContentRoots.length === 0" class="mt-4 block">
          <span class="mb-2 block md3-label-lg">{{ t('settings.github.vaultFoldersOptional') }}</span>
          <FluffmindTextArea
            v-model="contentRootsText"
            :placeholder="t('settings.github.vaultFoldersPlaceholder')"
            :disabled="!canManage"
          />
          <span class="mt-2 block md3-body-sm text-on-surface-variant">
            {{ t('settings.github.vaultFoldersHint') }}
          </span>
        </label>
        <p v-if="githubInstallationId && !loadingGitHubRepositories && githubInstallationRepositories.length === 0" class="mt-4 md3-body-md text-on-surface-variant">
          {{ t('settings.github.noRepositories') }}
        </p>
        <FluffmindButton
          class="mt-4"
          :disabled="linkingGitHub || !githubInstallationId || !githubAppRepository || !canManage"
          @click="linkGitHubAppRepository"
        >
          {{ linkingGitHub ? t('settings.github.linking') : t('settings.github.linkAppTitle') }}
        </FluffmindButton>

        <section v-if="showCreateGithubRepo" class="mt-6 border-t border-outline-variant pt-6">
          <h3 class="md3-title-sm">
            {{ t('settings.github.createRepoTitle') }}
          </h3>
          <p class="mt-1 md3-body-md text-on-surface-variant">
            {{ t('settings.github.createRepoIntro') }}
          </p>
          <div class="mt-4 grid gap-4 md:grid-cols-2">
            <label class="block">
              <span class="mb-2 block md3-label-lg">{{ t('settings.github.installationLabel') }}</span>
              <FluffmindSelect
                :model-value="githubInstallationId"
                :options="githubInstallationOptions"
                :placeholder="t('settings.github.chooseInstallation')"
                :disabled="loadingGitHubInstallations || !canManage"
                @update:model-value="selectGitHubInstallation"
              />
            </label>
            <label class="block">
              <span class="mb-2 block md3-label-lg">{{ t('settings.github.repoNameLabel') }}</span>
              <FluffmindTextField
                v-model="createRepoName"
                type="text"
                :placeholder="t('settings.github.repoNamePlaceholder')"
              />
            </label>
            <div class="flex items-end">
              <FluffmindCheckbox
                :model-value="createRepoPrivate"
                @update:model-value="createRepoPrivate = $event"
              >
                {{ t('settings.github.privateRepo') }}
              </FluffmindCheckbox>
            </div>
          </div>
          <FluffmindButton
            class="mt-4"
            :disabled="creatingGithubRepo || !githubInstallationId || !canManage"
            @click="createGithubRepositoryForWorkspace"
          >
            {{ creatingGithubRepo ? t('settings.github.creating') : t('settings.github.createRepo') }}
          </FluffmindButton>
        </section>
      </section>

      <section
        v-else-if="githubSetupChoice === 'pat'"
        class="rounded-xl bg-surface-container-low p-4"
      >
        <h3 class="md3-title-sm">
          {{ t('settings.github.linkPatTitle') }}
        </h3>
        <p class="mt-1 md3-body-md text-on-surface-variant">
          {{ t('settings.github.linkPatIntro') }}
        </p>
        <div class="mt-4 grid gap-4 md:grid-cols-2">
          <label class="block">
            <span class="mb-2 block md3-label-lg">{{ t('settings.github.repositoryLabel') }}</span>
            <FluffmindTextField
              v-model="githubRepository"
              type="text"
              :placeholder="t('settings.github.repositoryPlaceholder')"
            />
          </label>
          <label class="block">
            <span class="mb-2 block md3-label-lg">{{ t('settings.github.tokenLabel') }}</span>
            <FluffmindTextField
              v-model="githubToken"
              type="password"
              :placeholder="t('settings.github.tokenPlaceholder')"
            />
          </label>
        </div>
        <label v-if="workspaceContentRoots.length === 0" class="mt-4 block">
          <span class="mb-2 block md3-label-lg">{{ t('settings.github.vaultFoldersOptional') }}</span>
          <FluffmindTextArea
            v-model="contentRootsText"
            :placeholder="t('settings.github.vaultFoldersPlaceholder')"
            :disabled="!canManage"
          />
          <span class="mt-2 block md3-body-sm text-on-surface-variant">
            {{ t('settings.github.vaultFoldersHint') }}
          </span>
        </label>
        <FluffmindButton class="mt-4" :disabled="linkingGitHub || !canManage" @click="linkGitHubRepository">
          {{ linkingGitHub ? t('settings.github.linking') : t('settings.github.linkPat') }}
        </FluffmindButton>
      </section>
    </template>

    <p v-if="!canManage" class="mt-4 md3-body-md text-on-surface-variant">
      {{ t('settings.github.ownersOnly') }}
    </p>
    <p v-if="githubLinkSuccess" class="mt-4 md3-body-md text-tertiary">
      {{ githubLinkSuccess }}
    </p>
    <p v-if="githubLinkError" class="mt-4 md3-body-md text-error">
      {{ githubLinkError }}
    </p>
    <p v-if="githubSyncSuccess" class="mt-4 md3-body-md text-tertiary">
      {{ githubSyncSuccess }}
    </p>
    <p v-if="githubSyncError" class="mt-4 md3-body-md text-error">
      {{ githubSyncError }}
    </p>
  </FluffmindCard>
</template>
