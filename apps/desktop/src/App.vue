<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import AppShell from './app/AppShell.vue'
import StartupOverlay from './app/StartupOverlay.vue'
import { createDesktopRuntime } from './app/app-bootstrap'
import { createStartupMaskController } from './app/startup-mask'
import { createAppLifecycle } from './app/app-lifecycle'
import { useAppDialogs } from './app/app-dialogs'
import { activeTabSubtitle, activeTabTitle } from './app/tab-meta'
import { useViewStore } from './stores/view'
import { useTabsStore } from './stores/tabs'
import { useDocumentListStore } from './stores/document-list'
import { useAiPermissionStore } from './stores/ai-permission'
import { useFilePreviewStore } from './stores/file-preview'
import { createExternalDocSync } from './services/external-doc-sync'
import { fsService } from './platform/gateways/fs'
import { notifyError } from './services/errors'
import { t } from './i18n'

const tabs = useTabsStore()
const view = useViewStore()
const documentList = useDocumentListStore()
const aiPermission = useAiPermissionStore()
const filePreview = useFilePreviewStore()

// App shell is a thin orchestrator: it owns the app sub-objects (runtime,
// dialogs, lifecycle) and the small local UI state, then lets <AppShell> render
// them. No Tauri `invoke`/`listen`, no file-path walking and no index traversal
// lives here — those moved into the app/ modules.
const runtime = createDesktopRuntime()
const dialogs = useAppDialogs()
// The lifecycle owns app teardown: its `unmount()` disposes the runtime first
// (cancels in-flight vault switch/recovery, detaches index + fs-watcher,
// deactivates plugins, destroys the editor session, releases window tracking),
// then removes its own window listeners. So onBeforeUnmount is the one place the
// composition root tears everything down.
const lifecycle = createAppLifecycle({
  windowTracking: runtime.windowTracking,
  disposeRuntime: () => runtime.dispose(),
})

const dialogState = dialogs.state

const showSettings = ref(false)
const sidebarVisible = ref(true)
const railOpen = ref(false)
const startupVisible = ref(true)
const startupMask = createStartupMaskController(
  () => { startupVisible.value = false },
  undefined,
  450,
  2500,
)

// Start the display window during setup so a fast startup cannot complete
// before the first overlay paint and make the mask appear to do nothing.
startupMask.start()

watch(runtime.ready, (ready) => {
  if (ready) startupMask.markReady()
})

const activeTitle = computed(() => activeTabTitle(tabs.activeTab))
const activeSubtitle = computed(() => activeTabSubtitle(tabs.activeTab, tabs.vault))

watch(
  () => tabs.activeId,
  () => {
    const path = tabs.activeTab?.path
    if (path) documentList.touchRecent(path)
  },
)

// A preview is a layer over the editor, not a tab, so the one gesture that has
// to dismiss it is a change of what the tabs are showing. Opening a note from
// the tree, the palette or the recent list changes `activeId`; switching vault
// replaces every tab and clears it. Closing the preview from its own button
// never goes through here, which is why it stays open while the reader is in it.
watch(
  [() => tabs.openNonce, () => tabs.vault],
  () => filePreview.close(),
)

// A newly focused/open document starts in the configured default view mode,
// so "default view on open" stays meaningful even though the live mode is a
// single window-wide value the user can still change per session.
watch(
  () => tabs.activeId,
  () => {
    view.resetToDefault()
  },
)

function onOpenFolder(path: string): void {
  runtime.onOpenFolder(path)
}

// Raised by the app-level external-change service below (and by nothing else
// since the tree stopped forwarding conflicts).
function onConflict(req: { tabId: string; path: string }): void {
  dialogs.showConflict(req.tabId, req.path)
}

// The conflict prompt asks for the reload instead of performing it (§10.2), so
// the command lives here, next to the tab store it commands.
async function onReloadConflictFromDisk(tabId: string): Promise<void> {
  // Explicit: the user chose the disk version over their own edits, so this one
  // wins even though the tab is dirty. The automatic reload after an external
  // change must not, because its read takes time and the user may start typing
  // during it.
  await tabs.reloadFromDisk(tabId, { explicit: true })
  dialogs.close()
}

