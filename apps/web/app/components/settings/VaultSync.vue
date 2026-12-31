<script setup lang="ts">
import { FluffmindButton, useToast } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { syncApi, useSyncTargets } from '../../composables/useSyncTargets'
import { useVaultInvalidate } from '../../composables/useVaultInvalidate'
import type { ModuleInfo } from '../../utils/modules'
import type { Role } from '../../utils/settings'
import type { SyncTarget, Tone } from '../../utils/sync'
import { span, toMillis } from '../../utils/settings'
import { syncRights, targetKinds, targetTone, twoWaySource } from '../../utils/sync'

// Settings → Vault → Synchronisation (PRD-050 § UI sketch, card sync-4): an overview of Git and
// each target, the Git block (slot `git`), each target's sub-section and "Add a target". Writers
// and up see status and conflicts and run Sync now (Q6a); owners configure and confirm. Live: an
// SSE `sync` event loads the targets again. Below 768px Sync now and Add a target sit at the
// bottom (DESIGN.md § Responsive).
const props = defineProps<{
  vault: string
  role?: Role
  remote: boolean
  /** Git's line in the overview; `null` on a phone's own vault, which has none. */
  git: { tone: Tone, label: string, mode: string } | null
  github: boolean
}>()
const { t } = useI18n()
const toast = useToast()
const mobile = useMobile()

const rights = computed(() => syncRights(props.role, props.remote))
const { targets, load } = useSyncTargets(props.vault)
const modules = ref<ModuleInfo[]>([])
const kinds = computed(() => targetKinds(modules.value, props.vault))
const list = computed(() => targets.value ?? [])
const adding = ref(false)
const opened = ref<string | null>(null)
const sections = ref<Record<string, { focusForm: () => void }>>({})

onMounted(async () => {
  if (!rights.value.see) return
  modules.value = await $fetch<ModuleInfo[]>('/api/modules').catch(() => [])
  await load(modules.value)
})
useVaultInvalidate(() => rights.value.see ? props.vault : '', (event) => {
  if (event.reason === 'sync') void load(modules.value)
})

const kindName = (id: string) => {
  const m = modules.value.find(k => k.id === id)
  return m ? t(`${m.i18nPrefix}.name`) : id
}
function ago(at?: string) {
  const ms = toMillis(at)
  if (ms === null) return ''
  const s = span(ms, Date.now())
  return t('settings.sync.lastRun', { when: s.unit === 'now' ? t('settings.time.justNow') : t(`settings.time.ago.${s.unit}`, { n: s.n }) })
}
function line(target: SyncTarget) {
  return [t(`settings.sync.modeShort.${target.mode}`), outcome(target), ago(target.status.finishedAt)]
    .filter(Boolean)
    .join(' · ')
}
const needsFix = (target: SyncTarget) => target.status.status === 'signed-out' || target.status.status === 'forbidden'
const twoWay = (except?: string) => twoWaySource({ git: props.git?.mode, github: props.github }, list.value, except)

const running = ref<Record<string, boolean>>({})
async function runNow(target: SyncTarget) {
  running.value[target.id] = true
  let ran = false
  try {
    await $fetch(syncApi(props.vault, target.id, 'run'), { method: 'POST', body: {} })
    ran = true
  }
  catch (error) {
    const e = error as { status?: number, data?: { error?: string, retryAfter?: number } }
    toast.show(e.status === 429 ? t('settings.sync.tooSoon', { n: e.data?.retryAfter ?? 10 }) : e.data?.error ?? t('settings.sync.runFailed'), 'error')
  }
  finally {
    running.value[target.id] = false
  }
  await load(modules.value)
  // The outcome, said to everyone (a screen reader included): "nas: Up to date · 1 conflict".
  const after = list.value.find(x => x.id === target.id)
  if (ran && after) toast.show(t('settings.sync.ran', { name: after.id, status: outcome(after) }))
}
function outcome(target: SyncTarget) {
  const conflicts = target.status.summary.conflicts ?? 0
  return [t(`settings.sync.status.${target.status.status}`), conflicts ? t('settings.sync.conflictsCount', conflicts) : '']
    .filter(Boolean)
    .join(' · ')
}
async function runAll() {
  for (const target of list.value) await runNow(target)
}

