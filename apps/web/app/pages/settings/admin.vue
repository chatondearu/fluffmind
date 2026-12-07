<script setup lang="ts">
import {
  FluffmindButton,
  FluffmindCard,
  FluffmindChip,
  FluffmindConfirmDialog,
  FluffmindDialog,
  FluffmindTextField,
} from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'
import { useAdminWorkspaceDanger } from '../../composables/useAdminWorkspaceDanger'

const { t } = useI18n()

interface AdminUser {
  id: string
  email: string
  name: string
  role: string
  disabledAt: string | null
}

interface AdminWorkspaceRow {
  organizationId: string
  name: string
  slug: string
  vaultPath: string
  vaultExists: boolean
  gitRemoteUrl: string | null
  gitBranch: string
  contentRoots: string[]
  githubLinked: boolean
  githubOwner: string | null
  githubRepo: string | null
  ahead: number | null
  behind: number | null
}

interface WorkspaceMemberRow {
  memberId: string
  userId: string
  email: string
  name: string
  role: string
}

interface AdminWorkspaceMembersGroup {
  organizationId: string
  name: string
  slug: string
  members: WorkspaceMemberRow[]
}

interface AdminGithubLinkedWorkspace {
  organizationId: string
  name: string
  slug: string
  owner: string
  repo: string
}

interface AdminGithubInstallationRow {
  id: string
  installationId: string
  accountLogin: string
  accountType: string
  createdAt: string
  updatedAt: string
  linkedWorkspaces: AdminGithubLinkedWorkspace[]
}

interface AdminGithubBundle {
  appStatus: {
    configured: boolean
    slugConfigured: boolean
    webhookSecretConfigured: boolean
    oauthLoginConfigured: boolean
    requiredOk: boolean
    recommendedOk: boolean
    permissionsError: string | null
  }
  installations: AdminGithubInstallationRow[]
  installUrl: string | null
}

const usersLoading = ref(true)
const workspacesLoading = ref(true)
const membersLoading = ref(true)
const githubLoading = ref(true)
const usersError = ref<string | null>(null)
const workspacesError = ref<string | null>(null)
const membersError = ref<string | null>(null)
const githubError = ref<string | null>(null)
const githubActionError = ref<string | null>(null)
const users = ref<AdminUser[]>([])
const workspaces = ref<AdminWorkspaceRow[]>([])
const memberGroups = ref<AdminWorkspaceMembersGroup[]>([])
const orphans = ref<string[]>([])
const githubBundle = ref<AdminGithubBundle | null>(null)

function extractErrorMessage(error: unknown, fallback: string): string {
  const asRecordError = error as { data?: { message?: string }, message?: string }
  return asRecordError.data?.message || asRecordError.message || fallback
}

const {
  actionError: workspaceActionError,
  confirmAction,
  onConfirmAction,
  promptDialog,
  onPromptConfirm,
  resetHard,
  invalidateIndex,
  unlinkGithub,
  deleteWorkspace,
  rebindOrphan,
} = useAdminWorkspaceDanger({
  onAfterMutation: () => {
    void loadWorkspaces()
    void loadMembers()
  },
})

const promptValue = ref('')
watch(() => promptDialog.open, (isOpen) => {
  if (isOpen)
    promptValue.value = promptDialog.initialValue
})

type GithubPendingAction =
  | { kind: 'unlink-all', installation: AdminGithubInstallationRow }
  | { kind: 'remove-db', installation: AdminGithubInstallationRow }

const githubPendingAction = ref<GithubPendingAction | null>(null)
const githubConfirmOpen = computed({
  get: () => githubPendingAction.value !== null,
  set: (open: boolean) => {
    if (!open)
      githubPendingAction.value = null
  },
})

const githubConfirmValue = computed(
  () => githubPendingAction.value?.installation.installationId ?? '',
)

const githubConfirmTitle = computed(() => {
  if (!githubPendingAction.value)
    return ''
  return githubPendingAction.value.kind === 'unlink-all'
    ? t('admin.github.unlinkAllTitle')
    : t('admin.github.removeFromDbTitle')
})

const githubConfirmDescription = computed(() => {
  const pending = githubPendingAction.value
  if (!pending)
    return ''
  const label = pending.kind === 'unlink-all'
    ? t('admin.github.unlinkAllQuestion')
    : t('admin.github.removeFromDbQuestion')
  return t('admin.confirmAction.description', { question: label, value: pending.installation.installationId })
})

