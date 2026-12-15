<script setup lang="ts">
import { FluffmindButton, useToast } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import type { GithubStatus } from '../../composables/useGithubStatus'
import { fetchGithubStatus, foreignWriter, pendingUpdate } from '../../composables/useGithubStatus'

// "New version available" (owner decision 2026-12-08): a GitHub vault in `notify` mode whose
// branch has commits the vault has not applied, for the vault's owners (who may apply them).
// Else, another instance holds the branch's writer marker (ADR-034 § 5): this one commits
// without pushing, and its owners may claim the writer here.
// Not in the prototype: app-only parity item `shell.github-update`.
const props = defineProps<{ vault: string }>()
const { t } = useI18n()
const toast = useToast()
const { vaults } = useVaults()

const owner = computed(() => vaults.value.find(v => v.id === props.vault)?.role === 'owner')
const status = ref<GithubStatus | null>(null)
const behind = computed(() => pendingUpdate(status.value))
const foreign = computed(() => status.value?.snapshot?.status === 'foreign-writer' ? foreignWriter(status.value) : null)
const applying = ref(false)
const POLL_MS = 60_000

let timer: ReturnType<typeof setInterval> | undefined
async function refresh() {
  if (!owner.value) return
  status.value = await fetchGithubStatus(props.vault)
  // A plain vault never gets a remote (a clone is a new vault): stop asking.
  if (!status.value) clearInterval(timer)
}

async function apply() {
  if (applying.value) return
  applying.value = true
  try {
    status.value = await $fetch<GithubStatus>(`/api/vaults/${encodeURIComponent(props.vault)}/git/apply`, { method: 'POST', body: {} })
    const s = status.value.snapshot
    if (s?.status === 'diverged' || s?.status === 'error') toast.show(s.message ?? t('shell.github.failed'), 'error')
    else toast.show(t('shell.github.applied'))
  }
  catch {
    toast.show(t('shell.github.failed'), 'error')
  }
  finally {
    applying.value = false
  }
}

onMounted(() => {
  void refresh()
  timer = setInterval(refresh, POLL_MS)
})
onBeforeUnmount(() => clearInterval(timer))
watch(owner, () => refresh())
</script>

<template>
  <div v-if="behind > 0" class="gh-banner" role="status">
    <span class="i-lucide-git-pull-request-arrow icon" aria-hidden="true" />
    <span class="grow">{{ t('shell.github.newVersion', behind) }}</span>
    <FluffmindButton size="sm" :disabled="applying" @click="apply">
      {{ t('shell.github.apply') }}
    </FluffmindButton>
  </div>
  <div v-else-if="foreign" class="gh-banner" role="status">
    <span class="i-lucide-git-branch icon" aria-hidden="true" />
    <span class="grow">{{ t('shell.github.foreignWriter', { name: foreign.label || t('settings.vault.github.anotherInstance') }) }}</span>
    <ShellClaimWriter :vault="vault" :writer="foreign" :label="t('settings.vault.github.claimAction')" size="sm" @changed="status = $event" />
  </div>
</template>

<style scoped>
.gh-banner { display: flex; align-items: center; gap: var(--fm-space-xs); padding: var(--fm-space-xs) var(--fm-space-md); border-bottom: 0.0625rem solid var(--fm-hairline); background: var(--fm-surface); color: var(--fm-ink); font-size: var(--fm-text-ui); }
.icon { width: 1rem; height: 1rem; flex: none; color: var(--fm-primary); }
.grow { flex: 1; min-width: 0; }
@media (max-width: 47.99rem) {
  .gh-banner :deep(button) { min-height: 2.75rem; }
}
</style>
