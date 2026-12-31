<script setup lang="ts">
import { FluffmindButton, FluffmindRadioGroup, FluffmindSecretBox, FluffmindTextField, useToast } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { loadVaults } from '../composables/useVaults'
import { defaultVaultPath, isSshRepoUrl, vaultIdFor } from '../utils/onboarding'

// Add a vault (PRD-044 UI-8, prototype `#/onboarding`): the solo owner or a team admin
// writes a `[[vaults]]` entry through `PUT /api/admin/vaults/{id}`; the binary creates the
// folder and serves it at once. Replaces v1's auto-opening WorkspaceCreateDialog. A GitHub
// repository goes through `…/key`, `…/branches` and `…/clone` instead (github.rs; not in the
// prototype: app-only parity item `lock.onboarding-github`).
definePageMeta({ layout: 'bare' })

const { t } = useI18n()
const toast = useToast()
const router = useRouter()
useViewTitle(() => t('onboarding.title'))

await loadVaults()
const { session, team, canAddVault, android } = useVaults()
interface Entry { id: string, path: string }
// Without the list, a new id could name an existing entry, and the PUT would replace it.
const listed = canAddVault.value
  ? (await $fetch<{ vaults: Entry[] }>('/api/admin/vaults').catch(() => null))?.vaults ?? null
  : []
const entries = listed ?? []
const taken = entries.map(e => e.id)
const paths = entries.map(e => e.path)

type Source = 'folder' | 'new' | 'git'
const allSources: { value: Source, icon: string, disabled?: boolean }[] = [
  { value: 'folder', icon: 'i-lucide-folder' },
  { value: 'new', icon: 'i-lucide-plus' },
  { value: 'git', icon: 'i-lucide-git-branch' },
]
// No `git` on a phone: no repository to clone, and no snapshots (step 2).
const sources = computed(() => allSources.filter(s => !android.value || s.value !== 'git'))
const source = ref<Source>('folder')
const name = ref('')
const path = ref('')
const git = computed(() => session.value?.git !== false)
const snapshots = ref(git.value ? 'commit' : 'off')
const nameError = ref('')
const pathError = ref('')
const saving = ref(false)

const suggested = computed(() => defaultVaultPath(paths, vaultIdFor(name.value.trim() || 'notes', taken)) ?? '')
const snapshotOptions = computed(() => [
  { value: 'off', label: t('onboarding.snapshots.off') },
  { value: 'commit', label: t('onboarding.snapshots.commit'), disabled: !git.value },
  { value: 'sync', label: t('onboarding.snapshots.sync'), disabled: !git.value },
])

// The brand mark and a command name: not words to translate.
const LOGO = 'F'
const GIT = 'git'

const focus = (id: string) => nextTick(() => document.getElementById(id)?.focus())
onMounted(() => focus('onb-name'))

// A GitHub repository (github.rs): a deploy key over SSH, its branch, then the binary clones.
const url = ref('')
const urlError = ref('')
const overSsh = computed(() => isSshRepoUrl(url.value))
// The key belongs to the vault id it was made for: a later name change keeps that id.
const keyId = ref<string | null>(null)
const publicKey = ref('')
const branches = ref<string[]>([])
const branch = ref('')
const update = ref<'auto' | 'notify'>('auto')
const busy = ref(false)
const updateOptions = computed(() => [
  { value: 'auto', label: t('onboarding.github.update.auto') },
  { value: 'notify', label: t('onboarding.github.update.notify') },
])
const errorOf = (error: unknown) => (error as { data?: { error?: string } }).data?.error

/** The id of the vault being added (the deploy key's, once made). */
function gitVaultId(): string | null {
  if (keyId.value) return keyId.value
  const label = name.value.trim()
  if (!label) {
    nameError.value = t('onboarding.nameRequired')
    focus('onb-name')
    return null
  }
  return vaultIdFor(label, taken)
}

async function createKey() {
  const id = gitVaultId()
  if (!id || busy.value) return
  busy.value = true
  try {
    const res = await $fetch<{ publicKey: string }>(`/api/admin/vaults/${encodeURIComponent(id)}/key`, { method: 'POST', body: {} })
    keyId.value = id
    publicKey.value = res.publicKey
  }
  catch (error) {
    toast.show(errorOf(error) ?? t('onboarding.github.keyFailed'), 'error')
  }
  finally {
    busy.value = false
  }
}

