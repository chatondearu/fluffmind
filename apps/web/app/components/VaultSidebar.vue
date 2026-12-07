<script setup lang="ts">
import {
  FluffmindButton,
  FluffmindConfirmDialog,
  FluffmindDialog,
  FluffmindDivider,
  FluffmindIconButton,
  FluffmindTextField,
} from '@fluffmind/design-system/src/components'
import { $fetch } from 'ofetch'
import { useI18n } from 'vue-i18n'

import { slugifyFolderName, type VaultTreeNode } from '../utils/vault-tree'
import { refreshVaultNotes, useVaultTree } from '../composables/useVaultTree'

const props = withDefaults(defineProps<{
  workspaceId?: string
  workspaceName?: string
  mobileOpen?: boolean
  authEnabled?: boolean
  isAuthenticated?: boolean
  authPending?: boolean
  loggingOut?: boolean
}>(), {
  workspaceId: 'default',
  workspaceName: 'Workspace',
  mobileOpen: false,
  authEnabled: false,
  isAuthenticated: false,
  authPending: false,
  loggingOut: false,
})

const emit = defineEmits<{
  navigate: []
  close: []
  login: []
  logout: []
}>()

const { t } = useI18n()
const { effective: theme, toggle: toggleTheme } = useTheme()
const vaultId = useVaultId()

const showLogin = computed(() =>
  props.authEnabled && !props.isAuthenticated && !props.authPending,
)
const showLogout = computed(() =>
  props.authEnabled && props.isAuthenticated,
)

const route = useRoute()
const workspaceLabel = computed(() => props.workspaceName?.trim() || t('shell.workspace'))

const {
  tree,
  pending,
  search,
  isExpanded,
  toggleFolder,
  ensureExpanded,
  createFolder,
} = useVaultTree(props.workspaceId ?? 'default', workspaceLabel)

const folderDialogOpen = ref(false)
const folderDialogParent = ref<string | null>(null)
const folderName = ref('')
const renameOpen = ref(false)
const renameValue = ref('')
const renameTarget = ref<VaultTreeNode | null>(null)
const deleteOpen = ref(false)
const deleteTarget = ref<VaultTreeNode | null>(null)
const mutationError = ref<string | null>(null)

const activeId = computed(() => {
  if (route.path.startsWith('/notes/') || route.path.startsWith('/v/')) {
    const slug = route.params.slug
    return Array.isArray(slug) ? slug.join('/') : String(slug ?? '')
  }
  if (route.path.startsWith('/boards/')) {
    const slug = route.params.slug
    return Array.isArray(slug) ? slug.join('/') : String(slug ?? '')
  }
  return null
})

function expandActivePath() {
  ensureExpanded('')
  const id = activeId.value
  if (!id) return
  const segments = id.split('/').slice(0, -1)
  let path = ''
  for (const segment of segments) {
    path = path ? `${path}/${segment}` : segment
    ensureExpanded(path)
  }
}

watch(activeId, () => expandActivePath(), { immediate: true })

function newPageLink(folder: string | null = null) {
  if (folder) {
    return { path: '/notes/new', query: { folder } }
  }
  return { path: '/notes/new' }
}

function onNavigate() {
  emit('navigate')
  emit('close')
}

function goNewPage(folder: string | null) {
  navigateTo(newPageLink(folder))
  onNavigate()
}

function requestNewFolder(parent: string | null) {
  folderDialogParent.value = parent
  folderName.value = ''
  folderDialogOpen.value = true
}

async function confirmNewFolder() {
  const name = folderName.value.trim()
  if (!name) return
  folderDialogOpen.value = false
  await createFolder(folderDialogParent.value, name)
}

function requestRename(node: VaultTreeNode) {
  renameTarget.value = node
  renameValue.value = node.kind === 'folder' ? node.name : node.title
  renameOpen.value = true
}

function requestDelete(node: VaultTreeNode) {
  deleteTarget.value = node
  deleteOpen.value = true
}

