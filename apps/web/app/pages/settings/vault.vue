<script setup lang="ts">
import { FluffmindButton, FluffmindCheckbox, FluffmindConfirmDialog, FluffmindRadioGroup, FluffmindTextField, useToast } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import type { SnapshotStatus } from '../../composables/useVaults'
import type { Tone } from '../../utils/sync'
import { canClaimWriter, fetchGithubStatus, foreignWriter, writerSummary } from '../../composables/useGithubStatus'
import { loadVaults } from '../../composables/useVaults'
import { modulesRefusal } from '../../utils/modules'
import { parseRoots } from '../../utils/settings'

// Settings → Vault (UI-9, prototype vaultSettingsHtml): the vault's `[[vaults]]` entry through
// `/api/admin/vaults` (admins, the solo owner: R5a / UI-8), Git snapshots, "Snapshot now", and
// "Remove vault…", which drops the entry and never deletes the folder.
const { t, locale } = useI18n()
const toast = useToast()
const route = useRoute()
const router = useRouter()
const mobile = useMobile()
const { vault, team, admin, session } = await useSettings()

// Tabs (PRD-050 B9a): General · Synchronisation · Modules, kept in `?tab=` so a link opens it.
type Tab = 'general' | 'sync' | 'modules'
const tabs: Tab[] = ['general', 'sync', 'modules']
const tab = computed<Tab>(() => tabs.find(k => k !== 'general' && route.query.tab === k) ?? 'general')
function selectTab(k: Tab) {
  router.replace({ query: { ...route.query, tab: k === 'general' ? undefined : k } })
}
function onTabKeydown(event: KeyboardEvent) {
  const step = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : 0
  if (!step) return
  event.preventDefault()
  const next = tabs[(tabs.indexOf(tab.value) + step + tabs.length) % tabs.length]!
  selectTab(next)
  nextTick(() => document.getElementById(`vault-tab-${next}`)?.focus())
}

interface Entry { id: string, name?: string | null, path: string, contentRoots: string[], git: string, gitInit: boolean }
const id = computed(() => vault.value?.id ?? '')
// A remote server's vault (RS5) is managed on that server: nothing here asks for it.
const server = vault.value?.server ?? null
const owner = computed(() => !server && vault.value?.role === 'owner')
// Entry fields stay admin-only (R5a); the solo owner edits them too (UI-8).
const canEdit = computed(() => owner.value && (!team.value || admin.value))
let failure: unknown
const listed = canEdit.value
  ? await $fetch<{ editable: boolean, vaults: Entry[] }>('/api/admin/vaults').catch((error) => {
      failure = error
      return null
    })
  : null
// Why the Modules tab's switches are read-only for an owner, if they are.
const refusal = modulesRefusal(listed, failure)
const entry = ref(listed?.vaults.find(v => v.id === id.value) ?? null)
const editable = computed(() => canEdit.value && !!listed?.editable && !!entry.value)

const name = ref(entry.value?.name ?? vault.value?.name ?? id.value)
const roots = ref(entry.value?.contentRoots.join(', ') ?? '')
// The templates folder (PRD-049 § 6), as `/api/vaults` resolves it; an older remote gives none.
const templates = ref(vault.value?.templates ?? 'templates')
// Vault owners set it (`PUT /api/vaults/{vault}/templates`), not only admins; a remote
// vault's stays read-only here, as does a `--vault` server's.
const templatesEditable = computed(() => owner.value && listed?.editable !== false)
const { status: snapshot, label: snapshotLabel } = useSnapshotStatus(id.value)
if (!server)
  snapshot.value = (await $fetch<{ snapshot?: SnapshotStatus }>(vaultApi(id.value, 'sync-status')).catch(() => null))?.snapshot
const git = ref(entry.value?.git ?? snapshot.value?.mode ?? 'off')
const hasGit = computed(() => session.value?.git !== false)
const justNow = ref(false)
const snapshotting = ref(false)
const removing = ref(false)

