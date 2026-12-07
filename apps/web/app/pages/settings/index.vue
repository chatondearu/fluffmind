<script setup lang="ts">
import {
  FluffmindButton,
  FluffmindCard,
  FluffmindChip,
} from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()

// Env var names and routes shown in <code>: identifiers, never translated.
const code = {
  gitRemoteUrl: 'GIT_REMOTE_URL',
  githubWebhookSecret: 'GITHUB_WEBHOOK_SECRET',
  webhookRoute: 'POST /api/webhooks/github',
  authDisabledFalse: 'AUTH_DISABLED=false',
  betterAuthSecret: 'BETTER_AUTH_SECRET',
  betterAuthUrl: 'BETTER_AUTH_URL',
  githubClientId: 'GITHUB_CLIENT_ID',
  githubClientSecret: 'GITHUB_CLIENT_SECRET',
}

interface SyncStatus {
  remoteConfigured: boolean
  branch: string
  ahead: number
  behind: number
  diverged: boolean
}

interface DeploymentInfo {
  authEnabled: boolean
  gitRemoteConfigured: boolean
  webhookConfigured: boolean
  githubOAuthConfigured: boolean
  branch: string
  sync: SyncStatus | null
}

interface GitHubAppPermissionCheck {
  key: string
  label: string
  scope: 'repository' | 'account'
  requiredLevel: 'read' | 'write'
  required: boolean
  why: string
  ok: boolean
  actual: string | null
}

interface GitHubAppStatus {
  configured: boolean
  slugConfigured: boolean
  webhookSecretConfigured: boolean
  oauthLoginConfigured: boolean
  checks: GitHubAppPermissionCheck[]
  requiredOk: boolean
  recommendedOk: boolean
  permissionsError: string | null
}

const { data, error, pending, refresh } = await useFetch<DeploymentInfo>('/api/deployment-info')
const {
  data: githubApp,
  error: githubAppError,
  pending: githubAppPending,
  refresh: refreshGitHubApp,
} = await useFetch<GitHubAppStatus>('/api/github/app/status')

const permissionLabels = computed<Record<string, string>>(() => ({
  contents: t('settings.page.permissionContents'),
  metadata: t('settings.page.permissionMetadata'),
  members: t('settings.page.permissionMembers'),
  administration: t('settings.page.permissionAdministration'),
  emails: t('settings.page.permissionEmails'),
}))

const levelLabels = computed<Record<string, string>>(() => ({
  read: t('settings.page.levelRead'),
  write: t('settings.page.levelWrite'),
}))

function syncLabel(status: SyncStatus | null | undefined): string {
  if (!status) return t('settings.page.syncUnknown')
  if (!status.remoteConfigured) return t('settings.page.syncLocalOnly')
  if (status.behind > 0 && status.ahead > 0) return t('settings.page.syncBehindAhead', { behind: status.behind, ahead: status.ahead })
  if (status.behind > 0) return t('settings.page.syncBehind', { n: status.behind })
  if (status.ahead > 0) return t('settings.page.syncAhead', { n: status.ahead })
  return t('settings.page.syncUpToDate')
}

function permissionTitle(check: GitHubAppPermissionCheck): string {
  return permissionLabels.value[check.key] || check.label
}

function permissionLevel(check: GitHubAppPermissionCheck): string {
  return levelLabels.value[check.requiredLevel] || check.requiredLevel
}

async function refreshAll(): Promise<void> {
  await Promise.all([refresh(), refreshGitHubApp()])
}
</script>

