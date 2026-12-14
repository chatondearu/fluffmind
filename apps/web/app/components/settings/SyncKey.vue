<script setup lang="ts">
import { FluffmindButton, FluffmindCheckbox, FluffmindConfirmDialog, FluffmindSecretBox, FluffmindTextArea, useToast } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { syncKeyApi } from '../../composables/useSyncTargets'
import { keyReady } from '../../utils/sync'

// The vault's `age` key for an encrypted target (card sync-5, ADR-031 § 4): one per vault (O1a),
// created here and shown once with a required "I saved it" (Q5a), or imported from another
// device. A key this form did not create or import (an earlier visit, a reload) needs "I have
// this key saved elsewhere": the secret is never shown again. `ready` follows `keyReady`.
const props = defineProps<{ vault: string, disabled?: boolean, inUse?: boolean }>()
const ready = defineModel<boolean>('ready', { default: false })
const { t } = useI18n()
const toast = useToast()

const recipient = ref<string | null>(null)
const loaded = ref(false)
/** The key just created: shown once, never fetched again. */
const secret = ref('')
const saved = ref(false)
const imported = ref(false)
const held = ref(false)
const importing = ref(false)
const pasted = ref('')
const busy = ref(false)
const removing = ref(false)

const errorOf = (error: unknown) => (error as { data?: { error?: string } }).data?.error ?? t('settings.saveFailed')

onMounted(async () => {
  const key = await $fetch<{ recipient?: string }>(syncKeyApi(props.vault)).catch(() => ({ recipient: undefined }))
  recipient.value = key.recipient ?? null
  loaded.value = true
})

watchEffect(() => {
  ready.value = keyReady({ recipient: recipient.value, secret: secret.value, saved: saved.value, imported: imported.value, held: held.value })
})

async function add(identity?: string) {
  busy.value = true
  try {
    const key = await $fetch<{ recipient: string, identity?: string }>(syncKeyApi(props.vault), { method: 'POST', body: identity ? { identity } : {} })
    secret.value = key.identity ?? ''
    imported.value = !!identity
    recipient.value = key.recipient
    pasted.value = ''
    importing.value = false
  }
  catch (error) {
    toast.show(errorOf(error), 'error')
  }
  finally {
    busy.value = false
  }
}

async function remove() {
  busy.value = true
  try {
    await $fetch(syncKeyApi(props.vault), { method: 'DELETE', body: {} })
    recipient.value = null
    secret.value = ''
    saved.value = imported.value = held.value = false
  }
  catch (error) {
    toast.show(errorOf(error), 'error')
  }
  finally {
    busy.value = false
  }
}
</script>

<template>
  <div v-if="loaded" class="sync-key" data-testid="sync-key">
    <template v-if="secret">
      <p class="help">
        {{ t('settings.sync.key.once') }}
      </p>
      <FluffmindSecretBox
        :value="secret"
        :copy-label="t('settings.sync.key.copy')"
        :copied-message="t('settings.sync.key.copied')"
        :copy-failed-message="t('common.copyFailed')"
      />
      <FluffmindCheckbox v-model="saved" :label="t('settings.sync.key.saved')" :disabled="disabled" />
    </template>
    <template v-else-if="recipient">
      <p class="help sync-key-recipient">
        {{ t('settings.sync.key.set', { recipient }) }}
      </p>
      <FluffmindCheckbox v-if="!imported" v-model="held" :label="t('settings.sync.key.held')" :help="t('settings.sync.key.heldHelp')" :disabled="disabled" />
    </template>
    <template v-else>
      <p class="help">
        {{ t('settings.sync.key.none') }}
      </p>
      <div v-if="importing" class="field">
        <FluffmindTextArea
          id="sync-key-import"
          v-model="pasted"
          :rows="2"
          autocomplete="off"
          spellcheck="false"
          :label="t('settings.sync.key.importLabel')"
          :help="t('settings.sync.key.importHelp')"
        />
      </div>
      <div class="setting-actions">
        <template v-if="importing">
          <FluffmindButton :disabled="busy || disabled || !pasted.trim()" @click="add(pasted.trim())">
            {{ t('settings.sync.key.importAction') }}
          </FluffmindButton>
          <FluffmindButton variant="secondary" :disabled="busy" @click="importing = false">
            {{ t('dialog.cancel') }}
          </FluffmindButton>
        </template>
        <template v-else>
          <FluffmindButton variant="secondary" :disabled="busy || disabled" @click="add()">
            {{ t('settings.sync.key.create') }}
          </FluffmindButton>
          <FluffmindButton variant="secondary" :disabled="busy || disabled" @click="importing = true">
            {{ t('settings.sync.key.import') }}
          </FluffmindButton>
        </template>
      </div>
    </template>
    <div v-if="recipient && !inUse" class="setting-actions">
      <FluffmindButton variant="secondary" :disabled="busy || disabled" data-testid="sync-key-remove" @click="removing = true">
        {{ t('settings.sync.key.remove') }}
      </FluffmindButton>
    </div>
    <FluffmindConfirmDialog
      v-model:open="removing"
      :title="t('settings.sync.key.removeConfirm')"
      :description="t('settings.sync.key.removeDescription')"
      :confirm-label="t('settings.sync.key.remove')"
      :cancel-label="t('dialog.cancel')"
      :close-label="t('common.close')"
      danger
      @confirm="remove"
    />
  </div>
</template>
