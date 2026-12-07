<script setup lang="ts">
import {
  FluffmindButton,
  FluffmindCard,
  FluffmindChip,
  FluffmindConfirmDialog,
} from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'
import WorkspaceAgentSection from '../../../../components/settings/WorkspaceAgentSection.vue'
import WorkspaceGitHubSection from '../../../../components/settings/WorkspaceGitHubSection.vue'
import WorkspaceMembersSection from '../../../../components/settings/WorkspaceMembersSection.vue'
import { useAdminWorkspaceDanger } from '../../../../composables/useAdminWorkspaceDanger'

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

const { t } = useI18n()
const route = useRoute()
const workspaceId = computed(() => String(route.params.id || ''))

const loading = ref(true)
const pageError = ref<string | null>(null)
const workspace = ref<AdminWorkspaceRow | null>(null)
const membersReloadKey = ref(0)
const sectionsReloadKey = ref(0)

const membersSectionKey = computed(
  () => `${workspaceId.value}:${sectionsReloadKey.value}:${membersReloadKey.value}`,
)
const sectionsKey = computed(() => `${workspaceId.value}:${sectionsReloadKey.value}`)

function extractErrorMessage(error: unknown, fallback: string): string {
  const asRecordError = error as { data?: { message?: string }, message?: string, statusCode?: number }
  if (asRecordError.statusCode === 403)
    return t('admin.workspace.adminRequired')
  return asRecordError.data?.message || asRecordError.message || fallback
}

async function loadWorkspace(): Promise<void> {
  loading.value = true
  pageError.value = null
  try {
    const response = await $fetch<{ workspaces: AdminWorkspaceRow[] }>('/api/admin/workspaces')
    const found = response.workspaces.find(row => row.organizationId === workspaceId.value)
    if (!found) {
      workspace.value = null
      pageError.value = t('admin.workspace.notFound')
      return
    }
    workspace.value = found
    sectionsReloadKey.value += 1
  }
  catch (error) {
    workspace.value = null
    pageError.value = extractErrorMessage(error, t('admin.workspace.loadError'))
  }
  finally {
    loading.value = false
  }
}

const {
  actionError: workspaceActionError,
  confirmAction,
  onConfirmAction,
  resetHard,
  invalidateIndex,
  unlinkGithub,
  deleteWorkspace,
} = useAdminWorkspaceDanger({
  onAfterMutation: loadWorkspace,
  onDeleted: async () => {
    await navigateTo('/settings/admin')
  },
})

function onMembersChanged(): void {
  membersReloadKey.value += 1
}

// Same pattern as admin.vue: session cookie is not forwarded on SSR $fetch.
onMounted(() => {
  void loadWorkspace()
})
</script>

<template>
  <main class="md3-page max-w-3xl">
    <header class="mb-8">
      <p class="mb-3">
        <NuxtLink to="/settings/admin" class="md3-body-md text-primary underline">
          <span class="i-lucide-arrow-left" aria-hidden="true" /> {{ t('admin.page.title') }}
        </NuxtLink>
      </p>
      <template v-if="workspace">
        <h1 class="md3-display-sm">
          {{ workspace.name }}
        </h1>
        <p class="mt-1 md3-body-md text-on-surface-variant">
          {{ workspace.slug }}
          <span class="mx-1">·</span>
          <span class="break-all">{{ workspace.organizationId }}</span>
        </p>
      </template>
      <template v-else>
        <h1 class="md3-display-sm">
          {{ t('admin.workspace.title') }}
        </h1>
      </template>
    </header>

    <FluffmindCard v-if="pageError" padding="md" variant="outlined" class="mb-6">
      <p class="md3-body-md text-error">
        {{ pageError }}
      </p>
    </FluffmindCard>

    <p v-if="loading" class="md3-body-md text-on-surface-variant">
      {{ t('admin.workspace.loading') }}
    </p>

    <template v-else-if="workspace">
      <div class="mb-6 flex flex-wrap items-center gap-2">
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

      <WorkspaceMembersSection
        :key="`members-${membersSectionKey}`"
        :workspace-id="workspaceId"
        :can-manage="true"
      />
      <WorkspaceAgentSection
        :key="`agent-${sectionsKey}`"
        :workspace-id="workspaceId"
        :can-manage="true"
      />
      <WorkspaceGitHubSection
        :key="`github-${sectionsKey}`"
        :workspace-id="workspaceId"
        :can-manage="true"
        :workspace-slug="workspace.slug"
        :content-roots="workspace.contentRoots"
        @members-changed="onMembersChanged"
      />

      <FluffmindCard padding="lg" variant="outlined" class="mt-6">
        <h2 class="md3-title-md mb-1">
          {{ t('admin.workspace.dangerTitle') }}
        </h2>
        <p class="mb-4 md3-body-md text-on-surface-variant">
          {{ t('admin.workspaces.dangerIntro') }}
        </p>

        <FluffmindCard v-if="workspaceActionError" padding="md" variant="outlined" class="mb-4">
          <p class="md3-body-md text-error">
            {{ workspaceActionError }}
          </p>
        </FluffmindCard>

        <p class="mb-3 md3-body-sm text-on-surface-variant break-all">
          {{ workspace.vaultPath }}
        </p>

        <div class="flex flex-wrap items-center gap-2">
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
      </FluffmindCard>
    </template>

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
  </main>
</template>