<template>
  <main class="md3-page">
    <header class="mb-8 flex flex-wrap items-end justify-between gap-4">
      <div>
        <h1 class="md3-display-sm">
          {{ t('settings.page.title') }}
        </h1>
        <p class="mt-1 md3-body-md text-on-surface-variant">
          {{ t('settings.page.subtitle') }}
        </p>
      </div>
      <FluffmindButton variant="secondary" size="sm" as-child>
        <NuxtLink to="/">
          <span class="i-lucide-arrow-left" aria-hidden="true" /> {{ t('settings.page.backToNotes') }}
        </NuxtLink>
      </FluffmindButton>
    </header>

    <p v-if="pending" class="md3-body-md text-on-surface-variant">
      {{ t('settings.page.loading') }}
    </p>

    <FluffmindCard v-else-if="error" padding="lg" variant="outlined">
      <p class="md3-body-md text-error">
        {{ t('settings.page.loadError') }}
      </p>
      <FluffmindButton variant="secondary" class="mt-4" @click="refreshAll()">
        {{ t('settings.page.retry') }}
      </FluffmindButton>
    </FluffmindCard>

    <template v-else-if="data">
      <FluffmindCard padding="lg" class="mb-6">
        <h2 class="mb-4 md3-title-md">
          {{ t('settings.page.deployment') }}
        </h2>
        <dl class="grid gap-3">
          <div class="flex items-center justify-between gap-4">
            <dt class="md3-label-lg">
              {{ t('settings.page.authMode') }}
            </dt>
            <dd>
              <FluffmindChip>{{ data.authEnabled ? t('settings.page.authMulti') : t('settings.page.authSolo') }}</FluffmindChip>
            </dd>
          </div>
          <div class="flex items-center justify-between gap-4">
            <dt class="md3-label-lg">
              {{ t('settings.page.gitBranch') }}
            </dt>
            <dd class="md3-body-md">
              {{ data.branch }}
            </dd>
          </div>
          <div class="flex items-center justify-between gap-4">
            <dt class="md3-label-lg">
              {{ t('settings.page.gitRemote') }}
            </dt>
            <dd class="md3-body-md">
              {{ data.gitRemoteConfigured ? t('settings.page.configured') : t('settings.page.notConfigured') }}
            </dd>
          </div>
          <div class="flex items-center justify-between gap-4">
            <dt class="md3-label-lg">
              {{ t('settings.page.sync') }}
            </dt>
            <dd class="md3-body-md text-right">
              {{ syncLabel(data.sync) }}
            </dd>
          </div>
          <div class="flex items-center justify-between gap-4">
            <dt class="md3-label-lg">
              {{ t('settings.page.githubWebhook') }}
            </dt>
            <dd class="md3-body-md">
              {{ data.webhookConfigured ? t('settings.page.configured') : t('settings.page.notConfigured') }}
            </dd>
          </div>
        </dl>
      </FluffmindCard>

      <FluffmindCard padding="lg" class="mb-6">
        <div class="mb-4 flex flex-wrap items-center justify-between gap-3">
          <h2 class="md3-title-md">
            {{ t('settings.page.githubAppTitle') }}
          </h2>
          <FluffmindButton
            variant="secondary"
            size="sm"
            :disabled="githubAppPending"
            @click="refreshGitHubApp()"
          >
            {{ githubAppPending ? t('settings.page.checking') : t('settings.page.check') }}
          </FluffmindButton>
        </div>

        <p class="mb-4 md3-body-md text-on-surface-variant">
          {{ t('settings.page.githubAppIntro') }}
        </p>

        <p v-if="githubAppError" class="mb-4 md3-body-md text-error">
          {{ t('settings.page.githubAppLoadError') }}
        </p>

        <template v-else-if="githubApp">
          <ul class="mb-4 grid gap-2">
            <li class="flex items-center justify-between gap-3 md3-body-md">
              <span>{{ t('settings.page.appCredentials') }}</span>
              <span
                role="img"
                :aria-label="githubApp.configured ? t('common.configured') : t('common.notConfigured')"
                :class="githubApp.configured ? 'i-lucide-check text-success' : 'i-lucide-circle text-error'"
              />
            </li>
            <li class="flex items-center justify-between gap-3 md3-body-md">
              <span>{{ t('settings.page.appSlug') }}</span>
              <span
                role="img"
                :aria-label="githubApp.slugConfigured ? t('common.configured') : t('common.notConfigured')"
                :class="githubApp.slugConfigured ? 'i-lucide-check text-success' : 'i-lucide-circle text-on-surface-variant'"
              />
            </li>
            <li class="flex items-center justify-between gap-3 md3-body-md">
              <span>{{ t('settings.page.webhookSecret') }}</span>
              <span
                role="img"
                :aria-label="githubApp.webhookSecretConfigured ? t('common.configured') : t('common.notConfigured')"
                :class="githubApp.webhookSecretConfigured ? 'i-lucide-check text-success' : 'i-lucide-circle text-on-surface-variant'"
              />
            </li>
            <li class="flex items-center justify-between gap-3 md3-body-md">
              <span>{{ t('settings.page.oauthLogin') }}</span>
              <span
                role="img"
                :aria-label="githubApp.oauthLoginConfigured ? t('common.configured') : t('common.notConfigured')"
                :class="githubApp.oauthLoginConfigured ? 'i-lucide-check text-success' : 'i-lucide-circle text-on-surface-variant'"
              />
            </li>
          </ul>

          <p v-if="githubApp.permissionsError" class="mb-4 md3-body-md text-error">
            {{ githubApp.permissionsError }}
          </p>

          <p v-if="!githubApp.configured" class="mb-4 md3-body-md text-on-surface-variant">
            {{ t('settings.page.appNotConfigured') }}
          </p>

          <ul class="grid gap-3">
            <li
              v-for="check in githubApp.checks"
              :key="check.key"
              class="rounded-xl bg-surface-container-low px-4 py-3"
            >
              <div class="flex items-start justify-between gap-3">
                <div class="min-w-0">
                  <p class="md3-label-lg">
                    <span
                      role="img"
                      :aria-label="check.ok ? t('common.granted') : t('common.missing')"
                      class="mr-2"
                      :class="check.ok ? 'i-lucide-check text-success' : (check.required ? 'i-lucide-circle text-error' : 'i-lucide-circle text-on-surface-variant')"
                    />
                    {{ permissionTitle(check) }}
                    <span class="text-on-surface-variant">— {{ permissionLevel(check) }}</span>
                  </p>
                  <p class="mt-1 md3-body-md text-on-surface-variant">
                    {{ check.why }}
                    <span v-if="!check.required"> ({{ t('settings.page.recommended') }})</span>
                    <span v-else> ({{ t('settings.page.required') }})</span>
                  </p>
                  <i18n-t
                    v-if="check.actual"
                    keypath="settings.page.actualOnGithub"
                    tag="p"
                    class="mt-1 md3-body-md text-on-surface-variant"
                  >
                    <template #value>
                      <code class="text-on-surface">{{ check.actual }}</code>
                    </template>
                  </i18n-t>
                </div>
                <FluffmindChip variant="outlined">
                  {{ check.scope === 'account' ? t('settings.page.scopeAccount') : t('settings.page.scopeRepository') }}
                </FluffmindChip>
              </div>
            </li>
          </ul>

          <p
            v-if="githubApp.configured && githubApp.requiredOk && githubApp.recommendedOk"
            class="mt-4 md3-body-md text-tertiary"
          >
            {{ t('settings.page.allPermissionsOk') }}
          </p>
          <p
            v-else-if="githubApp.configured && githubApp.requiredOk"
            class="mt-4 md3-body-md text-on-surface-variant"
          >
            {{ t('settings.page.requiredPermissionsOk') }}
          </p>
          <p
            v-else-if="githubApp.configured"
            class="mt-4 md3-body-md text-error"
          >
            {{ t('settings.page.requiredPermissionsMissing') }}
          </p>
        </template>
      </FluffmindCard>

      <FluffmindCard
        v-if="!data.gitRemoteConfigured"
        padding="lg"
        variant="outlined"
        class="mb-6"
      >
        <h2 class="mb-2 md3-title-md">
          {{ t('settings.page.gitSyncTitle') }}
        </h2>
        <p class="md3-body-md text-on-surface-variant">
          {{ t('settings.page.gitSyncIntro') }}
        </p>
        <ul class="mt-3 list-inside list-disc md3-body-md text-on-surface-variant">
          <li><code class="text-on-surface">{{ code.gitRemoteUrl }}</code> — {{ t('settings.page.envGitRemoteUrl') }}</li>
          <i18n-t keypath="settings.page.envWebhookSecret" tag="li">
            <template #name>
              <code class="text-on-surface">{{ code.githubWebhookSecret }}</code>
            </template>
            <template #route>
              <code class="text-on-surface">{{ code.webhookRoute }}</code>
            </template>
          </i18n-t>
        </ul>
        <p class="mt-3 md3-body-md text-on-surface-variant">
          {{ t('settings.page.gitSyncOutro') }}
        </p>
      </FluffmindCard>

      <FluffmindCard
        v-if="!data.authEnabled"
        padding="lg"
        variant="outlined"
        class="mb-6"
      >
        <h2 class="mb-2 md3-title-md">
          {{ t('settings.page.multiAccountTitle') }}
        </h2>
        <p class="md3-body-md text-on-surface-variant">
          {{ t('settings.page.multiAccountIntro') }}
        </p>
        <ul class="mt-3 list-inside list-disc md3-body-md text-on-surface-variant">
          <li><code class="text-on-surface">{{ code.authDisabledFalse }}</code></li>
          <li><code class="text-on-surface">{{ code.betterAuthSecret }}</code> — {{ t('settings.page.envBetterAuthSecret') }}</li>
          <li><code class="text-on-surface">{{ code.betterAuthUrl }}</code> — {{ t('settings.page.envBetterAuthUrl') }}</li>
          <li><code class="text-on-surface">{{ code.githubClientId }}</code> / <code class="text-on-surface">{{ code.githubClientSecret }}</code> — {{ t('settings.page.envGithubClient') }}</li>
        </ul>
        <p class="mt-4 md3-body-md text-on-surface-variant">
          {{ t('settings.page.firstSignup') }}
        </p>
        <FluffmindButton variant="secondary" size="sm" as-child>
          <NuxtLink to="/signup" class="mt-4">
            {{ t('settings.page.createAccount') }}
          </NuxtLink>
        </FluffmindButton>
      </FluffmindCard>

      <FluffmindCard v-else padding="lg" class="mb-6">
        <h2 class="mb-2 md3-title-md">
          {{ t('settings.page.accountTitle') }}
        </h2>
        <p class="mb-4 md3-body-md text-on-surface-variant">
          {{ t('settings.page.accountIntro') }}
        </p>
        <FluffmindButton variant="secondary" size="sm" as-child>
          <NuxtLink to="/settings/workspace">
            {{ t('settings.page.workspaceSettingsLink') }} <span class="i-lucide-arrow-right" aria-hidden="true" />
          </NuxtLink>
        </FluffmindButton>
        <FluffmindButton variant="secondary" size="sm" as-child>
          <NuxtLink to="/settings/admin" class="mt-4">
            {{ t('settings.page.adminLink') }} <span class="i-lucide-arrow-right" aria-hidden="true" />
          </NuxtLink>
        </FluffmindButton>
        <p v-if="!data.githubOAuthConfigured" class="mt-4 md3-body-md text-on-surface-variant">
          {{ t('settings.page.githubLoginNotConfigured') }}
        </p>
      </FluffmindCard>
    </template>
  </main>
</template>