// A GitHub vault (github.rs, vault owners): its repository, updates and deploy key. A Git
// `sync` vault without GitHub gets a status too (`remote` null): its branch writer and Claim.
const github = ref(owner.value ? await fetchGithubStatus(id.value) : null)

// Agent access (R6, vault owners): whether this vault's agent tokens work at all.
const agentApi = () => `/api/vaults/${encodeURIComponent(id.value)}/agent`
const agents = ref(owner.value
  ? (await $fetch<{ agentEnabled: boolean }>(agentApi()).catch(() => null))?.agentEnabled ?? null
  : null)
// Command names, not words to translate.
const ENV = { url: 'FLUFFMIND_URL', token: 'FLUFFMIND_TOKEN' }
async function setAgents(agentEnabled: boolean) {
  try {
    agents.value = (await $fetch<{ agentEnabled: boolean }>(agentApi(), { method: 'PATCH', body: { agentEnabled } })).agentEnabled
  }
  catch {
    toast.show(t('settings.saveFailed'), 'error')
  }
}

const notice = computed(() => {
  if (!owner.value) return t('settings.vault.ownerOnly')
  if (!canEdit.value) return t('settings.vault.adminOnly')
  if (listed && !listed.editable) return t('settings.vault.notEditable')
  if (!listed) return t('settings.vault.loadFailed')
  return ''
})
const statusText = computed(() => justNow.value && snapshot.value?.status === 'clean'
  ? t('settings.vault.snapshotJustNow')
  : snapshotLabel.value)
const statusDot = computed(() => ({
  'off': 'dot-off',
  'unavailable': 'dot-off',
  'clean': 'dot-ok',
  'pending': 'dot-warn',
  'diverged': 'dot-warn',
  'foreign-writer': 'dot-warn',
  'error': 'dot-error',
})[snapshot.value?.mode === 'off' ? 'off' : snapshot.value?.status ?? 'off'])
const statusTone = computed(() => (statusDot.value ?? 'dot-off').slice(4) as Tone)

async function save() {
  if (!editable.value || !entry.value) return
  const label = name.value.trim()
  if (!label) {
    name.value = entry.value.name ?? id.value
    return
  }
  // Turning snapshots on may init the folder's repository, as the onboarding does.
  const next = { ...entry.value, name: label, contentRoots: parseRoots(roots.value), git: git.value, gitInit: entry.value.gitInit || git.value !== 'off' }
  try {
    await $fetch(`/api/admin/vaults/${encodeURIComponent(id.value)}`, {
      method: 'PUT',
      body: { name: next.name, path: next.path, contentRoots: next.contentRoots, git: next.git, gitInit: next.gitInit },
    })
    entry.value = next
    await loadVaults()
    // New content roots move a default templates folder into the first one.
    templates.value = vault.value?.templates ?? templates.value
    snapshot.value = (await $fetch<{ snapshot?: SnapshotStatus }>(vaultApi(id.value, 'sync-status')).catch(() => null))?.snapshot
    toast.show(t('settings.vault.saved'))
  }
  catch (error) {
    toast.show((error as { data?: { error?: string } }).data?.error ?? t('settings.saveFailed'), 'error')
  }
}

async function saveTemplates() {
  if (!templatesEditable.value) return
  try {
    // Empty = the default; the answer is the folder as resolved.
    const res = await $fetch<{ templates: string }>(`/api/vaults/${encodeURIComponent(id.value)}/templates`, {
      method: 'PUT',
      body: { templates: templates.value.trim() },
    })
    templates.value = res.templates
    await loadVaults()
    toast.show(t('settings.vault.saved'))
  }
  catch (error) {
    toast.show((error as { data?: { error?: string } }).data?.error ?? t('settings.saveFailed'), 'error')
  }
}

