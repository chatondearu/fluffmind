<script setup lang="ts">
import {
  FluffmindButton,
  FluffmindConfirmDialog,
  FluffmindDialog,
  FluffmindIconButton,
  FluffmindMenu,
  FluffmindMenuItem,
  FluffmindMenuSeparator,
  FluffmindTextField,
  useToast,
} from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { firstVaultId, loadVaults } from '../../composables/useVaults'
import { localSessionEnded, signInError, statusDot, statusKey, type RemoteStatus } from '../../utils/remotes'

// Settings → Servers (RS5, PRD-045 § 3): the remote servers whose vaults this app shows
// (`/api/remotes`, RS2; solo on loopback only). The secret goes once to this app's binary,
// which signs in to the server as this device and keeps that credential, never the secret.
// A refused sign-in is the server's answer (401 attempts left, 429 countdown) shown in the
// form: never this app's own session ending (no reload, no lock page).
const { t } = useI18n()
const toast = useToast()
const mobile = useMobile()
const route = useRoute()
const { session, android } = await useSettings()
const remembered = useState('vault-id', () => '')

interface Server { id: string, name: string, origin: string, account: string | null, status: RemoteStatus, api: number | null }
const available = computed(() => !!session.value?.remotes)
// Probes each server (5 s at most): the statuses are fresh.
const servers = ref<Server[] | null>(available.value ? await $fetch<Server[]>('/api/remotes').catch(() => null) : null)
const unlocked = computed(() => session.value?.mode === 'none')

function replace(saved: Server) {
  const list = servers.value ?? []
  servers.value = list.some(s => s.id === saved.id) ? list.map(s => s.id === saved.id ? saved : s) : [...list, saved]
}

// --- Add a server, or sign in to one again: one dialog (`target` null = add) ---
const signing = ref<{ target: Server | null } | null>(null)
const signingOpen = computed({ get: () => !!signing.value, set: (open) => { if (!open) signing.value = null } })
const url = ref('')
const email = ref('')
const secret = ref('')
const askEmail = ref(false)
const errors = reactive({ url: '', email: '', secret: '' })
const waitUntil = ref(0)
const now = ref(Date.now())
let timer: ReturnType<typeof setInterval> | undefined
const waiting = computed(() => Math.max(0, Math.ceil((waitUntil.value - now.value) / 1000)))
watch(waiting, (n) => {
  if (n) {
    errors.secret = t('settings.servers.tooMany', { n })
    return
  }
  clearInterval(timer)
  timer = undefined
  errors.secret = ''
})
onBeforeUnmount(() => clearInterval(timer))
// The secret leaves memory with the dialog.
watch(signing, () => {
  secret.value = ''
})

function startSignIn(target: Server | null) {
  signing.value = { target }
  url.value = ''
  email.value = target?.account ?? ''
  askEmail.value = !!target?.account
  Object.assign(errors, { url: '', email: '', secret: waiting.value ? errors.secret : '' })
}

async function submit() {
  const target = signing.value?.target
  if (!signing.value || waiting.value) return
  Object.assign(errors, { url: '', email: '', secret: '' })
  if (!target && !url.value.trim()) errors.url = t('settings.servers.urlRequired')
  if (askEmail.value && !email.value.trim()) errors.email = t('settings.servers.emailRequired')
  if (!secret.value) errors.secret = t('settings.servers.secretRequired')
  if (errors.url || errors.email || errors.secret) return
  const body = { secret: secret.value, ...(askEmail.value ? { email: email.value.trim() } : {}) }
  secret.value = ''
  try {
    const saved = target
      ? await $fetch<Server>(`/api/remotes/${encodeURIComponent(target.id)}/sign-in`, { method: 'POST', body })
      : await $fetch<Server>('/api/remotes', { method: 'POST', body: { ...body, url: url.value.trim() } })
    replace(saved)
    signing.value = null
    toast.show(target ? t('settings.servers.signedIn', { name: saved.name }) : t('settings.servers.added', { name: saved.name }))
    await loadVaults()
  }
  catch (error) {
    const e = signInError(error)
    // Sign in again has no URL field: what is about the server goes under the secret.
    const about = target ? 'secret' : 'url'
    // This app's own lock answers 401 too: then the binary serves its lock page.
    if (e.kind === 'wrong' && await localSessionEnded())
      window.location.reload()
    else if (e.kind === 'wrong')
      errors.secret = e.attemptsLeft === undefined ? t('settings.servers.wrong') : t('settings.servers.wrongLeft', { n: e.attemptsLeft })
    else if (e.kind === 'wait') {
      now.value = Date.now()
      waitUntil.value = now.value + e.seconds * 1000
      timer ??= setInterval(() => {
        now.value = Date.now()
      }, 1000)
    }
    else if (e.kind === 'email') {
      askEmail.value = true
      errors.email = t('settings.servers.needsEmail')
    }
    else if (e.kind === 'taken')
      errors.url = t('settings.servers.taken')
    else if (e.kind === 'url')
      errors[about] = t(android.value && e.reason === 'offline' ? 'phone.settings.servers.reason.offline' : `settings.servers.reason.${e.reason}`)
    else
      errors[about] = e.message ?? t('settings.saveFailed')
  }
}

