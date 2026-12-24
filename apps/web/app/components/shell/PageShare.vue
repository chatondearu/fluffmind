<script setup lang="ts">
import { FluffmindButton, FluffmindConfirmDialog, FluffmindDialog, FluffmindRadioGroup, FluffmindSecretBox, FluffmindTextField, useToast } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { canShare, DEFAULT_DAYS, expiryValue, MAX_DAYS, sortLinks, type Expiry, type PageLink } from '../../utils/page-links'
import { isoDay } from '../../utils/settings'

// "Share…" on an HTML page (ADR-033 § Public link, DESIGN.md `share-dialog`): an owner creates a
// read-only public link and revokes links. The URL is answered once and never shown again.
const open = defineModel<boolean>('open', { default: false })
const props = defineProps<{ vault: string, path: string }>()

const { t } = useI18n()
const toast = useToast()
const { vaults, session } = useVaults()

const api = (id = '') => `/api/vaults/${encodeURIComponent(props.vault)}/pages/links${id ? `/${encodeURIComponent(id)}` : ''}`
const name = computed(() => props.path.slice(props.path.lastIndexOf('/') + 1))
const allowed = computed(() => canShare(vaults.value, session.value, props.vault))

const expiry = ref<Expiry>('days')
const days = ref(String(DEFAULT_DAYS))
const daysError = ref('')
const url = ref('')
const busy = ref(false)
// `undefined` while loading, `null` when it failed.
const links = ref<PageLink[] | null>()
const listed = computed(() => sortLinks(links.value ?? [], props.path))

async function load() {
  links.value = await $fetch<{ links: PageLink[] }>(api()).then(d => d.links, () => null)
}

watch(open, (isOpen) => {
  // The link leaves memory with the dialog: it is shown once.
  url.value = ''
  if (!isOpen) return
  expiry.value = 'days'
  days.value = String(DEFAULT_DAYS)
  daysError.value = ''
  links.value = undefined
  void load()
}, { immediate: true })

async function create() {
  // Not before the list is in: a late answer would drop the new link from it.
  if (busy.value || url.value || !links.value) return
  const value = expiryValue(expiry.value, days.value)
  daysError.value = value ? '' : t('htmlPage.share.daysError', { max: MAX_DAYS })
  if (!value) return
  busy.value = true
  try {
    const { link, ...row } = await $fetch<PageLink & { link: string }>(api(), { method: 'POST', body: { path: props.path, expiry: value } })
    url.value = `${window.location.origin}${link}`
    links.value = [row, ...links.value]
  }
  catch (error) {
    toast.show((error as { data?: { error?: string } }).data?.error ?? t('htmlPage.share.failed'), 'error')
  }
  finally {
    busy.value = false
  }
}

const revoking = ref<PageLink | null>(null)
const revokeOpen = computed({ get: () => !!revoking.value, set: (isOpen) => { if (!isOpen) revoking.value = null } })
async function revoke(link: PageLink) {
  try {
    await $fetch(api(link.id), { method: 'DELETE', body: {} })
    links.value = links.value?.filter(l => l.id !== link.id)
    toast.show(t('htmlPage.share.revoked'))
  }
  catch {
    toast.show(t('htmlPage.share.failed'), 'error')
  }
}

const expires = (link: PageLink) => link.expiresAt === null
  ? t('htmlPage.share.untilRevoked')
  : t('htmlPage.share.expiresOn', { date: isoDay(link.expiresAt * 1000) })
const about = (link: PageLink) => [expires(link), link.active ? '' : t('htmlPage.share.inactive')].filter(Boolean).join(' · ')
</script>

<template>
  <FluffmindDialog v-if="allowed" v-model:open="open" :title="t('htmlPage.share.title', { name })" :close-label="t('common.close')" @submit="create">
    <p class="caption share-text" data-testid="share-residual">
      {{ t('htmlPage.share.residual') }}
    </p>
    <template v-if="!url">
      <FluffmindRadioGroup
        v-model="expiry"
        vertical
        :label="t('htmlPage.share.expiry')"
        :options="[{ value: 'days', label: t('htmlPage.share.afterDays') }, { value: 'never', label: t('htmlPage.share.untilRevoked') }]"
      />
      <FluffmindTextField
        v-if="expiry === 'days'"
        v-model="days"
        type="number"
        min="1"
        :max="MAX_DAYS"
        :label="t('htmlPage.share.days', { max: MAX_DAYS })"
        :error="daysError"
      />
    </template>
    <template v-else>
      <p class="caption share-text">
        {{ t('htmlPage.share.once') }}
      </p>
      <FluffmindSecretBox
        :value="url"
        :copy-label="t('htmlPage.share.copy')"
        :copied-message="t('htmlPage.share.copied')"
        :copy-failed-message="t('common.copyFailed')"
      />
      <!-- A new window: the desktop app hands it to the system browser (H13a). -->
      <a class="share-open" data-testid="share-open" :href="url" target="_blank" rel="noopener noreferrer">{{ t('htmlPage.share.open') }}</a>
    </template>

    <section class="share-links" :aria-label="t('htmlPage.share.links')">
      <h3>{{ t('htmlPage.share.links') }}</h3>
      <p v-if="links === null" class="caption share-text" role="alert">
        {{ t('htmlPage.share.loadFailed') }}
      </p>
      <p v-else-if="links && !links.length" class="caption share-text">
        {{ t('htmlPage.share.none') }}
      </p>
      <ul v-else>
        <li v-for="link in listed" :key="link.id" data-testid="share-link">
          <span class="share-about">
            <span class="share-path">{{ link.path }}</span>
            <span class="caption">{{ about(link) }}</span>
          </span>
          <FluffmindButton variant="danger" :aria-label="t('htmlPage.share.revokeNamed', { path: link.path, expiry: expires(link) })" @click="revoking = link">
            {{ t('htmlPage.share.revoke') }}
          </FluffmindButton>
        </li>
      </ul>
    </section>

    <template #actions>
      <FluffmindButton variant="secondary" @click="open = false">
        {{ t('common.close') }}
      </FluffmindButton>
      <FluffmindButton v-if="!url" type="submit" :disabled="busy || !links">
        {{ t('htmlPage.share.create') }}
      </FluffmindButton>
    </template>
  </FluffmindDialog>

  <FluffmindConfirmDialog
    v-model:open="revokeOpen"
    :title="t('htmlPage.share.revokeTitle')"
    :description="t('htmlPage.share.revokeDescription', { path: revoking?.path ?? '' })"
    :confirm-label="t('htmlPage.share.revoke')"
    :cancel-label="t('dialog.cancel')"
    :close-label="t('common.close')"
    danger
    @confirm="revoking && revoke(revoking)"
  />
</template>

<style scoped>
.share-text {
  margin: 0;
}

.share-open {
  color: var(--fm-link);
}

.share-links h3 {
  margin: 0 0 var(--fm-space-xs);
  font-size: inherit;
  color: var(--fm-ink);
}

.share-links ul {
  margin: 0;
  padding: 0;
  list-style: none;
}

.share-links li {
  display: flex;
  align-items: center;
  gap: var(--fm-space-sm);
  padding: var(--fm-space-xs) 0;
  border-top: 0.0625rem solid var(--fm-hairline);
}

.share-about {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-width: 0;
  overflow-wrap: anywhere;
}
</style>