async function snapshotNow() {
  if (snapshotting.value) return
  snapshotting.value = true
  try {
    const res = await $fetch<{ snapshot: SnapshotStatus }>(vaultApi(id.value, 'sync/snapshot'), { method: 'POST', body: {} })
    snapshot.value = res.snapshot
    justNow.value = res.snapshot.status === 'clean'
    toast.show(justNow.value ? t('settings.vault.snapshotDone') : snapshotLabel.value, res.snapshot.status === 'error' ? 'error' : undefined)
  }
  catch {
    toast.show(t('sync.snapshotFailed'), 'error')
  }
  finally {
    snapshotting.value = false
  }
}

async function remove() {
  try {
    await $fetch(`/api/admin/vaults/${encodeURIComponent(id.value)}`, { method: 'DELETE', body: {} })
    toast.show(t('settings.vault.removed', { name: name.value }))
    await loadVaults()
    await navigateTo('/')
  }
  catch (error) {
    toast.show((error as { data?: { error?: string } }).data?.error ?? t('settings.saveFailed'), 'error')
  }
}
</script>

<template>
  <!-- A remote server's vault has no tabs: it keeps the section's bottom padding on mobile. -->
  <div :class="{ 'settings-tabbed': !server }">
    <h1>{{ t('settings.vault.title', { name: vault?.name ?? id }) }}</h1>
    <template v-if="server">
      <SettingsRemoteVault :server="server" />
      <div class="field">
        <FluffmindTextField :model-value="templates" :label="t('settings.vault.templates')" :help="t('settings.vault.templatesHelp')" disabled />
      </div>
      <SettingsSpecialFolders :vault="id" />
    </template>
    <template v-else>
      <p v-if="notice" class="help settings-notice">
        {{ notice }}
      </p>
      <!-- Below 768px the tabs sit after the panel, as Settings → Team's (DOM order = visual order). -->
      <div v-if="!mobile" class="settings-tabs" role="tablist" :aria-label="t('settings.vault.tabs.label')" @keydown="onTabKeydown">
        <button
          v-for="k in tabs"
          :id="`vault-tab-${k}`"
          :key="k"
          type="button"
          role="tab"
          :aria-selected="tab === k"
          aria-controls="vault-panel"
          :tabindex="tab === k ? 0 : -1"
          @click="selectTab(k)"
        >
          {{ t(`settings.vault.tabs.${k}`) }}
        </button>
      </div>
      <div id="vault-panel" role="tabpanel" :aria-labelledby="`vault-tab-${tab}`">
        <template v-if="tab === 'general'">
          <div class="field">
            <FluffmindTextField v-model="name" :label="t('settings.vault.name')" :disabled="!editable" @change="save" />
          </div>
          <div class="field">
            <FluffmindTextField :model-value="entry?.path ?? ''" :label="t('settings.vault.folder')" :help="t('settings.vault.folderHelp')" disabled />
          </div>
          <div class="field">
            <FluffmindTextField v-model="roots" :label="t('settings.vault.roots')" :help="t('settings.vault.rootsHelp')" :placeholder="t('settings.vault.rootsPlaceholder')" :disabled="!editable" @change="save" />
          </div>
          <div class="field">
            <FluffmindTextField v-model="templates" :label="t('settings.vault.templates')" :help="t('settings.vault.templatesHelp')" :placeholder="t('settings.vault.templatesPlaceholder')" :disabled="!templatesEditable" @change="saveTemplates" />
          </div>
          <SettingsSpecialFolders :vault="id" />

          <!-- Agents stay on the Vault page, not a tab (PRD-050 Q7a). -->
          <template v-if="agents !== null">
            <h2>{{ t('settings.agents.title') }}</h2>
            <FluffmindCheckbox
              :model-value="agents"
              :label="t('settings.agents.enable', { name: vault?.name ?? id })"
              :help="`${t('settings.agents.enableHelp')} ${t('settings.agents.cli', { url: ENV.url, token: ENV.token })}`"
              @update:model-value="setAgents"
            />
          </template>

          <template v-if="editable">
            <h2>{{ t('settings.vault.danger') }}</h2>
            <div class="setting">
              <div>
                <div class="setting-title">
                  {{ t('settings.vault.removeTitle') }}
                </div>
                <p class="help">
                  {{ t('settings.vault.removeHelp') }}
                </p>
              </div>
              <FluffmindButton variant="danger" @click="removing = true">
                {{ t('settings.vault.remove') }}
              </FluffmindButton>
            </div>
            <FluffmindConfirmDialog
              v-model:open="removing"
              :title="t('settings.vault.removeConfirm', { name })"
              :description="t('settings.vault.removeDescription')"
              :confirm-label="t('settings.vault.removeAction')"
              :cancel-label="t('dialog.cancel')"
              :close-label="t('common.close')"
              danger
              @confirm="remove"
            />
          </template>
        </template>

        <!-- Built-in modules switched on for this vault (ADR-031 § 1). -->
        <SettingsVaultModules v-else-if="tab === 'modules'" :vault="id" :owner="owner" :refusal="refusal" />

        <!-- Overview, Git, then each sync target (card sync-4). -->
        <SettingsVaultSync
          v-else
          :vault="id"
          :role="vault?.role"
          :remote="!!server"
          :git="{ tone: statusTone, label: statusText, mode: git }"
          :github="!!github?.remote"
        >
          <template #git>
            <h2>{{ t('settings.vault.git') }}</h2>
            <p class="help">
              {{ t('settings.vault.gitHelp') }}
            </p>
            <FluffmindRadioGroup
              v-model="git"
              :label="t('settings.vault.git')"
              label-hidden
              :disabled="!editable"
              :help="hasGit ? undefined : t('settings.vault.noGit')"
              :options="[
                { value: 'off', label: t('settings.vault.gitOff') },
                { value: 'commit', label: t('settings.vault.gitCommit'), disabled: !hasGit },
                { value: 'sync', label: t('settings.vault.gitSync'), disabled: !hasGit },
              ]"
              @update:model-value="save"
            />
            <div class="settings-status">
              <span class="dot" :class="statusDot" aria-hidden="true" />
              <span>{{ statusText }}</span>
              <FluffmindButton variant="secondary" :disabled="!owner || snapshotting" @click="snapshotNow">
                <span class="i-lucide-git-commit-horizontal" aria-hidden="true" />
                {{ t('sync.snapshotNow') }}
              </FluffmindButton>
            </div>

            <SettingsVaultGithub
              v-if="github?.remote"
              :vault="id"
              :status="github"
              :can-edit="editable"
              @changed="(next) => { github = next; snapshot = next.snapshot }"
            />
            <div v-else-if="github" class="settings-status" data-testid="git-writer">
              <span>{{ t('settings.vault.github.writer') }} · {{ writerSummary(github.snapshot?.writer, t, locale) }}</span>
              <ShellClaimWriter
                v-if="canClaimWriter(github)"
                :vault="id"
                :writer="foreignWriter(github)"
                :label="t('settings.vault.github.claim')"
                variant="secondary"
                @changed="(next) => { github = next; snapshot = next.snapshot }"
              />
            </div>
          </template>
        </SettingsVaultSync>
      </div>
      <div v-if="mobile" class="settings-tabs" role="tablist" :aria-label="t('settings.vault.tabs.label')" @keydown="onTabKeydown">
        <button
          v-for="k in tabs"
          :id="`vault-tab-${k}`"
          :key="k"
          type="button"
          role="tab"
          :aria-selected="tab === k"
          aria-controls="vault-panel"
          :tabindex="tab === k ? 0 : -1"
          @click="selectTab(k)"
        >
          {{ t(`settings.vault.tabs.${k}`) }}
        </button>
      </div>
    </template>
  </div>
</template>
