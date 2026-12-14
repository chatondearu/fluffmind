<script setup lang="ts">
import { FluffmindButton, FluffmindCheckbox, FluffmindConfirmDialog, FluffmindRadioGroup, FluffmindTextField, useToast } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { syncApi, syncProbeApi } from '../../composables/useSyncTargets'
import type { ModuleInfo, ModuleValue } from '../../utils/modules'
import { span, toMillis } from '../../utils/settings'
import type { SyncConflict, SyncMode, SyncTarget, TwoWay } from '../../utils/sync'
import { newTargetId, targetBody, targetTone, targetValues, vaultFileLink } from '../../utils/sync'

// One sync target of Settings → Vault → Synchronisation (PRD-050 § UI sketch, DESIGN.md
// `sync-target`): its status, a waiting first run or mass delete, its conflicts, and for its
// owners the schema form, mode, interval, Test connection and Remove. `target` null: the
// "Add a target" form. Secrets are write-only: `(set)` + Change, never a value.
const props = defineProps<{
  vault: string
  target: SyncTarget | null
  /** The vault's sync modules (their schema and name). */
  kinds: ModuleInfo[]
  rights: { see: boolean, run: boolean, configure: boolean, confirm: boolean }
  /** The vault's other two-way source, if any: "Sync both ways" is then refused. */
  twoWay: TwoWay
  taken: string[]
  /** A target of the vault encrypts: the vault's key cannot be removed. */
  keyInUse?: boolean
  open?: boolean
}>()
const emit = defineEmits<{ changed: [], created: [target: SyncTarget], cancel: [], removed: [id: string] }>()
const { t } = useI18n()
const toast = useToast()

const kind = ref(props.target?.kind ?? props.kinds[0]?.id ?? '')
const module = computed(() => props.kinds.find(m => m.id === kind.value))
const schema = computed(() => module.value?.schema ?? [])
const kindName = (id: string) => {
  const m = props.kinds.find(k => k.id === id)
  return m ? t(`${m.i18nPrefix}.name`) : id
}
const title = computed(() => props.target ? `${kindName(props.target.kind)} — ${props.target.id}` : t('settings.sync.add'))

const id = ref(props.target?.id ?? newTargetId(kind.value, props.taken))
const values = ref<Record<string, ModuleValue>>(props.target ? targetValues(schema.value, props.target.settings) : {})
const mode = ref<SyncMode>(props.target?.mode ?? (props.twoWay ? 'backup' : 'sync'))
const interval = ref(String(props.target?.interval ?? 5))
// On a saved target a change re-uploads every file in the new form once the owner confirms the
// paused run, then deletes the old copies (T1a); turning it on needs the vault's key held.
const encrypt = ref(props.target?.encrypt ?? false)
const keyReady = ref(false)
const addable = computed(() => !!id.value.trim() && (!encrypt.value || keyReady.value))
const savable = computed(() => !encrypt.value || !!props.target?.encrypt || keyReady.value)
const secrets = computed(() => Object.fromEntries(Object.entries(props.target?.secrets ?? {}).map(([k, v]) => [k, v.set])))
// Ids, so two forms on the page never share a field id.
const formId = computed(() => `${kind.value}-${props.target?.id ?? 'new'}`)
// A new remount of the form clears the secrets typed into it after a save.
const formKey = ref(0)

watch(kind, (next) => {
  values.value = {}
  id.value = newTargetId(next, props.taken)
})

const twoWayReason = computed(() => {
  const two = props.twoWay
  if (!two) return ''
  return two.kind === 'target' ? t('settings.sync.twoWay.target', { name: two.id }) : t(`settings.sync.twoWay.${two.kind}`)
})

const status = computed(() => props.target?.status)
const tone = computed(() => status.value ? targetTone(status.value) : 'off')
const lastRun = computed(() => {
  const at = toMillis(status.value?.finishedAt)
  if (at === null) return ''
  const s = span(at, Date.now())
  return t('settings.sync.lastRun', { when: s.unit === 'now' ? t('settings.time.justNow') : t(`settings.time.ago.${s.unit}`, { n: s.n }) })
})
const waiting = computed(() => status.value?.status === 'dry-run' || status.value?.status === 'paused')
const plan = computed(() => {
  const p = status.value?.summary.plan
  return p ? t('settings.sync.plan', { ...p }) : ''
})