async function loadBranches() {
  urlError.value = ''
  if (!url.value.trim()) {
    urlError.value = t('onboarding.github.urlRequired')
    return focus('onb-url')
  }
  const id = gitVaultId()
  if (!id || busy.value) return
  busy.value = true
  try {
    const res = await $fetch<{ branches: string[], default: string | null }>(`/api/admin/vaults/${encodeURIComponent(id)}/branches`, { method: 'POST', body: { url: url.value.trim() } })
    branches.value = res.branches
    branch.value = res.default && res.branches.includes(res.default) ? res.default : res.branches[0] ?? ''
    if (!res.branches.length) urlError.value = t('onboarding.github.noBranch')
  }
  catch (error) {
    branches.value = []
    urlError.value = errorOf(error) ?? t('onboarding.github.cloneFailed')
    focus('onb-url')
  }
  finally {
    busy.value = false
  }
}

async function cloneVault(label: string) {
  if (!url.value.trim()) {
    urlError.value = t('onboarding.github.urlRequired')
    return focus('onb-url')
  }
  if (!branch.value) {
    urlError.value = t('onboarding.github.branchRequired')
    return focus('onb-url')
  }
  const id = gitVaultId()
  if (!id) return
  const folder = path.value.trim() || defaultVaultPath(paths, id)
  if (!folder) {
    pathError.value = t('onboarding.pathRequired')
    return focus('onb-path')
  }
  saving.value = true
  try {
    await $fetch(`/api/admin/vaults/${encodeURIComponent(id)}/clone`, {
      method: 'POST',
      body: { url: url.value.trim(), branch: branch.value, path: folder, name: label, update: update.value },
    })
  }
  catch (error) {
    saving.value = false
    urlError.value = errorOf(error) ?? t('onboarding.github.cloneFailed')
    return focus('onb-url')
  }
  await loadVaults()
  toast.show(t('onboarding.added', { name: label }))
  await navigateTo(`/v/${encodeURIComponent(id)}`)
}

async function submit() {
  if (saving.value) return
  nameError.value = ''
  pathError.value = ''
  urlError.value = ''
  const label = name.value.trim()
  if (!label) {
    nameError.value = t('onboarding.nameRequired')
    return focus('onb-name')
  }
  if (!listed) return toast.show(t('onboarding.failed'), 'error')
  if (source.value === 'git') return cloneVault(label)
  const id = vaultIdFor(label, taken)
  const folder = path.value.trim() || defaultVaultPath(paths, id)
  if (!folder) {
    pathError.value = t('onboarding.pathRequired')
    return focus('onb-path')
  }
  saving.value = true
  try {
    await $fetch(`/api/admin/vaults/${encodeURIComponent(id)}`, {
      method: 'PUT',
      body: { name: label, path: folder, git: snapshots.value, gitInit: snapshots.value !== 'off' },
    })
  }
  catch (error) {
    saving.value = false
    // A refused folder (a system folder, inside another vault, …): the binary says which.
    const message = (error as { statusCode?: number, data?: { error?: string } })
    if (message.statusCode === 400 && message.data?.error) {
      pathError.value = message.data.error
      return focus('onb-path')
    }
    return toast.show(t('onboarding.failed'), 'error')
  }
  // An empty folder gets a first note; an existing vault is opened as it is.
  const list = await $fetch<{ notes: unknown[] }>(vaultApi(id, 'notes')).catch(() => null)
  if (list && !list.notes.length) {
    await $fetch(vaultApi(id, 'notes'), {
      method: 'POST',
      body: { id: 'index', content: `# ${label}\n\n${t('onboarding.firstNote')}\n` },
    }).catch(() => {})
  }
  await loadVaults()
  toast.show(t('onboarding.added', { name: label }))
  await navigateTo(`/v/${encodeURIComponent(id)}`)
}

function back() {
  if (window.history.length > 1) router.back()
  else navigateTo('/')
}
</script>

