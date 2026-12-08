<script setup lang="ts">
import { FluffmindButton, FluffmindConfirmDialog, FluffmindDialog, FluffmindRadioGroup, FluffmindTextField, useToast } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { endSession, loadVaults } from '../../composables/useVaults'
import { device, span, toMillis } from '../../utils/settings'

// Settings → Security (UI-9, prototype securityHtml). Solo: the lock (PUT /api/lock: the
// current secret first, a PIN only on a loopback bind; removing a lock is CLI-only) and,
// once locked, the apps of other computers signed in with it (RS1, PRD-045 Q6). Team:
// your sessions (GET/DELETE /api/sessions), sign out everywhere, your password.
const { t } = useI18n()
const toast = useToast()
const { team, session } = await useSettings()

type Lock = 'none' | 'pin' | 'password'
const mode = computed<Lock>(() => (session.value?.mode === 'pin' || session.value?.mode === 'password') ? session.value.mode : 'none')
const choice = ref<Lock>(mode.value)
const loopback = computed(() => session.value?.loopback !== false)
const editable = computed(() => session.value?.lockEditable !== false)
const lockHelp = computed(() => [
  t('settings.security.lockHelp'),
  mode.value !== 'none' ? t('settings.security.noLockCli') : '',
  editable.value ? '' : t('settings.security.lockNotEditable'),
].filter(Boolean).join(' '))

// --- Secret dialog (solo lock, team password) ---
const dialog = ref<null | 'pin' | 'password'>(null)
const dialogOpen = computed({ get: () => !!dialog.value, set: (open) => { if (!open) dialog.value = null } })
const current = ref('')
const next = ref('')
const repeat = ref('')
const errors = reactive({ current: '', next: '', repeat: '' })
// Team: always your own password. Solo: the lock's secret, asked whenever a lock is set.
const needsCurrent = computed(() => team.value || mode.value !== 'none')
const currentLabel = computed(() => team.value || mode.value === 'password' ? t('settings.security.currentPassword') : t('settings.security.currentPin'))
watch(dialog, () => {
  current.value = ''
  next.value = ''
  repeat.value = ''
  Object.assign(errors, { current: '', next: '', repeat: '' })
})

function openSecret() {
  dialog.value = team.value ? 'password' : choice.value === 'pin' ? 'pin' : 'password'
}

async function saveSecret() {
  const kind = dialog.value
  if (!kind) return
  Object.assign(errors, { current: '', next: '', repeat: '' })
  if (needsCurrent.value && !current.value) errors.current = t('settings.security.currentRequired')
  if (kind === 'pin' && !/^\d{6,}$/.test(next.value)) errors.next = t('settings.security.pinRule')
  if (kind === 'password' && next.value.length < 8) errors.next = t('settings.security.passwordRule')
  if (!errors.next && next.value !== repeat.value) errors.repeat = t('settings.security.mismatch')
  if (errors.current || errors.next || errors.repeat) return
  try {
    if (team.value)
      await $fetch('/api/account/password', { method: 'POST', body: { current: current.value, password: next.value } })
    else
      await $fetch('/api/lock', { method: 'PUT', body: { mode: kind, secret: next.value, ...(needsCurrent.value ? { current: current.value } : {}) } })
    dialog.value = null
    toast.show(kind === 'pin' ? t('settings.security.pinSaved') : t('settings.security.passwordSaved'))
    await loadVaults()
    choice.value = mode.value
  }
  catch (error) {
    const e = error as { statusCode?: number, data?: { error?: string, attemptsLeft?: number, retryAfter?: number } }
    if (e.statusCode === 401)
      errors.current = e.data?.attemptsLeft !== undefined ? t('settings.security.wrongCurrentLeft', { n: e.data.attemptsLeft }) : t('settings.security.wrongCurrent')
    else if (e.statusCode === 429)
      errors.current = t('settings.security.tooMany', { n: e.data?.retryAfter ?? 30 })
    else
      errors.next = e.data?.error ?? t('settings.saveFailed')
  }
}

