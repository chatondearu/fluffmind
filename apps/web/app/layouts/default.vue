<script setup lang="ts">
import { useMediaQuery } from '@vueuse/core'
import { useI18n } from 'vue-i18n'

// The app shell (PRD-044 UI-3, prototype renderShell): skip link, the "Vault" sidebar, the
// top bar, `main`, the "Linked notes" rail. Below 768px the sidebar is a drawer and the
// top bar a bottom bar, rendered after `main` so the focus order follows what you see.
const { t } = useI18n()
const route = useRoute()
// Same breakpoint as shell.css (768px).
const mobile = useMediaQuery('(max-width: 47.99rem)')
const { state, currentNote, toggleSidebar, toggleMarkdown } = useShell()
const palette = usePalette()
const viewTitle = useState('view-title', () => '')
// The vault's sidebar, bars and dialogs are mounted per vault: each fetches its own vault's
// notes once, and nothing of one vault shows in another. A page whose URL names no vault
// waits for the session's vault list (none mounted while `vaultId` is empty).
const vaultId = useVaultId()
void loadVaults()

function closeDrawer(focusToggle = true) {
  if (!state.value.drawerOpen) return
  state.value.drawerOpen = false
  if (focusToggle) nextTick(() => document.getElementById('drawer-toggle')?.focus())
}

watch(() => route.fullPath, () => closeDrawer(false))
watch(mobile, () => closeDrawer(false))
// The drawer takes the focus when it opens (DESIGN.md § Accessibility).
watch(() => state.value.drawerOpen, async (open) => {
  if (!open) return
  await nextTick()
  document.querySelector<HTMLElement>('.sidebar a, .sidebar button')?.focus()
})

function onKeydown(event: KeyboardEvent) {
  const mod = (event.metaKey || event.ctrlKey) && !event.altKey
  const key = event.key.toLowerCase()
  if (mod && key === '\\') {
    event.preventDefault()
    toggleSidebar()
  }
  // ⌘K: the command palette (again: closes it); ⌘O: the quick switcher (UI-4).
  else if (mod && !event.shiftKey && key === 'k') {
    event.preventDefault()
    if (palette.request.value) palette.close()
    else palette.open('all')
  }
  else if (mod && !event.shiftKey && key === 'o') {
    event.preventDefault()
    palette.open('notes')
  }
  else if (mod && event.shiftKey && key === 'm') {
    event.preventDefault()
    toggleMarkdown()
  }
  // A menu or a dialog closes first.
  else if (event.key === 'Escape' && state.value.drawerOpen && !document.querySelector('[role="menu"], [role="dialog"]')) {
    closeDrawer()
  }
}

// iOS Safari ignores interactive-widget=resizes-content: lift the shell (and its bottom
// bar) by the part of the layout viewport the on-screen keyboard hides.
function fitKeyboard() {
  const vv = window.visualViewport
  if (vv) document.documentElement.style.setProperty('--keyboard-inset', `${Math.max(0, window.innerHeight - vv.height - vv.offsetTop)}px`)
}

onMounted(() => {
  document.addEventListener('keydown', onKeydown)
  window.visualViewport?.addEventListener('resize', fitKeyboard)
  window.visualViewport?.addEventListener('scroll', fitKeyboard)
})
onBeforeUnmount(() => {
  document.removeEventListener('keydown', onKeydown)
  window.visualViewport?.removeEventListener('resize', fitKeyboard)
  window.visualViewport?.removeEventListener('scroll', fitKeyboard)
})
</script>

<template>
  <div>
    <a class="skip-link" href="#main">{{ t('shell.skip') }}</a>
    <div class="shell" :class="{ 'sidebar-hidden': state.sidebarHidden && !mobile, 'drawer-open': state.drawerOpen && mobile }">
      <VaultSidebar v-if="vaultId" :key="vaultId" :mobile="mobile" />
      <div v-if="state.drawerOpen && mobile" class="scrim" @click="closeDrawer()" />
      <div class="shell-main">
        <div v-if="mobile" class="mobile-head">
          <span class="mobile-title" data-testid="mobile-title">{{ viewTitle }}</span>
        </div>
        <ShellTopBar v-else-if="vaultId" :key="vaultId" :mobile="false" />
        <div class="workspace">
          <main id="main" class="workspace-main" tabindex="-1">
            <ShellGithubBanner v-if="vaultId" :key="vaultId" :vault="vaultId" />
            <slot />
          </main>
          <ShellNoteRail v-if="currentNote && !state.railHidden" :id="currentNote.id" :key="`${currentNote.vault}:${currentNote.id}`" :vault="currentNote.vault" />
        </div>
        <ShellTopBar v-if="mobile && vaultId" :key="vaultId" :mobile="true" />
      </div>
    </div>
    <template v-if="vaultId">
      <ShellNoteDialogs :key="vaultId" />
      <ShellCommandPalette :key="vaultId" />
      <ShellHistoryPanel :key="vaultId" />
    </template>
  </div>
</template>