// The prompt's other answer, and the one that has to outlive the prompt: "Keep
// local" records on the tab that the user has seen the file's bytes and decided
// their own text wins, so the next save writes through instead of asking the
// same question again. Closing after the answer lands, exactly as the reload
// above does — the prompt must not be gone before the choice took effect.
async function onKeepLocalConflict(tabId: string): Promise<void> {
  await tabs.keepLocalConflict(tabId)
  dialogs.close()
}

// External-edit detection lives at the app level, NOT in the file tree: the
// tree only exists while the Folders panel is shown, so a note opened from the
// Notes panel (the default view) had nobody watching the disk. An external edit
// then went unnoticed and the next save overwrote it.
const externalDocSync = createExternalDocSync({
  read: (vault, path) => fsService.read(vault, path),
  onFsChange: (cb) => fsService.onFsChange(cb),
  getVault: () => tabs.vault,
  // Every open tab with what it believes is on disk, because the change is
  // decided for every tab holding the file and not only for the one on screen
  // (L05). A tab whose file changed behind it used to keep the stale text with
  // nothing on screen to say so, and the edit made on top of it was saved over
  // the version the user never saw.
  getOpenTabs: () => tabs.tabs.map((t) => ({
    id: t.id,
    path: t.path,
    dirty: t.dirty,
    savedContent: t.savedContent,
  })),
  onMissing: (tabId, path) => {
    // Detach first, then tell the user: the order matters because the detach is
    // what stops the next save from silently recreating the vanished path.
    if (tabs.detachMissingPath(tabId)) notifyError(t('tabs.missingOnDisk', { path }))
  },
  isSelfWrite: (path, disk) => tabs.isSelfWrite(path, disk),
  isPendingMove: (path) => tabs.isPendingMove(path),
  reload: (tabId) => tabs.reloadFromDisk(tabId),
  onConflict,
})

onMounted(() => {
  runtime.start()
  lifecycle.mount()
  dialogs.installPluginDeciders()
  void externalDocSync.start()
})

onBeforeUnmount(() => {
  startupMask.dispose()
  externalDocSync.stop()
  // Single app teardown: lifecycle.unmount() disposes the runtime AND removes the
  // window listeners, so nothing (vault switch, recovery scan, fs watcher, plugins,
  // editor session) outlives the app.
  lifecycle.unmount()
})
</script>

<template>
  <AppShell
    :sidebar-visible="sidebarVisible"
    :vault-path="runtime.vaultPath.value"
    :rail-open="railOpen"
    :show-settings="showSettings"
    :active-title="activeTitle"
    :active-subtitle="activeSubtitle"
    :conflict="dialogState.kind === 'conflict' ? { tabId: dialogState.tabId, path: dialogState.path } : null"
    :plugin-permission="dialogState.kind === 'permission' ? dialogState.request : null"
    :plugin-integrity="dialogState.kind === 'integrity' ? dialogState.request : null"
    :ai-write="aiPermission.pending"
    @toggle-sidebar="sidebarVisible = !sidebarVisible"
    @open-folder="onOpenFolder"
    @pick-folder="runtime.pickFolder"
    @open-settings="showSettings = true"
    @close-settings="showSettings = false"
    @close-conflict="dialogs.close"
    @reload-conflict-disk="onReloadConflictFromDisk"
    @keep-local-conflict="onKeepLocalConflict"
    @respond-ai-write="(approved: boolean, remember: boolean) => aiPermission.respond(approved, remember)"
    @resolve-permission="dialogs.resolvePermission"
    @resolve-integrity="dialogs.resolveIntegrity"
    @toggle-rail="railOpen = !railOpen"
    @toggle-settings="showSettings = !showSettings"
  />
  <Transition name="startup-mask" appear>
    <StartupOverlay v-if="startupVisible" />
  </Transition>
</template>

<style scoped>
.startup-mask-enter-active,
.startup-mask-leave-active {
  transition: opacity 360ms var(--app-ease), filter 360ms var(--app-ease);
}
.startup-mask-enter-from,
.startup-mask-leave-to {
  opacity: 0;
  filter: blur(10px);
}
</style>
