<script setup lang="ts">
import {
  FluffmindButton,
  FluffmindCard,
  FluffmindDivider,
  FluffmindTextField,
} from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'
import { authClient } from '../composables/useAuth'
import { ensureWorkspaceOnboarding } from '../composables/useOnboarding'
import { getAuthCallbackUrl } from '../utils/auth-callback-url'

const { t } = useI18n()
const route = useRoute()
const { public: { githubOAuthEnabled } } = useRuntimeConfig()
const email = ref('')
const password = ref('')
const loading = ref(false)
const errorMessage = ref<string | null>(null)
const callbackUrl = computed(() => getAuthCallbackUrl(route.query.redirect, '/'))
const infoMessage = computed(() => {
  const reason = route.query.reason
  if (typeof reason !== 'string')
    return null
  if (reason === 'auth-required')
    return t('auth.login.authRequired')
  if (reason === 'invite-only')
    return t('auth.login.inviteOnly')
  return null
})

const oauthErrorMessage = computed(() => {
  const error = route.query.error
  if (typeof error !== 'string')
    return null
  if (error === 'email_not_found') {
    return t('auth.login.githubEmailNotFound')
  }
  return t('auth.login.githubFailed', { error })
})

function extractErrorMessage(error: unknown): string {
  const asRecord = error as { message?: string, statusText?: string }
  return asRecord?.message ?? asRecord?.statusText ?? t('auth.login.failed')
}

async function loginWithEmail() {
  loading.value = true
  errorMessage.value = null

  const response = await authClient.signIn.email({
    email: email.value.trim(),
    password: password.value,
    callbackURL: callbackUrl.value,
  })

  if (response.error) {
    errorMessage.value = extractErrorMessage(response.error)
    loading.value = false
    return
  }

  await ensureWorkspaceOnboarding()
  await navigateTo(callbackUrl.value)
}

async function loginWithGitHub() {
  loading.value = true
  errorMessage.value = null

  const response = await authClient.signIn.social({
    provider: 'github',
    callbackURL: callbackUrl.value,
  })

  if (response.error) {
    errorMessage.value = extractErrorMessage(response.error)
    loading.value = false
    return
  }

  await ensureWorkspaceOnboarding()
  await navigateTo(callbackUrl.value)
}
</script>

<template>
  <main class="flex min-h-[calc(100vh-4rem)] items-center justify-center p-6">
    <FluffmindCard padding="lg" class="w-full max-w-md">
      <h1 class="md3-headline-sm">
        {{ t('auth.login.title') }}
      </h1>
      <p class="mt-2 mb-6 md3-body-md text-on-surface-variant">
        {{ t('auth.login.subtitle') }}
      </p>

      <p v-if="infoMessage" class="mt-2 mb-4 md3-body-md text-tertiary">
        {{ infoMessage }}
      </p>
      <p v-if="oauthErrorMessage" class="mt-2 mb-4 md3-body-md text-error">
        {{ oauthErrorMessage }}
      </p>

      <form class="flex flex-col gap-4" @submit.prevent="loginWithEmail">
        <label class="block">
          <span class="mb-2 block md3-label-lg">{{ t('auth.login.email') }}</span>
          <FluffmindTextField
            v-model="email"
            type="email"
            autocomplete="email"
            required
          />
        </label>
        <label class="block">
          <span class="mb-2 block md3-label-lg">{{ t('auth.login.password') }}</span>
          <FluffmindTextField
            v-model="password"
            type="password"
            autocomplete="current-password"
            required
          />
        </label>

        <p v-if="errorMessage" class="md3-body-md text-error">
          {{ errorMessage }}
        </p>

        <FluffmindButton type="submit" class="w-full" :disabled="loading">
          {{ loading ? t('auth.login.submitting') : t('auth.login.submit') }}
        </FluffmindButton>
      </form>

      <FluffmindDivider v-if="githubOAuthEnabled" class="my-6" />

      <FluffmindButton
        v-if="githubOAuthEnabled"
        variant="secondary"
        class="w-full"
        :disabled="loading"
        @click="loginWithGitHub"
      >
        {{ t('auth.login.github') }}
      </FluffmindButton>

      <p class="mt-6 md3-body-md text-on-surface-variant">
        {{ t('auth.login.noAccount') }}
        <NuxtLink :to="{ path: '/signup', query: route.query }" class="text-primary hover:underline">
          {{ t('auth.login.createAccount') }}
        </NuxtLink>
      </p>
    </FluffmindCard>
  </main>
</template>
