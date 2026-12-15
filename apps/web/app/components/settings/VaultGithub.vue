<script setup lang="ts">
import { FluffmindButton, FluffmindConfirmDialog, FluffmindRadioGroup, FluffmindSecretBox, FluffmindTextField, useToast } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import type { GithubStatus } from '../../composables/useGithubStatus'

// Settings → Vault, a GitHub vault (github.rs; not in the prototype: app-only parity item
// `settings.vault-github`): its repository, branch, updates, last fetch and state for the
// vault's owners; update settings and the deploy key (rotate, delete) for whoever edits the
// entry (admins, the solo owner). The key's private half never leaves the server.
const props = defineProps<{ vault: string, status: GithubStatus, canEdit: boolean }>()
const emit = defineEmits<{ changed: [status: GithubStatus] }>()
const { t, locale } = useI18n()
const toast = useToast()

const remote = computed(() => props.status.snapshot?.remote)
const update = ref(remote.value?.update ?? 'auto')
const interval = ref(String(remote.value?.intervalMinutes ?? 5))
const busy = ref(false)
const publicKey = ref(props.status.publicKey ?? '')
const previousKey = ref('')
const rotating = ref(false)
const deleting = ref(false)
const overSsh = computed(() => !props.status.remote?.startsWith('https://'))

const lastFetch = computed(() => remote.value?.lastFetch
  ? new Date(remote.value.lastFetch * 1000).toLocaleString(locale.value)
  : t('settings.vault.github.never'))
const state = computed(() => {
  const s = props.status.snapshot
  if (!s || !remote.value) return ''
  if (s.status === 'diverged' || s.status === 'error' || s.status === 'foreign-writer') return s.message ?? s.status
  if (remote.value.behind > 0) return t('settings.vault.github.behind', remote.value.behind)
  return t('settings.vault.github.upToDate')
})
// ADR-034 § 5: the branch's writer marker, and "Claim writer" while this instance is not it
// (only where snapshots push).
const writer = computed(() => props.status.snapshot?.writer ?? null)
const writerText = computed(() => {
  const w = writer.value
  if (!w) return t('settings.vault.github.writerNone')
  if (w.ours) return t('settings.vault.github.writerOurs')
  return t('settings.vault.github.writerOther', { name: w.label || t('settings.vault.github.anotherInstance'), since: w.since ? new Date(w.since).toLocaleString(locale.value) : '?' })
})
const canClaim = computed(() => props.status.snapshot?.mode === 'sync' && !writer.value?.ours)
const errorOf = (error: unknown) => (error as { data?: { error?: string } }).data?.error ?? t('settings.saveFailed')
const gitApi = (action = '') => `/api/vaults/${encodeURIComponent(props.vault)}/git${action}`
const adminApi = (path: string) => `/api/admin/vaults/${encodeURIComponent(props.vault)}/${path}`

async function run(action: 'check' | 'apply') {
  if (busy.value) return
  busy.value = true
  try {
    const next = await $fetch<GithubStatus>(gitApi(`/${action}`), { method: 'POST', body: {} })
    emit('changed', next)
    const failed = next.snapshot?.status === 'error' || next.snapshot?.status === 'diverged'
    toast.show(failed ? (next.snapshot?.message ?? t('settings.saveFailed')) : t(action === 'check' ? 'settings.vault.github.checked' : 'settings.vault.github.applied'), failed ? 'error' : undefined)
  }
  catch (error) {
    toast.show(errorOf(error), 'error')
  }
  finally {
    busy.value = false
  }
}

async function saveUpdates() {
  const minutes = Number(interval.value)
  if (!Number.isInteger(minutes) || minutes < 1 || minutes > 1440) {
    interval.value = String(remote.value?.intervalMinutes ?? 5)
    return toast.show(t('settings.vault.github.intervalInvalid'), 'error')
  }
  try {
    await $fetch(adminApi('git'), { method: 'PATCH', body: { update: update.value, intervalMinutes: minutes } })
    emit('changed', await $fetch<GithubStatus>(gitApi()))
    toast.show(t('settings.vault.saved'))
  }
  catch (error) {
    toast.show(errorOf(error), 'error')
  }
}

async function rotate() {
  try {
    const res = await $fetch<{ publicKey: string, previousKey?: string }>(adminApi('key'), { method: 'POST', body: { rotate: true } })
    publicKey.value = res.publicKey
    previousKey.value = res.previousKey ?? ''
  }
  catch (error) {
    toast.show(errorOf(error), 'error')
  }
}

async function removeKey() {
  try {
    await $fetch(adminApi('key'), { method: 'DELETE', body: {} })
    previousKey.value = publicKey.value
    publicKey.value = ''
    toast.show(t('settings.vault.github.keyDeleted'))
  }
  catch (error) {
    toast.show(errorOf(error), 'error')
  }
}
</script>