// --- Rename ---
const renaming = ref<Server | null>(null)
const renameOpen = computed({ get: () => !!renaming.value, set: (open) => { if (!open) renaming.value = null } })
const newName = ref('')
const nameError = ref('')
function startRename(server: Server) {
  renaming.value = server
  newName.value = server.name
  nameError.value = ''
}
async function rename() {
  const server = renaming.value
  const name = newName.value.trim()
  if (!server) return
  if (!name) {
    nameError.value = t('settings.servers.nameRequired')
    return
  }
  try {
    replace(await $fetch<Server>(`/api/remotes/${encodeURIComponent(server.id)}`, { method: 'PATCH', body: { name } }))
    renaming.value = null
    await loadVaults()
  }
  catch (error) {
    nameError.value = (error as { data?: { error?: string } }).data?.error ?? t('settings.saveFailed')
  }
}

// --- Remove ---
const removing = ref<Server | null>(null)
const removeOpen = computed({ get: () => !!removing.value, set: (open) => { if (!open) removing.value = null } })
async function remove(server: Server) {
  try {
    await $fetch(`/api/remotes/${encodeURIComponent(server.id)}`, { method: 'DELETE', body: {} })
    servers.value = (servers.value ?? []).filter(s => s.id !== server.id)
    await loadVaults()
    // The last vault visited may be one of its own: back to one this app still has.
    if (remembered.value.startsWith(`${server.id}~`)) remembered.value = firstVaultId()
    toast.show(t('settings.servers.removed', { name: server.name }))
  }
  catch {
    toast.show(t('settings.saveFailed'), 'error')
  }
}

// From a vault page's "Sign in again" (`?signIn=<server>`).
onMounted(() => {
  const server = servers.value?.find(s => s.id === route.query.signIn)
  if (server) startSignIn(server)
})
</script>

