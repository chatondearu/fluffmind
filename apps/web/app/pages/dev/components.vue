<script setup lang="ts">
// Components demo (UI-2): every design-system component in its states, for
// `cda-design-loop` and for UI-3…UI-9 to copy from. `nuxi dev` only.
import {
  FluffmindButton,
  FluffmindCheckbox,
  FluffmindConfirmDialog,
  FluffmindDialog,
  FluffmindIconButton,
  FluffmindMenu,
  FluffmindMenuItem,
  FluffmindMenuLabel,
  FluffmindMenuSeparator,
  FluffmindRadioGroup,
  FluffmindSecretBox,
  FluffmindSegmentedControl,
  FluffmindSelect,
  FluffmindTabs,
  FluffmindTextArea,
  FluffmindTextField,
  useToast,
} from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()
const { show } = useToast()

const name = ref('')
const nameError = ref('')
const path = ref('guides/onboarding')
const scope = ref('write')
const snapshots = ref('commit')
const orphans = ref(true)
const notes = ref('')
const mode = ref('rendered')
const rail = ref('backlinks')
const renameOpen = ref(false)
const renameValue = ref('')
const renameError = ref('')
const deleteOpen = ref(false)
const removeOpen = ref(false)
const endpoint = 'http://127.0.0.1:8788/mcp'

function openVault() {
  nameError.value = name.value.trim() ? '' : 'Give the vault a name.'
}

function rename() {
  if (renameValue.value.trim() === 'index') {
    renameError.value = 'A note already exists at index.md.'
    return
  }
  renameOpen.value = false
  show(`Renamed to ${renameValue.value}`)
}
</script>