// The conflict copies still in the vault, fetched again after every run.
const conflicts = ref<SyncConflict[]>([])
async function loadConflicts() {
  if (!props.target || !props.rights.see) return
  conflicts.value = await $fetch<{ conflicts: SyncConflict[] }>(syncApi(props.vault, props.target.id, 'conflicts'))
    .then(r => r.conflicts, () => [])
}
watch(() => props.target?.status.finishedAt, loadConflicts, { immediate: true })

const busy = ref(false)
const confirming = ref(false)
const removing = ref(false)
const probe = ref<{ ok: boolean, text: string } | null>(null)

const errorOf = (error: unknown) => (error as { data?: { error?: string } }).data?.error ?? t('settings.saveFailed')

function body() {
  const minutes = Number(interval.value)
  return { mode: mode.value, interval: Number.isInteger(minutes) ? minutes : interval.value, ...targetBody(schema.value, values.value, props.target?.settings) }
}

async function save() {
  if (!props.target) return
  const toggled = encrypt.value !== props.target.encrypt ? { encrypt: encrypt.value } : {}
  await $fetch(syncApi(props.vault, props.target.id), { method: 'PATCH', body: { ...body(), ...toggled } })
  formKey.value++
  values.value = { ...values.value, ...Object.fromEntries(schema.value.filter(f => f.type === 'secret').map(f => [f.name, ''])) }
  toast.show(t('settings.sync.saved'))
  emit('changed')
}

function probeText(res: { ok: boolean, status?: string, error?: string }) {
  if (res.ok) return t('settings.sync.probeOk')
  const why = res.status === 'signed-out' || res.status === 'forbidden' ? t(`settings.sync.status.${res.status}`) : res.error ?? ''
  return t('settings.sync.probeFailed', { error: why })
}

// Test connection on the form as it stands, saved or not (`POST …/sync/probe`): a saved
// target's untouched fields and stored secrets of the same origin count; nothing is saved.
async function runProbe() {
  const { settings, secrets } = targetBody(schema.value, values.value, props.target?.settings)
  const merged = Object.fromEntries(Object.entries({ ...props.target?.settings, ...settings }).filter(([, v]) => v !== null))
  const res = await $fetch<{ ok: boolean, status?: string, error?: string }>(syncProbeApi(props.vault), {
    method: 'POST',
    body: { kind: kind.value, settings: merged, secrets, target: props.target?.id },
  }).catch(error => ({ ok: false, error: errorOf(error) }))
  probe.value = { ok: res.ok, text: probeText(res) }
  return res.ok
}

async function test() {
  if (busy.value) return
  busy.value = true
  probe.value = null
  try {
    if (await runProbe()) failed.value = false
  }
  finally {
    busy.value = false
  }
}

// Nothing is saved until the connection test passes (PRD-050 § UI sketch), or on "… anyway".
const failed = ref(false)
async function submit(anyway = false) {
  if (busy.value || !module.value) return
  busy.value = true
  probe.value = null
  try {
    failed.value = !anyway && !(await runProbe())
    if (failed.value) return
    if (props.target) {
      await save()
      return
    }
    const created = await $fetch<SyncTarget>(syncApi(props.vault), { method: 'POST', body: { id: id.value.trim(), kind: kind.value, encrypt: encrypt.value, ...body() } })
    emit('created', created)
    toast.show(t('settings.sync.added', { name: `${kindName(created.kind)} — ${created.id}` }))
  }
  catch (error) {
    toast.show(errorOf(error), 'error')
  }
  finally {
    busy.value = false
  }
}

async function confirm() {
  const planId = status.value?.summary.planId
  if (!props.target || !planId) return
  try {
    await $fetch(syncApi(props.vault, props.target.id, 'confirm'), { method: 'POST', body: { plan: planId } })
  }
  catch (error) {
    toast.show(errorOf(error), 'error')
  }
  emit('changed')
}

