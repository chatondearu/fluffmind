<script setup lang="ts">
// Settings → Account (PRD-053 Q1): the name and email your snapshot commits carry. Not in the
// prototype.
import { FluffmindButton, FluffmindTextField, useToast } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { type GitIdentity, identityErrors } from '../../utils/settings'

const { t } = useI18n()
const toast = useToast()
const { vaults } = await useSettings()

const identity = ref<GitIdentity | null>(await $fetch<GitIdentity>('/api/account/git-identity').catch(() => null))
const name = ref(identity.value?.name ?? '')
const email = ref(identity.value?.email ?? '')
const errors = reactive({ name: '', email: '' })
const unset = computed(() => !identity.value?.name)
const repositories = computed(() => (identity.value?.repositories ?? []).map(r => ({
  ...r,
  vault: vaults.value.find(v => v.id === r.vault)?.name ?? r.vault,
})))

async function save() {
  const bad = identityErrors(name.value, email.value)
  errors.name = bad.name ? t('settings.account.nameRule') : ''
  errors.email = bad.email ? t('settings.account.emailRule') : ''
  if (bad.name || bad.email) return
  try {
    identity.value = await $fetch<GitIdentity>('/api/account/git-identity', { method: 'PUT', body: { name: name.value, email: email.value } })
    name.value = identity.value.name
    email.value = identity.value.email
    toast.show(identity.value.name ? t('settings.account.saved') : t('settings.account.cleared'))
  }
  catch {
    toast.show(t('settings.saveFailed'), 'error')
  }
}
</script>

<template>
  <div>
    <h1>{{ t('settings.account.title') }}</h1>
    <h2>{{ t('settings.account.identity') }}</h2>
    <p class="help settings-intro">
      {{ t('settings.account.intro') }}
    </p>
    <p v-if="!identity" role="alert">
      {{ t('settings.account.loadFailed') }}
    </p>
    <form v-else novalidate @submit.prevent="save">
      <FluffmindTextField v-model="name" :label="t('settings.account.name')" :error="errors.name" autocomplete="name" />
      <FluffmindTextField v-model="email" type="email" :label="t('settings.account.email')" :help="t('settings.account.emailHelp')" :error="errors.email" autocomplete="email" />
      <div v-if="unset" class="field" data-testid="identity-in-use">
        <p class="help">
          {{ t('settings.account.inUse', { identity: `${identity.pseudonym.name} <${identity.pseudonym.email}>` }) }}
        </p>
        <p v-for="r in repositories" :key="r.vault" class="help">
          {{ t('settings.account.inUseRepository', { vault: r.vault, identity: `${r.name} <${r.email}>` }) }}
        </p>
      </div>
      <FluffmindButton type="submit" class="settings-action">
        {{ t('settings.save') }}
      </FluffmindButton>
    </form>
  </div>
</template>