<template>
  <div class="center-screen">
    <form v-if="canAddVault" class="onb" novalidate @submit.prevent="submit">
      <span class="logo" aria-hidden="true">{{ LOGO }}</span>
      <h1 class="display">
        {{ t('onboarding.title') }}
      </h1>
      <p class="muted intro">
        {{ t('onboarding.intro') }}
      </p>

      <p class="step">
        {{ t(android ? 'phone.onboarding.step1' : 'onboarding.step1') }}
      </p>
      <fieldset class="choice-grid" :class="{ two: sources.length === 2 }">
        <legend class="sr-only">
          {{ t('onboarding.source.label') }}
        </legend>
        <label v-for="s in sources" :key="s.value" class="choice" :class="{ disabled: s.disabled }">
          <input v-model="source" type="radio" name="source" :value="s.value" :disabled="s.disabled">
          <strong><span class="icon" :class="s.icon" aria-hidden="true" />{{ t(`onboarding.source.${s.value}.title`) }}</strong>
          <span class="caption">{{ t(`onboarding.source.${s.value}.caption`) }}</span>
        </label>
      </fieldset>
      <div class="onb-field">
        <FluffmindTextField
          id="onb-name"
          v-model="name"
          :label="t('onboarding.name')"
          :error="nameError"
          :placeholder="t('onboarding.namePlaceholder')"
          autocomplete="off"
          maxlength="100"
        />
      </div>
      <template v-if="source === 'git'">
        <div class="onb-field">
          <FluffmindTextField
            id="onb-url"
            v-model="url"
            :label="t('onboarding.github.url')"
            :help="t('onboarding.github.urlHelp')"
            :error="urlError"
            :placeholder="t('onboarding.github.urlPlaceholder')"
            autocomplete="off"
            spellcheck="false"
            @change="branches = []; branch = ''"
          />
        </div>
        <section v-if="overSsh" class="onb-key" :aria-label="t('onboarding.github.key')">
          <p class="setting-title">
            {{ t('onboarding.github.key') }}
          </p>
          <template v-if="publicKey">
            <p class="help key-help">
              {{ t('onboarding.github.keyIntro') }}
            </p>
            <FluffmindSecretBox
              :value="publicKey"
              :copy-label="t('onboarding.github.copyKey')"
              :copied-message="t('onboarding.github.keyCopied')"
              :copy-failed-message="t('common.copyFailed')"
            />
          </template>
          <template v-else>
            <p class="help key-help">
              {{ t('onboarding.github.keyWhy') }}
            </p>
            <FluffmindButton variant="secondary" :disabled="busy" @click="createKey">
              <span class="i-lucide-key-round icon" aria-hidden="true" />
              {{ t('onboarding.github.createKey') }}
            </FluffmindButton>
          </template>
        </section>
        <div class="onb-field onb-branch">
          <label for="onb-branch" class="setting-title">{{ t('onboarding.github.branch') }}</label>
          <div class="branch-row">
            <select id="onb-branch" v-model="branch" class="settings-select" :disabled="!branches.length">
              <option v-if="!branches.length" value="">
                {{ t('onboarding.github.noBranchYet') }}
              </option>
              <option v-for="b in branches" :key="b" :value="b">
                {{ b }}
              </option>
            </select>
            <FluffmindButton variant="secondary" :disabled="busy || (overSsh && !publicKey)" @click="loadBranches">
              {{ t('onboarding.github.loadBranches') }}
            </FluffmindButton>
          </div>
        </div>
      </template>
      <div class="onb-field">
        <FluffmindTextField
          id="onb-path"
          v-model="path"
          :label="t('onboarding.path')"
          :help="team ? t('onboarding.pathHelpServer') : t(android ? 'phone.onboarding.pathHelpSolo' : 'onboarding.pathHelpSolo')"
          :error="pathError"
          :placeholder="suggested"
          autocomplete="off"
          spellcheck="false"
        />
      </div>

      <template v-if="source === 'git'">
        <p class="step">
          {{ t('onboarding.github.step2') }}
        </p>
        <FluffmindRadioGroup v-model="update" :label="t('onboarding.github.update.label')" label-hidden :options="updateOptions" />
        <p class="help">
          {{ t('onboarding.github.updateHelp') }}
        </p>
      </template>
      <template v-else-if="!android">
        <p class="step">
          {{ t('onboarding.step2') }}
        </p>
        <p class="help snap-intro">
          {{ t('onboarding.snapshotsIntro') }}
        </p>
        <FluffmindRadioGroup v-model="snapshots" :label="t('onboarding.snapshots.label')" label-hidden :options="snapshotOptions" />
        <i18n-t :keypath="git ? 'onboarding.gitHint' : 'onboarding.noGit'" tag="p" class="help">
          <template #git>
            <code class="raw-code">{{ GIT }}</code>
          </template>
        </i18n-t>
      </template>

      <div class="onb-actions">
        <FluffmindButton variant="secondary" size="lg" @click="back">
          {{ t('onboarding.back') }}
        </FluffmindButton>
        <FluffmindButton type="submit" size="lg" :disabled="saving">
          {{ saving && source === 'git' ? t('onboarding.github.cloning') : t('onboarding.open') }}
        </FluffmindButton>
      </div>
    </form>
    <div v-else class="onb empty" data-testid="empty-state">
      <span class="i-lucide-folder-open icon" aria-hidden="true" />
      <h1 class="display">
        {{ t('onboarding.noAccess.title') }}
      </h1>
      <p>{{ t('onboarding.noAccess.body') }}</p>
    </div>
  </div>