async function remove() {
  if (!props.target) return
  try {
    await $fetch(syncApi(props.vault, props.target.id), { method: 'DELETE', body: {} })
    toast.show(t('settings.sync.removed', { name: title.value }))
    emit('removed', props.target.id)
  }
  catch (error) {
    toast.show(errorOf(error), 'error')
  }
}

const details = ref<HTMLDetailsElement>()
/** "Fix" in the overview: opens the form and puts the focus in it. */
function focusForm() {
  if (!details.value) return
  details.value.open = true
  nextTick(() => {
    details.value?.scrollIntoView({ block: 'start' })
    details.value?.querySelector<HTMLElement>('.schema-form input, .schema-form button, .schema-form select')?.focus()
  })
}
defineExpose({ focusForm })
</script>

<template>
  <details v-if="target" ref="details" class="sync-target" :open="open" :data-target="target.id">
    <summary>
      <span class="sync-target-title">{{ title }}</span>
    </summary>
    <div class="settings-status" data-testid="sync-target-status">
      <span class="dot" :class="`dot-${tone}`" aria-hidden="true" />
      <span>{{ [t(`settings.sync.status.${status!.status}`), status!.summary.conflicts ? t('settings.sync.conflictsCount', status!.summary.conflicts) : '', lastRun].filter(Boolean).join(' · ') }}</span>
    </div>
    <p v-if="status?.error" class="help sync-error">
      {{ status.error }}
    </p>
    <p v-if="target.encrypt" class="help sync-encrypted" data-testid="sync-encrypted">
      <span class="i-lucide-lock" aria-hidden="true" />
      {{ t('settings.sync.encrypted') }}
    </p>

    <div v-if="waiting" class="sync-plan" data-testid="sync-plan">
      <p>{{ t(`settings.sync.waiting.${status!.status}`) }} {{ plan }}</p>
      <FluffmindButton v-if="rights.confirm" variant="secondary" @click="confirming = true">
        {{ t('settings.sync.confirm') }}
      </FluffmindButton>
      <FluffmindConfirmDialog
        v-model:open="confirming"
        :title="t(`settings.sync.confirmTitle.${status!.status}`, { name: title })"
        :description="plan"
        :confirm-label="t('settings.sync.confirmAction')"
        :cancel-label="t('dialog.cancel')"
        :close-label="t('common.close')"
        :danger="status!.status === 'paused'"
        @confirm="confirm"
      />
    </div>

    <template v-if="conflicts.length">
      <h3>{{ t('settings.sync.conflicts') }}</h3>
      <p class="help">
        {{ t('settings.sync.conflictsHelp') }}
      </p>
      <ul class="sync-conflicts" data-testid="sync-conflicts">
        <li v-for="c in conflicts" :key="c.copy">
          <NuxtLink :to="vaultFileLink(vault, c.path)">
            {{ c.path }}
          </NuxtLink>
          <span class="sync-pair" aria-hidden="true">↔</span>
          <NuxtLink :to="vaultFileLink(vault, c.copy)">
            {{ c.copy }}
          </NuxtLink>
        </li>
      </ul>
    </template>

    <template v-if="rights.configure">
      <h3>{{ t('settings.sync.settings') }}</h3>
      <SettingsSchemaForm :key="formKey" v-model="values" :module="formId" :schema="schema" :secrets="secrets" :disabled="busy" />
      <div class="field">
        <FluffmindRadioGroup
          v-model="mode"
          :label="t('settings.sync.mode')"
          :help="twoWayReason || undefined"
          :options="[
            { value: 'sync', label: t('settings.sync.modeSync'), disabled: !!twoWay },
            { value: 'backup', label: t('settings.sync.modeBackup') },
          ]"
        />
      </div>
      <div class="field">
        <FluffmindTextField :id="`sync-${formId}-interval`" v-model="interval" type="number" :label="t('settings.sync.every')" :help="t('settings.sync.everyHelp')" />
      </div>
      <div class="field">
        <FluffmindCheckbox :id="`sync-${formId}-encrypt`" v-model="encrypt" :disabled="busy" :label="t('settings.sync.encrypt')" :help="t('settings.sync.encryptChange')" />
      </div>
      <SettingsSyncKey v-if="!target.encrypt" v-show="encrypt" v-model:ready="keyReady" :vault="vault" :disabled="busy" :in-use="keyInUse" />
      <div class="setting-actions">
        <FluffmindButton :disabled="busy || !savable" @click="submit()">
          {{ t('settings.save') }}
        </FluffmindButton>
        <FluffmindButton variant="secondary" :disabled="busy" @click="test">
          {{ t('settings.sync.test') }}
        </FluffmindButton>
        <FluffmindButton variant="danger" :disabled="busy" @click="removing = true">
          {{ t('settings.sync.remove') }}
        </FluffmindButton>
      </div>
      <p class="help sync-probe" :class="{ 'sync-error': probe && !probe.ok }" role="status">
        {{ probe?.text }}
      </p>
      <FluffmindButton v-if="failed" variant="secondary" class="sync-anyway" :disabled="busy || !savable" @click="submit(true)">
        {{ t('settings.sync.saveAnyway') }}
      </FluffmindButton>
      <FluffmindConfirmDialog
        v-model:open="removing"
        :title="t('settings.sync.removeConfirm', { name: title })"
        :description="t('settings.sync.removeDescription')"
        :confirm-label="t('settings.sync.removeAction')"
        :cancel-label="t('dialog.cancel')"
        :close-label="t('common.close')"
        danger
        @confirm="remove"
      />
    </template>
  </details>

  <section v-else class="sync-target sync-add" :aria-label="title" data-testid="sync-add">
    <h3>{{ title }}</h3>
    <div class="field">
      <label class="setting-title" for="sync-add-kind">{{ t('settings.sync.kind') }}</label>
      <select id="sync-add-kind" v-model="kind" class="settings-select">
        <option v-for="k in kinds" :key="k.id" :value="k.id">
          {{ t(`${k.i18nPrefix}.name`) }}
        </option>
      </select>
    </div>
    <div class="field">
      <FluffmindTextField id="sync-add-name" v-model="id" :label="t('settings.sync.name')" :help="t('settings.sync.nameHelp')" />
    </div>
    <SettingsSchemaForm v-model="values" :module="formId" :schema="schema" :disabled="busy" />
    <div class="field">
      <FluffmindRadioGroup
        v-model="mode"
        :label="t('settings.sync.mode')"
        :help="twoWayReason || undefined"
        :options="[
          { value: 'sync', label: t('settings.sync.modeSync'), disabled: !!twoWay },
          { value: 'backup', label: t('settings.sync.modeBackup') },
        ]"
      />
    </div>
    <div class="field">
      <FluffmindTextField id="sync-add-interval" v-model="interval" type="number" :label="t('settings.sync.every')" :help="t('settings.sync.everyHelp')" />
    </div>
    <div class="field">
      <FluffmindCheckbox id="sync-add-encrypt" v-model="encrypt" :disabled="busy" :label="t('settings.sync.encrypt')" :help="t('settings.sync.encryptHelp')" />
    </div>
    <!-- v-show: unticking Encrypt must not drop a key shown once and not saved yet. -->
    <SettingsSyncKey v-show="encrypt" v-model:ready="keyReady" :vault="vault" :disabled="busy" :in-use="keyInUse" />
    <div class="setting-actions">
      <FluffmindButton :disabled="busy || !addable" @click="submit()">
        {{ t('settings.sync.addAction') }}
      </FluffmindButton>
      <FluffmindButton variant="secondary" :disabled="busy" @click="test">
        {{ t('settings.sync.test') }}
      </FluffmindButton>
      <FluffmindButton variant="secondary" :disabled="busy" @click="emit('cancel')">
        {{ t('dialog.cancel') }}
      </FluffmindButton>
    </div>
    <!-- Always rendered: a live region must exist before its text changes. -->
    <p class="help sync-probe" :class="{ 'sync-error': probe && !probe.ok }" role="status">
      {{ probe?.text }}
    </p>
    <FluffmindButton v-if="failed" variant="secondary" class="sync-anyway" :disabled="busy || !addable" @click="submit(true)">
      {{ t('settings.sync.addAnyway') }}
    </FluffmindButton>
  </section>
</template>
