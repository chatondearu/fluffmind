<script setup lang="ts">
import { FluffmindButton, FluffmindIconButton } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { parseValue, propertyRows, valueText, withoutProperty, withProperty } from '../../utils/note-properties'
import { tagColor } from '../../utils/shell'

// The properties under the title (PRD-044 UI-5, prototype `.props`): one row per
// frontmatter key, `tags` as chips to the tag view, lists as badges, the file path last.
// Editing writes the YAML through the note's save; the Properties modal is gone.
const props = defineProps<{ vault: string, id: string, readOnly: boolean }>()
const frontmatter = defineModel<Record<string, unknown>>({ required: true })

const { t } = useI18n()
const open = ref(true)
const rows = computed(() => propertyRows(frontmatter.value))

const editing = ref<string | null>(null)
const draft = ref('')
const adding = ref(false)
const newKey = ref('')
const newValue = ref('')
const keyError = ref('')

function edit(key: string) {
  editing.value = key
  draft.value = valueText(frontmatter.value[key])
  nextTick(() => document.getElementById(`prop-edit-${key}`)?.focus())
}

function commit(key: string) {
  if (editing.value !== key) return
  editing.value = null
  frontmatter.value = withProperty(frontmatter.value, key, parseValue(key, draft.value, frontmatter.value[key]))
}

function remove(key: string) {
  frontmatter.value = withoutProperty(frontmatter.value, key)
}

function startAdd() {
  adding.value = true
  newKey.value = ''
  newValue.value = ''
  keyError.value = ''
  nextTick(() => document.getElementById(`prop-new-key-${props.id}`)?.focus())
}

function add() {
  const key = newKey.value.trim()
  if (!key) return
  if (Object.hasOwn(frontmatter.value, key)) {
    keyError.value = t('notePage.property.keyExists', { key })
    return
  }
  frontmatter.value = withProperty(frontmatter.value, key, parseValue(key, newValue.value))
  adding.value = false
}
</script>

<template>
  <FluffmindButton variant="ghost" class="props-toggle" :aria-expanded="open" @click="open = !open">
    <span class="icon" :class="open ? 'i-lucide-chevron-down' : 'i-lucide-chevron-right'" aria-hidden="true" />{{ t('notePage.properties') }}
  </FluffmindButton>
  <template v-if="open">
    <dl class="props" data-testid="properties">
      <template v-for="[key, value] in rows" :key="key">
        <dt>
          <span v-if="key === 'tags'" class="i-lucide-tag icon" aria-hidden="true" />{{ key }}
        </dt>
        <dd>
          <template v-if="editing === key">
            <input
              :id="`prop-edit-${key}`"
              v-model="draft"
              class="prop-input"
              :aria-label="t('notePage.property.edit', { key })"
              :aria-describedby="Array.isArray(value) ? `prop-help-${key}` : undefined"
              @keydown.enter.prevent="commit(key)"
              @keydown.esc.prevent="editing = null"
              @blur="commit(key)"
            >
            <span v-if="Array.isArray(value)" :id="`prop-help-${key}`" class="caption">{{ t('notePage.property.valueHelp') }}</span>
          </template>
          <template v-else-if="key === 'tags' && Array.isArray(value)">
            <NuxtLink
              v-for="tag in value"
              :key="String(tag)"
              class="tag"
              :data-c="tagColor(String(tag))"
              :to="tagPath(vault, String(tag))"
              data-testid="tag-chip"
            >
              {{ `#${tag}` }}
            </NuxtLink>
          </template>
          <template v-else-if="Array.isArray(value)">
            <span v-for="(item, i) in value" :key="i" class="badge">{{ valueText(item) }}</span>
          </template>
          <template v-else>
            {{ valueText(value) }}
          </template>
          <span v-if="!readOnly && editing !== key" class="prop-actions">
            <FluffmindIconButton size="sm" :label="t('notePage.property.edit', { key })" @click="edit(key)">
              <span class="i-lucide-pencil" aria-hidden="true" />
            </FluffmindIconButton>
            <FluffmindIconButton size="sm" :label="t('notePage.property.remove', { key })" @click="remove(key)">
              <span class="i-lucide-x" aria-hidden="true" />
            </FluffmindIconButton>
          </span>
        </dd>
      </template>
      <dt>{{ t('notePage.property.path') }}</dt>
      <dd><code class="raw-code path">{{ `${id}.md` }}</code></dd>
    </dl>
    <form v-if="adding" class="prop-add" @submit.prevent="add">
      <input
        :id="`prop-new-key-${id}`"
        v-model="newKey"
        class="prop-input"
        :aria-label="t('notePage.property.key')"
        :placeholder="t('notePage.property.key')"
        :aria-invalid="!!keyError || undefined"
        :aria-describedby="keyError ? `prop-key-error-${id}` : undefined"
        @keydown.esc.prevent="adding = false"
      >
      <input
        v-model="newValue"
        class="prop-input"
        :aria-label="t('notePage.property.value')"
        :placeholder="t('notePage.property.value')"
        @keydown.esc.prevent="adding = false"
      >
      <FluffmindButton type="submit" size="sm" :disabled="!newKey.trim()">
        {{ t('notePage.property.save') }}
      </FluffmindButton>
      <p v-if="keyError" :id="`prop-key-error-${id}`" class="prop-error" role="alert">
        {{ keyError }}
      </p>
    </form>
    <FluffmindButton v-else-if="!readOnly" variant="ghost" class="add-prop" @click="startAdd">
      <span class="i-lucide-plus icon" aria-hidden="true" />{{ t('notePage.property.add') }}
    </FluffmindButton>
  </template>
</template>