// --- Team: sessions ---
// `kind: 'device'` is the FluffMind app of another computer (RS1), named by its `label`.
interface Session { id: string, current: boolean, kind?: 'browser' | 'device', label?: string | null, userAgent: string | null, createdAt: string, lastSeenAt: string | null }
const sessions = ref<Session[]>(team.value ? await $fetch<Session[]>('/api/sessions').catch(() => []) : [])
const now = Date.now()
function deviceName(s: Session) {
  if (s.kind === 'device') return t('settings.security.app', { label: s.label ?? '' })
  if (s.current) return t('settings.security.thisBrowser')
  const { browser, os } = device(s.userAgent)
  if (browser && os) return t('settings.security.device', { browser, os })
  return browser ?? os ?? t('settings.security.unknownDevice')
}
function lastActive(s: Session) {
  if (s.current) return t('settings.time.now')
  const ms = toMillis(s.lastSeenAt) ?? toMillis(s.createdAt)
  if (ms === null) return ''
  const d = span(ms, now)
  return d.unit === 'now' ? t('settings.time.justNow') : t(`settings.time.ago.${d.unit}`, { n: d.n })
}
async function signOut(s: Session) {
  try {
    await $fetch(`/api/sessions/${encodeURIComponent(s.id)}`, { method: 'DELETE', body: {} })
    sessions.value = sessions.value.filter(x => x.id !== s.id)
    toast.show(t('settings.security.signedOut', { device: deviceName(s) }))
  }
  catch {
    toast.show(t('settings.saveFailed'), 'error')
  }
}
// --- Solo: the apps of other computers signed in with the lock (GET/DELETE /api/devices) ---
interface Device { id: string, label: string | null, createdAt: string, lastSeenAt: string | null }
const devices = ref<Device[]>(!team.value && mode.value !== 'none' ? await $fetch<Device[]>('/api/devices').catch(() => []) : [])
function deviceActive(d: Device) {
  return lastActive({ id: d.id, current: false, userAgent: null, createdAt: d.createdAt, lastSeenAt: d.lastSeenAt })
}
async function signOutDevice(d: Device) {
  const name = t('settings.security.app', { label: d.label ?? '' })
  try {
    await $fetch(`/api/devices/${encodeURIComponent(d.id)}`, { method: 'DELETE', body: {} })
    devices.value = devices.value.filter(x => x.id !== d.id)
    toast.show(t('settings.security.signedOut', { device: name }))
  }
  catch {
    toast.show(t('settings.saveFailed'), 'error')
  }
}

const everywhere = ref(false)
async function signOutEverywhere() {
  await $fetch('/api/sessions/revoke-all', { method: 'POST', body: {} }).catch(() => {})
  window.location.reload()
}
</script>