</template>

<style scoped>
/* Prototype § Onboarding (styles.css .center-screen, .onb, .choice-grid). */
.center-screen { min-height: 100vh; display: grid; place-items: center; padding: var(--fm-space-md); background: var(--fm-sidebar); }
.onb { width: min(45rem, 100%); padding: var(--fm-space-xxxl); background: var(--fm-canvas); border: 0.0625rem solid var(--fm-hairline); border-radius: var(--fm-radius-lg); }
.logo { width: 2.5rem; height: 2.5rem; border-radius: var(--fm-radius-md); background: var(--fm-primary); color: var(--fm-on-primary); display: inline-grid; place-items: center; font-weight: 700; font-size: 1.25rem; }
.display { font-size: var(--fm-text-display); font-weight: 600; line-height: 1.2; letter-spacing: -0.03125rem; color: var(--fm-ink); margin: var(--fm-space-md) 0 var(--fm-space-xxs); }
.muted { color: var(--fm-slate); }
.intro { margin: 0; }
.step { font-size: var(--fm-text-caption); font-weight: 500; color: var(--fm-slate); margin: var(--fm-space-xl) 0 var(--fm-space-xxs); }
.choice-grid { display: grid; grid-template-columns: repeat(3, 1fr); gap: var(--fm-space-sm); margin: var(--fm-space-sm) 0 var(--fm-space-xl); border: 0; padding: 0; min-width: 0; }
.choice-grid.two { grid-template-columns: repeat(2, 1fr); }
.choice { position: relative; display: grid; gap: var(--fm-space-xxs); padding: var(--fm-space-md); border: 0.0625rem solid var(--fm-hairline); border-radius: var(--fm-radius-lg); cursor: pointer; }
.choice:has(input:checked) { border: 0.125rem solid var(--fm-primary); padding: 0.9375rem; }
.choice input { position: absolute; opacity: 0; }
.choice:has(input:focus-visible) { outline: 0.125rem solid var(--fm-primary); outline-offset: 0.125rem; }
.choice strong { color: var(--fm-ink); display: flex; gap: var(--fm-space-xs); align-items: center; }
.choice.disabled { cursor: not-allowed; opacity: 0.6; }
.icon { width: 1rem; height: 1rem; flex: none; }
.caption { font-size: var(--fm-text-caption); line-height: 1.4; color: var(--fm-slate); }
/* The prototype's rhythm: UA margins on its help line and radios, which the app's reset
   removes, and room under Name for its error line. */
.help { margin: 1em 0; font-size: var(--fm-text-caption); color: var(--fm-slate); }
.onb-field { margin-bottom: var(--fm-space-md); }
.onb-field :deep(p) { line-height: 1.5; }
.onb-field:first-of-type { margin-bottom: calc(var(--fm-space-md) + var(--fm-space-xxs)); }
.onb :deep([role="radiogroup"] input) { margin: 0.1875rem 0.1875rem 0 0.3125rem; }
.snap-intro { margin: 0 0 var(--fm-space-xs); }
.raw-code { font-family: var(--fm-font-mono); font-size: 0.875em; background: var(--fm-surface); border-radius: var(--fm-radius-xs); padding: 0.0625rem 0.25rem; color: var(--fm-error); }
.onb-actions { display: flex; justify-content: flex-end; gap: var(--fm-space-xs); margin-top: var(--fm-space-xl); }
.onb-key { display: grid; gap: var(--fm-space-xs); justify-items: start; margin-bottom: var(--fm-space-md); }
.onb-key > * { max-width: 100%; }
.onb-key .setting-title, .onb-branch .setting-title { margin: 0; font-weight: 500; color: var(--fm-ink); }
.key-help { margin: 0; }
.onb-branch { display: grid; gap: var(--fm-space-xxs); }
.branch-row { display: flex; gap: var(--fm-space-xs); }
.empty { text-align: center; }
@media (max-width: 47.99rem) {
  .choice-grid, .choice-grid.two { grid-template-columns: 1fr; }
  .onb { padding: var(--fm-space-xl) var(--fm-space-md); }
  .branch-row { flex-direction: column; }
}
</style>