function fix(target: SyncTarget) {
  opened.value = target.id
  nextTick(() => sections.value[target.id]?.focusForm())
}
function created(target: SyncTarget) {
  adding.value = false
  opened.value = target.id
  targets.value = [...list.value, target]
}
function removed(id: string) {
  targets.value = list.value.filter(t => t.id !== id)
}
</script>

<template>
  <div class="vault-sync">
    <template v-if="rights.see">
      <!-- Nothing to sum up on a phone's vault without a target. -->
      <h2 v-if="git || list.length">
        {{ t('settings.sync.overview') }}
      </h2>
      <ul v-if="git || list.length" class="sync-overview" data-testid="sync-overview">
        <li v-if="git" class="sync-row">
          <span class="dot" :class="`dot-${git.tone}`" aria-hidden="true" />
          <span class="sync-row-name">{{ t('settings.sync.git') }}</span>
          <span class="help">{{ git.label }}</span>
        </li>
        <li v-for="target in list" :key="target.id" class="sync-row" :data-target="target.id">
          <span class="dot" :class="`dot-${targetTone(target.status)}`" aria-hidden="true" />
          <span class="sync-row-name">{{ kindName(target.kind) }} — {{ target.id }}</span>
          <span class="help" data-testid="sync-row-status">{{ line(target) }}</span>
          <span class="sync-row-actions">
            <FluffmindButton
              v-if="needsFix(target) && rights.configure"
              variant="secondary"
              size="sm"
              :aria-label="t('settings.sync.fixFor', { name: target.id })"
              @click="fix(target)"
            >
              {{ t('settings.sync.fix') }}
            </FluffmindButton>
            <FluffmindButton
              v-if="!mobile && rights.run"
              variant="secondary"
              size="sm"
              :aria-label="t('settings.sync.syncNowFor', { name: target.id })"
              :disabled="running[target.id]"
              @click="runNow(target)"
            >
              {{ t('settings.sync.syncNow') }}
            </FluffmindButton>
          </span>
        </li>
      </ul>
      <p v-if="rights.configure && targets && !kinds.length" class="help settings-intro">
        {{ t('settings.sync.noKinds') }}
      </p>
      <FluffmindButton v-if="!mobile && rights.configure && kinds.length && !adding" variant="secondary" @click="adding = true">
        <span class="i-lucide-plus" aria-hidden="true" />
        {{ t('settings.sync.add') }}
      </FluffmindButton>
    </template>

    <slot name="git" />

    <template v-if="rights.see">
      <SettingsSyncTarget
        v-for="target in list"
        :key="target.id"
        :ref="(el) => { if (el) sections[target.id] = el as unknown as { focusForm: () => void } }"
        :vault="vault"
        :target="target"
        :kinds="modules"
        :rights="rights"
        :two-way="twoWay(target.id)"
        :taken="list.map(x => x.id)"
        :key-in-use="list.some(x => x.encrypt)"
        :open="opened === target.id || list.length === 1"
        @changed="load(modules)"
        @removed="removed"
      />
      <SettingsSyncTarget
        v-if="adding"
        :vault="vault"
        :target="null"
        :kinds="kinds"
        :rights="rights"
        :two-way="twoWay()"
        :taken="list.map(x => x.id)"
        :key-in-use="list.some(x => x.encrypt)"
        @created="created"
        @cancel="adding = false"
      />
      <div v-if="mobile && (list.length || (rights.configure && kinds.length))" class="sync-actions">
        <FluffmindButton v-if="list.length && rights.run" variant="secondary" class="settings-action" @click="runAll">
          {{ t('settings.sync.syncNow') }}
        </FluffmindButton>
        <FluffmindButton v-if="rights.configure && kinds.length && !adding" variant="secondary" class="settings-action" @click="adding = true">
          <span class="i-lucide-plus" aria-hidden="true" />
          {{ t('settings.sync.add') }}
        </FluffmindButton>
      </div>
    </template>
  </div>
</template>
