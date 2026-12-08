<script setup lang="ts">
import {
  FluffmindButton,
  FluffmindIconButton,
  FluffmindToaster,
} from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()
const route = useRoute()

const mobileSidebarOpen = ref(false)

function closeMobileSidebar() {
  mobileSidebarOpen.value = false
}

function openMobileSidebar() {
  mobileSidebarOpen.value = true
}

watch(() => route.fullPath, () => {
  mobileSidebarOpen.value = false
})
</script>

<template>
  <div class="h-screen overflow-hidden bg-surface text-on-surface">
    <NuxtRouteAnnouncer />

    <div class="flex h-full min-h-0">
      <VaultSidebar
        :workspace-name="t('shell.myVault')"
        :mobile-open="mobileSidebarOpen"
        @close="closeMobileSidebar"
      />

      <div
        v-if="mobileSidebarOpen"
        class="fixed inset-0 z-30 bg-black/40 md:hidden"
        @click="closeMobileSidebar"
      />

      <div class="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
        <header class="md3-top-bar shrink-0 flex-col items-stretch !min-h-0 py-3">
          <div class="flex w-full flex-wrap items-center gap-1">
            <FluffmindIconButton
              :label="t('shell.openSidebar')"
              class="md:hidden"
              @click="openMobileSidebar"
            >
              <span class="i-lucide-menu" aria-hidden="true" />
            </FluffmindIconButton>

            <div class="ml-auto flex flex-wrap items-center gap-1">
              <SyncStatusBar />

              <FluffmindButton variant="ghost" size="sm" as-child>
                <NuxtLink to="/settings/appearance">
                  {{ t('shell.settings') }}
                </NuxtLink>
              </FluffmindButton>
            </div>
          </div>
        </header>
        <div class="min-h-0 flex-1 overflow-y-auto">
          <NuxtPage />
        </div>
      </div>
    </div>
    <FluffmindToaster :close-label="t('common.close')" />
  </div>
</template>