<template>
  <div>
    <h1>{{ t('settings.security.title') }}</h1>
    <template v-if="team">
      <h2>{{ t('settings.security.sessions') }}</h2>
      <table class="settings-table">
        <thead>
          <tr>
            <th>{{ t('settings.security.deviceHeader') }}</th>
            <th>{{ t('settings.security.lastActive') }}</th>
            <th><span class="sr-only">{{ t('settings.actions') }}</span></th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="s in sessions" :key="s.id">
            <td>
              {{ deviceName(s) }}
              <span v-if="s.current" class="badge">{{ t('settings.security.current') }}</span>
            </td>
            <td>{{ lastActive(s) }}</td>
            <td class="end">
              <FluffmindButton v-if="!s.current" variant="danger" @click="signOut(s)">
                {{ t('settings.security.signOut') }}
              </FluffmindButton>
            </td>
          </tr>
        </tbody>
      </table>
      <div :style="{ marginTop: 'var(--fm-space-md)' }">
        <FluffmindButton variant="secondary" @click="everywhere = true">
          {{ t('settings.security.signOutEverywhere') }}
        </FluffmindButton>
      </div>
      <h2>{{ t('settings.security.password') }}</h2>
      <FluffmindButton variant="secondary" @click="openSecret">
        {{ t('settings.security.changePassword') }}
      </FluffmindButton>
      <FluffmindConfirmDialog
        v-model:open="everywhere"
        :title="t('settings.security.everywhereTitle')"
        :description="t('settings.security.everywhereDescription')"
        :confirm-label="t('settings.security.signOutEverywhere')"
        :cancel-label="t('dialog.cancel')"
        :close-label="t('common.close')"
        danger
        @confirm="signOutEverywhere"
      />
    </template>

    <template v-else>
      <p class="help">
        {{ t('settings.security.soloIntro') }}
      </p>
      <div class="setting">
        <div>
          <div class="setting-title">
            {{ t('settings.security.lock') }}
          </div>
          <p class="help">
            {{ lockHelp }}
          </p>
        </div>
        <FluffmindRadioGroup
          v-model="choice"
          :label="t('settings.security.lock')"
          label-hidden
          :disabled="!editable"
          :options="[
            { value: 'none', label: t('settings.security.noLock'), disabled: mode !== 'none' },
            { value: 'pin', label: t('settings.security.pin'), disabled: !loopback },
            { value: 'password', label: t('settings.security.masterPassword') },
          ]"
        />
      </div>
      <div v-if="choice !== 'none'" class="setting">
        <div class="setting-title">
          {{ choice === 'pin' ? t('settings.security.pin') : t('settings.security.masterPassword') }}
        </div>
        <div class="setting-actions">
          <FluffmindButton variant="secondary" :disabled="!editable" @click="openSecret">
            {{ t('settings.security.change') }}
          </FluffmindButton>
          <FluffmindButton v-if="mode !== 'none'" variant="secondary" @click="endSession">
            <span class="i-lucide-lock" aria-hidden="true" />
            {{ t('settings.security.lockNow') }}
          </FluffmindButton>
        </div>
      </div>
      <template v-if="mode !== 'none'">
        <h2>{{ t('settings.security.devices') }}</h2>
        <p class="help">
          {{ t('settings.security.devicesHelp') }}
        </p>
        <table v-if="devices.length" class="settings-table">
          <thead>
            <tr>
              <th>{{ t('settings.security.deviceHeader') }}</th>
              <th>{{ t('settings.security.lastActive') }}</th>
              <th><span class="sr-only">{{ t('settings.actions') }}</span></th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="d in devices" :key="d.id">
              <td>{{ t('settings.security.app', { label: d.label ?? '' }) }}</td>
              <td>{{ deviceActive(d) }}</td>
              <td class="end">
                <FluffmindButton variant="danger" @click="signOutDevice(d)">
                  {{ t('settings.security.signOut') }}
                </FluffmindButton>
              </td>
            </tr>
          </tbody>
        </table>
        <p v-else class="help">
          {{ t('settings.security.noDevices') }}
        </p>
      </template>
    </template>

    <FluffmindDialog
      v-model:open="dialogOpen"
      :title="dialog === 'pin' ? t('settings.security.setPin') : t('settings.security.setPassword')"
      :close-label="t('common.close')"
      @submit="saveSecret"
    >
      <FluffmindTextField v-if="needsCurrent" v-model="current" type="password" :label="currentLabel" :error="errors.current" autocomplete="current-password" />
      <FluffmindTextField
        v-model="next"
        type="password"
        :label="dialog === 'pin' ? t('settings.security.newPin') : t('settings.security.newPassword')"
        :inputmode="dialog === 'pin' ? 'numeric' : undefined"
        :error="errors.next"
        autocomplete="new-password"
      />
      <FluffmindTextField
        v-model="repeat"
        type="password"
        :label="dialog === 'pin' ? t('settings.security.repeatPin') : t('settings.security.repeatPassword')"
        :inputmode="dialog === 'pin' ? 'numeric' : undefined"
        :error="errors.repeat"
        autocomplete="new-password"
      />
      <template #actions>
        <FluffmindButton variant="secondary" @click="dialog = null">
          {{ t('dialog.cancel') }}
        </FluffmindButton>
        <FluffmindButton type="submit">
          {{ t('settings.save') }}
        </FluffmindButton>
      </template>
    </FluffmindDialog>
  </div>
</template>