const githubConfirmInputLabel = computed(() => {
  const id = githubConfirmValue.value
  return id ? t('admin.confirmAction.inputLabel', { value: id }) : ''
})

async function loadUsers() {
  usersLoading.value = true
  usersError.value = null
  try {
    const response = await $fetch<{ users: AdminUser[] }>('/api/admin/users')
    users.value = response.users
  }
  catch (error) {
    usersError.value = extractErrorMessage(error, t('admin.users.loadError'))
  }
  finally {
    usersLoading.value = false
  }
}

async function loadWorkspaces() {
  workspacesLoading.value = true
  workspacesError.value = null
  try {
    const response = await $fetch<{ workspaces: AdminWorkspaceRow[], orphans: string[] }>('/api/admin/workspaces')
    workspaces.value = response.workspaces
    orphans.value = response.orphans
  }
  catch (error) {
    workspacesError.value = extractErrorMessage(error, t('admin.workspaces.loadError'))
  }
  finally {
    workspacesLoading.value = false
  }
}

async function loadMembers() {
  membersLoading.value = true
  membersError.value = null
  try {
    const response = await $fetch<{ workspaces: AdminWorkspaceMembersGroup[] }>('/api/admin/workspace-members')
    memberGroups.value = response.workspaces
  }
  catch (error) {
    membersError.value = extractErrorMessage(error, t('admin.members.loadError'))
  }
  finally {
    membersLoading.value = false
  }
}

async function loadGithub() {
  githubLoading.value = true
  githubError.value = null
  try {
    githubBundle.value = await $fetch<AdminGithubBundle>('/api/admin/github')
  }
  catch (error) {
    githubError.value = extractErrorMessage(error, t('admin.github.loadError'))
  }
  finally {
    githubLoading.value = false
  }
}

// Load client-side only: these admin endpoints require a session cookie, which a
// top-level SSR `$fetch` does not forward — that produced a guaranteed 401 on the server
// followed by a re-fetch on the client (double request + error flash). Loading refs
// default to true, so SSR and the initial client render both show the loading state.
onMounted(() => {
  void Promise.all([loadUsers(), loadWorkspaces(), loadMembers(), loadGithub()])
})

async function promoteOrDemote(user: AdminUser) {
  const nextRole = user.role === 'admin' ? 'owner' : 'admin'
  await $fetch(`/api/admin/users/${user.id}/role`, {
    method: 'POST',
    body: { role: nextRole },
  })
  await loadUsers()
}

async function setDisabled(user: AdminUser, disabled: boolean) {
  await $fetch(`/api/admin/users/${user.id}/disabled`, {
    method: 'POST',
    body: { disabled },
  })
  await loadUsers()
}

async function revokeSessions(user: AdminUser) {
  await $fetch(`/api/admin/users/${user.id}/sessions/revoke`, {
    method: 'POST',
  })
  await loadUsers()
}

async function runGithubMutation(
  path: string,
  options: { method: 'POST' | 'DELETE', body?: Record<string, unknown> },
) {
  githubActionError.value = null
  try {
    await $fetch(path, options)
    await loadGithub()
  }
  catch (error) {
    githubActionError.value = extractErrorMessage(error, t('admin.danger.actionFailed'))
  }
}

async function resyncInstallation(installation: AdminGithubInstallationRow) {
  await runGithubMutation(
    `/api/admin/github/installations/${installation.installationId}/resync`,
    { method: 'POST' },
  )
}

function unlinkAllWorkspaces(installation: AdminGithubInstallationRow) {
  githubActionError.value = null
  githubPendingAction.value = { kind: 'unlink-all', installation }
}

function removeInstallationFromDb(installation: AdminGithubInstallationRow) {
  githubActionError.value = null
  githubPendingAction.value = { kind: 'remove-db', installation }
}

async function onGithubConfirmAction() {
  const pending = githubPendingAction.value
  githubPendingAction.value = null
  if (!pending)
    return

  const confirmInstallationId = pending.installation.installationId
  if (pending.kind === 'unlink-all') {
    await runGithubMutation(
      `/api/admin/github/installations/${pending.installation.installationId}/unlink-workspaces`,
      { method: 'POST', body: { confirmInstallationId } },
    )
    return
  }

  await runGithubMutation(
    `/api/admin/github/installations/${pending.installation.installationId}`,
    { method: 'DELETE', body: { confirmInstallationId } },
  )
}
</script>

