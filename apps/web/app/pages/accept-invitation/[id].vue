<script setup lang="ts">
import {
  FluffmindButton,
  FluffmindCard,
} from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'
import { authClient, useAuth } from '../../composables/useAuth'
import { ensureWorkspaceOnboarding } from '../../composables/useOnboarding'
import { getAuthCallbackUrl } from '../../utils/auth-callback-url'
import { acceptInvitationWithFallback } from '../../utils/invitations'

const { t } = useI18n()
const route = useRoute()
const { data: authSession, isPending } = await useAuth()

const invitationId = computed(() => {
  const rawId = route.params.id
  return typeof rawId === 'string' ? rawId : ''
})

const loading = ref(false)
const accepted = ref(false)
const errorMessage = ref<string | null>(null)
const started = ref(false)

const postAcceptRedirect = computed(() => getAuthCallbackUrl(route.query.redirect, '/settings/workspace'))
const loginLink = computed(() => `/login?redirect=${encodeURIComponent(route.fullPath)}`)

function extractErrorMessage(error: unknown): string {
  const asError = error as {
    data?: { message?: string }
    message?: string
  }
  return asError.data?.message
    || asError.message
    || t('auth.invitation.failed')
}

async function acceptInvitation() {
  if (started.value || !invitationId.value || !authSession.value?.session)
    return

  started.value = true
  loading.value = true
  errorMessage.value = null

  try {
    await acceptInvitationWithFallback(
      invitationId.value,
      (id) => {
        const endpoint = `/api/workspaces/invitations/${encodeURIComponent(id)}/accept`
        return $fetch<{ ok: true }>(endpoint, { method: 'POST' })
      },
      id => authClient.organization.acceptInvitation({ invitationId: id }),
    )

    accepted.value = true

    await ensureWorkspaceOnboarding()
    await navigateTo(postAcceptRedirect.value)
  } catch (error) {
    errorMessage.value = extractErrorMessage(error)
  } finally {
    loading.value = false
  }
}

watchEffect(() => {
  if (isPending)
    return
  void acceptInvitation()
})
</script>

<template>
  <main class="flex min-h-[calc(100vh-4rem)] items-center justify-center p-6">
    <FluffmindCard padding="lg" class="w-full max-w-md">
      <h1 class="md3-headline-sm">
        {{ t('auth.invitation.title') }}
      </h1>

      <p v-if="!invitationId" class="mt-4 md3-body-md text-error">
        {{ t('auth.invitation.invalid') }}
      </p>

      <template v-else-if="!authSession?.session && !isPending">
        <p class="mt-4 mb-6 md3-body-md text-on-surface-variant">
          {{ t('auth.invitation.signInRequired') }}
        </p>
        <FluffmindButton class="w-full" @click="navigateTo(loginLink)">
          {{ t('auth.invitation.goToLogin') }}
        </FluffmindButton>
      </template>

      <template v-else-if="loading">
        <p class="mt-4 md3-body-md text-on-surface-variant">
          {{ t('auth.invitation.accepting') }}
        </p>
      </template>

      <template v-else-if="accepted">
        <p class="mt-4 mb-6 md3-body-md text-tertiary">
          {{ t('auth.invitation.accepted') }}
        </p>
        <FluffmindButton class="w-full" @click="navigateTo('/settings/workspace')">
          {{ t('auth.invitation.openSettings') }}
        </FluffmindButton>
      </template>

      <template v-else-if="errorMessage">
        <p class="mt-4 mb-6 md3-body-md text-error">
          {{ errorMessage }}
        </p>
        <FluffmindButton variant="secondary" class="w-full" @click="started = false; void acceptInvitation()">
          {{ t('auth.invitation.retry') }}
        </FluffmindButton>
      </template>
    </FluffmindCard>
  </main>
</template>
