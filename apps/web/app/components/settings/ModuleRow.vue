<script setup lang="ts">
import { FluffmindCheckbox } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import type { ModuleInfo } from '../../utils/modules'

// One module (DESIGN.md `module-row`): its name, description, a Network tag, and its switch.
// `describedby`: the id of the text saying why the switch is disabled.
defineProps<{ module: ModuleInfo, on: boolean, disabled?: boolean, describedby?: string }>()
const emit = defineEmits<{ toggle: [on: boolean] }>()
const { t } = useI18n()
const { android } = useVaults()
</script>

<template>
  <div class="setting" :data-module="module.id">
    <div>
      <div class="setting-title">
        {{ t(`${module.i18nPrefix}.name`) }}
        <span v-if="module.network" class="tag" data-c="orange" :title="t(android ? 'phone.settings.modules.networkHelp' : 'settings.modules.networkHelp')">{{ t('settings.modules.network') }}</span>
      </div>
      <p class="help">
        {{ t(`${module.i18nPrefix}.description`) }}
      </p>
    </div>
    <FluffmindCheckbox
      :model-value="on"
      :label="t('settings.modules.onFor', { name: t(`${module.i18nPrefix}.name`) })"
      :disabled="disabled"
      :describedby="describedby"
      @update:model-value="emit('toggle', $event)"
    />
  </div>
</template>