<template>
  <main class="md3-page max-w-4xl">
    <header class="mb-8 flex flex-wrap items-end justify-between gap-4">
      <div>
        <h1 class="md3-display-sm">
          {{ t('admin.page.title') }}
        </h1>
        <p class="mt-1 md3-body-md text-on-surface-variant">
          {{ t('admin.page.subtitle') }}
        </p>
      </div>
    </header>

    <FluffmindCard padding="lg" variant="outlined" class="mb-6">
      <h2 class="md3-title-md mb-1">
        {{ t('admin.members.title') }}
      </h2>
      <p class="mb-4 md3-body-md text-on-surface-variant">
        {{ t('admin.members.intro') }}
      </p>

      <FluffmindCard v-if="membersError" padding="md" variant="outlined" class="mb-4">
        <p class="md3-body-md text-error">
          {{ membersError }}
        </p>
      </FluffmindCard>

      <template v-if="membersLoading">
        <p class="md3-body-md text-on-surface-variant">
          {{ t('admin.members.loading') }}
        </p>
      </template>

      <template v-else-if="!membersError">
        <p
          v-if="!memberGroups.length"
          class="md3-body-md text-on-surface-variant"
        >
          {{ t('admin.members.noWorkspaces') }}
        </p>

        <ul v-else class="divide-y divide-outline-variant">
          <li
            v-for="group in memberGroups"
            :key="group.organizationId"
            class="py-4"
          >
            <div class="flex flex-wrap items-start justify-between gap-4">
              <div class="min-w-0 flex-1">
                <p class="md3-title-sm">
                  {{ group.name }}
                  <span class="text-on-surface-variant">({{ group.slug }})</span>
                </p>

                <p
                  v-if="!group.members.length"
                  class="mt-2 md3-body-sm text-on-surface-variant"
                >
                  {{ t('admin.members.noMembers') }}
                </p>
                <ul v-else class="mt-2 space-y-1">
                  <li
                    v-for="member in group.members"
                    :key="member.memberId"
                    class="md3-body-md"
                  >
                    {{ member.email }}
                    <FluffmindChip class="ml-2 uppercase">
                      {{ member.role }}
                    </FluffmindChip>
                  </li>
                </ul>
              </div>

              <NuxtLink
                :to="`/settings/admin/workspaces/${group.organizationId}`"
                class="md3-body-md text-primary underline"
              >
                {{ t('admin.members.manage') }}
              </NuxtLink>
            </div>
          </li>
        </ul>
      </template>
    </FluffmindCard>

    <FluffmindCard padding="lg" class="mb-6">
      <h2 class="md3-title-md mb-4">
        {{ t('admin.users.title') }}
      </h2>

      <FluffmindCard v-if="usersError" padding="md" variant="outlined" class="mb-4">
        <p class="md3-body-md text-error">
          {{ usersError }}
        </p>
      </FluffmindCard>

      <template v-if="usersLoading">
        <p class="md3-body-md text-on-surface-variant">
          {{ t('admin.users.loading') }}
        </p>
      </template>

      <template v-else-if="!usersError">
        <ul class="divide-y divide-outline-variant">
          <li v-for="user in users" :key="user.id" class="py-4">
            <div class="flex flex-wrap items-start justify-between gap-4">
              <div>
                <p class="md3-title-sm">
                  {{ user.name }} <span class="text-on-surface-variant">({{ user.email }})</span>
                </p>
                <p class="md3-body-md text-on-surface-variant break-all">
                  {{ user.id }}
                </p>
                <div class="mt-2 flex flex-wrap items-center gap-2">
                  <FluffmindChip class="uppercase">
                    {{ user.role }}
                  </FluffmindChip>
                  <FluffmindChip v-if="user.disabledAt" variant="outlined">
                    {{ t('admin.users.disabled') }}
                  </FluffmindChip>
                  <FluffmindChip v-else variant="outlined">
                    {{ t('admin.users.enabled') }}
                  </FluffmindChip>
                </div>
              </div>

              <div class="flex flex-wrap items-center justify-end gap-2">
                <FluffmindButton variant="secondary" size="sm" @click="promoteOrDemote(user)">
                  {{ user.role === 'admin' ? t('admin.users.demote') : t('admin.users.promote') }}
                </FluffmindButton>
                <FluffmindButton
                  variant="secondary"
                  size="sm"
                  @click="setDisabled(user, !user.disabledAt)"
                >
                  {{ user.disabledAt ? t('admin.users.enable') : t('admin.users.disable') }}
                </FluffmindButton>
                <FluffmindButton variant="secondary" size="sm" @click="revokeSessions(user)">
                  {{ t('admin.users.revokeSessions') }}
                </FluffmindButton>
              </div>
            </div>
          </li>
        </ul>
      </template>
    </FluffmindCard>

    <FluffmindCard padding="lg" variant="outlined" class="mb-6">
      <h2 class="md3-title-md mb-1">
        {{ t('admin.workspaces.dangerTitle') }}
      </h2>
      <p class="mb-4 md3-body-md text-on-surface-variant">
        {{ t('admin.workspaces.dangerIntro') }}
      </p>

      <FluffmindCard v-if="workspaceActionError" padding="md" variant="outlined" class="mb-4">
        <p class="md3-body-md text-error">
          {{ workspaceActionError }}
        </p>
      </FluffmindCard>

      <FluffmindCard v-if="workspacesError" padding="md" variant="outlined" class="mb-4">
        <p class="md3-body-md text-error">
          {{ workspacesError }}
        </p>
      </FluffmindCard>

      <template v-if="workspacesLoading">
        <p class="md3-body-md text-on-surface-variant">
          {{ t('admin.workspaces.loading') }}
        </p>
      </template>

      <template v-else-if="!workspacesError">
        <ul class="divide-y divide-outline-variant">
          <li v-for="workspace in workspaces" :key="workspace.organizationId" class="py-4">
            <div class="flex flex-wrap items-start justify-between gap-4">
              <div class="min-w-0 flex-1">
                <p class="md3-title-sm">
                  <NuxtLink
                    :to="`/settings/admin/workspaces/${workspace.organizationId}`"
                    class="text-primary underline"
                  >
                    {{ workspace.name }}
                    <span class="text-on-surface-variant">({{ workspace.slug }})</span>
                  </NuxtLink>
                </p>
                <p class="md3-body-md text-on-surface-variant break-all">
                  {{ workspace.organizationId }}
                </p>
                <p class="mt-1 md3-body-sm text-on-surface-variant break-all">
                  {{ workspace.vaultPath }}
                </p>
                <div class="mt-2 flex flex-wrap items-center gap-2">
                  <FluffmindChip :variant="workspace.vaultExists ? 'filled' : 'outlined'">
                    {{ workspace.vaultExists ? t('admin.workspaces.vaultPresent') : t('admin.workspaces.vaultMissing') }}
                  </FluffmindChip>
                  <FluffmindChip v-if="workspace.githubLinked" variant="outlined">
                    {{ t('admin.workspaces.githubLinked', { owner: workspace.githubOwner, repo: workspace.githubRepo }) }}
                  </FluffmindChip>
                  <FluffmindChip v-else variant="outlined">
                    {{ t('admin.workspaces.githubNotLinked') }}
                  </FluffmindChip>
                  <FluffmindChip v-if="workspace.contentRoots.length" variant="outlined">
                    {{ t('admin.workspaces.roots', { roots: workspace.contentRoots.join(', ') }) }}
                  </FluffmindChip>
                </div>
              </div>

              <div class="flex flex-wrap items-center justify-end gap-2">
                <FluffmindButton
                  v-if="workspace.gitRemoteUrl"
                  variant="danger"
                  size="sm"
                  @click="resetHard(workspace)"
                >
                  {{ t('admin.workspaces.resetHard') }}
                </FluffmindButton>
                <FluffmindButton variant="secondary" size="sm" @click="invalidateIndex(workspace)">
                  {{ t('admin.workspaces.invalidateIndex') }}
                </FluffmindButton>
                <FluffmindButton
                  v-if="workspace.githubLinked"
                  variant="secondary"
                  size="sm"
                  @click="unlinkGithub(workspace)"
                >
                  {{ t('admin.workspaces.forceUnlinkGithub') }}
                </FluffmindButton>
                <FluffmindButton variant="danger" size="sm" @click="deleteWorkspace(workspace)">
                  {{ t('admin.workspaces.delete') }}
                </FluffmindButton>
              </div>
            </div>
          </li>
        </ul>

        <section v-if="orphans.length" class="mt-6 border-t border-outline-variant pt-4">
          <h3 class="md3-title-sm mb-2">
            {{ t('admin.workspaces.orphansTitle') }}
          </h3>
          <p class="mb-3 md3-body-sm text-on-surface-variant">
            {{ t('admin.workspaces.orphansIntro') }}
          </p>
          <ul class="divide-y divide-outline-variant">
            <li v-for="folder in orphans" :key="folder" class="flex flex-wrap items-center justify-between gap-4 py-3">
              <p class="md3-body-md font-mono">
                {{ folder }}
              </p>
              <FluffmindButton variant="secondary" size="sm" @click="rebindOrphan(folder)">
                {{ t('admin.workspaces.rebind') }}
              </FluffmindButton>
            </li>
          </ul>
        </section>
      </template>
    </FluffmindCard>

    <FluffmindCard padding="lg" variant="outlined">
      <h2 class="md3-title-md mb-1">
        {{ t('admin.github.title') }}
      </h2>
      <p class="mb-4 md3-body-md text-on-surface-variant">
        {{ t('admin.github.intro') }}
      </p>

      <FluffmindCard v-if="githubActionError" padding="md" variant="outlined" class="mb-4">
        <p class="md3-body-md text-error">
          {{ githubActionError }}
        </p>
      </FluffmindCard>

      <FluffmindCard v-if="githubError" padding="md" variant="outlined" class="mb-4">
        <p class="md3-body-md text-error">
          {{ githubError }}
        </p>
      </FluffmindCard>

      <template v-if="githubLoading">
        <p class="md3-body-md text-on-surface-variant">
          {{ t('admin.github.loading') }}
        </p>
      </template>

      <template v-else-if="!githubError && githubBundle">
        <section class="mb-6">
          <h3 class="md3-title-sm mb-2">
            {{ t('admin.github.appStatus') }}
          </h3>
          <div class="flex flex-wrap items-center gap-2">
            <FluffmindChip :variant="githubBundle.appStatus.configured ? 'filled' : 'outlined'">
              {{ githubBundle.appStatus.configured ? t('admin.github.appConfigured') : t('admin.github.appNotConfigured') }}
            </FluffmindChip>
            <FluffmindChip :variant="githubBundle.appStatus.slugConfigured ? 'filled' : 'outlined'">
              {{ githubBundle.appStatus.slugConfigured ? t('admin.github.slugOk') : t('admin.github.slugMissing') }}
            </FluffmindChip>
            <FluffmindChip :variant="githubBundle.appStatus.webhookSecretConfigured ? 'filled' : 'outlined'">
              {{ githubBundle.appStatus.webhookSecretConfigured ? t('admin.github.webhookOk') : t('admin.github.webhookMissing') }}
            </FluffmindChip>
            <FluffmindChip :variant="githubBundle.appStatus.oauthLoginConfigured ? 'filled' : 'outlined'">
              {{ githubBundle.appStatus.oauthLoginConfigured ? t('admin.github.oauthOk') : t('admin.github.oauthMissing') }}
            </FluffmindChip>
            <FluffmindChip :variant="githubBundle.appStatus.requiredOk ? 'filled' : 'outlined'">
              {{ githubBundle.appStatus.requiredOk ? t('admin.github.requiredOk') : t('admin.github.requiredKo') }}
            </FluffmindChip>
            <FluffmindChip :variant="githubBundle.appStatus.recommendedOk ? 'filled' : 'outlined'">
              {{ githubBundle.appStatus.recommendedOk ? t('admin.github.recommendedOk') : t('admin.github.recommendedKo') }}
            </FluffmindChip>
          </div>
          <p v-if="githubBundle.appStatus.permissionsError" class="mt-2 md3-body-sm text-error">
            {{ githubBundle.appStatus.permissionsError }}
          </p>
          <p v-if="githubBundle.installUrl" class="mt-3">
            <a
              :href="githubBundle.installUrl"
              target="_blank"
              rel="noopener noreferrer"
              class="md3-body-md text-primary underline"
            >
              {{ t('admin.github.install') }}
            </a>
          </p>
        </section>

        <section>
          <h3 class="md3-title-sm mb-2">
            {{ t('admin.github.installations') }}
          </h3>

          <p
            v-if="!githubBundle.installations.length"
            class="md3-body-md text-on-surface-variant"
          >
            {{ t('admin.github.noInstallations') }}
          </p>

          <ul v-else class="divide-y divide-outline-variant">
            <li
              v-for="installation in githubBundle.installations"
              :key="installation.id"
              class="py-4"
            >
              <div class="flex flex-wrap items-start justify-between gap-4">
                <div class="min-w-0 flex-1">
                  <p class="md3-title-sm">
                    {{ installation.accountLogin }}
                    <span class="text-on-surface-variant">({{ installation.accountType }})</span>
                  </p>
                  <p class="md3-body-md text-on-surface-variant break-all">
                    {{ t('admin.github.installationId', { id: installation.installationId }) }}
                  </p>
                  <p class="md3-body-sm text-on-surface-variant">
                    {{ t('admin.github.dates', { created: installation.createdAt, updated: installation.updatedAt }) }}
                  </p>

                  <div v-if="installation.linkedWorkspaces.length" class="mt-3">
                    <p class="md3-label-md text-on-surface-variant mb-1">
                      {{ t('admin.github.linkedWorkspaces') }}
                    </p>
                    <ul class="divide-y divide-outline-variant rounded-lg border border-outline-variant">
                      <li
                        v-for="ws in installation.linkedWorkspaces"
                        :key="ws.organizationId"
                        class="px-3 py-2"
                      >
                        <p class="md3-body-md">
                          {{ ws.name }}
                          <span class="text-on-surface-variant">({{ ws.slug }})</span>
                        </p>
                        <p class="md3-body-sm text-on-surface-variant break-all">
                          {{ ws.organizationId }} · {{ ws.owner }}/{{ ws.repo }}
                        </p>
                      </li>
                    </ul>
                  </div>
                  <p v-else class="mt-2 md3-body-sm text-on-surface-variant">
                    {{ t('admin.github.noLinkedWorkspaces') }}
                  </p>
                </div>

                <div class="flex flex-wrap items-center justify-end gap-2">
                  <FluffmindButton
                    variant="secondary"
                    size="sm"
                    @click="resyncInstallation(installation)"
                  >
                    {{ t('admin.github.resync') }}
                  </FluffmindButton>
                  <FluffmindButton
                    variant="danger"
                    size="sm"
                    @click="unlinkAllWorkspaces(installation)"
                  >
                    {{ t('admin.github.unlinkAll') }}
                  </FluffmindButton>
                  <FluffmindButton
                    variant="danger"
                    size="sm"
                    @click="removeInstallationFromDb(installation)"
                  >
                    {{ t('admin.github.removeFromDb') }}
                  </FluffmindButton>
                </div>
              </div>
            </li>
          </ul>
        </section>
      </template>
    </FluffmindCard>

    <FluffmindConfirmDialog
      v-model:open="confirmAction.open"
      danger
      :title="confirmAction.title"
      :description="confirmAction.description"
      :confirm-value="confirmAction.confirmValue"
      :confirm-value-label="confirmAction.inputLabel"
      :confirm-label="confirmAction.confirmLabel"
      :cancel-label="t('admin.confirmAction.cancel')"
      :close-label="t('common.close')"
      @confirm="onConfirmAction"
    />

    <FluffmindDialog
      v-model:open="promptDialog.open"
      :title="promptDialog.title"
      :description="promptDialog.description"
      :close-label="t('common.close')"
      @submit="promptValue.trim() && onPromptConfirm(promptValue)"
    >
      <FluffmindTextField v-model="promptValue" :label="promptDialog.placeholder" autocomplete="off" />
      <template #actions>
        <FluffmindButton variant="secondary" @click="promptDialog.open = false">
          {{ t('admin.confirmAction.cancel') }}
        </FluffmindButton>
        <FluffmindButton type="submit" :disabled="!promptValue.trim()">
          {{ promptDialog.confirmLabel }}
        </FluffmindButton>
      </template>
    </FluffmindDialog>

    <FluffmindConfirmDialog
      v-model:open="githubConfirmOpen"
      danger
      :title="githubConfirmTitle"
      :description="githubConfirmDescription"
      :confirm-value="githubConfirmValue"
      :confirm-value-label="githubConfirmInputLabel"
      :confirm-label="t('admin.confirmAction.confirm')"
      :cancel-label="t('admin.confirmAction.cancel')"
      :close-label="t('common.close')"
      @confirm="onGithubConfirmAction"
    />
  </main>
</template>