<template>
  <div>
    <h1>{{ t('settings.servers.title') }}</h1>
    <p v-if="!available" class="help settings-notice">
      {{ t('settings.servers.unavailable') }}
    </p>
    <template v-else>
      <p class="help settings-intro">
        {{ t(android ? 'phone.settings.servers.intro' : 'settings.servers.intro') }}
      </p>
      <i18n-t v-if="unlocked" keypath="settings.servers.pinHint" tag="p" class="help settings-notice" data-testid="servers-pin-hint">
        <template #security>
          <NuxtLink to="/settings/security">
            {{ t('settings.security.title') }}
          </NuxtLink>
        </template>
      </i18n-t>
      <div class="settings-toolbar">
        <h2>{{ t('settings.servers.list') }}</h2>
        <FluffmindButton v-if="!mobile" @click="startSignIn(null)">
          <span class="i-lucide-plus" aria-hidden="true" />
          {{ t('settings.servers.add') }}
        </FluffmindButton>
      </div>
      <p v-if="!servers" class="help settings-notice">
        {{ t('settings.loadFailed') }}
      </p>
      <table v-else class="settings-table" data-testid="servers">
        <thead>
          <tr>
            <th>{{ t('settings.servers.server') }}</th>
            <th>{{ t('settings.servers.account') }}</th>
            <th>{{ t('settings.servers.status') }}</th>
            <th><span class="sr-only">{{ t('settings.actions') }}</span></th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="server in servers" :key="server.id">
            <td>
              <!-- Also the section's icon (useSettings.ts): Uno only generates icons named in a .vue file. -->
              <div class="inline-flex items-center gap-2">
                <span class="i-lucide-server icon" aria-hidden="true" />{{ server.name }}
              </div>
              <div class="help">
                {{ server.origin }}
              </div>
            </td>
            <td>{{ server.account ?? t('settings.servers.noAccount') }}</td>
            <td>
              <span class="inline-flex items-center gap-2">
                <span class="dot" :class="statusDot(server.status)" aria-hidden="true" />{{ t(statusKey(server.status)) }}
              </span>
            </td>
            <td class="end">
              <FluffmindMenu :label="t('settings.servers.actions')" align="end">
                <template #trigger>
                  <FluffmindIconButton :label="t('settings.servers.moreFor', { name: server.name })">
                    <span class="i-lucide-ellipsis" aria-hidden="true" />
                  </FluffmindIconButton>
                </template>
                <FluffmindMenuItem icon="i-lucide-log-in" @select="startSignIn(server)">
                  {{ t('remotes.signInAgain') }}
                </FluffmindMenuItem>
                <FluffmindMenuItem icon="i-lucide-pencil" @select="startRename(server)">
                  {{ t('settings.servers.rename') }}
                </FluffmindMenuItem>
                <FluffmindMenuSeparator />
                <FluffmindMenuItem icon="i-lucide-trash-2" danger @select="removing = server">
                  {{ t('settings.servers.remove') }}
                </FluffmindMenuItem>
              </FluffmindMenu>
            </td>
          </tr>
          <tr v-if="!servers.length">
            <td colspan="4" class="help">
              {{ t('settings.servers.none') }}
            </td>
          </tr>
        </tbody>
      </table>
      <FluffmindButton v-if="mobile" class="settings-action" @click="startSignIn(null)">
        <span class="i-lucide-plus" aria-hidden="true" />
        {{ t('settings.servers.add') }}
      </FluffmindButton>
      <p class="help" :style="{ marginTop: 'var(--fm-space-md)' }">
        {{ t(android ? 'phone.settings.servers.credentials' : 'settings.servers.credentials') }}
      </p>
    </template>

    <FluffmindDialog
      v-model:open="signingOpen"
      :title="signing?.target ? t('settings.servers.signInTitle', { name: signing.target.name }) : t('settings.servers.addTitle')"
      :close-label="t('common.close')"
      @submit="submit"
    >
      <FluffmindTextField
        v-if="!signing?.target"
        v-model="url"
        type="url"
        :label="t('settings.servers.url')"
        :placeholder="t('settings.servers.urlPlaceholder')"
        :help="t('settings.servers.urlHelp')"
        :error="errors.url"
        autocomplete="url"
      />
      <!-- The secret is the remote's, on this app's origin: a password manager must neither fill
           this app's own lock nor overwrite it, so it is keyed by the remote's origin (username). -->
      <input class="sr-only" type="text" name="username" autocomplete="username" :value="signing?.target?.origin ?? url" readonly tabindex="-1" aria-hidden="true" data-testid="remote-username">
      <FluffmindTextField v-if="askEmail" v-model="email" type="email" :label="t('settings.servers.email')" :error="errors.email" autocomplete="email" />
      <FluffmindTextField v-model="secret" type="password" :label="t('settings.servers.secret')" :error="errors.secret" autocomplete="new-password" />
      <template #actions>
        <FluffmindButton variant="secondary" @click="signing = null">
          {{ t('dialog.cancel') }}
        </FluffmindButton>
        <FluffmindButton type="submit" :disabled="waiting > 0">
          {{ signing?.target ? t('remotes.signInAgain') : t('settings.servers.addAction') }}
        </FluffmindButton>
      </template>
    </FluffmindDialog>

    <FluffmindDialog v-model:open="renameOpen" :title="t('settings.servers.renameTitle')" :close-label="t('common.close')" @submit="rename">
      <FluffmindTextField v-model="newName" :label="t('settings.servers.name')" :error="nameError" />
      <template #actions>
        <FluffmindButton variant="secondary" @click="renaming = null">
          {{ t('dialog.cancel') }}
        </FluffmindButton>
        <FluffmindButton type="submit">
          {{ t('settings.save') }}
        </FluffmindButton>
      </template>
    </FluffmindDialog>

    <FluffmindConfirmDialog
      v-model:open="removeOpen"
      :title="t('settings.servers.removeTitle', { name: removing?.name ?? '' })"
      :description="t(android ? 'phone.settings.servers.removeDescription' : 'settings.servers.removeDescription')"
      :confirm-label="t('settings.servers.removeAction')"
      :cancel-label="t('dialog.cancel')"
      :close-label="t('common.close')"
      danger
      @confirm="removing && remove(removing)"
    />
  </div>
</template>