const deleteDescription = computed(() => {
  const node = deleteTarget.value
  if (!node) return ''
  if (node.kind === 'folder') {
    return t('sidebar.deleteFolderConfirm', { name: node.name })
  }
  return t('sidebar.deleteNoteConfirm', { title: node.title })
})

async function confirmRename() {
  const node = renameTarget.value
  const name = renameValue.value.trim()
  if (!node || !name) return
  renameOpen.value = false
  mutationError.value = null

  try {
    const slug = slugifyFolderName(name)
    if (!slug) return

    if (node.kind === 'page' && node.noteId) {
      const parent = node.noteId.includes('/') ? node.noteId.split('/').slice(0, -1).join('/') : ''
      const newId = parent ? `${parent}/${slug}` : slug
      await $fetch(`/api/notes/${node.noteId}`, { method: 'PATCH', body: { newId } })
      if (activeId.value === node.noteId) {
        await navigateTo(notePath(vaultId.value, newId))
      }
    } else if (node.kind === 'folder') {
      const parent = node.path.includes('/') ? node.path.split('/').slice(0, -1).join('/') : ''
      const newPath = parent ? `${parent}/${slug}` : slug
      await $fetch(`/api/folders/${node.path}`, { method: 'PATCH', body: { newPath } })
    }

    await refreshVaultNotes()
  } catch (error) {
    mutationError.value = extractErrorMessage(error)
  }
}

async function confirmDelete() {
  const node = deleteTarget.value
  if (!node) return
  mutationError.value = null

  try {
    // `body: {}` sends JSON: the Rust front door refuses other writes (CSRF guard).
    if (node.kind === 'page' && node.noteId) {
      await $fetch(`/api/notes/${node.noteId}`, { method: 'DELETE', body: {} })
      if (activeId.value === node.noteId) {
        await navigateTo('/')
      }
    } else if (node.kind === 'folder') {
      await $fetch(`/api/folders/${node.path}?recursive=1`, { method: 'DELETE', body: {} })
      if (activeId.value?.startsWith(`${node.path}/`)) {
        await navigateTo('/')
      }
    }

    await refreshVaultNotes()
  } catch (error) {
    mutationError.value = extractErrorMessage(error)
  }
}

function extractErrorMessage(err: unknown): string {
  const asRecord = err as { data?: { statusMessage?: string }, statusMessage?: string }
  return asRecord?.data?.statusMessage ?? asRecord?.statusMessage ?? t('sidebar.actionFailed')
}
</script>