<template>
  <section :aria-labelledby="`github-${vault}`">
    <h2 :id="`github-${vault}`">
      {{ t('settings.vault.github.title') }}
    </h2>
    <dl class="gh-facts">
      <dt>{{ t('settings.vault.github.repository') }}</dt>
      <dd><code>{{ status.remote }}</code></dd>
      <dt>{{ t('settings.vault.github.branch') }}</dt>
      <dd>{{ remote?.branch }}</dd>
      <dt>{{ t('settings.vault.github.lastFetch') }}</dt>
      <dd>{{ lastFetch }}</dd>
      <dt>{{ t('settings.vault.github.state') }}</dt>
      <dd data-testid="github-state">
        {{ state }}
      </dd>
      <dt>{{ t('settings.vault.github.writer') }}</dt>
      <dd data-testid="github-writer">
        {{ writerText }}
      </dd>
    </dl>
    <p v-if="remote?.pushRefused" class="help settings-notice" role="note">
      {{ t('settings.vault.github.pushRefused') }}
    </p>
    <div class="setting-actions">
      <FluffmindButton variant="secondary" :disabled="busy" @click="run('check')">
        <span class="i-lucide-refresh-cw" aria-hidden="true" />
        {{ t('settings.vault.github.check') }}
      </FluffmindButton>
      <FluffmindButton v-if="(remote?.behind ?? 0) > 0" :disabled="busy" @click="run('apply')">
        {{ t('settings.vault.github.apply') }}
      </FluffmindButton>
      <ShellClaimWriter
        v-if="canClaim"
        :vault="vault"
        :writer="writer"
        :label="t('settings.vault.github.claim')"
        variant="secondary"
        @changed="emit('changed', $event)"
      />
    </div>

    <h2>{{ t('settings.vault.github.updates') }}</h2>
    <FluffmindRadioGroup
      v-model="update"
      :label="t('settings.vault.github.updates')"
      label-hidden
      :disabled="!canEdit"
      :options="[
        { value: 'auto', label: t('onboarding.github.update.auto') },
        { value: 'notify', label: t('onboarding.github.update.notify') },
      ]"
      @update:model-value="saveUpdates"
    />
    <div class="field gh-interval">
      <FluffmindTextField
        v-model="interval"
        type="number"
        inputmode="numeric"
        :label="t('settings.vault.github.interval')"
        :disabled="!canEdit"
        @change="saveUpdates"
      />
    </div>

    <template v-if="canEdit && overSsh">
      <h2>{{ t('settings.vault.github.key') }}</h2>
      <p class="help settings-intro">
        {{ publicKey ? t('settings.vault.github.keyHelp') : t('settings.vault.github.noKey') }}
      </p>
      <div v-if="publicKey" class="field">
        <FluffmindSecretBox
          :value="publicKey"
          :copy-label="t('onboarding.github.copyKey')"
          :copied-message="t('onboarding.github.keyCopied')"
          :copy-failed-message="t('common.copyFailed')"
        />
      </div>
      <div v-if="previousKey" class="field">
        <span class="setting-title">{{ t('settings.vault.github.oldKey') }}</span>
        <FluffmindSecretBox
          :value="previousKey"
          :copy-label="t('onboarding.github.copyKey')"
          :copied-message="t('onboarding.github.keyCopied')"
          :copy-failed-message="t('common.copyFailed')"
        />
      </div>
      <div class="setting-actions">
        <FluffmindButton variant="secondary" @click="rotating = true">
          {{ publicKey ? t('settings.vault.github.rotate') : t('onboarding.github.createKey') }}
        </FluffmindButton>
        <FluffmindButton v-if="publicKey" variant="danger" @click="deleting = true">
          {{ t('settings.vault.github.deleteKey') }}
        </FluffmindButton>
      </div>
      <FluffmindConfirmDialog
        v-model:open="rotating"
        :title="t('settings.vault.github.rotateConfirm')"
        :description="t('settings.vault.github.rotateDescription')"
        :confirm-label="t('settings.vault.github.rotateAction')"
        :cancel-label="t('dialog.cancel')"
        :close-label="t('common.close')"
        @confirm="rotate"
      />
      <FluffmindConfirmDialog
        v-model:open="deleting"
        :title="t('settings.vault.github.deleteConfirm')"
        :description="t('settings.vault.github.deleteDescription')"
        :confirm-label="t('settings.vault.github.deleteAction')"
        :cancel-label="t('dialog.cancel')"
        :close-label="t('common.close')"
        danger
        @confirm="removeKey"
      />
    </template>
  </section>
</template>

<style scoped>
.gh-facts { display: grid; grid-template-columns: max-content 1fr; gap: var(--fm-space-xxs) var(--fm-space-md); margin: 0 0 var(--fm-space-sm); }
.gh-facts dt { color: var(--fm-slate); }
.gh-facts dd { margin: 0; min-width: 0; overflow-wrap: anywhere; color: var(--fm-ink); }
.gh-facts code { font-family: var(--fm-font-mono); font-size: 0.875em; }
.gh-interval { max-width: 12rem; margin-top: var(--fm-space-sm); }
@media (max-width: 47.99rem) {
  .gh-facts { grid-template-columns: 1fr; }
  .gh-facts dd { margin-bottom: var(--fm-space-xs); }
  .setting-actions :deep(button) { min-height: 2.75rem; }
}
</style>
