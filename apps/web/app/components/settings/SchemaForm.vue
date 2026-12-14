<script setup lang="ts">
import { FluffmindButton, FluffmindCheckbox, FluffmindTextField } from '@fluffmind/design-system/src/components'
import { reactive } from 'vue'
import { useI18n } from 'vue-i18n'

import type { ModuleField, ModuleValue } from '../../utils/modules'
import { inputType } from '../../utils/modules'

// A module's settings rendered from its schema (ADR-031 § 1.5, DESIGN.md `schema-form`). A secret
// is write-only: the binary only says whether one is set (`secrets`), so the form shows "(set)"
// and a Change button, then an empty field; it never holds the stored value.
const props = defineProps<{
  /** The module's id: keeps the field ids unique when several forms share a page. */
  module: string
  schema: ModuleField[]
  modelValue: Record<string, ModuleValue>
  /** The secret fields that hold a value on the server. */
  secrets?: Record<string, boolean>
  disabled?: boolean
}>()
const emit = defineEmits<{ 'update:modelValue': [value: Record<string, ModuleValue>] }>()
const { t } = useI18n()

// Secrets being replaced: their field shows instead of "(set)".
const changing = reactive<Record<string, boolean>>({})

function value(field: ModuleField): ModuleValue {
  return props.modelValue[field.name] ?? (field.type === 'bool' ? field.default === 'true' : field.default ?? '')
}
function set(field: ModuleField, next: ModuleValue) {
  emit('update:modelValue', { ...props.modelValue, [field.name]: next })
}
function label(field: ModuleField) {
  return field.required ? t('modules.form.required', { label: t(field.label) }) : t(field.label)
}
const fieldId = (field: ModuleField) => `module-${props.module}-${field.name}`
</script>

<template>
  <div class="schema-form">
    <div v-for="field in schema" :key="field.name" class="field">
      <FluffmindCheckbox
        v-if="field.type === 'bool'"
        :model-value="value(field) === true"
        :label="label(field)"
        :help="field.help ? t(field.help) : undefined"
        :disabled="disabled"
        @update:model-value="set(field, $event)"
      />
      <template v-else-if="field.type === 'enum'">
        <label class="setting-title" :for="fieldId(field)">{{ label(field) }}</label>
        <select
          :id="fieldId(field)"
          class="settings-select"
          :value="value(field)"
          :disabled="disabled"
          @change="set(field, ($event.target as HTMLSelectElement).value)"
        >
          <option v-for="option in field.options ?? []" :key="option" :value="option">
            {{ option }}
          </option>
        </select>
        <p v-if="field.help" class="help">
          {{ t(field.help) }}
        </p>
      </template>
      <template v-else-if="field.type === 'secret' && secrets?.[field.name] && !changing[field.name]">
        <span class="setting-title">{{ label(field) }}</span>
        <div class="setting-actions">
          <span class="help" data-secret-state>{{ t('modules.form.set') }}</span>
          <FluffmindButton
            variant="secondary"
            :aria-label="t('modules.form.changeFor', { label: t(field.label) })"
            :disabled="disabled"
            @click="changing[field.name] = true"
          >
            {{ t('modules.form.change') }}
          </FluffmindButton>
        </div>
        <p v-if="field.help" class="help">
          {{ t(field.help) }}
        </p>
      </template>
      <FluffmindTextField
        v-else
        :model-value="field.type === 'secret' ? String(modelValue[field.name] ?? '') : String(value(field))"
        :type="inputType(field)"
        :label="label(field)"
        :help="field.help ? t(field.help) : (field.type === 'secret' && !secrets?.[field.name] ? t('modules.form.notSet') : undefined)"
        :disabled="disabled"
        @update:model-value="set(field, $event)"
      />
    </div>
  </div>
</template>