<template>
  <!-- The sidebar landmark (DESIGN.md § Accessibility); UI-3 restyles it into the shell. -->
  <nav
    :aria-label="t('sidebar.landmark')"
    class="md3-sidebar h-full min-h-0"
    :class="mobileOpen ? 'fixed inset-y-0 left-0 z-40 shadow-md3-2' : 'hidden md:flex'"
  >
    <div class="flex items-center justify-between gap-2 px-4 py-4">
      <NuxtLink to="/" class="block min-w-0 flex-1" @click="onNavigate">
        <p class="md3-title-md truncate text-on-surface">
          {{ t('shell.appName') }}
        </p>
      </NuxtLink>
      <VaultContextMenu
        :node="{ kind: 'folder', name: workspaceLabel, path: '', href: '/', title: workspaceLabel, children: [] }"
        @new-page="goNewPage(null)"
        @new-folder="requestNewFolder(null)"
      />
    </div>

    <div class="px-3 pb-3">
      <FluffmindTextField
        v-model="search"
        type="search"
        :placeholder="t('sidebar.searchPlaceholder')"
      />
    </div>

    <FluffmindDivider />

    <div class="min-h-0 flex-1 overflow-y-auto px-3 py-3">
      <p v-if="pending" class="px-3 py-2 md3-label-md">
        {{ t('sidebar.loading') }}
      </p>
      <p v-else-if="mutationError" class="px-3 py-2 text-sm text-error">
        {{ mutationError }}
      </p>
      <ul v-else class="m-0 flex list-none flex-col gap-0.5 p-0">
        <VaultTreeItem
          v-for="node in tree"
          :key="node.path || 'root'"
          :node="node"
          :depth="0"
          :active-id="activeId"
          :is-expanded="isExpanded"
          @toggle="toggleFolder"
          @new-page="goNewPage"
          @new-folder="requestNewFolder"
          @rename="requestRename"
          @delete="requestDelete"
          @navigate="onNavigate"
        />
      </ul>
    </div>

    <FluffmindDivider />

    <div class="flex flex-col gap-1 px-3 py-3">
      <FluffmindButton variant="secondary" size="sm" class="w-full" as-child>
        <NuxtLink to="/graph" @click="onNavigate">
          {{ t('sidebar.graph') }}
        </NuxtLink>
      </FluffmindButton>

      <div class="flex items-center gap-1">
        <FluffmindButton variant="ghost" size="sm" class="w-full" as-child>
          <NuxtLink to="/settings/appearance" class="flex-1" @click="onNavigate">
            <span class="i-lucide-settings" aria-hidden="true" />
            {{ t('shell.settings') }}
          </NuxtLink>
        </FluffmindButton>
        <FluffmindIconButton
          :label="theme === 'dark' ? t('sidebar.lightTheme') : t('sidebar.darkTheme')"
          @click="toggleTheme"
        >
          <span :class="theme === 'dark' ? 'i-lucide-sun' : 'i-lucide-moon'" aria-hidden="true" />
        </FluffmindIconButton>
      </div>

      <FluffmindButton
        v-if="showLogin"
        variant="secondary"
        size="sm"
        class="w-full"
        @click="emit('login'); onNavigate()"
      >
        {{ t('sidebar.signIn') }}
      </FluffmindButton>

      <FluffmindButton
        v-if="showLogout"
        variant="secondary"
        size="sm"
        class="w-full"
        :disabled="loggingOut"
        @click="emit('logout'); onNavigate()"
      >
        {{ loggingOut ? t('sidebar.signingOut') : t('sidebar.signOut') }}
      </FluffmindButton>
    </div>

    <FluffmindDialog
      v-model:open="folderDialogOpen"
      :title="t('dialog.newFolder')"
      :description="t('dialog.newFolderDescription')"
      :close-label="t('common.close')"
      @submit="confirmNewFolder"
    >
      <FluffmindTextField v-model="folderName" :label="t('dialog.folderName')" autocomplete="off" />
      <template #actions>
        <FluffmindButton variant="secondary" @click="folderDialogOpen = false">
          {{ t('dialog.cancel') }}
        </FluffmindButton>
        <FluffmindButton type="submit" :disabled="!folderName.trim()">
          {{ t('dialog.create') }}
        </FluffmindButton>
      </template>
    </FluffmindDialog>

    <FluffmindDialog
      v-model:open="renameOpen"
      :title="t('dialog.rename')"
      :description="renameTarget?.kind === 'folder' ? t('sidebar.renameFolderHelp') : t('sidebar.renameNoteHelp')"
      :close-label="t('common.close')"
      @submit="confirmRename"
    >
      <FluffmindTextField v-model="renameValue" :label="t('dialog.newName')" autocomplete="off" />
      <template #actions>
        <FluffmindButton variant="secondary" @click="renameOpen = false">
          {{ t('dialog.cancel') }}
        </FluffmindButton>
        <FluffmindButton type="submit" :disabled="!renameValue.trim()">
          {{ t('dialog.rename') }}
        </FluffmindButton>
      </template>
    </FluffmindDialog>

    <FluffmindConfirmDialog
      v-model:open="deleteOpen"
      danger
      :title="t('sidebar.deleteTitle')"
      :description="deleteDescription"
      :confirm-label="t('sidebar.delete')"
      :cancel-label="t('dialog.cancel')"
      :close-label="t('common.close')"
      @confirm="confirmDelete"
    />
  </nav>
</template>