<template>
  <main class="mx-auto grid max-w-[var(--fm-settings-content-width)] gap-10 px-4 py-8 md:px-8">
    <h1 class="m-0 text-h1 font-semibold text-ink">
      Components
    </h1>

    <section class="grid gap-3">
      <h2 class="m-0 text-h3 font-semibold text-ink">
        Buttons
      </h2>
      <div class="flex flex-wrap items-center gap-2">
        <FluffmindButton>Create token</FluffmindButton>
        <FluffmindButton variant="secondary">
          Snapshot now
        </FluffmindButton>
        <FluffmindButton variant="ghost">
          <span class="i-lucide-plus" aria-hidden="true" /> Add property
        </FluffmindButton>
        <FluffmindButton variant="danger">
          Revoke
        </FluffmindButton>
        <FluffmindButton variant="danger-fill">
          Delete
        </FluffmindButton>
        <FluffmindButton disabled>
          Disabled
        </FluffmindButton>
        <FluffmindButton size="lg">
          Open vault
        </FluffmindButton>
        <FluffmindButton variant="secondary" as-child>
          <NuxtLink to="/settings/appearance">A link styled as a button</NuxtLink>
        </FluffmindButton>
      </div>
      <div class="flex items-center gap-1">
        <FluffmindIconButton label="Search">
          <span class="i-lucide-search" aria-hidden="true" />
        </FluffmindIconButton>
        <FluffmindIconButton label="New note">
          <span class="i-lucide-plus" aria-hidden="true" />
        </FluffmindIconButton>
        <FluffmindIconButton label="Toggle linked notes" :aria-pressed="true">
          <span class="i-lucide-panel-right" aria-hidden="true" />
        </FluffmindIconButton>
      </div>
    </section>

    <section class="grid gap-3">
      <h2 class="m-0 text-h3 font-semibold text-ink">
        Fields
      </h2>
      <form class="grid max-w-120 gap-4" @submit.prevent="openVault">
        <FluffmindTextField v-model="name" label="Name" :error="nameError" />
        <FluffmindTextField v-model="path" label="Folder path" help="A folder on this computer; it is created if missing." />
        <FluffmindSelect
          v-model="scope"
          label="Scope"
          :options="[{ value: 'read', label: 'Read only' }, { value: 'write', label: 'Read + write' }]"
        />
        <FluffmindRadioGroup
          v-model="snapshots"
          label="Snapshots"
          help="Git commits of the vault, every few minutes."
          :options="[{ value: 'off', label: 'Off' }, { value: 'commit', label: 'Commit' }, { value: 'sync', label: 'Commit and push' }]"
        />
        <FluffmindCheckbox v-model="orphans" label="Show orphans" help="Notes with no links." />
        <FluffmindTextArea v-model="notes" label="Description" />
        <div>
          <FluffmindButton type="submit" size="lg">
            Open vault
          </FluffmindButton>
        </div>
      </form>
    </section>

    <section class="grid gap-3">
      <h2 class="m-0 text-h3 font-semibold text-ink">
        Segmented control and tabs
      </h2>
      <div>
        <FluffmindSegmentedControl
          v-model="mode"
          label="Editor mode"
          :options="[{ value: 'rendered', label: 'Rendered' }, { value: 'markdown', label: 'Markdown', icon: 'i-lucide-code' }]"
        />
      </div>
      <FluffmindTabs
        v-model="rail"
        label="Linked notes"
        :tabs="[{ value: 'backlinks', label: 'Backlinks 2' }, { value: 'outgoing', label: 'Outgoing 3' }, { value: 'outline', label: 'Outline' }]"
      >
        <template #backlinks>
          <p class="m-0 text-caption text-slate">
            Roadmap · Weekly review
          </p>
        </template>
        <template #outgoing>
          <p class="m-0 text-caption text-slate">
            index · sprint-board · Glossary
          </p>
        </template>
        <template #outline>
          <p class="m-0 text-caption text-slate">
            Day one · Week one
          </p>
        </template>
      </FluffmindTabs>
    </section>

    <section class="grid gap-3">
      <h2 class="m-0 text-h3 font-semibold text-ink">
        Menus, dialogs and toasts
      </h2>
      <div class="flex flex-wrap items-center gap-2">
        <FluffmindMenu label="Switch vault">
          <template #trigger>
            <FluffmindButton variant="ghost">
              Vault: Handbook <span class="i-lucide-chevron-down" aria-hidden="true" />
            </FluffmindButton>
          </template>
          <FluffmindMenuLabel>Vaults</FluffmindMenuLabel>
          <FluffmindMenuItem icon="i-lucide-check">
            Handbook
          </FluffmindMenuItem>
          <FluffmindMenuItem hint="agents">
            neomind
          </FluffmindMenuItem>
          <FluffmindMenuItem hint="read-only">
            Archive
          </FluffmindMenuItem>
          <FluffmindMenuSeparator />
          <FluffmindMenuItem icon="i-lucide-plus">
            Add vault…
          </FluffmindMenuItem>
        </FluffmindMenu>

        <FluffmindMenu label="Roadmap" align="end">
          <template #trigger>
            <FluffmindIconButton label="More actions for Roadmap">
              <span class="i-lucide-ellipsis" aria-hidden="true" />
            </FluffmindIconButton>
          </template>
          <FluffmindMenuItem icon="i-lucide-link" @select="show('Copied: [[roadmap]]')">
            Copy link
          </FluffmindMenuItem>
          <FluffmindMenuItem icon="i-lucide-pencil" @select="renameValue = 'roadmap'; renameError = ''; renameOpen = true">
            Rename…
          </FluffmindMenuItem>
          <FluffmindMenuItem icon="i-lucide-trash-2" danger @select="deleteOpen = true">
            Delete…
          </FluffmindMenuItem>
        </FluffmindMenu>

        <FluffmindButton variant="danger" @click="removeOpen = true">
          Remove vault…
        </FluffmindButton>
        <FluffmindButton variant="secondary" @click="show('Snapshot saved.')">
          Info toast
        </FluffmindButton>
        <FluffmindButton variant="secondary" @click="show('Snapshot failed: git is not installed.', 'error')">
          Error toast
        </FluffmindButton>
      </div>
      <FluffmindSecretBox
        :value="endpoint"
        copy-label="Copy MCP endpoint"
        :copied-message="t('common.copied', { value: endpoint })"
        :copy-failed-message="t('common.copyFailed')"
      />
    </section>

    <FluffmindDialog v-model:open="renameOpen" title="Rename note" :close-label="t('common.close')" @submit="rename">
      <FluffmindTextField v-model="renameValue" label="File path" :error="renameError" help="Without .md; folders with /." />
      <template #actions>
        <FluffmindButton variant="secondary" @click="renameOpen = false">
          {{ t('dialog.cancel') }}
        </FluffmindButton>
        <FluffmindButton type="submit">
          {{ t('dialog.rename') }}
        </FluffmindButton>
      </template>
    </FluffmindDialog>

    <FluffmindConfirmDialog
      v-model:open="deleteOpen"
      danger
      title="Delete Roadmap?"
      description="The file roadmap.md is deleted from the vault folder. Git keeps its history."
      confirm-label="Delete"
      :cancel-label="t('dialog.cancel')"
      :close-label="t('common.close')"
      @confirm="show('Deleted roadmap.md')"
    />

    <FluffmindConfirmDialog
      v-model:open="removeOpen"
      danger
      title="Remove Handbook?"
      description="The vault leaves FluffMind; its folder and files stay on disk."
      confirm-value="Handbook"
      confirm-value-label="Type Handbook to confirm"
      confirm-label="Remove vault"
      :cancel-label="t('dialog.cancel')"
      :close-label="t('common.close')"
      @confirm="show('Handbook removed.')"
    />
  </main>
</template>
